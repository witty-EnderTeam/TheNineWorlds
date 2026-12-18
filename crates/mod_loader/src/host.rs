use bevy::prelude::*;
use nw_core::{ModDisabled, StableObjectId};
use nw_mod_api::{GameContext, IGameHost};
use stabby::string::String as SString;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
enum HostCommand {
    SpawnEntity {
        owner: String,
        name: String,
    },
    SetObjectEnabled {
        owner: String,
        object_id: String,
        enabled: bool,
    },
    RemoveOwner(String),
}

#[derive(Resource, Clone, Default)]
pub struct HostCommandQueue(Arc<Mutex<Vec<HostCommand>>>);

#[derive(Resource, Default)]
pub(crate) struct ModObjectVisibility(HashMap<String, HashMap<String, bool>>);

impl ModObjectVisibility {
    fn is_enabled(&self, object_id: &str) -> bool {
        self.0
            .values()
            .filter_map(|owned_objects| owned_objects.get(object_id))
            .all(|enabled| *enabled)
    }
}

#[derive(Component)]
pub struct ModSpawnedEntity {
    pub owner: String,
    pub name: String,
}

/// Mod host implementation backed by commands applied on Bevy's main schedule.
#[derive(Clone)]
pub struct GameHost {
    commands: HostCommandQueue,
    owner: String,
}

impl GameHost {
    pub fn new(commands: HostCommandQueue) -> Self {
        Self {
            commands,
            owner: String::new(),
        }
    }

    pub fn for_mod(&self, owner: impl Into<String>) -> Self {
        Self {
            commands: self.commands.clone(),
            owner: owner.into(),
        }
    }

    pub fn remove_mod_contributions(&self, owner: impl Into<String>) {
        self.push_command(HostCommand::RemoveOwner(owner.into()));
    }

    fn push_command(&self, command: HostCommand) -> bool {
        match self.commands.0.lock() {
            Ok(mut commands) => {
                commands.push(command);
                true
            }
            Err(error) => {
                error!("Mod host command queue is unavailable: {error}");
                false
            }
        }
    }
}

impl IGameHost for GameHost {
    extern "C" fn log(&self, msg: SString) {
        info!("[mod:{}] {}", self.owner, msg.as_str());
    }

    extern "C" fn spawn_entity(&self, name: SString) -> bool {
        let name = name.as_str().trim();
        if name.is_empty() {
            return false;
        }

        self.push_command(HostCommand::SpawnEntity {
            owner: self.owner.clone(),
            name: name.to_owned(),
        })
    }

    extern "C" fn set_object_enabled(&self, object_id: SString, enabled: bool) -> bool {
        let object_id = object_id.as_str().trim();
        if object_id.is_empty() {
            return false;
        }

        self.push_command(HostCommand::SetObjectEnabled {
            owner: self.owner.clone(),
            object_id: object_id.to_owned(),
            enabled,
        })
    }

    extern "C" fn register_tick_handler(&self) {
        info!("[mod:{}] Registered tick handler", self.owner);
    }
}

pub(crate) fn apply_host_commands(
    mut commands: Commands,
    host_commands: Res<HostCommandQueue>,
    mut object_visibility: ResMut<ModObjectVisibility>,
    mut stable_objects: Query<(
        Entity,
        &StableObjectId,
        &mut Visibility,
        Option<&ModDisabled>,
    )>,
    spawned_entities: Query<(Entity, &ModSpawnedEntity)>,
) {
    let queued = match host_commands.0.lock() {
        Ok(mut queue) => std::mem::take(&mut *queue),
        Err(error) => {
            error!("Mod host command queue is unavailable: {error}");
            return;
        }
    };

    let mut spawned_this_update: HashMap<String, Vec<Entity>> = HashMap::new();
    for command in queued {
        match command {
            HostCommand::SpawnEntity { owner, name } => {
                let entity = commands
                    .spawn(ModSpawnedEntity {
                        owner: owner.clone(),
                        name,
                    })
                    .id();
                spawned_this_update.entry(owner).or_default().push(entity);
            }
            HostCommand::SetObjectEnabled {
                owner,
                object_id,
                enabled,
            } => {
                object_visibility
                    .0
                    .entry(owner)
                    .or_default()
                    .insert(object_id, enabled);
            }
            HostCommand::RemoveOwner(owner) => {
                object_visibility.0.remove(&owner);
                if let Some(entities) = spawned_this_update.remove(&owner) {
                    for entity in entities {
                        commands.entity(entity).despawn();
                    }
                }
                for (entity, spawned) in &spawned_entities {
                    if spawned.owner == owner {
                        commands.entity(entity).despawn();
                    }
                }
            }
        }
    }

    for (entity, object_id, mut visibility, disabled) in &mut stable_objects {
        if object_visibility.is_enabled(object_id.as_str()) {
            *visibility = Visibility::Inherited;
            if disabled.is_some() {
                commands.entity(entity).remove::<ModDisabled>();
            }
        } else {
            *visibility = Visibility::Hidden;
            if disabled.is_none() {
                commands.entity(entity).insert(ModDisabled);
            }
        }
    }
}

pub fn create_game_context(host: GameHost) -> GameContext {
    stabby::sync::Arc::new(host).into()
}

#[cfg(test)]
mod tests {
    use super::{GameHost, HostCommandQueue, ModSpawnedEntity, apply_host_commands};
    use bevy::prelude::*;
    use nw_core::{ModDisabled, StableObjectId};
    use nw_mod_api::IGameHost;
    use stabby::string::String as SString;

    #[test]
    fn mod_object_visibility_is_owned_and_restored_on_unload() {
        let queue = HostCommandQueue::default();
        let mut app = App::new();
        app.insert_resource(queue.clone())
            .init_resource::<super::ModObjectVisibility>()
            .add_systems(Update, apply_host_commands);
        let object = app
            .world_mut()
            .spawn((
                StableObjectId::new("nine_worlds:test_object"),
                Visibility::Inherited,
            ))
            .id();
        let host = GameHost::new(queue.clone()).for_mod("test-mod");

        assert!(host.set_object_enabled(SString::from("nine_worlds:test_object"), false));
        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(object).unwrap(),
            Visibility::Hidden
        );
        assert!(app.world().get::<ModDisabled>(object).is_some());

        let other_host = GameHost::new(queue.clone()).for_mod("other-mod");
        assert!(other_host.set_object_enabled(SString::from("nine_worlds:test_object"), false));
        assert!(host.set_object_enabled(SString::from("nine_worlds:test_object"), true));
        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(object).unwrap(),
            Visibility::Hidden
        );

        other_host.remove_mod_contributions("other-mod");
        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(object).unwrap(),
            Visibility::Inherited
        );
        assert!(app.world().get::<ModDisabled>(object).is_none());
    }

    #[test]
    fn unloading_mod_removes_entities_it_spawned() {
        let queue = HostCommandQueue::default();
        let mut app = App::new();
        app.insert_resource(queue.clone())
            .init_resource::<super::ModObjectVisibility>()
            .add_systems(Update, apply_host_commands);
        let host = GameHost::new(queue).for_mod("test-mod");

        assert!(host.spawn_entity(SString::from("test entity")));
        app.update();
        let spawned = app
            .world_mut()
            .query::<&ModSpawnedEntity>()
            .single(app.world())
            .unwrap();
        assert_eq!(spawned.owner, "test-mod");
        assert_eq!(spawned.name, "test entity");

        host.remove_mod_contributions("test-mod");
        app.update();
        let mut query = app.world_mut().query::<&ModSpawnedEntity>();
        assert_eq!(query.iter(app.world()).count(), 0);

        assert!(host.spawn_entity(SString::from("transient entity")));
        host.remove_mod_contributions("test-mod");
        app.update();
        let mut query = app.world_mut().query::<&ModSpawnedEntity>();
        assert_eq!(query.iter(app.world()).count(), 0);
    }

    #[cfg(target_os = "windows")]
    #[test]
    #[ignore = "run after cargo build -p remove-world-pillar"]
    fn compiled_pillar_mod_disables_and_restores_the_stable_object() {
        use super::ModObjectVisibility;
        use crate::runtime::ModManager;
        use nw_core::WORLD_PILLAR_OBJECT_ID;
        use std::fs;
        use std::time::{SystemTime, UNIX_EPOCH};

        let workspace = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let local_dll = workspace
            .join("mods")
            .join("remove-world-pillar")
            .join("target")
            .join("debug")
            .join("remove_world_pillar.dll");
        let workspace_dll = workspace
            .join("target")
            .join("debug")
            .join("remove_world_pillar.dll");
        let dll = if local_dll.is_file() {
            local_dll
        } else {
            workspace_dll
        };
        assert!(
            dll.is_file(),
            "build the pillar mod first: {}",
            dll.display()
        );

        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let install_dir = std::env::temp_dir().join(format!(
            "nine-worlds-pillar-mod-{}-{nonce}",
            std::process::id()
        ));
        let queue = HostCommandQueue::default();
        let mut app = App::new();
        app.insert_resource(queue.clone())
            .init_resource::<ModObjectVisibility>()
            .add_systems(Update, apply_host_commands);
        let pillar = app
            .world_mut()
            .spawn((
                StableObjectId::new(WORLD_PILLAR_OBJECT_ID),
                Visibility::Inherited,
            ))
            .id();

        let mut manager = ModManager::new(install_dir.clone());
        manager.set_host(GameHost::new(queue));
        let mod_name = manager.install_mod_library(&dll).unwrap();
        manager.enable_mod(&mod_name).unwrap();
        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(pillar).unwrap(),
            Visibility::Hidden
        );
        assert!(app.world().get::<ModDisabled>(pillar).is_some());

        manager.unload_mod(&mod_name).unwrap();
        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(pillar).unwrap(),
            Visibility::Inherited
        );
        assert!(app.world().get::<ModDisabled>(pillar).is_none());
        fs::remove_dir_all(install_dir).unwrap();
    }
}

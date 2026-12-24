use bevy::prelude::*;
use nw_core::{
    GameDrivenTransform, ModDisabled, ModEntityOverrides, StableObjectId, StableObjectIds,
    TransformOriginal, is_valid_entity_position, is_valid_entity_rotation, is_valid_entity_scale,
};
use nw_mod_api::{API_VERSION, GameContext, IGameHost};
use stabby::string::String as SString;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
enum HostCommand {
    SpawnEntity {
        owner: String,
        id: String,
    },
    SetEntityVisible {
        owner: String,
        object_id: String,
        visible: bool,
    },
    SetEntityTranslation {
        owner: String,
        object_id: String,
        translation: [f32; 3],
    },
    SetEntityRotation {
        owner: String,
        object_id: String,
        yaw_deg: f32,
        pitch_deg: f32,
        roll_deg: f32,
    },
    SetEntityScale {
        owner: String,
        object_id: String,
        scale: [f32; 3],
    },
    RemoveOwner(String),
}

#[derive(Resource, Clone, Default)]
pub struct HostCommandQueue(Arc<Mutex<Vec<HostCommand>>>);

/// Visibility rules owned per mod, plus the visibility saved before the first
/// rule so the entity can return to its own state after the last rule is gone.
#[derive(Resource, Default)]
pub(crate) struct ModObjectVisibility {
    rules: HashMap<String, HashMap<String, bool>>,
    originals: HashMap<String, Visibility>,
}

impl ModObjectVisibility {
    fn is_enabled(&self, object_id: &str) -> bool {
        self.rules
            .values()
            .filter_map(|owned_objects| owned_objects.get(object_id))
            .all(|enabled| *enabled)
    }

    fn has_rule(&self, object_id: &str) -> bool {
        self.rules
            .values()
            .any(|owned_objects| owned_objects.contains_key(object_id))
    }

    fn remove_owner(&mut self, owner: &str) {
        self.rules.remove(owner);
    }
}

#[derive(Component)]
pub struct ModSpawnedEntity {
    pub owner: String,
    pub id: String,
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

    fn parse_object_id(&self, raw_id: &SString) -> Option<StableObjectId> {
        match StableObjectId::parse(raw_id.as_str().trim()) {
            Ok(object_id) => Some(object_id),
            Err(error) => {
                warn!("[mod:{}] {error}", self.owner);
                None
            }
        }
    }
}

impl IGameHost for GameHost {
    extern "C" fn api_version(&self) -> u32 {
        API_VERSION
    }

    extern "C" fn log(&self, msg: SString) {
        info!("[mod:{}] {}", self.owner, msg.as_str());
    }

    extern "C" fn spawn_entity(&self, id: SString) -> bool {
        let Some(object_id) = self.parse_object_id(&id) else {
            return false;
        };
        if object_id.is_reserved() {
            warn!(
                "[mod:{}] Cannot spawn entity in reserved namespace '{}': {}",
                self.owner,
                object_id.namespace(),
                object_id.as_str()
            );
            return false;
        }

        self.push_command(HostCommand::SpawnEntity {
            owner: self.owner.clone(),
            id: object_id.as_str().to_owned(),
        })
    }

    extern "C" fn set_entity_visible(&self, object_id: SString, visible: bool) -> bool {
        let Some(object_id) = self.parse_object_id(&object_id) else {
            return false;
        };

        self.push_command(HostCommand::SetEntityVisible {
            owner: self.owner.clone(),
            object_id: object_id.as_str().to_owned(),
            visible,
        })
    }

    extern "C" fn set_entity_position(&self, object_id: SString, x: f32, y: f32, z: f32) -> bool {
        let Some(object_id) = self.parse_object_id(&object_id) else {
            return false;
        };
        let translation = [x, y, z];
        if !is_valid_entity_position(translation) {
            warn!(
                "[mod:{}] Rejected position for {}: values must be finite and within {} units",
                self.owner,
                object_id.as_str(),
                nw_core::MAX_ENTITY_POSITION
            );
            return false;
        }

        self.push_command(HostCommand::SetEntityTranslation {
            owner: self.owner.clone(),
            object_id: object_id.as_str().to_owned(),
            translation,
        })
    }

    extern "C" fn set_entity_rotation_deg(
        &self,
        object_id: SString,
        yaw_deg: f32,
        pitch_deg: f32,
        roll_deg: f32,
    ) -> bool {
        let Some(object_id) = self.parse_object_id(&object_id) else {
            return false;
        };
        if !is_valid_entity_rotation(yaw_deg, pitch_deg, roll_deg) {
            warn!(
                "[mod:{}] Rejected rotation for {}: angles must be finite and within {} degrees",
                self.owner,
                object_id.as_str(),
                nw_core::MAX_ENTITY_ROTATION_DEGREES
            );
            return false;
        }

        self.push_command(HostCommand::SetEntityRotation {
            owner: self.owner.clone(),
            object_id: object_id.as_str().to_owned(),
            yaw_deg,
            pitch_deg,
            roll_deg,
        })
    }

    extern "C" fn set_entity_scale(&self, object_id: SString, x: f32, y: f32, z: f32) -> bool {
        let Some(object_id) = self.parse_object_id(&object_id) else {
            return false;
        };
        let scale = [x, y, z];
        if !is_valid_entity_scale(scale) {
            warn!(
                "[mod:{}] Rejected scale for {}: values must be between {} and {}",
                self.owner,
                object_id.as_str(),
                nw_core::MIN_ENTITY_SCALE,
                nw_core::MAX_ENTITY_SCALE
            );
            return false;
        }

        self.push_command(HostCommand::SetEntityScale {
            owner: self.owner.clone(),
            object_id: object_id.as_str().to_owned(),
            scale,
        })
    }
}

fn entity_ids<'a>(
    singular: Option<&'a StableObjectId>,
    plural: Option<&'a StableObjectIds>,
) -> impl Iterator<Item = &'a str> {
    singular
        .map(|id| id.as_str())
        .into_iter()
        .chain(plural.into_iter().flat_map(|ids| ids.iter().map(|id| id.as_str())))
}

#[allow(clippy::type_complexity)]
pub(crate) fn apply_host_commands(
    mut commands: Commands,
    host_commands: Res<HostCommandQueue>,
    mut object_visibility: ResMut<ModObjectVisibility>,
    mut overrides: ResMut<ModEntityOverrides>,
    mut stable_objects: Query<(
        Entity,
        Option<&StableObjectId>,
        Option<&StableObjectIds>,
        Option<&mut Visibility>,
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
            HostCommand::SpawnEntity { owner, id } => {
                let entity = commands
                    .spawn((
                        StableObjectId::new(id.clone()),
                        Visibility::Inherited,
                        ModSpawnedEntity { owner: owner.clone(), id },
                    ))
                    .id();
                spawned_this_update.entry(owner).or_default().push(entity);
            }
            HostCommand::SetEntityVisible {
                owner,
                object_id,
                visible,
            } => {
                object_visibility
                    .rules
                    .entry(owner)
                    .or_default()
                    .insert(object_id, visible);
            }
            HostCommand::SetEntityTranslation {
                owner,
                object_id,
                translation,
            } => {
                if !overrides.set_translation(&owner, &object_id, translation) {
                    warn!("[mod:{owner}] Rejected translation for {object_id}");
                }
            }
            HostCommand::SetEntityRotation {
                owner,
                object_id,
                yaw_deg,
                pitch_deg,
                roll_deg,
            } => {
                if !overrides.set_rotation_deg(&owner, &object_id, yaw_deg, pitch_deg, roll_deg) {
                    warn!("[mod:{owner}] Rejected rotation for {object_id}");
                }
            }
            HostCommand::SetEntityScale {
                owner,
                object_id,
                scale,
            } => {
                if !overrides.set_scale(&owner, &object_id, scale) {
                    warn!("[mod:{owner}] Rejected scale for {object_id}");
                }
            }
            HostCommand::RemoveOwner(owner) => {
                object_visibility.remove_owner(&owner);
                overrides.remove_owner(&owner);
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

    for (entity, singular, plural, visibility, disabled) in &mut stable_objects {
        let ids: Vec<String> = entity_ids(singular, plural).map(str::to_owned).collect();
        if ids.is_empty() {
            continue;
        }
        let has_rule = ids.iter().any(|id| object_visibility.has_rule(id));
        if has_rule {
            if let Some(mut visibility) = visibility {
                for id in &ids {
                    if object_visibility.has_rule(id) {
                        let current = *visibility;
                        object_visibility
                            .originals
                            .entry(id.clone())
                            .or_insert(current);
                    }
                }
                if ids.iter().all(|id| object_visibility.is_enabled(id)) {
                    if let Some(original) =
                        ids.iter().find_map(|id| object_visibility.originals.get(id))
                    {
                        *visibility = *original;
                    }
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
        } else if let Some(mut visibility) = visibility
            && let Some(original) = ids
                .iter()
                .find_map(|id| object_visibility.originals.remove(id))
        {
            *visibility = original;
            if disabled.is_some() {
                commands.entity(entity).remove::<ModDisabled>();
            }
        }
    }
}

/// Applies queued transform changes to entities the game does not move each
/// frame. When the last mod change for an ID is removed, the saved transform is
/// restored.
#[allow(clippy::type_complexity)]
pub(crate) fn apply_entity_overrides(
    mut overrides: ResMut<ModEntityOverrides>,
    mut entities: Query<
        (
            Option<&StableObjectId>,
            Option<&StableObjectIds>,
            &mut Transform,
        ),
        Without<GameDrivenTransform>,
    >,
) {
    let mut present = HashSet::new();
    for (object_id, object_ids, mut transform) in &mut entities {
        let ids: Vec<&str> = entity_ids(object_id, object_ids).collect();
        let mut applied = false;
        for id in &ids {
            present.insert((*id).to_owned());
            if overrides.has_overrides(id) {
                applied = true;
                overrides.record_original(id, TransformOriginal::from_transform(&transform));
                if let Some(translation) = overrides.effective_translation(id) {
                    transform.translation = Vec3::from_array(translation);
                }
                if let Some(rotation) = overrides.effective_rotation(id) {
                    transform.rotation =
                        Quat::from_xyzw(rotation[0], rotation[1], rotation[2], rotation[3]);
                }
                if let Some(scale) = overrides.effective_scale(id) {
                    transform.scale = Vec3::from_array(scale);
                }
            }
        }
        if !applied {
            let mut restored = false;
            for id in &ids {
                if let Some(original) = overrides.take_original_if_cleared(id)
                    && !restored
                {
                    original.apply_to(&mut transform);
                    restored = true;
                }
            }
        }
    }
    overrides.prune_originals_outside(&present);
}

pub fn create_game_context(host: GameHost) -> GameContext {
    stabby::sync::Arc::new(host).into()
}

#[cfg(test)]
mod tests {
    use super::{
        GameHost, HostCommandQueue, ModObjectVisibility, ModSpawnedEntity, apply_entity_overrides,
        apply_host_commands,
    };
    use bevy::prelude::*;
    use nw_core::{ModDisabled, ModEntityOverrides, StableObjectId, TransformOriginal};
    use nw_mod_api::IGameHost;
    use stabby::string::String as SString;

    fn host_app(queue: HostCommandQueue) -> App {
        let mut app = App::new();
        app.insert_resource(queue)
            .init_resource::<ModObjectVisibility>()
            .init_resource::<ModEntityOverrides>()
            .add_systems(Update, (apply_host_commands, apply_entity_overrides).chain());
        app
    }

    #[test]
    fn mod_object_visibility_is_owned_and_restored_on_unload() {
        let queue = HostCommandQueue::default();
        let mut app = host_app(queue.clone());
        let object = app
            .world_mut()
            .spawn((
                StableObjectId::new("tnw::test::test_object"),
                Visibility::Inherited,
            ))
            .id();
        let host = GameHost::new(queue.clone()).for_mod("test-mod");

        assert!(host.set_entity_visible(SString::from("tnw::test::test_object"), false));
        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(object).unwrap(),
            Visibility::Hidden
        );
        assert!(app.world().get::<ModDisabled>(object).is_some());

        let other_host = GameHost::new(queue.clone()).for_mod("other-mod");
        assert!(other_host.set_entity_visible(SString::from("tnw::test::test_object"), false));
        assert!(host.set_entity_visible(SString::from("tnw::test::test_object"), true));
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
    fn ids_must_be_namespace_snake_case_and_game_namespaces_are_reserved() {
        let queue = HostCommandQueue::default();
        let mut app = host_app(queue.clone());
        let host = GameHost::new(queue).for_mod("test-mod");

        for bad_id in [
            "",
            "example_entity",
            "test_mod:BadName",
            "tnw:player",
            "ui:mod_menu",
            "tnw::Bad",
            "tnw::entities::BadName",
        ] {
            assert!(!host.spawn_entity(SString::from(bad_id)));
        }
        assert!(!host.spawn_entity(SString::from("tnw::midgard::entities::player")));
        assert!(!host.spawn_entity(SString::from("tnw::midgard::world::world_pillar")));
        assert!(!host.set_entity_visible(SString::from("NineWorlds:world_pillar"), false));
        assert!(!host.set_entity_visible(SString::from("tnw::Player"), false));
        assert!(!host.set_entity_position(SString::from("tnw::Player"), 0.0, 0.0, 0.0));
        app.update();
        let mut spawned = app.world_mut().query::<&ModSpawnedEntity>();
        assert_eq!(spawned.iter(app.world()).count(), 0);
    }

    #[test]
    fn transform_changes_are_applied_and_restored_on_unload() {
        let queue = HostCommandQueue::default();
        let mut app = host_app(queue.clone());
        let original_transform = Transform::from_xyz(1.0, 2.0, 3.0);
        let object = app
            .world_mut()
            .spawn((
                StableObjectId::new("tnw::test::test_object"),
                original_transform,
            ))
            .id();
        let host = GameHost::new(queue.clone()).for_mod("test-mod");

        assert!(host.set_entity_position(SString::from("tnw::test::test_object"), 4.0, 5.0, 6.0));
        assert!(host.set_entity_rotation_deg(SString::from("tnw::test::test_object"), 90.0, 0.0, 0.0));
        assert!(host.set_entity_scale(SString::from("tnw::test::test_object"), 2.0, 2.0, 2.0));
        app.update();
        let transform = app.world().get::<Transform>(object).unwrap();
        assert_eq!(transform.translation, Vec3::new(4.0, 5.0, 6.0));
        assert_eq!(transform.scale, Vec3::new(2.0, 2.0, 2.0));
        assert!((transform.rotation.to_euler(EulerRot::YXZ).0 - std::f32::consts::FRAC_PI_2).abs() < 1e-6);

        host.remove_mod_contributions("test-mod");
        app.update();
        let transform = app.world().get::<Transform>(object).unwrap();
        assert_eq!(transform.translation, original_transform.translation);
        assert_eq!(transform.rotation, original_transform.rotation);
        assert_eq!(transform.scale, original_transform.scale);
    }

    #[test]
    fn transform_layers_resolve_after_one_mod_is_removed() {
        let queue = HostCommandQueue::default();
        let mut app = host_app(queue.clone());
        let object = app
            .world_mut()
            .spawn((
                StableObjectId::new("tnw::test::test_object"),
                Transform::default(),
            ))
            .id();
        let first = GameHost::new(queue.clone()).for_mod("first-mod");
        let second = GameHost::new(queue.clone()).for_mod("second-mod");

        assert!(first.set_entity_scale(SString::from("tnw::test::test_object"), 2.0, 2.0, 2.0));
        assert!(second.set_entity_scale(SString::from("tnw::test::test_object"), 3.0, 3.0, 3.0));
        app.update();
        assert_eq!(
            app.world().get::<Transform>(object).unwrap().scale,
            Vec3::splat(3.0)
        );

        second.remove_mod_contributions("second-mod");
        app.update();
        assert_eq!(
            app.world().get::<Transform>(object).unwrap().scale,
            Vec3::splat(2.0)
        );

        first.remove_mod_contributions("first-mod");
        app.update();
        assert_eq!(
            app.world().get::<Transform>(object).unwrap().scale,
            Vec3::ONE
        );
    }

    #[test]
    fn rejects_unsafe_transform_input() {
        let queue = HostCommandQueue::default();
        let host = GameHost::new(queue).for_mod("test-mod");

        let player = "tnw::midgard::entities::player";
        assert!(!host.set_entity_position(SString::from(player), f32::NAN, 0.0, 0.0));
        assert!(!host.set_entity_position(SString::from(player), 1.0e9, 0.0, 0.0));
        assert!(!host.set_entity_scale(SString::from(player), 0.0, 1.0, 1.0));
        assert!(!host.set_entity_scale(SString::from(player), 1.0, 1_000.0, 1.0));
        assert!(!host.set_entity_rotation_deg(SString::from(player), f32::INFINITY, 0.0, 0.0));
    }

    #[test]
    fn unloading_mod_removes_entities_it_spawned() {
        let queue = HostCommandQueue::default();
        let mut app = host_app(queue.clone());
        let host = GameHost::new(queue).for_mod("test-mod");

        assert!(host.spawn_entity(SString::from("test_mod::entities::test_entity")));
        app.update();
        let spawned = app
            .world_mut()
            .query::<&ModSpawnedEntity>()
            .single(app.world())
            .unwrap();
        assert_eq!(spawned.owner, "test-mod");
        assert_eq!(spawned.id, "test_mod::entities::test_entity");

        host.remove_mod_contributions("test-mod");
        app.update();
        let mut query = app.world_mut().query::<&ModSpawnedEntity>();
        assert_eq!(query.iter(app.world()).count(), 0);

        assert!(host.spawn_entity(SString::from("test_mod::entities::transient_entity")));
        host.remove_mod_contributions("test-mod");
        app.update();
        let mut query = app.world_mut().query::<&ModSpawnedEntity>();
        assert_eq!(query.iter(app.world()).count(), 0);
    }

    #[test]
    fn transform_original_round_trip() {
        let transform = Transform::from_xyz(1.0, 2.0, 3.0).with_scale(Vec3::splat(2.0));
        let original = TransformOriginal::from_transform(&transform);
        let mut restored = Transform::default();
        original.apply_to(&mut restored);
        assert_eq!(restored.translation, transform.translation);
        assert_eq!(restored.rotation, transform.rotation);
        assert_eq!(restored.scale, transform.scale);
    }

    #[cfg(target_os = "windows")]
    #[test]
    #[ignore = "run after cargo build -p remove-world-pillar"]
    fn compiled_pillar_mod_disables_and_restores_the_stable_object() {
        use crate::runtime::ModManager;
        use nw_core::{StableObject, WorldPillar};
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
        let mut app = host_app(queue.clone());
        let pillar = app
            .world_mut()
            .spawn((
                StableObjectId::new(WorldPillar::ID),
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

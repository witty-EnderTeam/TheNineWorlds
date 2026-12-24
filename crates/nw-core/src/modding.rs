use bevy::prelude::*;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::any::TypeId;

/// Game namespace. Built-in game objects use this prefix.
pub const TNW_NAMESPACE: &str = "tnw";
/// Shared game-core namespace.
pub const CORE_NAMESPACE: &str = "core";
/// User interface namespace.
pub const UI_NAMESPACE: &str = "ui";
/// Namespaces owned by the game. Mods cannot spawn entities in these namespaces.
pub const RESERVED_NAMESPACES: &[&str] = &[
    TNW_NAMESPACE,
    CORE_NAMESPACE,
    UI_NAMESPACE,
    "assets",
    "audio",
    "renderer",
];

/// Largest accepted translation or position value on one axis.
pub const MAX_ENTITY_POSITION: f32 = 100_000.0;
/// Smallest accepted scale value.
pub const MIN_ENTITY_SCALE: f32 = 0.01;
/// Largest accepted scale value.
pub const MAX_ENTITY_SCALE: f32 = 100.0;
/// Largest accepted rotation angle in degrees, per axis.
pub const MAX_ENTITY_ROTATION_DEGREES: f32 = 3_600.0;

/// Declares a Bevy marker component that carries a stable mod-visible ID.
///
/// The ID is `namespace::path::object_id`. `namespace` and `path` are required.
/// The object name is inferred from the struct name unless `name = "..."` is
/// given. If `path` ends with the object name, that segment is used directly;
/// otherwise the name is appended to `path`.
///
/// A build script validates the declaration and generates the registry entry,
/// the `StableObject` implementation, and the marker collection system.
#[macro_export]
macro_rules! stable_object {
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident;
        namespace = $namespace:literal
        $(, path = $path:literal)?
        $(, name = $object_name:literal)?
        $(,)?
    ) => {
        $(#[$meta])*
        $vis struct $name;
    };
}

/// A Bevy marker component with a build-generated stable ID.
pub trait StableObject: Component + Send + Sync + 'static {
    const NAMESPACE: &'static str;
    const PATH: &'static str;
    const NAME: &'static str;
    const ID: &'static str;
}

/// Metadata for one stable game object, written by the build script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StableObjectDef {
    pub namespace: &'static str,
    pub path: &'static str,
    pub name: &'static str,
    pub id: &'static str,
    pub type_name: &'static str,
}

/// Owned registry record for one registered stable object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StableObjectEntry {
    pub namespace: String,
    pub path: String,
    pub name: String,
    pub id: String,
    pub type_name: String,
}

impl StableObjectEntry {
    fn from_def(def: &StableObjectDef) -> Self {
        Self {
            namespace: def.namespace.to_owned(),
            path: def.path.to_owned(),
            name: def.name.to_owned(),
            id: def.id.to_owned(),
            type_name: def.type_name.to_owned(),
        }
    }
}

/// Registered marker component check, used to attach stable IDs to entities.
#[derive(Clone, Copy, Debug)]
struct MarkerMatcher {
    id: &'static str,
    matches: fn(&World, Entity) -> bool,
}

/// Collected stable IDs, grouped by namespace (`tnw`, `core`, `ui`, mod namespaces, ...).
#[derive(Resource, Debug, Default)]
pub struct StableIdRegistry {
    entries: Vec<StableObjectEntry>,
    by_id: HashMap<String, usize>,
    by_namespace: HashMap<String, Vec<usize>>,
    type_ids: HashMap<String, TypeId>,
    markers: Vec<MarkerMatcher>,
}

impl StableIdRegistry {
    /// Adds one generated object to its namespace list. Returns `false` when
    /// the ID is already registered.
    pub fn register(&mut self, def: StableObjectDef) -> bool {
        self.insert_entry(StableObjectEntry::from_def(&def))
    }

    /// Adds one already-validated entry. Returns `false` on duplicate ID.
    pub fn register_entry(&mut self, entry: StableObjectEntry) -> bool {
        self.insert_entry(entry)
    }

    /// Registers an ID from outside the generated object list, such as a mod
    /// definition. Returns `Ok(false)` when the ID is already registered.
    pub fn register_external(
        &mut self,
        id: &str,
        type_name: &str,
    ) -> Result<bool, InvalidStableId> {
        let object_id = StableObjectId::parse(id)?;
        let entry = StableObjectEntry {
            namespace: object_id.namespace().to_owned(),
            path: object_id.path().to_owned(),
            name: object_id.name().to_owned(),
            id: object_id.as_str().to_owned(),
            type_name: type_name.to_owned(),
        };
        Ok(self.insert_entry(entry))
    }

    fn insert_entry(&mut self, entry: StableObjectEntry) -> bool {
        if self.by_id.contains_key(&entry.id) {
            return false;
        }
        let index = self.entries.len();
        self.by_id.insert(entry.id.clone(), index);
        self.by_namespace
            .entry(entry.namespace.clone())
            .or_default()
            .push(index);
        self.entries.push(entry);
        true
    }

    /// Returns every registered object.
    pub fn iter(&self) -> impl Iterator<Item = &StableObjectEntry> {
        self.entries.iter()
    }

    /// Returns the number of registered objects.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns all objects in one namespace.
    pub fn namespace(&self, namespace: &str) -> Vec<&StableObjectEntry> {
        self.by_namespace
            .get(namespace)
            .map(|indices| indices.iter().map(|index| &self.entries[*index]).collect())
            .unwrap_or_default()
    }

    /// Resolves a full stable ID.
    pub fn resolve(&self, id: &str) -> Option<&StableObjectEntry> {
        self.by_id.get(id).map(|index| &self.entries[*index])
    }

    /// Alias for [`Self::resolve`].
    pub fn get(&self, id: &str) -> Option<&StableObjectEntry> {
        self.resolve(id)
    }

    /// Resolves an object by namespace and full hierarchical path.
    pub fn by_path(&self, namespace: &str, path: &str) -> Option<&StableObjectEntry> {
        self.resolve(&format!("{namespace}::{path}"))
    }

    /// Returns the registered Rust type name for an ID.
    pub fn type_name(&self, id: &str) -> Option<&str> {
        self.resolve(id).map(|entry| entry.type_name.as_str())
    }

    /// Returns the registered component [`TypeId`] for an ID, when present.
    pub fn type_id(&self, id: &str) -> Option<TypeId> {
        self.type_ids.get(id).copied()
    }

    fn set_type_id(&mut self, id: &str, type_id: TypeId) {
        self.type_ids.insert(id.to_owned(), type_id);
    }

    fn add_marker_matcher(&mut self, id: &'static str, matches: fn(&World, Entity) -> bool) {
        if !self.markers.iter().any(|marker| marker.id == id) {
            self.markers.push(MarkerMatcher { id, matches });
        }
    }
}

/// Entities whose marker components were added since the last sync.
#[derive(Resource, Default)]
pub struct PendingStableEntities {
    entities: Vec<Entity>,
}

/// System set for marker collectors. The sync system runs after this set.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CollectStableMarkers;

/// System set for attaching `StableObjectIds`.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SyncStableIds;

fn marker_matches<T: Component>(world: &World, entity: Entity) -> bool {
    world
        .get_entity(entity)
        .ok()
        .and_then(|entity_ref| entity_ref.get::<T>())
        .is_some()
}

/// Records an entity when it gains marker component `T`.
pub fn collect_added_stable_marker<T: StableObject>(
    entities: Query<Entity, Added<T>>,
    mut pending: ResMut<PendingStableEntities>,
) {
    for entity in &entities {
        pending.entities.push(entity);
    }
}

/// Rebuilds `StableObjectIds` from all registered marker components on each
/// pending entity. Runs only when a marker was added.
pub fn apply_pending_stable_ids(world: &mut World) {
    let pending = {
        let mut resource = world.resource_mut::<PendingStableEntities>();
        std::mem::take(&mut resource.entities)
    };
    if pending.is_empty() {
        return;
    }

    let markers: Vec<MarkerMatcher> = world
        .get_resource::<StableIdRegistry>()
        .map(|registry| registry.markers.clone())
        .unwrap_or_default();

    let mut seen = HashSet::new();
    for entity in pending {
        if !seen.insert(entity) {
            continue;
        }
        if world.get_entity(entity).is_err() {
            continue;
        }
        let ids: Vec<StableObjectId> = markers
            .iter()
            .filter(|marker| (marker.matches)(world, entity))
            .map(|marker| StableObjectId::new(marker.id))
            .collect();
        debug_assert!(
            !ids.is_empty() || markers.is_empty(),
            "entity {entity:?} gained a stable marker but no registered ID matched"
        );
        if ids.is_empty() {
            let has_component = world
                .get_entity(entity)
                .ok()
                .is_some_and(|entity_ref| entity_ref.get::<StableObjectIds>().is_some());
            if has_component {
                world.entity_mut(entity).remove::<StableObjectIds>();
            }
        } else {
            world
                .entity_mut(entity)
                .insert(StableObjectIds::from_ids(ids));
        }
    }
}

/// Spawns entities that are guaranteed to carry a stable marker type.
///
/// The marker type `T` must implement [`StableObject`]. The compiler checks
/// this bound at every call site, so only registered stable marker types can
/// be used. The spawned entity still receives its [`StableObjectIds`] component
/// later, during the normal sync pass.
pub trait SpawnStableExt {
    /// Spawns an entity whose only initial component is the stable marker `marker`.
    ///
    /// `T` must implement [`StableObject`], which the compiler checks at the call
    /// site.
    fn spawn_stable<T: StableObject>(&mut self, marker: T) -> EntityCommands<'_>;

    /// Spawns an entity carrying the stable marker `marker` plus `bundle`.
    fn spawn_stable_with<T: StableObject, B: Bundle>(
        &mut self,
        marker: T,
        bundle: B,
    ) -> EntityCommands<'_>;
}

impl<'w, 's> SpawnStableExt for Commands<'w, 's> {
    fn spawn_stable<T: StableObject>(&mut self, marker: T) -> EntityCommands<'_> {
        self.spawn(marker)
    }

    fn spawn_stable_with<T: StableObject, B: Bundle>(
        &mut self,
        marker: T,
        bundle: B,
    ) -> EntityCommands<'_> {
        self.spawn((marker, bundle))
    }
}

/// Panics in debug builds when `entity` has no [`StableObjectIds`] component.
///
/// Use this in systems or helpers that assume an entity is identified. It is a
/// no-op in release builds.
pub fn debug_assert_has_stable_id(world: &World, entity: Entity) {
    debug_assert!(
        world.get::<StableObjectIds>(entity).is_some(),
        "entity {entity:?} has no stable ID"
    );
}

/// Registers one marker type with the app.
pub fn register_stable_object_type<T: StableObject>(app: &mut App) {
    if let Some(mut registry) = app.world_mut().get_resource_mut::<StableIdRegistry>() {
        registry.set_type_id(T::ID, TypeId::of::<T>());
        registry.add_marker_matcher(T::ID, marker_matches::<T>);
    }
    app.add_systems(
        PreUpdate,
        collect_added_stable_marker::<T>.in_set(CollectStableMarkers),
    );
}

/// Registers a crate's generated stable object list with the app.
pub fn register_stable_objects(app: &mut App, defs: &'static [StableObjectDef]) {
    app.init_resource::<StableIdRegistry>();
    app.init_resource::<PendingStableEntities>();
    {
        let mut registry = app.world_mut().resource_mut::<StableIdRegistry>();
        for def in defs {
            if !registry.register(*def) {
                warn!("Duplicate stable ID registration ignored: {}", def.id);
            }
        }
    }
    app.configure_sets(PreUpdate, CollectStableMarkers.before(SyncStableIds));
    app.add_systems(PreUpdate, apply_pending_stable_ids.in_set(SyncStableIds));
}

/// Returns true when a namespace belongs to the game and is reserved for spawning.
pub fn is_reserved_namespace(namespace: &str) -> bool {
    RESERVED_NAMESPACES.contains(&namespace)
}

/// A stable ID for one Bevy marker: `namespace::path::object_id`.
///
/// The namespace is one snake_case name such as `tnw`, `core`, or a mod name.
/// The path after `::` is a hierarchy of snake_case segments ending in the
/// object name.
#[derive(Component, Debug, Clone, PartialEq, Eq, Hash)]
pub struct StableObjectId(String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidStableId {
    id: String,
    reason: &'static str,
}

impl fmt::Display for InvalidStableId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid stable ID '{}': {}", self.id, self.reason)
    }
}

impl std::error::Error for InvalidStableId {}

impl StableObjectId {
    /// Creates an ID from a known-valid literal. Panics in debug builds when the
    /// literal is not valid.
    pub fn new(id: impl Into<String>) -> Self {
        let id = id.into();
        debug_assert!(
            is_valid_stable_id(&id),
            "invalid stable ID '{id}': expected namespace::path::object_id"
        );
        Self(id)
    }

    /// Parses and validates an ID from untrusted input, such as mod calls.
    pub fn parse(id: impl Into<String>) -> Result<Self, InvalidStableId> {
        let id = id.into();
        if let Some(reason) = invalid_stable_id_reason(&id) {
            return Err(InvalidStableId { id, reason });
        }
        Ok(Self(id))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The namespace before the first `::`, such as `tnw`.
    pub fn namespace(&self) -> &str {
        self.0.split_once("::").map_or("", |(namespace, _)| namespace)
    }

    /// The full hierarchical path after the namespace, such as
    /// `midgard::entities::water_plane`.
    pub fn path(&self) -> &str {
        self.0.split_once("::").map_or("", |(_, path)| path)
    }

    /// The last path segment, which is the object name.
    pub fn name(&self) -> &str {
        self.path().rsplit("::").next().unwrap_or("")
    }

    /// Iterates over the path segments after the namespace.
    pub fn path_segments(&self) -> impl Iterator<Item = &str> {
        self.path().split("::").filter(|segment| !segment.is_empty())
    }

    /// Returns true when the ID is in a game-owned namespace.
    pub fn is_reserved(&self) -> bool {
        is_reserved_namespace(self.namespace())
    }
}

/// Returns true when `id` is `namespace::path::object_id`.
pub fn is_valid_stable_id(id: &str) -> bool {
    invalid_stable_id_reason(id).is_none()
}

fn invalid_stable_id_reason(id: &str) -> Option<&'static str> {
    let Some((namespace, path)) = id.split_once("::") else {
        return Some("expected namespace::path::object_id");
    };
    if namespace.is_empty() || path.is_empty() {
        return Some("namespace and path must not be empty");
    }
    if namespace.contains(':') {
        return Some("use a single '::' between namespace and path");
    }
    if !is_valid_namespace(namespace) {
        return Some("namespace must be snake_case");
    }
    let segments: Vec<&str> = path.split("::").collect();
    if segments.len() < 2 {
        return Some("path must be `type::object_id` or deeper");
    }
    if segments.iter().any(|segment| !is_snake_case(segment)) {
        return Some("path segments must be snake_case");
    }
    None
}

/// Returns true when `namespace` is one snake_case name.
pub fn is_valid_namespace(namespace: &str) -> bool {
    is_snake_case(namespace)
}

/// Returns true when `value` is lower snake_case with single underscores.
pub fn is_snake_case(value: &str) -> bool {
    let mut bytes = value.bytes();
    match bytes.next() {
        Some(byte) if byte.is_ascii_lowercase() => {}
        _ => return false,
    }
    let mut previous_was_underscore = false;
    for byte in bytes {
        if byte == b'_' {
            if previous_was_underscore {
                return false;
            }
            previous_was_underscore = true;
        } else if byte.is_ascii_lowercase() || byte.is_ascii_digit() {
            previous_was_underscore = false;
        } else {
            return false;
        }
    }
    !previous_was_underscore
}

/// All stable object IDs from marker components on one entity.
///
/// Multiple marker components produce multiple IDs. The list is sorted by
/// registration order and never picks a single ID silently.
#[derive(Component, Debug, Clone, Default, PartialEq, Eq)]
pub struct StableObjectIds {
    ids: Vec<StableObjectId>,
}

impl StableObjectIds {
    pub fn from_ids(ids: Vec<StableObjectId>) -> Self {
        let mut value = Self::default();
        for id in ids {
            value.add(id);
        }
        value
    }

    /// Adds an ID when it is not already in the list.
    pub fn add(&mut self, id: StableObjectId) -> bool {
        if self.ids.contains(&id) {
            return false;
        }
        self.ids.push(id);
        true
    }

    pub fn ids(&self) -> &[StableObjectId] {
        &self.ids
    }

    pub fn iter(&self) -> impl Iterator<Item = &StableObjectId> {
        self.ids.iter()
    }

    pub fn contains(&self, id: &str) -> bool {
        self.ids.iter().any(|existing| existing.as_str() == id)
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }
}

#[derive(Component, Debug, Clone, Copy)]
pub struct ModDisabled;

/// Marks an entity whose transform the game rewrites each frame, such as the
/// player model. Mod transform overrides for it are applied by the game's own
/// animation system, so no original transform is saved or restored.
#[derive(Component, Debug, Clone, Copy)]
pub struct GameDrivenTransform;

/// Returns true when a translation has finite values inside the safe range.
pub fn is_valid_entity_position(position: [f32; 3]) -> bool {
    position
        .iter()
        .all(|value| value.is_finite() && value.abs() <= MAX_ENTITY_POSITION)
}

/// Returns true when a scale has finite values inside the safe range.
pub fn is_valid_entity_scale(scale: [f32; 3]) -> bool {
    scale
        .iter()
        .all(|value| value.is_finite() && (MIN_ENTITY_SCALE..=MAX_ENTITY_SCALE).contains(value))
}

/// Returns true when yaw, pitch, and roll are finite and inside the safe range.
pub fn is_valid_entity_rotation(yaw_deg: f32, pitch_deg: f32, roll_deg: f32) -> bool {
    [yaw_deg, pitch_deg, roll_deg]
        .iter()
        .all(|value| value.is_finite() && value.abs() <= MAX_ENTITY_ROTATION_DEGREES)
}

/// Full copy of an entity's transform, saved so mod changes can be undone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransformOriginal {
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

impl TransformOriginal {
    pub fn from_transform(transform: &Transform) -> Self {
        Self {
            translation: transform.translation.to_array(),
            rotation: transform.rotation.to_array(),
            scale: transform.scale.to_array(),
        }
    }

    pub fn apply_to(&self, transform: &mut Transform) {
        transform.translation = Vec3::from_array(self.translation);
        transform.rotation = Quat::from_array(self.rotation);
        transform.scale = Vec3::from_array(self.scale);
    }
}

/// Mod-requested transform changes, stored by stable object ID.
///
/// Each field keeps one value per mod in application order. The newest value
/// wins. When a mod is removed, its values are dropped and the previous value
/// or the saved original transform takes effect again.
#[derive(Resource, Debug, Default)]
pub struct ModEntityOverrides {
    originals: HashMap<String, TransformOriginal>,
    translations: HashMap<String, Vec<(String, [f32; 3])>>,
    rotations: HashMap<String, Vec<(String, [f32; 4])>>,
    scales: HashMap<String, Vec<(String, [f32; 3])>>,
}

impl ModEntityOverrides {
    /// Queues a translation change for `id`, owned by `owner`.
    pub fn set_translation(&mut self, owner: &str, id: &str, translation: [f32; 3]) -> bool {
        if !is_valid_entity_position(translation) {
            return false;
        }
        upsert(&mut self.translations, owner, id, translation);
        true
    }

    /// Queues a rotation change in degrees, using YXZ order (yaw, pitch, roll).
    pub fn set_rotation_deg(
        &mut self,
        owner: &str,
        id: &str,
        yaw_deg: f32,
        pitch_deg: f32,
        roll_deg: f32,
    ) -> bool {
        if !is_valid_entity_rotation(yaw_deg, pitch_deg, roll_deg) {
            return false;
        }
        let rotation = Quat::from_euler(
            EulerRot::YXZ,
            yaw_deg.to_radians(),
            pitch_deg.to_radians(),
            roll_deg.to_radians(),
        )
        .to_array();
        upsert(&mut self.rotations, owner, id, rotation);
        true
    }

    /// Queues a scale change for `id`, owned by `owner`.
    pub fn set_scale(&mut self, owner: &str, id: &str, scale: [f32; 3]) -> bool {
        if !is_valid_entity_scale(scale) {
            return false;
        }
        upsert(&mut self.scales, owner, id, scale);
        true
    }

    /// Removes every transform change made by `owner`.
    pub fn remove_owner(&mut self, owner: &str) {
        remove_owner_from(&mut self.translations, owner);
        remove_owner_from(&mut self.rotations, owner);
        remove_owner_from(&mut self.scales, owner);
    }

    /// Returns true when at least one mod changes a field of `id`.
    pub fn has_overrides(&self, id: &str) -> bool {
        has_entries(&self.translations, id)
            || has_entries(&self.rotations, id)
            || has_entries(&self.scales, id)
    }

    pub fn effective_translation(&self, id: &str) -> Option<[f32; 3]> {
        last_value(&self.translations, id)
    }

    pub fn effective_rotation(&self, id: &str) -> Option<[f32; 4]> {
        last_value(&self.rotations, id)
    }

    pub fn effective_scale(&self, id: &str) -> Option<[f32; 3]> {
        last_value(&self.scales, id)
    }

    /// Saves the base transform before the first change is applied to `id`.
    pub fn record_original(&mut self, id: &str, original: TransformOriginal) {
        self.originals
            .entry(id.to_owned())
            .or_insert(original);
    }

    /// Returns the saved transform once no mod changes `id` any more.
    pub fn take_original_if_cleared(&mut self, id: &str) -> Option<TransformOriginal> {
        if self.has_overrides(id) {
            return None;
        }
        self.originals.remove(id)
    }

    /// Drops saved transforms for IDs that no longer exist and have no changes.
    pub fn prune_originals_outside(&mut self, present: &HashSet<String>) {
        let stale: Vec<String> = self
            .originals
            .keys()
            .filter(|id| !present.contains(*id) && !self.has_overrides(id))
            .cloned()
            .collect();
        for id in stale {
            self.originals.remove(&id);
        }
    }
}

fn upsert<T: Copy>(
    map: &mut HashMap<String, Vec<(String, T)>>,
    owner: &str,
    id: &str,
    value: T,
) {
    let entries = map.entry(id.to_owned()).or_default();
    entries.retain(|(entry_owner, _)| entry_owner != owner);
    entries.push((owner.to_owned(), value));
}

fn remove_owner_from<T>(map: &mut HashMap<String, Vec<(String, T)>>, owner: &str) {
    for entries in map.values_mut() {
        entries.retain(|(entry_owner, _)| entry_owner != owner);
    }
    map.retain(|_, entries| !entries.is_empty());
}

fn has_entries<T>(map: &HashMap<String, Vec<(String, T)>>, id: &str) -> bool {
    map.get(id).is_some_and(|entries| !entries.is_empty())
}

fn last_value<T: Copy>(map: &HashMap<String, Vec<(String, T)>>, id: &str) -> Option<T> {
    map.get(id)
        .and_then(|entries| entries.last())
        .map(|(_, value)| *value)
}

#[cfg(test)]
mod tests {
    use super::{
        TNW_NAMESPACE, ModEntityOverrides, SpawnStableExt, StableIdRegistry, StableObject,
        StableObjectDef, StableObjectId, StableObjectIds, TransformOriginal, is_snake_case,
        is_valid_namespace, is_valid_stable_id, register_stable_object_type, register_stable_objects,
    };
    use bevy::prelude::{App, Component, EulerRot, Quat};

    #[test]
    fn accepts_namespaced_hierarchical_ids() {
        assert!(is_valid_stable_id(
            "tnw::midgard::world::world_id"
        ));
        assert!(is_valid_stable_id(
            "tnw::midgard::entities::water_plane"
        ));
        assert!(is_valid_stable_id("tnw::ui::layers::mod_menu"));
        assert!(is_valid_stable_id("example_mod::entities::lantern"));
        assert!(is_valid_stable_id("my_mod::entities::tree_1"));
    }

    #[test]
    fn rejects_bad_shapes() {
        for id in [
            "",
            "player",
            "tnw:player",
            "tnw::water_plane",
            "tnw::",
            "::midgard::entities::water_plane",
            "game//tnw::midgard::entities::water_plane",
            "game/TNW::midgard::entities::water_plane",
            "tnw::midgard::WaterPlane",
            "tnw::midgard::entities::water__plane",
            "tnw::midgard::entities::_water",
            "tnw::midgard::entities::water_",
            "tnw::midgard::entities::water::",
            "game/tnw:midgard::entities::water_plane",
            "tnw::midgard::entities::water_plane::extra_bad?",
        ] {
            assert!(!is_valid_stable_id(id), "expected '{id}' to be invalid");
        }
    }

    #[test]
    fn namespace_and_snake_case_rules_are_strict() {
        assert!(is_valid_namespace("tnw"));
        assert!(is_valid_namespace("core"));
        assert!(is_valid_namespace("example_mod"));
        assert!(!is_valid_namespace(""));
        assert!(!is_valid_namespace("game/tnw"));
        assert!(!is_valid_namespace("mod/example_mod"));
        assert!(!is_valid_namespace("TNW"));
        assert!(!is_valid_namespace("tnw/extra"));
        assert!(is_snake_case("final_boss"));
        assert!(!is_snake_case("final__boss"));
        assert!(!is_snake_case("FinalBoss"));
    }

    #[test]
    fn parse_reports_namespace_path_name_and_reserved_status() {
        let id = StableObjectId::parse("tnw::midgard::entities::water_plane").unwrap();
        assert_eq!(id.namespace(), TNW_NAMESPACE);
        assert_eq!(id.path(), "midgard::entities::water_plane");
        assert_eq!(id.name(), "water_plane");
        assert_eq!(
            id.path_segments().collect::<Vec<_>>(),
            vec!["midgard", "entities", "water_plane"]
        );
        assert!(id.is_reserved());
        let mod_id = StableObjectId::parse("example::entities::lantern").unwrap();
        assert_eq!(mod_id.namespace(), "example");
        assert!(!mod_id.is_reserved());
        assert!(StableObjectId::parse("tnw::Bad").is_err());
    }

    #[test]
    fn overrides_layer_per_mod_and_restore_original_on_removal() {
        let mut overrides = ModEntityOverrides::default();
        let original = TransformOriginal {
            translation: [1.0, 2.0, 3.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0, 1.0, 1.0],
        };

        assert!(overrides.set_translation("mod_a", "example_mod::test::thing", [10.0, 0.0, 0.0]));
        overrides.record_original("example_mod::test::thing", original);
        assert!(overrides.set_translation("mod_b", "example_mod::test::thing", [20.0, 0.0, 0.0]));
        assert_eq!(
            overrides.effective_translation("example_mod::test::thing"),
            Some([20.0, 0.0, 0.0])
        );

        overrides.remove_owner("mod_b");
        assert_eq!(
            overrides.effective_translation("example_mod::test::thing"),
            Some([10.0, 0.0, 0.0])
        );
        assert!(overrides.has_overrides("example_mod::test::thing"));
        assert_eq!(
            overrides.take_original_if_cleared("example_mod::test::thing"),
            None
        );

        overrides.remove_owner("mod_a");
        assert!(!overrides.has_overrides("example_mod::test::thing"));
        assert_eq!(
            overrides.take_original_if_cleared("example_mod::test::thing"),
            Some(original)
        );
        assert_eq!(
            overrides.take_original_if_cleared("example_mod::test::thing"),
            None
        );
    }

    #[test]
    fn rejects_unsafe_transform_values() {
        let mut overrides = ModEntityOverrides::default();
        let id = "tnw::midgard::entities::water_plane";

        assert!(!overrides.set_translation("m", id, [f32::NAN, 0.0, 0.0]));
        assert!(!overrides.set_translation("m", id, [1.0e9, 0.0, 0.0]));
        assert!(!overrides.set_scale("m", id, [0.0, 1.0, 1.0]));
        assert!(!overrides.set_scale("m", id, [1.0, 1000.0, 1.0]));
        assert!(!overrides.set_rotation_deg("m", id, f32::INFINITY, 0.0, 0.0));
        assert!(!overrides.has_overrides(id));
    }

    #[test]
    fn rotation_is_stored_as_yaw_pitch_roll_quaternion() {
        let mut overrides = ModEntityOverrides::default();
        let id = "tnw::midgard::entities::water_plane";

        assert!(overrides.set_rotation_deg("m", id, 90.0, 0.0, 0.0));
        let rotation = overrides.effective_rotation(id).unwrap();
        let expected =
            Quat::from_euler(EulerRot::YXZ, std::f32::consts::FRAC_PI_2, 0.0, 0.0).to_array();
        for (actual, expected) in rotation.iter().zip(expected.iter()) {
            assert!((actual - expected).abs() < 1e-6);
        }
    }

    fn def(namespace: &'static str, path: &'static str, name: &'static str, type_name: &'static str) -> StableObjectDef {
        StableObjectDef {
            namespace,
            path,
            name,
            id: Box::leak(format!("{namespace}::{path}").into_boxed_str()),
            type_name,
        }
    }

    #[test]
    fn registry_lookup_enumeration_and_duplicate_detection() {
        let mut registry = StableIdRegistry::default();
        assert!(registry.register(def(
            "tnw",
            "midgard::entities::water_plane",
            "water_plane",
            "WaterPlane"
        )));
        assert!(registry.register(def(
            "tnw",
            "midgard::world::world_id",
            "world_id",
            "WorldRoot"
        )));
        assert!(registry.register(def(
            "tnw",
            "ui::layers::mod_menu",
            "mod_menu",
            "ModMenuOverlay"
        )));
        assert!(!registry.register(def(
            "tnw",
            "midgard::entities::water_plane",
            "water_plane",
            "WaterPlane"
        )));

        assert_eq!(registry.len(), 3);
        assert_eq!(registry.iter().count(), 3);
        assert_eq!(registry.namespace("tnw").len(), 3);
        assert_eq!(
            registry.namespace("tnw")[0].id,
            "tnw::midgard::entities::water_plane"
        );
        assert!(
            registry
                .resolve("tnw::midgard::world::world_id")
                .is_some()
        );
        assert_eq!(
            registry
                .by_path("tnw", "midgard::entities::water_plane")
                .unwrap()
                .type_name,
            "WaterPlane"
        );
        assert_eq!(
            registry
                .type_name("tnw::ui::layers::mod_menu"),
            Some("ModMenuOverlay")
        );
        assert!(registry.resolve("tnw::midgard::entities::missing").is_none());
    }

    #[test]
    fn registry_accepts_external_mod_registrations() {
        let mut registry = StableIdRegistry::default();
        assert_eq!(
            registry.register_external("example_mod::entities::lantern", "Lantern"),
            Ok(true)
        );
        assert_eq!(
            registry.register_external("example_mod::entities::lantern", "Lantern"),
            Ok(false)
        );
        assert!(
            registry
                .register_external("tnw::Bad", "Bad")
                .is_err()
        );
        assert_eq!(registry.len(), 1);
        assert!(
            registry
                .resolve("example_mod::entities::lantern")
                .is_some()
        );
    }

    #[derive(Component)]
    struct MarkerA;

    impl StableObject for MarkerA {
        const NAMESPACE: &'static str = "tnw";
        const PATH: &'static str = "test::marker_a";
        const NAME: &'static str = "marker_a";
        const ID: &'static str = "tnw::test::marker_a";
    }

    #[derive(Component)]
    struct MarkerB;

    impl StableObject for MarkerB {
        const NAMESPACE: &'static str = "tnw";
        const PATH: &'static str = "test::marker_b";
        const NAME: &'static str = "marker_b";
        const ID: &'static str = "tnw::test::marker_b";
    }

    #[test]
    fn entities_share_marker_ids_and_keep_distinct_entity_ids() {
        static DEFS: &[StableObjectDef] = &[
            StableObjectDef {
                namespace: "tnw",
                path: "test::marker_a",
                name: "marker_a",
                id: "tnw::test::marker_a",
                type_name: "MarkerA",
            },
            StableObjectDef {
                namespace: "tnw",
                path: "test::marker_b",
                name: "marker_b",
                id: "tnw::test::marker_b",
                type_name: "MarkerB",
            },
        ];
        let mut app = App::new();
        register_stable_objects(&mut app, DEFS);
        register_stable_object_type::<MarkerA>(&mut app);
        register_stable_object_type::<MarkerB>(&mut app);

        let first = app.world_mut().spawn(MarkerA).id();
        let second = app.world_mut().spawn(MarkerA).id();
        let both = app.world_mut().spawn((MarkerA, MarkerB)).id();

        app.update();

        assert_ne!(first, second);
        assert_eq!(
            app.world()
                .get::<StableObjectIds>(first)
                .unwrap()
                .ids()
                .iter()
                .map(|id| id.as_str())
                .collect::<Vec<_>>(),
            vec!["tnw::test::marker_a"]
        );
        assert_eq!(
            app.world()
                .get::<StableObjectIds>(second)
                .unwrap()
                .ids()[0]
                .as_str(),
            "tnw::test::marker_a"
        );
        let both_ids = app.world().get::<StableObjectIds>(both).unwrap();
        assert_eq!(
            both_ids
                .ids()
                .iter()
                .map(|id| id.as_str())
                .collect::<Vec<_>>(),
            vec!["tnw::test::marker_a", "tnw::test::marker_b"]
        );
        assert!(app.world().get::<StableObjectId>(first).is_none());
        assert_eq!(
            app.world().resource::<StableIdRegistry>().namespace("tnw").len(),
            2
        );
        assert!(
            app.world()
                .resource::<StableIdRegistry>()
                .type_id("tnw::test::marker_a")
                .is_some()
        );
    }

    #[test]
    fn spawn_stable_requires_stable_marker_and_attaches_id() {
        static DEFS: &[StableObjectDef] = &[StableObjectDef {
            namespace: "tnw",
            path: "test::marker_a",
            name: "marker_a",
            id: "tnw::test::marker_a",
            type_name: "MarkerA",
        }];
        let mut app = App::new();
        register_stable_objects(&mut app, DEFS);
        register_stable_object_type::<MarkerA>(&mut app);

        let entity = {
            let mut commands = app.world_mut().commands();
            let ec = commands.spawn_stable(MarkerA);
            ec.id()
        };
        app.update();

        assert!(app.world().get::<StableObjectIds>(entity).is_some());
    }

    #[test]
    fn marker_ids_are_not_recreated_every_frame() {
        static DEFS: &[StableObjectDef] = &[StableObjectDef {
            namespace: "tnw",
            path: "test::marker_a",
            name: "marker_a",
            id: "tnw::test::marker_a",
            type_name: "MarkerA",
        }];
        let mut app = App::new();
        register_stable_objects(&mut app, DEFS);
        register_stable_object_type::<MarkerA>(&mut app);
        let entity = app.world_mut().spawn(MarkerA).id();
        app.update();
        app.update();

        let ids = app.world().get::<StableObjectIds>(entity).unwrap();
        assert_eq!(ids.ids().len(), 1);
    }
}

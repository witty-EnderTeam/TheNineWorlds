extern crate self as nw_core;

pub mod account;
pub mod chat;
pub mod dev_mode;
pub mod game_state;
pub mod modding;
pub mod mods_index;
pub mod player;
pub mod save;
pub mod world;

include!(concat!(env!("OUT_DIR"), "/stable_ids.rs"));

pub use account::{Account, AccountSystem};
pub use chat::{CHAT_FADE_DELAY_SECS, CHAT_FADE_DURATION_SECS, ChatMessage, ChatState};
pub use dev_mode::DevMode;
pub use game_state::GameState;
pub use modding::{
    CORE_NAMESPACE, CollectStableMarkers, GameDrivenTransform,
    InvalidStableId, MAX_ENTITY_POSITION, MAX_ENTITY_ROTATION_DEGREES, MAX_ENTITY_SCALE,
    MIN_ENTITY_SCALE, ModDisabled, ModEntityOverrides, PendingStableEntities,
    RESERVED_NAMESPACES, StableIdRegistry, StableObject, StableObjectDef, StableObjectEntry,
    StableObjectId, StableObjectIds, SyncStableIds, TNW_NAMESPACE, TransformOriginal,
    UI_NAMESPACE, SpawnStableExt, collect_added_stable_marker, debug_assert_has_stable_id,
    is_snake_case, is_reserved_namespace,
    is_valid_entity_position, is_valid_entity_rotation,
    is_valid_entity_scale, is_valid_namespace, is_valid_stable_id, register_stable_object_type,
    register_stable_objects,
};
pub use mods_index::{ModEntry, ModsIndex};
pub use player::{
    AvatarAnimation, AvatarBone, AvatarPart, AvatarPartType, CameraLook, FireLight, GameControlSet,
    Mana, PhysicsClock, PlayerCamera, PlayerPhysics, PlayerPlugin, PlayerStats, RuneKnowledge,
    animate_avatar, control_camera, detect_interactions,
};
pub use save::{
    ChapterProgress, Checkpoint, GameSettings, MultiplayerDefaults, PhysicsSettings,
    PlayerStatsSave, SaveFile, StorySave, get_settings_path,
};
pub use world::{
    ActiveInteraction, Interactable, InteractableKind, MythicFigureLore, NineWorld, PlayerPosition,
    RuneDialogue, RuneId, RunePanel, WorldEntity, HouseRoot, HouseWoodMaterialApplied, WorldPillar,
    WorldState, flicker_fire_light,
};

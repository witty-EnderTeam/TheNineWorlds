# The Nine Worlds Modding SDK

## Current capabilities

Mods are Rust `cdylib` libraries loaded through the versioned Stabby ABI. A mod
implements `IMod` and exports `stabby_mod_entry`. The loader provides a
`GameContext` during `init` and calls `on_tick` for enabled mods.

The current host API provides:

- `api_version()` to check the host ABI version at run time.
- `log(message)` for game-log output.
- `spawn_entity(id)` to create a mod-owned ECS entity. The `id` must be a valid
  stable ID in a mod namespace. The loader assigns the ID to the entity and
  despawns it when the mod is disabled.
- `set_entity_visible(id, visible)` to show or hide an entity by stable ID.
- `set_entity_position(id, x, y, z)` to set the entity translation.
- `set_entity_rotation_deg(id, yaw, pitch, roll)` to set the rotation in degrees
  (YXZ order).
- `set_entity_scale(id, x, y, z)` to set the entity scale.

Every call returns `true` when the host accepts it. Invalid IDs, reserved
spawn namespaces, non-finite values, and values outside the safe limits return
`false` and write a warning to the game log.

Mods do not receive raw Bevy `Entity` values or direct access to the Bevy world.
Only safe operations are exposed: visibility and transform fields. Each change
is owned by the calling mod. When the mod is disabled, the loader removes its
rules. If no other mod changes the same field, the entity returns to its
original transform or visibility.

## Stable IDs

Every mod-visible object has a stable ID in the form
`namespace::path::object_id`:

- The namespace is one snake_case name, such as `tnw`, `core`, `ui`, `assets`,
  `audio`, `renderer`, or a mod namespace such as `example_mod`.
- The rest is a hierarchical path of snake_case segments separated by `::`.
- The path has at least two segments: `type::object_id` or deeper.
- `tnw`, `core`, `ui`, `assets`, `audio`, and `renderer` are reserved for the
  game. Mods spawn entities in their own namespace (for example
  `example_mod::entities::lantern`). The host rejects reserved namespaces in
  `spawn_entity`.
- Examples: `tnw::midgard::world::world_pillar`,
  `tnw::midgard::entities::water_plane`,
  `tnw::midgard::entities::player`,
  `tnw::ui::layers::mod_menu`.

A stable ID identifies WHAT an object is. Bevy `Entity` values identify each
runtime instance. Many entities can share one stable ID and keep different
Entity IDs.

Game objects declare their ID directly on a Bevy marker component with the
`stable_object!` macro:

```rust
nw_core::stable_object! {
    #[derive(Component)]
    pub struct PlayerModelRoot;
    namespace = "tnw",           // required
    path = "midgard::entities",  // required
    name = "player",            // optional; inferred from the struct name
}
```

The name is inferred as snake_case from the struct name when `name` is
omitted. If `path` already ends with the object name, that segment is used
without repeating it. For example, `path = "midgard::entities::water_plane"`
on `struct WaterPlane` produces the same ID as
`path = "midgard::entities"`.

A build script checks every declaration. It fails the build when a namespace
or path is missing, invalid, or duplicated across the workspace, or when the
marker does not derive `Component`. The script generates the registry entries
and marker collection systems. When a marker component is added to an entity,
the game attaches `StableObjectIds` with every registered ID on that entity.
It does not pick one ID when an entity has several markers, and it does not
replace the entity's own Bevy `Entity` ID.

`StableIdRegistry` lets tools and code enumerate IDs, query by namespace or
full ID, resolve by path, and find the Rust type name. Mod definitions can add
entries with `register_external`.

The player model carries `tnw::midgard::entities::player`. It is moved by
the game every frame, so its transform overrides are applied on top of the
player pose and simply stop when the mod is disabled.

## Developer mode

Press **F5** to toggle developer mode (unless chat is open). It shows the
developer HUD. Press **Ctrl+H** to show or hide the scene inspector tree in
that HUD; F5 off and on again also returns to the plain HUD. The scene
inspector shows entities, their stable IDs, real Bevy parent/child links, and
component type names. Component values appear when the component type is
registered for Bevy reflection; other components are marked as not
inspectable. The ID browser shows only registered stable IDs as a hierarchy.
Developer mode releases the mouse, pauses camera and movement input, and does
no snapshot work while it is off.

## Stable ABI

`nw-mod-api` defines the only shared surface between the game and mod DLLs:

- `API_VERSION` is `3`.
- `ENTRY_POINT` is `stabby_mod_entry`.
- `IMod` is the mod side: `init`, `on_tick`, `name`.
- `IGameHost` is the game side: the host methods listed above.
- `GameContext` and `ModRef` are Stabby trait object pointers that are safe
  across the DLL boundary.

The game checks the manifest `api_version` before it loads a library. A mod
with a different version is rejected instead of being loaded with an
incompatible trait layout. Increase `API_VERSION` whenever a trait or shared
type layout changes.

## Mod files and installation

Each library needs an adjacent TOML manifest using the same file stem:

```text
remove_world_pillar.dll
remove_world_pillar.toml
```

The manifest fields are `name`, `version`, `author`, `description`,
`entry_point`, and `api_version`. The `entry_point` must be
`stabby_mod_entry`.

The main-menu **Mods** screen opens a native file picker for DLL installation.
Select a DLL with its matching TOML manifest alongside it; the installer copies
both into the user's mod directory and loads the library. It rejects missing
or incompatible manifests rather than guessing an API version. Mods can be
enabled or disabled from that screen.

On Windows, the default directory is:

```text
%APPDATA%\TheNineWorlds\mods
```

Enabled mod names are saved in `enabled-mods.json` in that directory and loaded
on the next game start.

## Building a mod

Depend on `nw-mod-api` plus `stabby` and build as a `cdylib`; the DLL must use
the same target architecture as the game.

Install the `mjod` CLI once from the repository root:

```powershell
cargo install --path .\mjod-cli
```

Then build and package a mod with `mjod` from that mod's directory:

```powershell
cd mods\remove-world-pillar
mjod build
```

For an optimized release build, use `mjod build --release`. Build artifacts go
to the mod's `target\debug\` or `target\release\` directory, and the packaged
`.mjod` file is written into the mod directory. You can also use the CLI from
another directory after registering the project with `mjod profile add`.

```toml
[lib]
crate-type = ["cdylib"]

[dependencies]
nw-mod-api = { path = "../../crates/mod_loader/nw-mod-api" }
stabby = { workspace = true }
```

See [`mods/remove-world-pillar`](../mods/remove-world-pillar) for a minimal
working mod and its manifest.

## Safety and compatibility

These are native dynamic libraries and can execute arbitrary code in the game
process. Install only mods from sources you trust. The host API restricts the
provided game access, but it does not sandbox DLL code.

The SDK is still intentionally small. Event subscriptions, method overrides,
dependency resolution, and isolated execution are not implemented yet.

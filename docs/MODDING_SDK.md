# The Nine Worlds Modding SDK

## Current capabilities

Mods are Rust `cdylib` libraries loaded through the versioned Stabby ABI. A mod
implements `IMod` and exports `stabby_mod_entry`. The loader provides a
`GameContext` during `init` and calls `on_tick` for enabled mods.

The current host API provides:

- `log(message)` for game-log output.
- `spawn_entity(name)` to create a mod-owned named ECS entity. The loader
  despawns these entities when the mod is disabled.
- `set_object_enabled(stable_id, enabled)` to enable or disable game objects
  explicitly exposed through stable IDs. Rules are owned by the requesting mod
  and removed when it is disabled.

Mods do not receive raw Bevy `Entity` values or direct access to the Bevy world.
An object must be explicitly assigned a stable ID by the game before a mod can
change it. The current example ID is `nine_worlds:world_pillar`.

The API version is `2`. A mod with a different `api_version` is rejected
instead of being loaded with an incompatible trait layout.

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

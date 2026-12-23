# Project Architecture

## Workspace layout

```text
apps/
  nw-game/       Game executable and top-level Bevy app setup
crates/
  nw-core/       Shared game state, settings, and gameplay data
  nw-renderer/   Bevy plugin for world scenes, camera, and rendering
  nw-physics/    Avian-backed player movement and collision
  nw-audio/      Background music and sound-effect playback
  nw-assets/     Asset-related crate (currently a placeholder)
  nw-gameplay/   Gameplay crate (currently a placeholder)
  nw-ui/         UI crate (currently a placeholder)
  nw-tools/      Tools crate (currently a placeholder)
nw-worlds/
  midgardr/      Midgardr environment, house, light, and wood material
assets/
  models/        glTF binary models, including WoodHouse.glb
  shaders/       World material shaders
```

The root `Cargo.toml` is the Cargo workspace manifest. `apps/nw-game` is its
only application and its default member, so `cargo run` from the repository
root runs the game.

## Runtime flow

1. `nw-game` creates the Bevy app and configures the asset directory. It adds
   the renderer, audio, and menu plugins, then schedules scene setup when the
   game enters single-player.
2. `nw-renderer` owns camera controls, player presentation, interaction
   handling, and world-travel reloads. It calls the active world crate to
   spawn the environment.
3. `nw-worlds/midgardr` owns Midgardr's ground, paths, trees, house, lighting,
   and double-sided procedural wood material.
4. `nw-physics` provides the Avian-backed player physics used by the renderer.
5. `nw-audio` loads music and sound effects through the same asset server and
   uses shared settings from `nw-core`.
6. `nw-core` contains data shared across systems, such as game settings,
   player statistics, interactions, and world state.

## Dependency direction

```text
nw-game
  ├── nw-renderer
  │   ├── nw-core
  │   ├── nw-physics
  │   └── nw-midgardr
  ├── nw-audio ───── nw-core
  └── nw-core
```

`nw-assets`, `nw-gameplay`, `nw-ui`, and `nw-tools` remain placeholders.

## Model loading and scale

Bevy asset paths are relative to the configured assets directory. The active
house is loaded as `models/WoodHouse.glb` by `nw-worlds/midgardr`; its procedural
wood shader is `assets/shaders/house_wood.wesl`.

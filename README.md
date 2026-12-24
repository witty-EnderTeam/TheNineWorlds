# The Nine Worlds

The Nine Worlds is a Rust game built with Bevy. From the repository root, run:

```powershell
cargo run
```

Cargo uses its standard `target/` build directory. The game executable and
runtime assets are in `target/debug/` after `cargo build`, or
`target/release/` after `cargo build -r`.

Mod projects build into their own `<mod>/target/` directory through the
`mjod build` CLI command.

## Controls

- **F4** cycles between first-person, third-person, and front-facing camera views.
- **F5** toggles developer mode: the developer HUD, ECS scene inspector, and stable ID browser.
- The optional performance overlay (FPS, 1% / 0.1% lows, average frame time, and frame-time graph) is in Settings.
- In third-person views, mouse movement persistently rotates the camera and
  pivots the player; vertical movement raises or lowers the camera.
- In third-person views, hold **right mouse** and move the mouse to orbit; release
  to smoothly return to the persistent camera angle.
- Use the **mouse wheel** to zoom in or out.

See [ARCHITECTURE.md](ARCHITECTURE.md) for the workspace layout, crate responsibilities, and runtime flow. Worldbuilding notes are in [LORE.md](LORE.md).

# Copilot instructions for The Nine Worlds

## Project overview

- This is a Rust/Bevy 0.20.1 game workspace for Windows. Use Windows-style paths in commands and documentation.
- The repository root is the Cargo workspace. `nw-game` is the default member and app entry point.
- Read `ARCHITECTURE.md` before changing crate boundaries or runtime flow, and `docs/CODE_CONVENTIONS.md` before adding Rust or Bevy code.
- Treat `LORE.md` and `README.md` as supporting context. Do not invent lore or change documented controls without a request.

## Architecture and dependencies

- Keep the dependency direction narrow:
  - `nw-game` composes plugins and the app.
  - `nw-renderer` owns Bevy scene/camera/movement integration and depends on `nw-core`, `nw-physics`, and `nw-midgardr`.
  - `nw-core` holds shared state and public gameplay data.
  - `nw-physics` owns Jolt-backed player physics.
  - `nw-audio` owns audio playback and settings integration.
  - `nw-worlds/midgardr` owns the Midgardr environment.
- Use ECS resources and components for game state. Use ordinary Rust types for utilities and public data.
- Avoid circular crate dependencies and unrelated abstractions. Add public APIs only when another crate needs them.
- Keep modding behavior explicit and deterministic. Never silently ignore mod conflicts or expose raw Bevy `Entity` IDs as stable public mod identifiers.

## Working in Rust and Bevy

- Follow the existing edition 2024, snake_case, PascalCase, and Rustfmt conventions.
- Prefer focused public APIs; use `pub(crate)` or private visibility unless cross-crate access is required.
- Prefer `Result` and descriptive errors over panics for fallible operations.
- Avoid unnecessary clones and allocations. Preserve clear ownership and borrowing.
- For Bevy code, prefer small components with one responsibility, system sets for scheduling, efficient queries, and command buffers for deferred entity changes.
- Use Bevy messages/events for decoupled communication and keep message data minimal.
- Run `cargo fmt --all` after Rust edits. Do not reformat unrelated files or generated output.

## Assets and runtime paths

- Bevy asset paths are relative to the configured assets directory.
- The active Midgardr scene loads `models/WoodHouse.glb`; the house shader is `assets/shaders/house_wood.wesl`.
- Preserve asset lookup behavior that works from both the repository root and the built executable.
- Do not add a new asset dependency or hard-code absolute Windows paths.

## Commands

Run commands from the repository root using PowerShell.

- `just fmt-check` - verify formatting without changes
- `just check` - check the full workspace
- `just lint` - run Clippy with warnings denied
- `just test` - run the workspace tests
- `just verify` - run formatting, check, lint, and tests
- `just run` - run the default `nw-game` member
- `cargo test -p <crate> -p <crate>` - run a smaller targeted test set when appropriate

Use the smallest validation that covers the change. Run `just verify` for cross-crate or behavioral changes. Do not claim a test passed unless the command was run and completed successfully.

## Testing and review

- Add or update focused unit tests for core Rust behavior and integration tests for cross-module behavior.
- For physics changes, test fixed/jumping/grounded behavior and use tolerances for floating-point assertions.
- For modding changes, test lifecycle, conflicts, cleanup, and error reporting rather than only happy paths.
- Inspect the final diff and avoid touching `target/`, unrelated source changes, dependency lock updates, or files not needed for the task.
- Preserve existing save compatibility unless the request explicitly asks for a format migration.

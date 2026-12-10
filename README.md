# The Nine Worlds

The Nine Worlds is a Rust game built with Bevy. From the repository root, run:

```powershell
cargo run
```

Build output is directed to `payload/` by [.cargo/config.toml](.cargo/config.toml).
The game executable and runtime assets are in `payload/debug/` after
`cargo build`, or `payload/release/` after `cargo build -r`. Cargo also places
its normal intermediate build files under those profile directories.

See [ARCHITECTURE.md](ARCHITECTURE.md) for the workspace layout, crate responsibilities, and runtime flow. Worldbuilding notes are in [LORE.md](LORE.md).

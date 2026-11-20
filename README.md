# The Nine Worlds — Root Repository

This repository is now the **home for docs, lore, and project meta only**.
The actual code lives in two independent sub-repositories:

| Sub-repo | What it contains |
|----------|------------------|
| [`game/`](game/README.md) | Bevy game runtime — all game crates, the editor, and the player binary. |
| [`server/`](server/README.md) | Dedicated server with its own GUI, networking, and a stripped-down `nw-core`/`nw-physics`. |

## Project structure

- `game/` — Game workspace (own git repo, own Cargo workspace).
- `server/` — Server workspace (own git repo, own Cargo workspace).
- `assets/` — Models, textures, audio and world content (tracked in the game repo).
- `LORE.md` — Worldbuilding canon.
- `todo.md` — Development roadmap.
- `landing.html` — Public landing page.

## Build

See the sub-repo READMEs for build instructions. The root `Cargo.toml` is kept for
reference but no longer builds anything on its own.

## License

See `LICENSE`. It is currently a draft source-available licence, not an open-source licence.

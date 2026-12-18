# Mod Ideas

Small concepts that can be used to exercise the mod SDK as it grows:

- **World Pillar Toggle** — hide or restore the Yggdrasil pillar using its
  stable object ID. Implemented as `mods/remove-world-pillar`.
- **Lantern Companion** — spawn a mod-owned entity and verify it is cleaned up
  when the mod is disabled.
- **Realm Welcome** — log a short realm-specific message when the mod is
  enabled, then add a proper world-enter event when events are supported.
- **Quiet Footsteps** — adjust player footstep audio through a future public
  settings API.
- **Rune Tracker** — show discovered runes through a future HUD extension API.
- **World Palette** — change exposed environment colors through a future
  material API.

The last four ideas need API capabilities that are not currently exposed; they
are notes for future SDK work, not claims about present functionality.

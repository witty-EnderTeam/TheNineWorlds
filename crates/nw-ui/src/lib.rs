//! nw-ui: UI menus plugin for The Nine Worlds.
//!
//! Provides all game menus: title screen, settings, pause, rune panel, etc.

pub mod dev_tools;
pub mod menus;
pub mod states;
pub mod stats;

include!(concat!(env!("OUT_DIR"), "/stable_ids.rs"));

#[cfg(test)]
mod tests;

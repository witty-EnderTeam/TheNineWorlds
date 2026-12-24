//! In-game chat input state shared by UI and movement systems.

use bevy::prelude::*;
use std::collections::VecDeque;

/// How long the chat panel stays fully visible after the last message before it
/// starts to fade out while closed.
pub const CHAT_FADE_DELAY_SECS: f32 = 5.0;
/// How long the fade-out takes once it begins.
pub const CHAT_FADE_DURATION_SECS: f32 = 0.6;

/// A single chat log entry shown in the chat panel.
#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub text: String,
}

/// Shared chat focus/input state. When `open`, movement keys are gated and the
/// cursor is freed so the player can interact with the chat panel.
#[derive(Resource, Debug, Default)]
pub struct ChatState {
    pub open: bool,
    pub draft: String,
    /// Full local chat history. Messages are kept so the panel can be scrolled
    /// all the way back to the beginning.
    pub messages: VecDeque<ChatMessage>,
    /// Set when chat opens so the UI can focus the text field once.
    pub request_focus: bool,
    /// Suppress the opening `T` (and one frame of stray input) from entering the draft.
    pub suppress_open_key: bool,
    /// Frames left to keep clearing the draft after opening chat while winit/egui
    /// deliver the opening key's text event.
    suppress_open_frames: u8,
    /// Seconds since the last message while the input is closed.
    idle_secs: f32,
}

impl ChatState {
    pub fn blocks_movement(&self) -> bool {
        self.open
    }

    pub fn open_chat(&mut self) {
        self.open = true;
        self.idle_secs = 0.0;
        self.draft.clear();
        self.request_focus = true;
        self.suppress_open_key = true;
        self.suppress_open_frames = 2;
    }

    pub fn close_chat(&mut self) {
        self.open = false;
        self.idle_secs = 0.0;
        self.draft.clear();
        self.request_focus = false;
        self.suppress_open_key = false;
        self.suppress_open_frames = 0;
    }

    /// Drops the opening hotkey's text event for the first couple of UI frames.
    pub fn clear_opening_input(&mut self) {
        if !self.suppress_open_key {
            return;
        }
        self.draft.clear();
        self.suppress_open_frames = self.suppress_open_frames.saturating_sub(1);
        if self.suppress_open_frames == 0 {
            self.suppress_open_key = false;
        }
    }

    pub fn send_draft(&mut self) {
        let text = self.draft.trim().to_string();
        self.draft.clear();
        if !text.is_empty() {
            self.push_message(text);
        }
        self.close_chat();
    }

    pub fn push_message(&mut self, text: String) {
        self.messages.push_back(ChatMessage { text });
        self.idle_secs = 0.0;
    }

    /// Ages the idle timer; call once per frame from UI or gameplay. Messages are
    /// never removed here, so the panel only fades when no new messages appear.
    pub fn tick(&mut self, delta_secs: f32) {
        if self.open {
            self.idle_secs = 0.0;
        } else if !self.messages.is_empty() {
            let max_idle = CHAT_FADE_DELAY_SECS + CHAT_FADE_DURATION_SECS;
            self.idle_secs = (self.idle_secs + delta_secs.max(0.0)).min(max_idle);
        }
    }

    /// Opacity multiplier for the whole chat panel. It stays fully opaque while
    /// open or shortly after a new message, then fades to zero after a quiet
    /// period without new messages.
    pub fn panel_fade(&self) -> f32 {
        if self.open
            || self.idle_secs >= CHAT_FADE_DELAY_SECS + CHAT_FADE_DURATION_SECS
            || self.idle_secs <= CHAT_FADE_DELAY_SECS
        {
            return if self.open || self.idle_secs <= CHAT_FADE_DELAY_SECS {
                1.0
            } else {
                0.0
            };
        }
        let elapsed = self.idle_secs - CHAT_FADE_DELAY_SECS;
        (1.0 - elapsed / CHAT_FADE_DURATION_SECS).clamp(0.0, 1.0)
    }

    /// Whether the chat panel should be drawn at all.
    pub fn panel_visible(&self) -> bool {
        self.open || (!self.messages.is_empty() && self.panel_fade() > 0.0)
    }

    /// Seconds since the last chat activity while the panel is closed.
    pub fn idle_secs(&self) -> f32 {
        self.idle_secs
    }
}

#[cfg(test)]
mod tests {
    use super::{CHAT_FADE_DELAY_SECS, CHAT_FADE_DURATION_SECS, ChatState};

    #[test]
    fn messages_are_kept_and_panel_fades_after_idle() {
        let mut chat = ChatState::default();
        assert!(!chat.panel_visible());

        chat.push_message("first".into());
        assert_eq!(chat.messages.len(), 1);
        assert!(chat.panel_visible());
        assert_eq!(chat.panel_fade(), 1.0);

        chat.tick(CHAT_FADE_DELAY_SECS);
        assert_eq!(chat.panel_fade(), 1.0);
        assert!(chat.panel_visible());

        chat.tick(CHAT_FADE_DURATION_SECS);
        assert_eq!(chat.panel_fade(), 0.0);
        assert!(!chat.panel_visible());
        assert_eq!(chat.messages.len(), 1);
        assert_eq!(chat.messages[0].text, "first");
    }

    #[test]
    fn new_message_restores_panel_and_resets_fade() {
        let mut chat = ChatState::default();
        chat.push_message("old".into());
        chat.tick(CHAT_FADE_DELAY_SECS + CHAT_FADE_DURATION_SECS);
        assert!(!chat.panel_visible());

        chat.push_message("new".into());
        assert!(chat.panel_visible());
        assert_eq!(chat.panel_fade(), 1.0);
        assert_eq!(chat.messages.len(), 2);
    }

    #[test]
    fn open_chat_stays_visible_without_messages() {
        let mut chat = ChatState::default();
        chat.open_chat();
        chat.tick(60.0);
        assert!(chat.panel_visible());
        assert_eq!(chat.panel_fade(), 1.0);
        assert!(chat.blocks_movement());

        chat.close_chat();
        assert!(!chat.panel_visible());
        assert!(!chat.blocks_movement());
    }

    #[test]
    fn opening_key_is_suppressed_for_a_couple_of_frames() {
        let mut chat = ChatState::default();
        chat.open_chat();
        chat.draft = "t".into();
        chat.clear_opening_input();
        assert!(chat.draft.is_empty());
        assert!(chat.suppress_open_key);

        chat.draft = "t".into();
        chat.clear_opening_input();
        assert!(chat.draft.is_empty());
        assert!(!chat.suppress_open_key);

        chat.draft = "hello".into();
        chat.clear_opening_input();
        assert_eq!(chat.draft, "hello");
    }

    #[test]
    fn send_draft_keeps_history_and_closes_input() {
        let mut chat = ChatState::default();
        chat.open_chat();
        chat.draft = "hello".into();
        chat.send_draft();

        assert!(!chat.open);
        assert!(chat.draft.is_empty());
        assert_eq!(chat.messages.len(), 1);
        assert_eq!(chat.messages[0].text, "hello");
        assert!(chat.panel_visible());
    }
}

//! In-game chat input state shared by UI and movement systems.

use bevy::prelude::*;
use std::collections::VecDeque;

/// Max messages retained in the local chat log.
const MAX_CHAT_MESSAGES: usize = 40;
/// How long a sent message stays visible above the chat bar.
pub const CHAT_MESSAGE_VISIBLE_SECS: f32 = 8.0;

/// A single chat log entry shown above the input bar.
#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub text: String,
    pub age_secs: f32,
}

/// Shared chat focus/input state. When `open`, movement keys are gated.
#[derive(Resource, Debug, Default)]
pub struct ChatState {
    pub open: bool,
    pub draft: String,
    pub messages: VecDeque<ChatMessage>,
    /// Set when chat opens so the UI can focus the text field once.
    pub request_focus: bool,
    /// Suppress the opening `T` (and one frame of stray input) from entering the draft.
    pub suppress_open_key: bool,
}

impl ChatState {
    pub fn blocks_movement(&self) -> bool {
        self.open
    }

    pub fn open_chat(&mut self) {
        self.open = true;
        self.draft.clear();
        self.request_focus = true;
        self.suppress_open_key = true;
    }

    pub fn close_chat(&mut self) {
        self.open = false;
        self.draft.clear();
        self.request_focus = false;
        self.suppress_open_key = false;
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
        self.messages.push_back(ChatMessage {
            text,
            age_secs: 0.0,
        });
        while self.messages.len() > MAX_CHAT_MESSAGES {
            self.messages.pop_front();
        }
    }

    /// Ages messages; call once per frame from UI or gameplay.
    pub fn tick(&mut self, delta_secs: f32) {
        for message in &mut self.messages {
            message.age_secs += delta_secs;
        }
    }
}

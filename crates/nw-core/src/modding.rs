use bevy::prelude::Component;

pub const WORLD_PILLAR_OBJECT_ID: &str = "nine_worlds:world_pillar";

#[derive(Component, Debug, Clone, PartialEq, Eq, Hash)]
pub struct StableObjectId(String);

impl StableObjectId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Component, Debug, Clone, Copy)]
pub struct ModDisabled;

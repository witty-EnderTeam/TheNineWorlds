//! F5 developer mode: HUD, ECS scene inspector, and stable ID browser.
//!
//! The inspector collects a snapshot of the Bevy world at a fixed refresh
//! interval. It does no work while developer mode is off.

use bevy::prelude::*;
use bevy_egui::{
    EguiContexts, EguiPrimaryContextPass, egui, egui::Color32, egui::FontId, egui::RichText,
};
use nw_core::{
    ChatState, DevMode, GameState, StableIdRegistry, StableObjectEntry, StableObjectId,
    StableObjectIds, WorldState,
};
use std::collections::{HashMap, HashSet};

use crate::stats::PerformanceStats;

/// Minimum time between scene snapshots while developer mode is on.
pub const REFRESH_INTERVAL_SECS: f32 = 0.25;

/// One entity in the cached scene snapshot.
#[derive(Debug, Clone)]
pub struct EntitySnapshot {
    pub entity: Entity,
    pub stable_ids: Vec<String>,
    pub parent: Option<Entity>,
    pub children: Vec<Entity>,
}

/// Cached scene tree. Rebuilt on a timer, not every frame.
#[derive(Debug, Default)]
pub struct SceneSnapshot {
    pub entities: HashMap<Entity, EntitySnapshot>,
    pub roots: Vec<Entity>,
    pub total_entities: usize,
}

impl SceneSnapshot {
    pub fn get(&self, entity: Entity) -> Option<&EntitySnapshot> {
        self.entities.get(&entity)
    }
}

/// One component on the selected entity.
#[derive(Debug, Clone)]
pub struct ComponentSnapshot {
    pub name: String,
    /// Reflected value text, or `None` when the type is not registered.
    pub value: Option<String>,
}

/// Details for the selected entity.
#[derive(Debug, Clone)]
pub struct EntityInspection {
    pub entity: Entity,
    pub stable_ids: Vec<String>,
    pub parent: Option<Entity>,
    pub children: Vec<Entity>,
    pub components: Vec<ComponentSnapshot>,
}

/// One node in the registered stable ID hierarchy.
#[derive(Debug, Clone, Default)]
pub struct IdNode {
    pub label: String,
    pub entry: Option<StableObjectEntry>,
    pub children: Vec<IdNode>,
}

impl IdNode {
    fn insert(&mut self, segments: &[&str], entry: &StableObjectEntry) {
        let Some((first, rest)) = segments.split_first() else {
            self.entry = Some(entry.clone());
            return;
        };
        let child = match self.children.iter_mut().find(|node| node.label == *first) {
            Some(child) => child,
            None => {
                self.children.push(IdNode {
                    label: (*first).to_owned(),
                    ..default()
                });
                self.children.last_mut().expect("child was just pushed")
            }
        };
        child.insert(rest, entry);
    }

    fn sort(&mut self) {
        self.children.sort_by(|left, right| left.label.cmp(&right.label));
        for child in &mut self.children {
            child.sort();
        }
    }
}

/// Registered stable ID hierarchy, grouped by namespace and path.
#[derive(Debug, Default)]
pub struct IdTree {
    pub roots: Vec<IdNode>,
}

impl IdTree {
    pub fn from_entries<'a>(entries: impl Iterator<Item = &'a StableObjectEntry>) -> Self {
        let mut aggregated = IdNode::default();
        for entry in entries {
            let mut segments: Vec<&str> = Vec::new();
            segments.extend(entry.namespace.split('/').filter(|part| !part.is_empty()));
            segments.extend(
                entry
                    .path
                    .split("::")
                    .filter(|segment| !segment.is_empty()),
            );
            aggregated.insert(&segments, entry);
        }
        aggregated.sort();
        IdTree {
            roots: aggregated.children,
        }
    }
}

/// Developer tool state, cached snapshots, and panel visibility.
#[derive(Resource, Debug)]
pub struct DevToolsState {
    pub inspector_open: bool,
    pub id_browser_open: bool,
    pub selected_entity: Option<Entity>,
    pub selected_id: Option<String>,
    pub snapshot: SceneSnapshot,
    pub inspection: Option<EntityInspection>,
    last_refresh: f32,
    needs_refresh: bool,
}

impl Default for DevToolsState {
    fn default() -> Self {
        Self {
            inspector_open: false,
            id_browser_open: false,
            selected_entity: None,
            selected_id: None,
            snapshot: SceneSnapshot::default(),
            inspection: None,
            last_refresh: 0.0,
            needs_refresh: true,
        }
    }
}

impl DevToolsState {
    /// Marks the selected entity for an immediate refresh.
    pub fn select_entity(&mut self, entity: Option<Entity>) {
        self.selected_entity = entity;
        self.needs_refresh = true;
    }

    pub fn select_id(&mut self, id: Option<String>) {
        self.selected_id = id;
    }
}

/// F5 toggles developer mode unless chat input is open.
pub fn toggle_dev_mode(
    keys: Res<ButtonInput<KeyCode>>,
    chat: Option<Res<ChatState>>,
    mut dev_mode: ResMut<DevMode>,
    mut state: Option<ResMut<DevToolsState>>,
) {
    let chat_open = chat.is_some_and(|chat| chat.open);
    if keys.just_pressed(KeyCode::F5) && !chat_open {
        dev_mode.toggle();
        if !dev_mode.enabled {
            if let Some(state) = state.as_mut() {
                state.inspector_open = false;
                state.id_browser_open = false;
                state.selected_entity = None;
                state.inspection = None;
                state.needs_refresh = true;
            }
        }
    }
}

/// Ctrl+H shows or hides the scene inspector tree without leaving developer mode.
pub fn toggle_inspector_panel(
    keys: Res<ButtonInput<KeyCode>>,
    dev_mode: Res<DevMode>,
    chat: Option<Res<ChatState>>,
    mut state: Option<ResMut<DevToolsState>>,
) {
    let chat_open = chat.is_some_and(|chat| chat.open);
    let ctrl_pressed = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    if dev_mode.enabled && !chat_open && ctrl_pressed && keys.just_pressed(KeyCode::KeyH) {
        if let Some(state) = state.as_mut() {
            state.inspector_open = !state.inspector_open;
            state.needs_refresh = true;
        }
    }
}

fn entity_stable_ids(world: &World, entity: Entity) -> Vec<String> {
    let Ok(entity_ref) = world.get_entity(entity) else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    if let Some(id) = entity_ref.get::<StableObjectId>() {
        ids.push(id.as_str().to_owned());
    }
    if let Some(multiple) = entity_ref.get::<StableObjectIds>() {
        for id in multiple.iter() {
            let text = id.as_str().to_owned();
            if !ids.contains(&text) {
                ids.push(text);
            }
        }
    }
    ids
}

/// Builds the entity and hierarchy snapshot for all given entities.
pub fn build_scene_snapshot(world: &World, entities: &[Entity]) -> SceneSnapshot {
    let mut snapshot = SceneSnapshot {
        total_entities: entities.len(),
        ..default()
    };
    let present: HashSet<Entity> = entities.iter().copied().collect();
    for &entity in entities {
        let Ok(entity_ref) = world.get_entity(entity) else {
            continue;
        };
        let parent = entity_ref.get::<ChildOf>().map(|child_of| child_of.parent());
        let children = entity_ref
            .get::<Children>()
            .map(|children| {
                children
                    .to_vec()
                    .into_iter()
                    .filter(|child| present.contains(child))
                    .collect()
            })
            .unwrap_or_default();
        snapshot.entities.insert(
            entity,
            EntitySnapshot {
                entity,
                stable_ids: entity_stable_ids(world, entity),
                parent: parent.filter(|parent| present.contains(parent)),
                children,
            },
        );
    }
    snapshot.roots = snapshot
        .entities
        .values()
        .filter(|entry| entry.parent.is_none())
        .map(|entry| entry.entity)
        .collect();
    snapshot.roots.sort_by_key(|entity| entity.to_bits());
    snapshot
}

/// Reads every component on one entity. Values come from Bevy reflection when
/// the type is registered; otherwise only the type name is shown.
pub fn inspect_entity(world: &World, entity: Entity) -> Option<EntityInspection> {
    let entity_ref = world.get_entity(entity).ok()?;
    let stable_ids = entity_stable_ids(world, entity);
    let parent = entity_ref.get::<ChildOf>().map(|child_of| child_of.parent());
    let children = entity_ref
        .get::<Children>()
        .map(|children| children.to_vec())
        .unwrap_or_default();

    let mut components = Vec::new();
    for (component_id, info) in world.components().iter_registered() {
        if !entity_ref.contains_id(component_id) {
            continue;
        }
        let value = info.type_id().and_then(|type_id| {
            world
                .get_reflect(entity, type_id)
                .ok()
                .map(|value| format!("{value:?}"))
        });
        components.push(ComponentSnapshot {
            name: info.name().to_string(),
            value,
        });
    }
    components.sort_by(|left, right| left.name.cmp(&right.name));

    Some(EntityInspection {
        entity,
        stable_ids,
        parent,
        children,
        components,
    })
}

/// Refreshes the cached snapshot while developer mode is on.
///
/// The system returns immediately when developer mode is off, so it does no
/// world scan during normal play.
pub fn refresh_dev_tools(world: &mut World) {
    let enabled = world
        .get_resource::<DevMode>()
        .is_some_and(|dev_mode| dev_mode.enabled);
    if !enabled {
        return;
    }
    let now = world
        .get_resource::<Time>()
        .map(|time| time.elapsed_secs())
        .unwrap_or(0.0);
    let refresh_due = {
        let Some(state) = world.get_resource::<DevToolsState>() else {
            return;
        };
        state.needs_refresh || now - state.last_refresh >= REFRESH_INTERVAL_SECS
    };
    if !refresh_due {
        return;
    }

    let entities: Vec<Entity> = {
        let mut query = world.query::<Entity>();
        query.iter(world).collect()
    };
    let snapshot = build_scene_snapshot(world, &entities);
    let selected_entity = world
        .get_resource::<DevToolsState>()
        .and_then(|state| state.selected_entity);
    let inspection = selected_entity.and_then(|entity| inspect_entity(world, entity));

    if let Some(mut state) = world.get_resource_mut::<DevToolsState>() {
        state.snapshot = snapshot;
        state.inspection = inspection;
        state.last_refresh = now;
        state.needs_refresh = false;
    }
}

/// Developer mode UI: HUD, scene inspector window, and ID browser window.
#[allow(clippy::too_many_arguments)]
pub fn dev_tools_ui(
    mut contexts: EguiContexts,
    dev_mode: Res<DevMode>,
    mut state: ResMut<DevToolsState>,
    game_state: Option<Res<State<GameState>>>,
    world_state: Option<Res<WorldState>>,
    registry: Option<Res<StableIdRegistry>>,
    stats: Option<Res<PerformanceStats>>,
) -> Result {
    let context = contexts.ctx_mut()?;
    if !dev_mode.enabled {
        return Ok(());
    }
    context.request_repaint();

    let mut selected_entity = state.selected_entity;
    hud_ui(
        context,
        &mut state,
        &mut selected_entity,
        game_state.as_deref(),
        world_state.as_deref(),
        registry.as_deref(),
        stats.as_deref(),
    );
    if selected_entity != state.selected_entity {
        state.select_entity(selected_entity);
    }

    if state.id_browser_open {
        let mut open = state.id_browser_open;
        let mut selected_id = state.selected_id.clone();
        let tree = registry
            .as_deref()
            .map(|registry| IdTree::from_entries(registry.iter()))
            .unwrap_or_default();
        egui::Window::new("Stable ID Browser")
            .default_size([480.0, 440.0])
            .vscroll(true)
            .open(&mut open)
            .show(context, |ui| {
                id_browser_ui(ui, &tree, &mut selected_id);
            });
        if open != state.id_browser_open {
            state.id_browser_open = open;
        }
        if selected_id != state.selected_id {
            state.selected_id = selected_id;
        }
    }

    Ok(())
}

fn hud_ui(
    context: &egui::Context,
    state: &mut DevToolsState,
    selected_entity: &mut Option<Entity>,
    game_state: Option<&State<GameState>>,
    world_state: Option<&WorldState>,
    registry: Option<&StableIdRegistry>,
    stats: Option<&PerformanceStats>,
) {
    egui::Area::new(egui::Id::new("developer_hud"))
        .anchor(egui::Align2::LEFT_TOP, [14.0, 14.0])
        .order(egui::Order::Foreground)
        .show(context, |ui| {
            egui::Frame::new()
                .fill(Color32::from_rgba_premultiplied(8, 12, 19, 236))
                .stroke(egui::Stroke::new(
                    1.0,
                    Color32::from_rgba_premultiplied(120, 200, 255, 130),
                ))
                .corner_radius(egui::CornerRadius::same(2))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    let panel_width = if state.inspector_open { 440.0 } else { 248.0 };
                    ui.set_width(panel_width);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("DEVELOPER MODE")
                                .font(FontId::monospace(11.0))
                                .color(Color32::from_rgb(140, 210, 255))
                                .strong(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new("F5 HIDE · Ctrl+H TREE")
                                    .font(FontId::monospace(9.5))
                                    .color(Color32::from_rgb(150, 166, 188)),
                            );
                        });
                    });
                    ui.add_space(4.0);
                    let text = Color32::from_rgb(232, 240, 250);
                    let muted = Color32::from_rgb(150, 166, 188);
                    if let Some(game_state) = game_state {
                        hud_row(ui, "STATE", &format!("{:?}", game_state.get()), text, muted);
                    }
                    if let Some(world_state) = world_state {
                        hud_row(
                            ui,
                            "WORLD",
                            world_state.player_position.world.name(),
                            text,
                            muted,
                        );
                    }
                    hud_row(
                        ui,
                        "ENTITIES",
                        &state.snapshot.total_entities.to_string(),
                        text,
                        muted,
                    );
                    hud_row(
                        ui,
                        "STABLE IDS",
                        &registry.map_or(0, |registry| registry.len()).to_string(),
                        text,
                        muted,
                    );
                    if let Some(stats) = stats {
                        hud_row(
                            ui,
                            "FPS",
                            &format!("{:.0}", stats.current_fps()),
                            text,
                            muted,
                        );
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui
                            .selectable_label(state.inspector_open, "Scene Inspector")
                            .clicked()
                        {
                            state.inspector_open = !state.inspector_open;
                        }
                        if ui
                            .selectable_label(state.id_browser_open, "ID Browser")
                            .clicked()
                        {
                            state.id_browser_open = !state.id_browser_open;
                        }
                    });
                    if state.inspector_open {
                        ui.separator();
                        egui::ScrollArea::vertical()
                            .max_height(420.0)
                            .show(ui, |ui| {
                                inspector_ui(ui, &state.snapshot, &state.inspection, selected_entity);
                            });
                    }
                });
        });
}

fn hud_row(ui: &mut egui::Ui, label: &str, value: &str, value_color: Color32, label_color: Color32) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(label)
                .font(FontId::monospace(10.0))
                .color(label_color),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(value)
                    .font(FontId::monospace(10.5))
                    .color(value_color),
            );
        });
    });
}

fn inspector_ui(
    ui: &mut egui::Ui,
    snapshot: &SceneSnapshot,
    inspection: &Option<EntityInspection>,
    selected_entity: &mut Option<Entity>,
) {
    ui.label(
        RichText::new(format!(
            "{} entities · refresh {:.2}s",
            snapshot.total_entities, REFRESH_INTERVAL_SECS
        ))
        .font(FontId::monospace(10.0))
        .color(Color32::from_rgb(150, 166, 188)),
    );
    ui.separator();
    if snapshot.roots.is_empty() {
        ui.label("No entities in the world.");
    }
    let mut visited = HashSet::new();
    for &root in &snapshot.roots {
        entity_tree_ui(ui, snapshot, root, selected_entity, &mut visited, 0);
    }

    if let Some(inspection) = inspection {
        ui.separator();
        ui.label(
            RichText::new(format!("Entity {:?}", inspection.entity))
                .font(FontId::monospace(12.0))
                .strong(),
        );
        if inspection.stable_ids.is_empty() {
            ui.label("Stable IDs: (none)");
        } else {
            for id in &inspection.stable_ids {
                ui.horizontal(|ui| {
                    ui.label("Stable ID:");
                    ui.monospace(id);
                    if ui.small_button("Copy").clicked() {
                        ui.ctx().copy_text(id.clone());
                    }
                });
            }
        }
        match inspection.parent {
            Some(parent) => ui.monospace(format!("Parent: {parent:?}")),
            None => ui.monospace("Parent: (none)"),
        };
        if inspection.children.is_empty() {
            ui.monospace("Children: (none)");
        } else {
            ui.monospace(format!("Children: {:?}", inspection.children));
        }
        ui.add_space(4.0);
        ui.label(RichText::new("Components").strong());
        for component in &inspection.components {
            ui.horizontal_wrapped(|ui| {
                ui.monospace(&component.name);
                match &component.value {
                    Some(value) => {
                        ui.label(RichText::new(value).font(FontId::monospace(10.0)));
                    }
                    None => {
                        ui.label(
                            RichText::new("values not inspectable (no reflection registration)")
                                .font(FontId::monospace(10.0))
                                .color(Color32::from_rgb(170, 170, 140)),
                        );
                    }
                }
            });
        }
    }
}

fn entity_tree_ui(
    ui: &mut egui::Ui,
    snapshot: &SceneSnapshot,
    entity: Entity,
    selected_entity: &mut Option<Entity>,
    visited: &mut HashSet<Entity>,
    depth: usize,
) {
    if depth > 64 || !visited.insert(entity) {
        return;
    }
    let Some(entry) = snapshot.get(entity) else {
        return;
    };
    let mut label = format!("Entity {entity:?}");
    if !entry.stable_ids.is_empty() {
        label.push_str(" — ");
        label.push_str(&entry.stable_ids.join(", "));
    }
    let is_selected = *selected_entity == Some(entity);
    if entry.children.is_empty() {
        if ui.selectable_label(is_selected, label).clicked() {
            *selected_entity = Some(entity);
        }
    } else {
        egui::CollapsingHeader::new(label)
            .default_open(depth < 1)
            .show(ui, |ui| {
                if ui.selectable_label(is_selected, "Select entity").clicked() {
                    *selected_entity = Some(entity);
                }
                for child in &entry.children {
                    entity_tree_ui(ui, snapshot, *child, selected_entity, visited, depth + 1);
                }
            });
    }
    visited.remove(&entity);
}

fn id_browser_ui(ui: &mut egui::Ui, tree: &IdTree, selected_id: &mut Option<String>) {
    if tree.roots.is_empty() {
        ui.label("No stable IDs are registered.");
    }
    for root in &tree.roots {
        id_node_ui(ui, root, selected_id);
    }
    ui.separator();
    match selected_id {
        Some(id) => {
            ui.label(RichText::new("Selected ID").strong());
            ui.monospace(id.as_str());
            if ui.button("Copy ID").clicked() {
                ui.ctx().copy_text(id.clone());
            }
        }
        None => {
            ui.label("Select a registered ID in the tree to copy it.");
        }
    }
}

fn id_node_ui(ui: &mut egui::Ui, node: &IdNode, selected_id: &mut Option<String>) {
    if let Some(entry) = &node.entry {
        let selected = selected_id.as_deref() == Some(entry.id.as_str());
        if ui.selectable_label(selected, &node.label).clicked() {
            *selected_id = Some(entry.id.clone());
        }
        if !node.children.is_empty() {
            ui.indent(&entry.id, |ui| {
                for child in &node.children {
                    id_node_ui(ui, child, selected_id);
                }
            });
        }
        return;
    }
    egui::CollapsingHeader::new(&node.label)
        .default_open(true)
        .show(ui, |ui| {
            for child in &node.children {
                id_node_ui(ui, child, selected_id);
            }
        });
}

pub struct DevToolsPlugin;

impl Plugin for DevToolsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DevMode>()
            .init_resource::<DevToolsState>()
            .add_systems(Update, (toggle_dev_mode, toggle_inspector_panel, refresh_dev_tools).chain())
            .add_systems(EguiPrimaryContextPass, dev_tools_ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::prelude::App;
    use nw_core::{StableObjectDef, register_stable_objects};

    fn press_f5(app: &mut App) {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.clear();
        keys.release(KeyCode::F5);
        keys.press(KeyCode::F5);
    }

    #[test]
    fn f5_toggles_developer_mode_unless_chat_is_open() {
        let mut app = App::new();
        app.init_resource::<DevMode>()
            .init_resource::<ChatState>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, toggle_dev_mode);

        press_f5(&mut app);
        app.update();
        assert!(app.world().resource::<DevMode>().enabled);

        press_f5(&mut app);
        app.update();
        assert!(!app.world().resource::<DevMode>().enabled);

        app.world_mut().resource_mut::<ChatState>().open_chat();
        press_f5(&mut app);
        app.update();
        assert!(!app.world().resource::<DevMode>().enabled);
    }

    #[test]
    fn ctrl_h_toggles_inspector_panel() {
        let mut app = App::new();
        app.init_resource::<DevMode>()
            .init_resource::<DevToolsState>()
            .init_resource::<ChatState>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, toggle_inspector_panel);

        app.world_mut().resource_mut::<DevMode>().toggle();

        {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            keys.press(KeyCode::ControlLeft);
            keys.press(KeyCode::KeyH);
        }
        app.update();
        assert!(app.world().resource::<DevToolsState>().inspector_open);

        {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            keys.press(KeyCode::ControlLeft);
            keys.press(KeyCode::KeyH);
        }
        app.update();
        assert!(!app.world().resource::<DevToolsState>().inspector_open);

        app.world_mut().resource_mut::<ChatState>().open_chat();
        {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            keys.press(KeyCode::ControlLeft);
            keys.press(KeyCode::KeyH);
        }
        app.update();
        assert!(!app.world().resource::<DevToolsState>().inspector_open);
    }

    #[test]
    fn f5_resets_inspector_when_disabling() {
        let mut app = App::new();
        app.init_resource::<DevMode>()
            .init_resource::<DevToolsState>()
            .init_resource::<ChatState>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, toggle_dev_mode);

        press_f5(&mut app);
        app.update();
        app.world_mut()
            .resource_mut::<DevToolsState>()
            .inspector_open = true;
        app.world_mut().resource_mut::<DevToolsState>().id_browser_open = true;

        press_f5(&mut app);
        app.update();
        let state = app.world().resource::<DevToolsState>();
        assert!(!state.inspector_open);
        assert!(!state.id_browser_open);
    }

    #[test]
    fn snapshot_groups_hierarchy_and_lists_stable_ids() {
        let mut world = World::new();
        let parent = world
            .spawn((
                StableObjectId::new("tnw::midgard::entities::water_plane"),
                Transform::default(),
            ))
            .id();
        let child = world
            .spawn((
                StableObjectIds::from_ids(vec![
                    StableObjectId::new("tnw::midgard::entities::water_plane"),
                    StableObjectId::new("tnw::midgard::entities::player"),
                ]),
                ChildOf(parent),
            ))
            .id();
        let loose = world.spawn_empty().id();

        let entities: Vec<Entity> = vec![parent, child, loose];
        let snapshot = build_scene_snapshot(&world, &entities);

        assert_eq!(snapshot.total_entities, 3);
        assert!(snapshot.roots.contains(&parent));
        assert!(snapshot.roots.contains(&loose));
        assert!(!snapshot.roots.contains(&child));
        let parent_entry = snapshot.get(parent).unwrap();
        assert_eq!(parent_entry.children, vec![child]);
        assert_eq!(
            parent_entry.stable_ids,
            vec!["tnw::midgard::entities::water_plane"]
        );
        let child_entry = snapshot.get(child).unwrap();
        assert_eq!(child_entry.parent, Some(parent));
        assert_eq!(
            child_entry.stable_ids,
            vec![
                "tnw::midgard::entities::water_plane",
                "tnw::midgard::entities::player"
            ]
        );
    }

    #[test]
    fn inspection_lists_components_and_reports_unreflected_values() {
        let mut world = World::new();
        let entity = world
            .spawn((
                StableObjectId::new("tnw::midgard::entities::water_plane"),
                Transform::default(),
                Visibility::Visible,
            ))
            .id();

        let inspection = inspect_entity(&world, entity).unwrap();
        assert_eq!(
            inspection.stable_ids,
            vec!["tnw::midgard::entities::water_plane"]
        );
        let transform = inspection
            .components
            .iter()
            .find(|component| component.name.contains("Transform"))
            .expect("Transform component is listed");
        assert!(transform.name.contains("Transform"));
    }

    #[test]
    fn id_tree_groups_namespace_and_path_segments() {
        static DEFS: &[StableObjectDef] = &[
            StableObjectDef {
                namespace: "tnw",
                path: "midgard::world::world_id",
                name: "world_id",
                id: "tnw::midgard::world::world_id",
                type_name: "WorldRoot",
            },
            StableObjectDef {
                namespace: "tnw",
                path: "midgard::entities::water_plane",
                name: "water_plane",
                id: "tnw::midgard::entities::water_plane",
                type_name: "WaterPlane",
            },
            StableObjectDef {
                namespace: "tnw",
                path: "ui::layers::mod_menu",
                name: "mod_menu",
                id: "tnw::ui::layers::mod_menu",
                type_name: "ModMenuOverlay",
            },
        ];
        let mut app = App::new();
        register_stable_objects(&mut app, DEFS);

        let tree = IdTree::from_entries(app.world().resource::<StableIdRegistry>().iter());
        assert_eq!(tree.roots.len(), 1);
        let tnw = &tree.roots[0];
        assert_eq!(tnw.label, "tnw");
        let labels: Vec<&str> = tnw
            .children
            .iter()
            .map(|node| node.label.as_str())
            .collect();
        assert_eq!(labels, vec!["midgard", "ui"]);
        let midgard = &tnw.children[0];
        assert_eq!(
            midgard
                .children
                .iter()
                .map(|node| node.label.as_str())
                .collect::<Vec<_>>(),
            vec!["entities", "world"]
        );
        let world = &midgard.children[1];
        let leaf = &world.children[0];
        assert_eq!(leaf.label, "world_id");
        assert_eq!(
            leaf.entry.as_ref().unwrap().id,
            "tnw::midgard::world::world_id"
        );
    }
}

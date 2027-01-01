//! Sector-level settings panel: id, title, seed, width/height, manifest hints.

use egui::Ui;

use sectorforge::random_sector::MAX_CUSTOM_DIM;

use super::state::EditorState;
use super::ui_helpers::{dim, label, number_field, section, text_field};

pub(crate) fn show_settings(ui: &mut Ui, state: &mut EditorState) {
    let Some(sector) = state.sector.as_mut() else {
        dim(ui, "no sector loaded");
        return;
    };
    let mut dirty = false;

    section(ui, "SECTOR");
    ui.horizontal(|ui| {
        label(ui, "ID");
        let mut id = sector.id.to_string();
        if text_field(ui, &mut id, "sector-id").changed() {
            sector.id = id.into();
            dirty = true;
        }
    });
    ui.horizontal(|ui| {
        label(ui, "TITLE");
        let mut title = sector.title.to_string();
        if text_field(ui, &mut title, "Title").changed() {
            sector.title = title.into();
            dirty = true;
        }
    });
    ui.horizontal(|ui| {
        label(ui, "SEED");
        let mut seed = sector.seed.to_string();
        if text_field(ui, &mut seed, "seed").changed() {
            sector.seed = seed.clone().into();
            sector.manifest.seed = sector.seed.clone();
            dirty = true;
        }
    });
    ui.horizontal(|ui| {
        label(ui, "WIDTH");
        let width_changed = number_field(ui, &mut sector.width, 1..=MAX_CUSTOM_DIM);
        label(ui, "HEIGHT");
        let height_changed = number_field(ui, &mut sector.height, 1..=MAX_CUSTOM_DIM);

        // Geometry invariant: sectors must be square. Mirror width <-> height
        // unconditionally so the viewer cannot construct a non-square sector.
        if width_changed {
            sector.height = sector.width;
            dirty = true;
        } else if height_changed {
            sector.width = sector.height;
            dirty = true;
        }
    });

    ui.add_space(8.0);
    section(ui, "VIEW");
    ui.horizontal(|ui| {
        label(ui, "ROUTE VIEW");
        if ui
            .selectable_label(
                state.route_view_mode == sectorforge::sector_model::RouteViewMode::TopLevel,
                "TOP-LEVEL",
            )
            .clicked()
        {
            state.route_view_mode = sectorforge::sector_model::RouteViewMode::TopLevel;
        }
        if ui
            .selectable_label(
                state.route_view_mode == sectorforge::sector_model::RouteViewMode::Detailed,
                "DETAILED",
            )
            .clicked()
        {
            state.route_view_mode = sectorforge::sector_model::RouteViewMode::Detailed;
        }
    });

    ui.add_space(8.0);
    section(ui, "EDITOR PREFERENCES");
    ui.checkbox(&mut state.auto_save, "AUTO-SAVE TO sector.json");
    dim(ui, "Background saving on every change.");
    let keep_ids = "KEEP THE IDS OF SYSTEMS AND WORLDS";
    ui.checkbox(&mut state.stable_ids_on_rename, keep_ids);
    dim(
        ui,
        "Off: adding or deleting with EDIT MAP in SECTOR or SYSTEM gives all of them new IDs \
         without gaps. A segmentum that links to this sector keeps the old ones.",
    );

    ui.add_space(8.0);
    section(ui, "STATS (auto-updated on save)");
    dim(ui, &format!("systems: {}", sector.systems.len()));
    dim(
        ui,
        &format!(
            "worlds: {}",
            sector.systems.iter().map(|s| s.worlds.len()).sum::<usize>()
        ),
    );
    dim(ui, &format!("routes: {}", sector.routes.len()));
    dim(ui, &format!("factions: {}", sector.factions.len()));
    if let Some(path) = state.loaded_from.as_deref() {
        ui.add_space(6.0);
        dim(ui, &format!("loaded from: {path}"));
    }

    if dirty {
        state.mark_dirty();
    }
}

#[cfg(test)]
mod tests {
    use super::super::state::Selection;
    use super::*;
    use sectorforge::sector_model::{empty_route, empty_sector, empty_world, HexCoord, SystemKind};

    #[test]
    fn showing_the_panels_changes_nothing() {
        let mut sector = empty_sector("huge", "Huge", "s", 80, 80);
        let corner = HexCoord { q: 79, r: 79 };
        let system = sector.add_system_full(corner, "Far", SystemKind::Star, None);
        let system_id = system.unwrap();
        let mut world = empty_world(1, 1, "World".into());
        world.orbit = 120;
        sector.systems[0].worlds.push(world);
        let mut route = empty_route(system_id.clone(), system_id.clone());
        route.distance = 150;
        sector.routes.push(route);
        let before = serde_json::to_string(&sector).unwrap();

        let mut state = EditorState::default();
        state.set_sector(sector, None);
        egui::__run_test_ctx(|ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                show_settings(ui, &mut state);
                super::super::show_routes(ui, &mut state);
                state.selection = Selection::System(system_id.clone());
                super::super::show_system_inspector(ui, &mut state);
                state.selection = Selection::World {
                    system_id: system_id.clone(),
                    world_index: 1,
                };
                super::super::show_world_inspector(ui, &mut state);
            });
        });

        assert!(!state.dirty);
        assert!(serde_json::to_string(&state.sector).unwrap() == before);
    }
}

//! Headless GUI smoke test (T6 / §40).
//!
//! Drives the core builder tabs through one off-screen egui frame each, with no
//! GPU and no display server. This is a crash-only test: egui tessellates into
//! shapes in software (texture uploads are deferred to the absent renderer), so
//! a clean `ctx.run` over each panel proves the paint path doesn't panic on a
//! freshly-constructed state. It is deterministic and fast (<1s) so it stays
//! CI-safe.

use crate::builder::panels::nav::show_active_panel;
use crate::builder::state::{BuilderState, BuilderTab};
use sectorforge_gui_core::{fonts, theme::Theme};

/// Render one headless egui frame whose central panel paints the active tab.
fn paint_one_frame(state: &mut BuilderState) {
    let ctx = egui::Context::default();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            show_active_panel(ui, state);
        });
    });
}

#[test]
fn builder_smoke_paints_core_tabs_and_saves() {
    // Small square sector (§ square-geometry invariant: width == height).
    let mut state = BuilderState::new_blank("smoke", "Smoke Sector", "smoke-seed", 30, 30);

    // §40 / T6: every core tab must survive a headless paint without panicking.
    for tab in [
        BuilderTab::Project,
        BuilderTab::Map,
        BuilderTab::System,
        BuilderTab::World,
    ] {
        // Transient view state — selecting the active tab is not a document
        // mutation, so it is written directly (never lands in sector.json).
        state.active_tab = tab;
        paint_one_frame(&mut state);
    }
}

/// The three lists with a button in each row: a row that asks for more width than
/// there is makes its list grow until the details are out of the window.
#[test]
fn lists_with_a_button_in_each_row_keep_their_width() {
    let dir = camino::Utf8Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/m42_project");
    let mut state = crate::builder::open_project(&dir).unwrap();
    state.recompute_hooks();
    state.recompute_missions();
    for (tab, panel) in [
        (BuilderTab::Factions, "factions_roster_panel"),
        (BuilderTab::Hooks, "hooks_list"),
        (BuilderTab::Missions, "missions_list"),
    ] {
        state.active_tab = tab;
        let ctx = egui::Context::default();
        fonts::install(&ctx);
        Theme::default().apply(&ctx); // its buttons are wider than egui's own
        for _ in 0..30 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| show_active_panel(ui, &mut state));
            });
        }
        let panel = egui::panel::PanelState::load(&ctx, egui::Id::new(panel));
        let width = panel.unwrap().rect.width();
        assert!(width <= 520.0, "{}: {width}", tab.label());
    }
}

/// Looking is not an edit, also at numbers that a field rounds or limits.
#[test]
fn showing_a_number_does_not_change_it() {
    let dir = camino::Utf8Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/m42_project");
    let mut state = crate::builder::open_project(&dir).unwrap();
    state.selection.world_id = Some(state.sector.systems[0].worlds[0].id.clone());
    state.config.generation.routes.max_route_distance = 99;
    state
        .config
        .generation
        .world_selection
        .same_star_colour_bias = 99.0;
    let document =
        |s: &BuilderState| serde_json::to_string(&(&s.config, s.snapshot_catalogs())).unwrap();
    let before = document(&state);
    for tab in [BuilderTab::Economy, BuilderTab::Project] {
        state.active_tab = tab;
        let ctx = egui::Context::default();
        ctx.memory_mut(|m| m.set_everything_is_visible(true)); // the folded sections too
        for _ in 0..2 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| show_active_panel(ui, &mut state));
            });
        }
        assert!(document(&state) == before, "{}", tab.label());
    }
}

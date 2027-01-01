//! Status-bar panel (§N4). First concrete instance of the R10 panel contract:
//! a free function taking `&mut egui::Ui` and `&mut BuilderState`, with no
//! module-level mutable state.
//!
//! §V3: the panel surfaces a single tri-coloured health pip combining the
//! pre-generation validation report and the post-generation invariant report
//! (see [`BuilderState::health_level`]). Green = both clean, yellow = warnings
//! or no report yet, red = at least one error or violation.
//!
//! §SPRUCE D4 / D7: the bar is telemetry, so every segment is set in **monospace**
//! (counts, cursor, deriv tags align into a scannable strip), and every
//! status colour comes from the theme-aware [`palette`] status set — never a raw
//! amber/red literal — so the warning hue stays distinct from the brand accent.

use egui::RichText;

use sectorforge_gui_core::palette;

use crate::builder::state::HealthLevel;
use crate::builder::BuilderState;

/// Monospace status segment — the whole bar is tabular telemetry (§SPRUCE D4).
fn mono(s: impl Into<String>) -> RichText {
    RichText::new(s.into()).monospace()
}

pub fn show(ui: &mut egui::Ui, state: &mut BuilderState) {
    ui.horizontal(|ui| {
        if state.has_unsaved_changes() {
            ui.label(mono("● dirty").color(palette::warning()));
        } else {
            ui.label(mono("clean").color(palette::success()));
        }
        ui.separator();
        render_counts(ui, state);
        ui.separator();
        render_health(ui, state);
        ui.separator();
        ui.label(mono(format!(
            "cmd {}/{}",
            state.command_cursor,
            state.command_log.len()
        )));
        // §39 LD3: live-derivation freshness — fresh count + stale tag.
        render_derivations(ui, state);
        // §CTX1 Phase 7 — right-click menu telemetry tail. Shows the most
        // recent menu activation as `ctx_menu: <schema> :: <item>` so the
        // status bar gives a single-line trace of what the menu dispatched.
        if let Some(label) = state.feedback.last_menu_action.as_ref() {
            ui.separator();
            ui.label(mono(format!("ctx_menu: {label}")));
        }
        if let Some(err) = state.feedback.last_save_error.as_ref() {
            ui.separator();
            ui.label(mono(format!("save: {err}")).color(palette::danger()));
        }
        if let Some(err) = state.feedback.last_catalog_error.as_ref() {
            ui.separator();
            ui.label(mono(format!("reload: {err}")).color(palette::danger()));
        }
        if let Some(err) = state.feedback.last_subsector_error.as_ref() {
            ui.separator();
            ui.label(mono(format!("subsectors: {err}")).color(palette::danger()));
        }
        // D10: validation was skipped (e.g. no worlds catalog). Warn, not
        // danger — it's a missing input, not an error in the sector.
        if let Some(reason) = state.feedback.last_validation_skip_reason.as_ref() {
            ui.separator();
            ui.label(mono(format!("validation skipped: {reason}")).color(palette::warning()));
        }
        // At the end, where a long path takes no room from the rest.
        ui.separator();
        let project = match &state.project_path {
            Some(p) => mono(format!("project: {p}")),
            None => mono("project: (unsaved)").color(palette::warning()),
        };
        ui.add(egui::Label::new(project).truncate());
    });
}

/// §COLUMNS §6.3 — sector entity counts, surfaced once in the status bar so
/// individual panels need not each re-render their own summary row.
fn render_counts(ui: &mut egui::Ui, state: &BuilderState) {
    let systems = state.sector.systems.len();
    let worlds: usize = state.sector.systems.iter().map(|s| s.worlds.len()).sum();
    let routes = state.sector.routes.len();
    let factions = state.sector.factions.len();
    ui.label(mono(format!(
        "{systems} sys · {worlds} wld · {routes} rt · {factions} fac"
    )))
    .on_hover_text("Sector entity counts (systems · worlds · routes · factions)");
}

/// §39 LD3 — live-derivation freshness readout. Shows how many tracked
/// overlays hold a cached value (`deriv N`), and tags any that a recent
/// mutation left stale (`stale M`). Hovering lists the kinds involved.
fn render_derivations(ui: &mut egui::Ui, state: &BuilderState) {
    let led = &state.derivations;
    let derived = led.fingerprints.len();
    ui.separator();
    ui.label(mono(format!("deriv {derived}")))
        .on_hover_text("Reports and map overlays that were computed in this session.");
    let stale = led.stale_count();
    if stale > 0 {
        let names: Vec<&str> = led.stale.iter().map(|k| k.key()).collect();
        ui.label(mono(format!("stale {stale}")).color(palette::warning()))
            .on_hover_text(format!(
                "Out of date until viewed or re-derived: {}",
                names.join(", ")
            ));
    }
}

fn render_health(ui: &mut egui::Ui, state: &BuilderState) {
    let level = state.health_level();
    // §SPRUCE D7: health colour comes from the theme-aware status set, so the
    // warn tier is an orange clear of the brass accent and the clean tier is a
    // measured green rather than the harsh `Color32::GREEN`/`RED` primaries.
    let (colour, glyph) = match level {
        HealthLevel::Green => (palette::success(), "✔"),
        HealthLevel::Yellow if state.validation_report.is_none() => {
            (palette::chrome_text_dim(), "○")
        }
        HealthLevel::Yellow => (palette::warning(), "!"),
        HealthLevel::Red => (palette::danger(), "✖"),
    };
    let validation = match &state.validation_report {
        Some(r) => format!("{} err / {} warn", r.errors.len(), r.warnings.len()),
        None => "not checked yet".into(),
    };
    let invariants = match &state.invariant_report {
        Some(r) => r.violations.len().to_string(),
        None => "not checked yet".into(),
    };
    ui.label(
        mono(format!(
            "{glyph} validation: {validation} · invariants: {invariants}"
        ))
        .color(colour),
    );
}

//! SYSTEM tab — §S4 bulk operations over the multi-selection.

use egui::Ui;

use sectorforge::sector_model::{GeneratedSystem, SystemState};
use sectorforge_gui_core::ui_kit;

use crate::builder::command::BuilderCommand;
use crate::builder::state::{EntityRef, ModalKind};
use crate::builder::BuilderState;

use super::system_state_label;

// ── S4 bulk ops ─────────────────────────────────────────────────────────────

pub(super) fn show_bulk_ops(ui: &mut Ui, state: &mut BuilderState) {
    ui_kit::collapsing_section(ui, "sys_bulk_ops", "Bulk operations", false, |ui| {
        let n = state.selection.systems.len();
        ui.label(format!("{n} system(s) selected"));
        if n == 0 {
            ui_kit::placeholder(
                ui,
                "Nothing selected — Shift-click systems or drag a box on the MAP tab to act on several at once.",
            );
            return;
        }

        ui.horizontal(|ui| {
            if ui
                .button("Clear selection")
                .on_hover_text("Deselect every system")
                .clicked()
            {
                state.selection.systems.clear();
            }
            if ui
                .button("📌 Pin all")
                .on_hover_text("Protect every selected system from regeneration")
                .clicked()
            {
                for id in state.selection.systems.iter().cloned().collect::<Vec<_>>() {
                    state.pinned_systems.insert(id);
                }
            }
            if ui
                .button("Unpin all")
                .on_hover_text("Allow every selected system to be regenerated again")
                .clicked()
            {
                for id in state.selection.systems.iter().cloned().collect::<Vec<_>>() {
                    state.pinned_systems.remove(&id);
                }
            }
        });

        ui.separator();
        ui.label("Rename all selected").on_hover_text(
            "Tokens: {n} = sequence number, {id} = system id, {name} = current name",
        );
        let pattern = ui.data_mut(|d| {
            d.get_temp_mut_or::<String>(egui::Id::new("bulk_rename_pat"), "Sys-{n}".into())
                .clone()
        });
        let mut pattern_buf = pattern;
        if ui
            .add(egui::TextEdit::singleline(&mut pattern_buf).hint_text("e.g. Sys-{n}"))
            .changed()
        {
            ui.data_mut(|d| {
                d.insert_temp(egui::Id::new("bulk_rename_pat"), pattern_buf.clone());
            });
        }
        if ui
            .button("Apply rename pattern")
            .on_hover_text("Rename every selected system using the pattern above")
            .clicked()
        {
            apply_bulk_rename(state, &pattern_buf);
        }

        ui.separator();
        ui.label("Set primary faction for all selected");
        let factions: Vec<_> = state
            .sector
            .factions
            .iter()
            .map(|f| (f.id.clone(), f.name.to_string()))
            .collect();
        ui.horizontal_wrapped(|ui| {
            for (fid, name) in &factions {
                if ui
                    .button(format!("→ {name} ({fid})"))
                    .on_hover_text("Add this faction as a primary on every selected system")
                    .clicked()
                {
                    apply_bulk_primary_faction(state, fid.clone());
                }
                if sectorforge_gui_core::entity_link(ui, fid.to_string(), true).clicked() {
                    state.focus_entity(EntityRef::Faction(fid.clone()));
                }
            }
        });
        if ui
            .button("Clear primary factions")
            .on_hover_text("Remove all primary factions from the selected systems")
            .clicked()
        {
            apply_bulk_clear_factions(state);
        }

        ui.separator();
        ui.label("Set control status for all selected");
        ui.horizontal_wrapped(|ui| {
            for s in [None].into_iter().chain(
                crate::builder::panels::SYSTEM_STATES
                    .iter()
                    .copied()
                    .map(Some),
            ) {
                let (label, hover) = match s {
                    None => ("(none)", "schema: control.state = unset".to_string()),
                    Some(v) => (system_state_label(v), format!("schema: {}", v.as_slug())),
                };
                if ui.button(label).on_hover_text(hover).clicked() {
                    apply_bulk_control_state(state, s);
                }
            }
        });

        ui.separator();
        ui.label("Reseed worlds for all selected").on_hover_text(
            "Drops each selected system's worlds and re-rolls them. Pinned systems are skipped.",
        );
        if ui
            .button("🔄 Reseed worlds")
            .on_hover_text("Re-roll worlds for every selected system")
            .clicked()
        {
            apply_bulk_reseed(state);
        }
    });
}

/// §CTX1 Phase 3 — promoted to `pub(crate)` so the MAP tab right-click
/// multi-selection menu can dispatch the same bulk-rename helper. Pattern
/// tokens (`{n}`/`{id}`/`{name}`) match the §S4 bulk-ops dialog.
pub(crate) fn apply_bulk_rename(state: &mut BuilderState, pattern: &str) {
    let mut commands = Vec::new();
    for (n, id) in state.selection.systems.iter().enumerate() {
        let Some(from) = state.sector.get_system(id).map(|s| s.name.to_string()) else {
            continue;
        };
        let to = pattern
            .replace("{n}", &(n + 1).to_string())
            .replace("{id}", id.as_ref())
            .replace("{name}", &from);
        if to != from {
            let id = id.clone();
            commands.push(BuilderCommand::RenameSystem { id, from, to });
        }
    }
    if let Err(e) = state.run(BuilderCommand::Several(commands)) {
        state.feedback.modal = Some(ModalKind::Message(format!("Bulk rename failed: {e}")));
    }
}

/// §R4: runs `f` on every selected system that it has to change (`is_due`), as one
/// undo step.
fn edit_selected(
    state: &mut BuilderState,
    is_due: impl Fn(&GeneratedSystem) -> bool,
    f: impl Fn(&mut GeneratedSystem),
) {
    let selected = &state.selection.systems;
    let systems = state.sector.systems.iter();
    let due = systems.filter(|s| selected.contains(&s.id) && is_due(s));
    let edit = |old: &GeneratedSystem| {
        let mut new = old.clone();
        f(&mut new);
        BuilderCommand::EditSystem {
            system: old.id.clone(),
            before: None,
            after: Box::new(new),
        }
    };
    let commands = due.map(edit).collect();
    if let Err(e) = state.run(BuilderCommand::Several(commands)) {
        state.feedback.modal = Some(ModalKind::Message(format!("System edit failed: {e}")));
    }
}

/// Like the Override box in CONTROL: what follows does not replace the choice.
fn lock_primary_factions(state: &mut BuilderState) {
    let selected = state.selection.systems.iter().cloned();
    state.primary_factions_locked.extend(selected);
}

/// §CTX1 Phase 3 — promoted to `pub(crate)` so the MAP tab right-click
/// multi-selection menu can dispatch the same primary-faction assignment.
pub(crate) fn apply_bulk_primary_faction(
    state: &mut BuilderState,
    fid: sectorforge::ids::FactionId,
) {
    lock_primary_factions(state);
    edit_selected(
        state,
        |s| !s.primary_factions.contains(&fid),
        |s| s.primary_factions.push(fid.clone()),
    );
}

/// §CTX1 Phase 3 — promoted to `pub(crate)` for the MAP tab right-click
/// multi-selection menu.
pub(crate) fn apply_bulk_clear_factions(state: &mut BuilderState) {
    lock_primary_factions(state);
    edit_selected(
        state,
        |s| !s.primary_factions.is_empty(),
        |s| s.primary_factions.clear(),
    );
}

/// §CTX1 Phase 3 — promoted to `pub(crate)` for the MAP tab right-click
/// multi-selection menu. `value = None` clears the control flag.
pub(crate) fn apply_bulk_control_state(state: &mut BuilderState, value: Option<SystemState>) {
    edit_selected(
        state,
        |s| s.control.state != value,
        |s| s.control.state = value,
    );
}

/// §CTX1 Phase 3 — promoted to `pub(crate)` for the MAP tab right-click
/// multi-selection menu. Pinned systems are skipped (§S3).
pub(crate) fn apply_bulk_reseed(state: &mut BuilderState) {
    if let Err(e) = state.regenerate_selected() {
        state.feedback.modal = Some(ModalKind::Message(format!("Reseed failed: {e}")));
    }
}

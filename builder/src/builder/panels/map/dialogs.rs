//! MAP tab transient dialogs.
//!
//! Modal-style egui windows that survive a frame on `state.pending_*` fields:
//! Place, Rename, Bulk-Rename, Region-Rename, Collision. Kept inside the panel
//! so the host shell does not need to learn new [`ModalKind`] variants for
//! §S1 / §S6 / §CTX1 Phase 3 / §CTX1 Phase 5.

use crate::builder::command::BuilderCommand;
use crate::builder::state::{PendingBulkRename, PendingPlace, PendingRegionRename, PendingRename};
use crate::builder::{BuilderState, ModalKind};
use sectorforge_gui_core::modal::Keys;

/// Centred fixed window with an `ok` / Cancel button row, shared by these
/// dialogs and `system_map`'s world rename. `body` draws the prompt, gives its
/// text field to [`Keys::first_field`] and returns whether `ok` is enabled.
/// Returns `(commit, close)`.
pub(in crate::builder::panels) fn prompt_window(
    ctx: &egui::Context,
    title: &str,
    ok: &str,
    body: impl FnOnce(&mut egui::Ui, &Keys) -> bool,
) -> (bool, bool) {
    let (mut commit, mut close) = (false, false);
    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.data_mut(|d| d.insert_temp(prompt_id(), ui.layer_id()));
            let keys = Keys::new(ui);
            let ok_enabled = body(ui, &keys);
            ui.horizontal(|ui| {
                commit = keys.ok(&ui.add_enabled(ok_enabled, egui::Button::new(ok)));
                close = keys.cancel(&ui.button("Cancel")) || commit;
            });
        });
    (commit, close)
}

/// Whether the last picture showed one of these windows.
pub(in crate::builder::panels) fn prompt_is_open(ctx: &egui::Context) -> bool {
    let last = ctx.data(|d| d.get_temp::<egui::LayerId>(prompt_id()));
    last.is_some_and(|window| ctx.memory(|m| m.areas().visible_last_frame(&window)))
}

fn prompt_id() -> egui::Id {
    egui::Id::new("prompt_window")
}

pub(super) fn show_place_dialog(ctx: &egui::Context, state: &mut BuilderState) {
    let Some(pending) = state.drag.pending_place.clone() else {
        return;
    };
    let mut name = pending.name.clone();
    let (commit, close) = prompt_window(ctx, "Place system", "Place", |ui, keys| {
        ui.label(format!("hex ({}, {})", pending.coord.q, pending.coord.r));
        keys.first_field(&ui.text_edit_singleline(&mut name));
        !name.trim().is_empty()
    });
    if commit {
        let cmd = BuilderCommand::AddSystem {
            coord: pending.coord,
            name: name.clone(),
            result_id: None,
        };
        if let Err(e) = state.run(cmd) {
            state.feedback.modal = Some(ModalKind::Message(format!("Add failed: {e}")));
        }
    }
    if close {
        state.drag.pending_place = None;
    } else {
        state.drag.pending_place = Some(PendingPlace {
            coord: pending.coord,
            name,
        });
    }
}

pub(super) fn show_rename_dialog(ctx: &egui::Context, state: &mut BuilderState) {
    let Some(pending) = state.drag.pending_rename.clone() else {
        return;
    };
    let mut text = pending.text.clone();
    let (commit, close) = prompt_window(ctx, "Rename system", "Rename", |ui, keys| {
        ui.label(pending.id.to_string());
        keys.first_field(&ui.text_edit_singleline(&mut text));
        !text.trim().is_empty()
    });
    if commit {
        let from = state
            .sector
            .systems
            .iter()
            .find(|s| s.id == pending.id)
            .map(|s| s.name.to_string())
            .unwrap_or_default();
        let cmd = BuilderCommand::RenameSystem {
            id: pending.id.clone(),
            from,
            to: text.clone(),
        };
        if let Err(e) = state.run(cmd) {
            state.feedback.modal = Some(ModalKind::Message(format!("Rename failed: {e}")));
        }
    }
    if close {
        state.drag.pending_rename = None;
    } else {
        state.drag.pending_rename = Some(PendingRename {
            id: pending.id,
            text,
        });
    }
}

/// §CTX1 Phase 3 — BULK RENAME pattern dialog opened from the MAP tab's
/// right-click multi-selection menu. Pattern tokens (`{n}`, `{id}`,
/// `{name}`) match the §S4 bulk-ops dialog and dispatch through
/// [`crate::builder::panels::system::apply_bulk_rename`] on commit.
pub(super) fn show_bulk_rename_dialog(ctx: &egui::Context, state: &mut BuilderState) {
    let Some(pending) = state.drag.pending_bulk_rename.clone() else {
        return;
    };
    let n = state.selection.systems.len();
    let mut pattern = pending.pattern.clone();
    let (commit, close) = prompt_window(ctx, "Bulk rename selection", "Rename", |ui, keys| {
        ui.label(format!("{n} system(s) selected"));
        ui.label("Pattern — `{n}` = sequence, `{id}` = system id, `{name}` = current name");
        keys.first_field(&ui.text_edit_singleline(&mut pattern));
        true
    });
    if commit {
        crate::builder::panels::system::apply_bulk_rename(state, &pattern);
    }
    if close {
        state.drag.pending_bulk_rename = None;
    } else {
        state.drag.pending_bulk_rename = Some(PendingBulkRename { pattern });
    }
}

/// §CTX1 Phase 5 — modal rename dialog for the §6.5 "RENAME REGION…" entry.
/// Commits through [`BuilderCommand::RenameRegion`] so the change is undoable.
pub(super) fn show_region_rename_dialog(ctx: &egui::Context, state: &mut BuilderState) {
    let Some(pending) = state.drag.pending_region_rename.clone() else {
        return;
    };
    let before = state
        .sector
        .regions
        .iter()
        .find(|r| r.id == pending.region)
        .map(|r| r.name.clone())
        .unwrap_or_default();
    let mut text = pending.text.clone();
    let (commit, close) = prompt_window(ctx, "Rename region", "Rename", |ui, keys| {
        ui.label(format!("region: {} — current: {}", pending.region, before));
        keys.first_field(&ui.text_edit_singleline(&mut text));
        !text.trim().is_empty() && text != before
    });
    if commit {
        let cmd = BuilderCommand::RenameRegion {
            region: pending.region.clone(),
            before: before.clone(),
            after: text.clone(),
        };
        if let Err(e) = state.run(cmd) {
            state.feedback.modal = Some(ModalKind::Message(format!("Rename region failed: {e}")));
        }
    }
    if close {
        state.drag.pending_region_rename = None;
    } else {
        state.drag.pending_region_rename = Some(PendingRegionRename {
            region: pending.region,
            text,
        });
    }
}

pub(super) fn show_collision_dialog(ctx: &egui::Context, state: &mut BuilderState) {
    let Some(pending) = state.drag.pending_collision.clone() else {
        return;
    };
    let (swap, close) = prompt_window(ctx, "Hex occupied", "Swap", |ui, _| {
        ui.label(format!(
            "Hex ({},{}) is held by {}.",
            pending.target.q, pending.target.r, pending.occupant
        ));
        true
    });
    if swap {
        let cmd = BuilderCommand::SwapSystems {
            a: pending.dragging.clone(),
            b: pending.occupant.clone(),
            lengths: Vec::new(),
        };
        if let Err(e) = state.run(cmd) {
            state.feedback.modal = Some(ModalKind::Message(format!("Swap failed: {e}")));
        }
    }
    if close {
        state.drag.pending_collision = None;
    }
}

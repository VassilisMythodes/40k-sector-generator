//! SYSTEM tab — identity (§S2 + §S6), star, and tags/notes sections.

use std::sync::Arc;

use egui::{RichText, TextEdit, Ui};

use sectorforge::ids::SystemId;
use sectorforge::sector_model::{HexCoord, SystemKind};
use sectorforge_gui_core::{palette, ui_kit};

use crate::builder::command::BuilderCommand;
use crate::builder::panels::{roster, text_field};
use crate::builder::state::ModalKind;
use crate::builder::BuilderState;

use super::system_kind_label;

pub(super) fn show_identity_section(ui: &mut Ui, state: &mut BuilderState, sys_idx: usize) {
    ui_kit::collapsing_section(ui, "sys_identity", "Identity", true, |ui| {
        let sys = &state.sector.systems[sys_idx];
        let id = sys.id.clone();
        let coord = sys.coord;
        let kind = sys.kind;
        // A choice waits for its button under what the system says now, so it is gone when the
        // system changes in another way.
        let kind_choice_key =
            egui::Id::new(("sys_identity_kind_choice", id.as_str(), kind.as_slug()));
        let coord_q_key = egui::Id::new(("sys_identity_coord_q", id.as_str(), coord));
        let coord_r_key = egui::Id::new(("sys_identity_coord_r", id.as_str(), coord));
        let source_name = sys.name.clone();
        // Persist q/r across frames so DragValue edits survive until the
        // user clicks "Apply coord". Without this the locals reseed from
        // `coord` next frame and the in-flight value is lost.
        let mut q = ui
            .data_mut(|d| d.get_temp::<i32>(coord_q_key))
            .unwrap_or(coord.q);
        let mut r = ui
            .data_mut(|d| d.get_temp::<i32>(coord_r_key))
            .unwrap_or(coord.r);
        // Persist kind_choice across frames so the "Apply kind" button
        // remains visible after the user picks a new option in the combo.
        // Without this the local reseeds from `kind` next frame and the
        // pending selection is lost before the user can confirm it.
        let mut kind_choice = ui
            .data_mut(|d| d.get_temp::<SystemKind>(kind_choice_key))
            .unwrap_or(kind);

        let mut new_name = None;
        egui::Grid::new("sys_identity_grid")
            .num_columns(2)
            .show(ui, |ui| {
                ui.label("ID")
                    .on_hover_text("Unique system id (schema: id). Read-only — used by routes, presence, and saved files.");
                ui.monospace(id.to_string());
                ui.end_row();
                ui.label("Name")
                    .on_hover_text("Display name shown in lists and on the map (schema: name).");
                new_name = text_field(ui, &source_name, |t| TextEdit::singleline(t)).inner;
                ui.end_row();
                ui.label("Coordinate")
                    .on_hover_text("Sector grid cell, column q / row r (schema: coord). Click Apply coordinate to move.");
                ui.horizontal(|ui| {
                    ui.add(
                        egui::DragValue::new(&mut q)
                            .range(0..=state.sector.width as i32 - 1)
                            .prefix("q"),
                    );
                    ui.add(
                        egui::DragValue::new(&mut r)
                            .range(0..=state.sector.height as i32 - 1)
                            .prefix("r"),
                    );
                });
                ui.data_mut(|d| {
                    d.insert_temp(coord_q_key, q);
                    d.insert_temp(coord_r_key, r);
                });
                ui.end_row();
                ui.label("Type")
                    .on_hover_text("What kind of location this is (schema: kind). Changes the glyph drawn on the map.");
                ui_kit::combo("sys_kind", system_kind_label(kind_choice)).show_ui(ui, |ui| {
                    for k in [
                        SystemKind::Star,
                        SystemKind::SpecialLocation,
                        SystemKind::BlackHole,
                        SystemKind::WarpAnomaly,
                        SystemKind::SpaceStation,
                    ] {
                        ui.selectable_value(&mut kind_choice, k, system_kind_label(k))
                            .on_hover_text(format!("schema: {}", k.as_slug()));
                    }
                });
                ui.data_mut(|d| d.insert_temp(kind_choice_key, kind_choice));
                ui.end_row();
                ui.label("Pinned")
                    .on_hover_text("When on, the generator won't regenerate or reseed this system.");
                let mut pinned = state.pinned_systems.contains(&id);
                if ui
                    .checkbox(&mut pinned, "Protect from regeneration")
                    .changed()
                {
                    if pinned {
                        state.pinned_systems.insert(id.clone());
                    } else {
                        state.pinned_systems.remove(&id);
                    }
                }
                ui.end_row();
            });

        if let Some(to) = new_name {
            let cmd = BuilderCommand::RenameSystem {
                id: id.clone(),
                from: source_name.to_string(),
                to,
            };
            if let Err(e) = state.run(cmd) {
                state.feedback.modal = Some(ModalKind::Message(format!("Rename failed: {e}")));
            }
        }
        ui.horizontal(|ui| {
            if ui
                .button("Apply coordinate")
                .on_hover_text("Move this system to the entered grid cell")
                .clicked()
            {
                let new_coord = HexCoord { q, r };
                if new_coord != coord {
                    apply_coord_move(state, id.clone(), coord, new_coord);
                }
                ui.data_mut(|d| {
                    d.remove::<i32>(coord_q_key);
                    d.remove::<i32>(coord_r_key);
                });
            }
            if kind_choice != kind
                && ui
                    .button("Apply type")
                    .on_hover_text("Change this system's type")
                    .clicked()
            {
                // §R4: route the kind change through EditSystem so undo/redo
                // and the validation pump pick it up (was a direct field
                // write). `worlds` rides through the system clone unchanged.
                let sys_id = state.sector.systems[sys_idx].id.clone();
                if let Err(e) = state.edit_system(sys_id, |sys| sys.kind = kind_choice) {
                    state.feedback.modal =
                        Some(ModalKind::Message(format!("System edit failed: {e}")));
                } else {
                    ui.data_mut(|d| d.remove::<SystemKind>(kind_choice_key));
                }
            }
        });
    });
}

pub(super) fn apply_coord_move(
    state: &mut BuilderState,
    id: SystemId,
    from: HexCoord,
    to: HexCoord,
) {
    if to.q < 0
        || to.r < 0
        || (to.q as u32) >= state.sector.width
        || (to.r as u32) >= state.sector.height
    {
        state.feedback.modal = Some(ModalKind::Message(format!(
            "Coord ({},{}) out of bounds {}x{}.",
            to.q, to.r, state.sector.width, state.sector.height
        )));
        return;
    }
    let occupant = state
        .sector
        .systems
        .iter()
        .find(|s| s.coord == to && s.id != id)
        .map(|s| s.id.clone());
    if let Some(occupant) = occupant {
        state.drag.pending_collision = Some(crate::builder::state::PendingCollision {
            dragging: id,
            target: to,
            occupant,
        });
        return;
    }
    let cmd = BuilderCommand::MoveSystem {
        id,
        from,
        to,
        lengths: Vec::new(),
    };
    if let Err(e) = state.run(cmd) {
        state.feedback.modal = Some(ModalKind::Message(format!("Move failed: {e}")));
    }
}

// ── star ────────────────────────────────────────────────────────────────────

pub(super) fn show_star_section(
    ui: &mut Ui,
    state: &mut BuilderState,
    sys_idx: usize,
) -> egui::CollapsingResponse<()> {
    // §UO P3a: framed to match `ui_kit::collapsing_section`, but kept as a raw
    // `Frame::group` + `CollapsingHeader` because the caller consumes
    // `header_response.scroll_to_me` (§S star-grid anchor) — which the helper's
    // `Option<R>` return does not expose. Margins mirror the helper exactly.
    egui::Frame::group(ui.style())
        .inner_margin(egui::Margin::same(8.0))
        .rounding(egui::Rounding::same(6.0))
        .show(ui, |ui| {
            egui::CollapsingHeader::new("Star")
                .default_open(false)
                .show(ui, |ui| {
                    let mut has_star = state.sector.systems[sys_idx].star.is_some();
                    let mut toggle_star = false;
                    if ui
                        .checkbox(&mut has_star, "Has a central star")
                        .on_hover_text("Whether this system has a star at its centre (schema: star).")
                        .changed()
                    {
                        toggle_star = true;
                    }
                    let mut star_buf = state.sector.systems[sys_idx].star.clone();
                    let mut field_changed = false;
                    if let Some(star) = star_buf.as_mut() {
                        egui::Grid::new("sys_star_grid")
                            .num_columns(2)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.colored_label(
                                        palette::star_color(&star.colour_code),
                                        RichText::new("⬛").small(),
                                    );
                                    ui.label("Colour class").on_hover_text(
                                        "Spectral colour class, e.g. G or M (schema: colour_code). Sets the star's tint on the map.",
                                    );
                                });
                                let code = text_field(ui, &star.colour_code, |t| {
                                    TextEdit::singleline(t)
                                });
                                if let Some(code) = code.inner {
                                    star.colour_code = code.into();
                                    field_changed = true;
                                }
                                ui.end_row();
                                ui.label("Colour name").on_hover_text(
                                    "Human name for the colour, e.g. Yellow (schema: colour_name).",
                                );
                                let name = text_field(ui, &star.colour_name, |t| {
                                    TextEdit::singleline(t)
                                });
                                if let Some(name) = name.inner {
                                    star.colour_name = name.into();
                                    field_changed = true;
                                }
                                ui.end_row();
                                ui.label("Spectral type").on_hover_text(
                                    "Optional detailed spectral type, e.g. G2V (schema: spectral_type). Leave blank if unknown.",
                                );
                                let spectral = star.spectral_type.as_deref().unwrap_or_default();
                                let spectral =
                                    text_field(ui, spectral, |t| TextEdit::singleline(t));
                                if let Some(text) = spectral.inner {
                                    star.spectral_type =
                                        (!text.trim().is_empty()).then(|| text.into());
                                    field_changed = true;
                                }
                                ui.end_row();
                            });
                    }

                    // §R4: both the present-toggle and the colour/spectral field edits
                    // now funnel through SetStar (was a direct `sector_mut().star`
                    // write). `before: None` lets `apply` snapshot the prior star so
                    // revert is exact. Mirrors the SetStar call shape used by the
                    // in-system right-click menu in `panels/system_map.rs`.
                    let current_star = state.sector.systems[sys_idx].star.clone();
                    if toggle_star {
                        let after = if has_star && current_star.is_none() {
                            Some(sectorforge::sector_model::GeneratedStar {
                                colour_code: Arc::from("G"),
                                colour_name: Arc::from("Yellow"),
                                spectral_type: None,
                                source_row_index: None,
                            })
                        } else if !has_star {
                            None
                        } else {
                            current_star.clone()
                        };
                        // Only the present/absent toggle is meaningful here; the no-op
                        // re-check (star already present, still present) leaves `after`
                        // == `current_star` and must not push a command. `GeneratedStar`
                        // has no `PartialEq`, so compare presence rather than value.
                        if after.is_some() != current_star.is_some() {
                            let cmd = BuilderCommand::SetStar {
                                system: state.sector.systems[sys_idx].id.clone(),
                                before: None,
                                after,
                            };
                            if let Err(e) = state.run(cmd) {
                                state.feedback.modal =
                                    Some(ModalKind::Message(format!("Star update failed: {e}")));
                            }
                        }
                    } else if field_changed {
                        let cmd = BuilderCommand::SetStar {
                            system: state.sector.systems[sys_idx].id.clone(),
                            before: None,
                            after: star_buf,
                        };
                        if let Err(e) = state.run(cmd) {
                            state.feedback.modal =
                                Some(ModalKind::Message(format!("Star update failed: {e}")));
                        }
                    }
                })
        })
        .inner
}

// ── tags + notes ────────────────────────────────────────────────────────────

pub(super) fn show_tags_notes_section(ui: &mut Ui, state: &mut BuilderState, sys_idx: usize) {
    ui_kit::collapsing_section(ui, "sys_tags_notes", "Tags + Notes", false, |ui| {
        let sys = &state.sector.systems[sys_idx];
        let sys_id = sys.id.clone();
        let (mut tags, mut notes) = (sys.tags.clone(), sys.notes.clone());
        ui.label("Tags").on_hover_text(
            "Free-form labels, comma-separated (schema: tags). Used for filtering and flavour.",
        );
        let mut changed = roster::csv_field(ui, &mut tags, ",", "");
        ui.label("Notes")
            .on_hover_text("GM notes, one per line (schema: notes).");
        changed |= roster::list_field(ui, &mut notes, "\n", |t| TextEdit::multiline(t));
        if changed {
            // §R4: tags and notes ride an EditSystem clone (was a direct
            // `systems[i]` write) so they land on the undo log.
            if let Err(e) = state.edit_system(sys_id, |sys| (sys.tags, sys.notes) = (tags, notes)) {
                state.feedback.modal = Some(ModalKind::Message(format!("System edit failed: {e}")));
            }
        }
    });
}

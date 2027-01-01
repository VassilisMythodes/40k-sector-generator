//! WORLD tab — identity (§W1 / §W3), classification, and tags/notes sections.

use egui::{RichText, TextEdit, Ui};

use sectorforge::worlds::{StarColour, WorldType};
use sectorforge_gui_core::palette;
use sectorforge_gui_core::ui_kit::{self, labeled};

use crate::builder::command::BuilderCommand;
use crate::builder::panels::{roster, text_field};
use crate::builder::state::ModalKind;
use crate::builder::BuilderState;

use super::{combo_enum, edit_world_rows};

// ── identity (W1 / W3) ──────────────────────────────────────────────────────

pub(super) fn show_identity_section(
    ui: &mut Ui,
    state: &mut BuilderState,
    sys_idx: usize,
    w_idx: usize,
) {
    ui_kit::collapsing_section(ui, "world_identity", "Identity", true, |ui| {
        let w = &state.sector.systems[sys_idx].worlds[w_idx];
        let wid = w.id.clone();
        let name = w.name.clone();
        let index_str = w.index.to_string();
        let source_row_str = w.source_row_index.to_string();
        let mut orbit = w.orbit;
        let mut orbit_changed = false;
        let mut new_name = None;
        labeled(
            ui,
            "ID",
            "Unique identifier (schema: id). Stable handle used by routes, presence, and saved files.",
            |ui| {
                ui.monospace(wid.to_string());
            },
        );
        labeled(
            ui,
            "Order in system",
            "Position of this world within its system, counting outward (schema: index).",
            |ui| {
                ui.monospace(index_str);
            },
        );
        labeled(
            ui,
            "Source row",
            "Row this world came from in the worlds data table (schema: source_row_index).",
            |ui| {
                ui.monospace(source_row_str);
            },
        );
        labeled(
            ui,
            "Name",
            "Display name shown in lists and on the map (schema: name).",
            |ui| new_name = text_field(ui, &name, |t| TextEdit::singleline(t)).inner,
        );
        labeled(
            ui,
            "Orbit",
            "Orbital slot of this world around its star (schema: orbit). 1 = innermost.",
            |ui| {
                orbit_changed = ui
                    .add(
                        egui::DragValue::new(&mut orbit)
                            .range(1..=99)
                            .clamp_existing_to_range(false),
                    )
                    .changed();
            },
        );
        labeled(
            ui,
            "Pinned",
            "Protect this world from re-roll and preview regeneration (schema: pinned_worlds).",
            |ui| {
                let mut pinned = state.pinned_worlds.contains(&wid);
                if ui.checkbox(&mut pinned, "keep on re-roll").changed() {
                    if pinned {
                        state.pinned_worlds.insert(wid.clone());
                    } else {
                        state.pinned_worlds.remove(&wid);
                    }
                }
            },
        );
        // §R4: orbit/name now route through the narrow commands so the edit
        // is undoable. Snapshot the live values, then dispatch with no
        // borrow of `state.sector` held across `state.run`.
        if orbit_changed {
            if let Err(e) = state.run(BuilderCommand::SetWorldOrbit {
                world: wid.clone(),
                before: 0,
                after: orbit,
            }) {
                state.feedback.modal = Some(ModalKind::Message(format!("World edit failed: {e}")));
            }
        }
        let new_name = new_name.map(|text| text.trim().to_owned());
        if let Some(after) = new_name.filter(|new| *new != *name) {
            if let Err(e) = state.run(BuilderCommand::RenameWorld {
                world: wid.clone(),
                before: String::new(),
                after,
            }) {
                state.feedback.modal = Some(ModalKind::Message(format!("World edit failed: {e}")));
            }
        }
    });
}

// ── classification ─────────────────────────────────────────────────────────

pub(super) fn show_classification_section(
    ui: &mut Ui,
    state: &mut BuilderState,
    sys_idx: usize,
    w_idx: usize,
) {
    ui_kit::collapsing_section(ui, "world_classification", "Classification", true, |ui| {
        edit_world_rows(ui, state, sys_idx, w_idx, |ui, w| {
            let prev = w.star_colour;
            labeled(
                ui,
                "Star colour",
                "Spectral class of the system's star (schema: star_colour_code). Sets the light and habitable band.",
                |ui| {
                    ui_kit::combo("w_star", format!("{} ({})", prev.code(), prev.short_name()))
                        .show_ui(ui, |ui| {
                            for v in StarColour::VARIANTS {
                                ui.selectable_value(
                                    &mut w.star_colour,
                                    *v,
                                    format!("{} — {}", v.code(), v.short_name()),
                                );
                            }
                        });
                },
            );
            let mut changed = w.star_colour != prev;
            changed |= combo_enum(
                ui,
                "World type",
                "Overall world archetype (schema: world_type) — e.g. Hive, Agri, Forge, Death.",
                "w_type",
                &mut w.world_type,
                WorldType::VARIANTS,
                WorldType::display_name,
            );
            changed
        });
    });
}

// ── tags + notes ────────────────────────────────────────────────────────────

pub(super) fn show_tags_notes_section(
    ui: &mut Ui,
    state: &mut BuilderState,
    sys_idx: usize,
    w_idx: usize,
) {
    ui_kit::collapsing_section(ui, "world_tags_notes", "Tags + Notes", false, |ui| {
        let w = &state.sector.systems[sys_idx].worlds[w_idx];
        let wid = w.id.clone();
        let fixed = sectorforge::generation::tags_for_world(&w.world);
        let mut tags = w.tags.clone();
        tags.retain(|t| !fixed.contains(t));
        let mut notes = w.notes.clone();
        ui.label("Tags")
            .on_hover_text("Comma-separated keywords for filtering and search (schema: tags).");
        let mut changed = roster::csv_field(ui, &mut tags, ",", "your own tags, comma-separated");
        let text = format!("These follow the fields above: {}", fixed.join(", "));
        ui.label(
            RichText::new(text)
                .small()
                .color(palette::chrome_text_dim()),
        );
        ui.label("Notes")
            .on_hover_text("Free-form notes, one per line (schema: notes).");
        changed |= roster::list_field(ui, &mut notes, "\n", |t| TextEdit::multiline(t));
        if changed {
            // §R4: commit tags and notes via EditWorld on a world clone, which adds the fixed tags.
            if let Err(e) = state.edit_world(wid, |w| (w.tags, w.notes) = (tags, notes)) {
                state.feedback.modal = Some(ModalKind::Message(format!("World edit failed: {e}")));
            }
        }
    });
}

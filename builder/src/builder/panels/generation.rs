//! §6 Generation panel (G1..G6).
//!
//! Provides feature-parity controls over every `[generation]`,
//! `[generation.placement]`, `[generation.world_selection]`,
//! `[generation.routes]`, and `[generation.relations]` field (§G1), the
//! seed-lock toggle plus deterministic re-roll (§G2), the live debounced
//! preview pipeline (§G3, §G4), per-subsector partial regeneration (§G5),
//! and the "New sector from preset" launcher (§G6) that scaffolds a fresh
//! project on disk and opens it in a new [`super::super::BuilderWorkspace`]
//! tab.
//!
//! Hosted from [`super::project::show`] as a collapsing header so the §N1
//! tab list (locked at 24 tabs) stays stable.

use egui::{RichText, Ui};

use sectorforge::sector_model::HexCoord;
use sectorforge_gui_core::{
    dialogs, modal, palette,
    ui_kit::{self, labeled},
    widgets,
};

use crate::builder::project_io::{new_project, size_fault, NewProjectOptions};
use crate::builder::state::{ConfirmAction, PartialRegenRect};
use crate::builder::{BuilderCommand, BuilderError, BuilderState, BuilderWorkspace, ModalKind};

const DEBOUNCE_SECONDS: f64 = 0.20;

/// Dimmed sub-header inside a section, used to group related field rows
/// (Basics / Placement / …). Replaces the old raw `ui.label("placement")` /
/// `ui.label("world_selection")` lines that surfaced schema keys as headings.
fn subhead(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(text).strong());
    ui.separator();
}

/// §6 entry point. Renders every G1..G6 surface.
pub(crate) fn show(ui: &mut Ui, state: &mut BuilderState) {
    show_g1_parameters(ui, state);
    ui.add_space(6.0);
    show_g2_seed_lock(ui, state);
    ui.add_space(6.0);
    show_g3_g4_preview(ui, state);
    ui.add_space(6.0);
    show_g5_partial_regen(ui, state);
    ui.add_space(6.0);
    show_g6_new_from_preset(ui, state);
}

// ── G1 ──────────────────────────────────────────────────────────────────────

fn show_g1_parameters(ui: &mut Ui, state: &mut BuilderState) {
    let mut changed = false;
    ui_kit::collapsing_section(
        ui,
        "gen_parameters",
        "How the sector is built",
        true,
        |ui| {
            ui.label(
                RichText::new(
                    "These settings drive the generator. Edit one and the live preview re-rolls.",
                )
                .color(palette::chrome_text_dim()),
            );
            ui.separator();
            // Square-sector invariant: highlight it right where the grid dims
            // are edited so it is unmissable in the generator UI.
            ui.colored_label(
                palette::warning(),
                "◧ Sectors are always square — width and height stay locked equal.",
            );
            if let Some(fault) = size_fault(&state.config.generation) {
                ui.colored_label(palette::danger(), fault);
            }
            ui.add_space(2.0);
            let gen = &mut state.config.generation;

            subhead(ui, "Basics");
            labeled(
            ui,
            "Seed",
            "Random seed for this sector (schema: seed). Same seed + same settings = the same sector every time.",
            |ui| {
                changed |= ui.text_edit_singleline(&mut gen.seed).changed();
            },
        );
            // Sectors must be square: mirror either edit into the other dimension
            // so they stay locked equal. Two rows, one shared invariant note.
            labeled(
            ui,
            "Sector width",
            "Sector width in hexes (schema: sector_width). Locked equal to height — sectors are always square.",
            |ui| {
                if ui
                    .add(
                        egui::DragValue::new(&mut gen.sector_width)
                            .range(1..=200)
                            .clamp_existing_to_range(false),
                    )
                    .changed()
                {
                    gen.sector_height = gen.sector_width;
                    changed = true;
                }
            },
        );
            labeled(
            ui,
            "Sector height",
            "Sector height in hexes (schema: sector_height). Locked equal to width — sectors are always square.",
            |ui| {
                if ui
                    .add(
                        egui::DragValue::new(&mut gen.sector_height)
                            .range(1..=200)
                            .clamp_existing_to_range(false),
                    )
                    .changed()
                {
                    gen.sector_width = gen.sector_height;
                    changed = true;
                }
            },
        );
            labeled(
                ui,
                "Star systems",
                "How many star systems to place (schema: system_count).",
                |ui| {
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut gen.system_count)
                                .range(0..=2000)
                                .clamp_existing_to_range(false),
                        )
                        .changed();
                },
            );
            labeled(
                ui,
                "Min worlds / system",
                "Fewest worlds any system may hold (schema: min_worlds_per_system).",
                |ui| {
                    let worlds = egui::DragValue::new(&mut gen.min_worlds_per_system)
                        .range(0..=20)
                        .clamp_existing_to_range(false);
                    if ui.add(worlds).changed() {
                        let most = &mut gen.max_worlds_per_system;
                        *most = gen.min_worlds_per_system.max(*most);
                        changed = true;
                    }
                },
            );
            labeled(
                ui,
                "Max worlds / system",
                "Most worlds any system may hold (schema: max_worlds_per_system).",
                |ui| {
                    let worlds = egui::DragValue::new(&mut gen.max_worlds_per_system)
                        .range(0..=20)
                        .clamp_existing_to_range(false);
                    if ui.add(worlds).changed() {
                        let fewest = &mut gen.min_worlds_per_system;
                        *fewest = gen.max_worlds_per_system.min(*fewest);
                        changed = true;
                    }
                },
            );
            labeled(
                ui,
                "Features / world",
                "How many notable features each world may gain (schema: world_feature_count).",
                |ui| {
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut gen.world_feature_count)
                                .range(0..=10)
                                .clamp_existing_to_range(false),
                        )
                        .changed();
                },
            );
            labeled(
            ui,
            "Allow empty hexes",
            "Let some hexes stay starless instead of forcing a system everywhere (schema: allow_empty_hexes).",
            |ui| {
                changed |= ui.checkbox(&mut gen.allow_empty_hexes, "").changed();
            },
        );

            subhead(ui, "Where systems go");
            labeled(
                ui,
                "Clustering",
                "Higher = systems clump into denser pockets (schema: placement.cluster_bias).",
                |ui| {
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut gen.placement.cluster_bias, 0.0..=1.0)
                                .clamping(egui::SliderClamping::Edits),
                        )
                        .changed();
                },
            );
            labeled(
            ui,
            "Min system spacing",
            "Smallest gap allowed between two systems, in hexes (schema: placement.minimum_system_distance).",
            |ui| {
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut gen.placement.minimum_system_distance)
                            .range(1..=16)
                            .clamp_existing_to_range(false),
                    )
                    .changed();
            },
        );

            subhead(ui, "Worlds in each system");
            labeled(
            ui,
            "Same star-colour bias",
            "Higher = worlds in a system lean toward one star colour (schema: world_selection.same_star_colour_bias).",
            |ui| {
                changed |= ui
                    .add(
                        egui::Slider::new(
                            &mut gen.world_selection.same_star_colour_bias,
                            0.0..=5.0,
                        )
                        .clamping(egui::SliderClamping::Edits),
                    )
                    .changed();
            },
        );
            labeled(
            ui,
            "Strict star colour",
            "Force every world in a system to share one star colour (schema: world_selection.strict_same_star_colour).",
            |ui| {
                changed |= ui
                    .checkbox(&mut gen.world_selection.strict_same_star_colour, "")
                    .changed();
            },
        );
            labeled(
            ui,
            "Avoid duplicate types",
            "Try not to repeat a world type within the same system (schema: world_selection.avoid_duplicate_world_type_in_system).",
            |ui| {
                changed |= ui
                    .checkbox(
                        &mut gen.world_selection.avoid_duplicate_world_type_in_system,
                        "",
                    )
                    .changed();
            },
        );

            subhead(ui, "Warp routes");
            labeled(
                ui,
                "Generate routes",
                "Draw warp routes between systems (schema: routes.enabled).",
                |ui| {
                    changed |= ui.checkbox(&mut gen.routes.enabled, "").changed();
                },
            );
            labeled(
                ui,
                "Max route length",
                "Longest a single route may span, in hexes (schema: routes.max_route_distance).",
                |ui| {
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut gen.routes.max_route_distance)
                                .range(1..=16)
                                .clamp_existing_to_range(false),
                        )
                        .changed();
                },
            );
            labeled(
                ui,
                "Route density",
                "Higher = more routes drawn between systems (schema: routes.route_density).",
                |ui| {
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut gen.routes.route_density, 0.0..=1.0)
                                .clamping(egui::SliderClamping::Edits),
                        )
                        .changed();
                },
            );
            labeled(
            ui,
            "Connect everything",
            "Guarantee every system is reachable by warp route (schema: routes.ensure_connected_graph).",
            |ui| {
                changed |= ui
                    .checkbox(&mut gen.routes.ensure_connected_graph, "")
                    .changed();
            },
        );

            subhead(ui, "Faction relations");
            labeled(
            ui,
            "Min world presence",
            "Fewest worlds a faction needs before it counts as present (schema: relations.min_world_presence).",
            |ui| {
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut gen.relations.min_world_presence)
                            .range(0..=64)
                            .clamp_existing_to_range(false),
                    )
                    .changed();
            },
        );
        },
    );

    if changed {
        state.mark_file_dirty("sectorforge.toml");
        let now = ui.ctx().input(|i| i.time);
        state.generation.preview.schedule(now, DEBOUNCE_SECONDS);
    }
}

// ── G2 ──────────────────────────────────────────────────────────────────────

fn show_g2_seed_lock(ui: &mut Ui, state: &mut BuilderState) {
    ui_kit::collapsing_section(ui, "gen_seed", "Seed control", true, |ui| {
        ui.horizontal(|ui| {
            ui.checkbox(&mut state.generation.seed_locked, "Lock seed")
                .on_hover_text(
                    "When locked, re-rolling keeps the same seed so the sector stays put.",
                );
            if state.generation.seed_locked {
                ui_kit::placeholder(ui, "locked — re-roll keeps this seed");
            } else {
                ui.label(
                    RichText::new(format!(
                        "re-rolls so far: {}",
                        state.generation.seed_reroll_counter
                    ))
                    .color(palette::chrome_text_dim()),
                );
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui
                .button("🎲  Re-roll")
                .on_hover_text("Draw a fresh seed (or keep it when locked) and rebuild the preview")
                .clicked()
            {
                state.reroll_seed();
                let now = ui.ctx().input(|i| i.time);
                state.generation.preview.schedule(now, DEBOUNCE_SECONDS);
            }
            ui.label(
                RichText::new(format!("active seed: {}", &state.config.generation.seed))
                    .color(palette::chrome_text_dim()),
            );
        });
    });
}

// ── G3 / G4 ─────────────────────────────────────────────────────────────────

fn show_g3_g4_preview(ui: &mut Ui, state: &mut BuilderState) {
    ui_kit::collapsing_section(ui, "gen_live_preview", "Live preview", true, |ui| {
        if state.data_catalogs.worlds.is_none() {
            ui.colored_label(
                palette::warning(),
                "Open a project with a worlds catalog to enable the preview.",
            );
        }
        let now = ui.ctx().input(|i| i.time);
        // Build the project input up front so the closure handed to
        // `pump` does not borrow `state` while `state.generation.preview` is held.
        let pending_input = state.synthesize_project_input();
        let new_result = state
            .generation
            .preview
            .pump(ui.ctx(), now, move || pending_input);
        if new_result {
            ui.ctx().request_repaint();
        }
        ui.horizontal(|ui| {
            if ui
                .button("🔄  Regenerate preview")
                .on_hover_text("Rebuild the preview now from the current settings")
                .clicked()
            {
                let now = ui.ctx().input(|i| i.time);
                state.generation.preview.schedule(now, 0.0);
            }
            if ui
                .button("✖  Cancel preview")
                .on_hover_text("Discard the in-progress or finished preview")
                .clicked()
            {
                state.generation.preview.clear();
            }
        });
        if let Some(preview_sector) = state.generation.preview.sector.as_ref() {
            ui.colored_label(
                palette::success(),
                format!(
                    "PREVIEW READY — {} system(s), {} route(s)",
                    preview_sector.systems.len(),
                    preview_sector.routes.len()
                ),
            );
            // Applying the preview replaces the sector and clears undo history —
            // a deliberate session boundary, so the note spells it out.
            // §BEAUTY §6.6: the marquee "apply" action gets the bespoke brass
            // primary button (was a flat green fill).
            if widgets::primary_button(ui, "✅  Apply preview")
                .on_hover_text(
                    "Replace the current sector with this preview. This starts a fresh session and clears undo history; pinned systems are kept.",
                )
                .clicked()
            {
                let done = &state.command_log[..state.command_cursor];
                let by_hand = |c: &BuilderCommand| !matches!(c, BuilderCommand::EditCatalog { .. });
                // Settings and data files stay as they are, but their undo steps go too.
                let lost = if state.has_unsaved_changes() && done.iter().any(by_hand) {
                    "unsaved changes"
                } else {
                    "undo history"
                };
                if state.command_log.is_empty() {
                    apply_preview(state);
                } else {
                    state.feedback.modal = Some(ModalKind::ConfirmDestructive {
                        title: "Replace your sector?".into(),
                        body: format!(
                            "The preview will replace your sector, and your {lost} will be lost. \
                             Pinned systems and snapshots are kept."
                        ),
                        action: ConfirmAction::ApplyPreview,
                    });
                }
            }
        } else if state.generation.preview.job.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Generating preview…");
            });
        } else if let Some(err) = state.generation.preview.error.as_ref() {
            ui.colored_label(palette::danger(), err);
        } else {
            ui_kit::placeholder(ui, "No preview yet — edit any setting above to build one.");
        }
    });
}

pub(crate) fn apply_preview(state: &mut BuilderState) {
    state.feedback.modal = Some(ModalKind::Message(match state.apply_preview() {
        Ok(()) => "The preview is your sector now. Pinned systems were kept.".into(),
        Err(e) => format!("The preview was not applied: {e}."),
    }));
}

// ── G5 ──────────────────────────────────────────────────────────────────────

fn show_g5_partial_regen(ui: &mut Ui, state: &mut BuilderState) {
    ui_kit::collapsing_section(
        ui,
        "gen_partial_regen",
        "Rebuild part of the map",
        false,
        |ui| {
            // §CTX1 Phase 4 — hint shown when the MAP tab's right-click
            // `START PARTIAL REGEN HERE` item armed an anchor. The next
            // primary click on the map completes the rect anchor→click.
            if let Some(anchor) = state.map_view.partial_regen_anchor {
                ui.colored_label(
                    palette::info(),
                    format!(
                        "Corner set at ({},{}) — click the opposite corner on the map to finish the box.",
                        anchor.q, anchor.r
                    ),
                );
                if ui
                    .button("Cancel corner")
                    .on_hover_text("Forget the armed corner and start over")
                    .clicked()
                {
                    state.map_view.partial_regen_anchor = None;
                }
                ui.separator();
            }
            let mut rect = state
                .map_view
                .partial_regen_rect
                .unwrap_or(PartialRegenRect {
                    min_q: 0,
                    min_r: 0,
                    max_q: 0,
                    max_r: 0,
                });
            let mut changed = false;
            ui.label(
                RichText::new("Box to rebuild (hex coordinates):")
                    .color(palette::chrome_text_dim()),
            );
            labeled(
                ui,
                "Left edge (q)",
                "Smallest column in the box (schema: min_q).",
                |ui| {
                    changed |= ui.add(egui::DragValue::new(&mut rect.min_q)).changed();
                },
            );
            labeled(
                ui,
                "Top edge (r)",
                "Smallest row in the box (schema: min_r).",
                |ui| {
                    changed |= ui.add(egui::DragValue::new(&mut rect.min_r)).changed();
                },
            );
            labeled(
                ui,
                "Right edge (q)",
                "Largest column in the box (schema: max_q).",
                |ui| {
                    changed |= ui.add(egui::DragValue::new(&mut rect.max_q)).changed();
                },
            );
            labeled(
                ui,
                "Bottom edge (r)",
                "Largest row in the box (schema: max_r).",
                |ui| {
                    changed |= ui.add(egui::DragValue::new(&mut rect.max_r)).changed();
                },
            );
            if changed {
                // Normalise the corners so the helper doesn't see inverted rects.
                state.map_view.partial_regen_rect = Some(PartialRegenRect::from_corners(
                    HexCoord {
                        q: rect.min_q,
                        r: rect.min_r,
                    },
                    HexCoord {
                        q: rect.max_q,
                        r: rect.max_r,
                    },
                ));
            }

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui
                    .button("Clear box")
                    .on_hover_text("Forget the selected box")
                    .clicked()
                {
                    state.map_view.partial_regen_rect = None;
                }
                if ui
                    .button("🔄  Rebuild these hexes")
                    .on_hover_text(
                        "Regenerate only the systems inside the box; pinned systems, and those with a pinned world, are skipped",
                    )
                    .clicked()
                {
                    let text = match state.regenerate_partial() {
                        Ok(0) => "The box holds no systems that are free to change.".into(),
                        Ok(n) => format!(
                            "{n} system(s) rebuilt. Undo brings the old ones back.\n\nHISTORY, \
                             ECONOMY and RELATIONS may still describe the old ones: the button at \
                             the top of each tab brings it up to date."
                        ),
                        Err(e) => format!("Nothing was rebuilt: {e}"),
                    };
                    state.feedback.modal = Some(ModalKind::Message(text));
                }
            });
            ui.label(
                RichText::new("Hexes outside the box and pinned systems stay untouched.")
                    .color(palette::chrome_text_dim()),
            );
        },
    );
}

// ── G6 ──────────────────────────────────────────────────────────────────────

fn show_g6_new_from_preset(ui: &mut Ui, state: &mut BuilderState) {
    ui_kit::collapsing_section(
        ui,
        "gen_new_from_preset",
        "Start a new sector from a preset",
        false,
        |ui| {
            if ui
                .button("🚀  Open preset launcher")
                .on_hover_text("Pick a preset, a folder, and a seed for a brand-new sector")
                .clicked()
            {
                let folder = if cfg!(target_arch = "wasm32") {
                    "/Projects/new-sector"
                } else {
                    "./new-sector"
                };
                state.feedback.modal = Some(ModalKind::NewFromPreset {
                    preset_id: "embattled-frontier".to_string(),
                    dest: folder.into(),
                    seed: state.config.generation.seed.clone(),
                    error: None,
                });
            }
        },
    );
}

/// The contents of the preset launcher's window.
pub(crate) fn show_preset_launcher(ui: &mut Ui, workspace: &mut BuilderWorkspace) {
    let state = workspace.active_mut();
    let Some(ModalKind::NewFromPreset {
        preset_id,
        dest,
        seed,
        error,
    }) = &mut state.feedback.modal
    else {
        return;
    };
    let keys = modal::Keys::new(ui);
    labeled(
        ui,
        "Preset",
        "Which starting preset to scaffold from (schema: preset id).",
        |ui| keys.first_field(&ui.text_edit_singleline(preset_id)),
    );
    labeled(
        ui,
        "Save to folder",
        "Where the new project files will be written (schema: destination path).",
        |ui| {
            let mut text = dest.to_string();
            if ui.text_edit_singleline(&mut text).changed() {
                *dest = text.into();
            }
        },
    );
    labeled(
        ui,
        "Seed",
        "Starting seed for the new sector (schema: seed).",
        |ui| {
            ui.text_edit_singleline(seed);
        },
    );
    if let Some(error) = error {
        ui.colored_label(palette::danger(), error.as_str());
    }
    ui.add_space(4.0);
    let create = ui
        .button("🚀  Create and open")
        .on_hover_text("Scaffold the project on disk and open it in a new tab");
    let cancel = ui
        .button("Cancel")
        .on_hover_text("Close the launcher without creating anything");
    if keys.ok(&create) {
        let dest = if cfg!(target_arch = "wasm32") {
            dialogs::in_projects(dest.as_str(), None) // all else is gone with the page
        } else {
            Some(dest.clone()).filter(|d| !d.as_str().trim().is_empty())
        };
        let no_folder = || BuilderError::Refused("type a folder for it first".into());
        let created = dest.ok_or_else(no_folder).and_then(|dest| {
            new_project(NewProjectOptions {
                id: dest.file_name().unwrap_or("new-sector").to_string(),
                title: dest.file_name().unwrap_or("New Sector").to_string(),
                dest,
                seed: seed.clone(),
                width: state.config.generation.sector_width,
                height: state.config.generation.sector_height,
                preset: Some(preset_id.clone()),
            })
        });
        match created {
            Ok(new_state) => {
                state.feedback.modal = None;
                workspace.push(new_state);
            }
            Err(e) => *error = Some(format!("Couldn't create the new sector: {e}")),
        }
    } else if keys.cancel(&cancel) {
        state.feedback.modal = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sectorforge::sector_model::HexCoord;
    use sectorforge::worlds_toml::WorldsConfig;

    #[test]
    fn partial_regen_rect_contains_normalises_corners() {
        let r = PartialRegenRect::from_corners(HexCoord { q: 3, r: 4 }, HexCoord { q: 1, r: 2 });
        assert_eq!(r.min_q, 1);
        assert_eq!(r.max_q, 3);
        assert!(r.contains(HexCoord { q: 2, r: 3 }));
        assert!(!r.contains(HexCoord { q: 0, r: 0 }));
    }

    #[test]
    fn reroll_locked_keeps_seed() {
        let mut state = BuilderState::new_blank("t", "T", "seed-a", 4, 4);
        state.generation.seed_locked = true;
        let out = state.reroll_seed();
        assert_eq!(out, "seed-a");
        assert_eq!(state.config.generation.seed, "seed-a");
        assert_eq!(state.generation.seed_reroll_counter, 0);
    }

    #[test]
    fn reroll_unlocked_advances_seed_and_counter() {
        let mut state = BuilderState::new_blank("t", "T", "seed-a", 4, 4);
        let s1 = state.reroll_seed();
        let s2 = state.reroll_seed();
        assert_ne!(s1, s2);
        assert_eq!(state.generation.seed_reroll_counter, 2);
        assert_eq!(state.config.generation.seed, s2);
    }

    #[test]
    fn apply_preview_with_no_scratch_is_refused() {
        let mut state = BuilderState::new_blank("t", "T", "seed", 4, 4);
        assert!(state.apply_preview().is_err());
    }

    #[test]
    fn partial_regen_without_input_errors() {
        let mut state = BuilderState::new_blank("t", "T", "seed", 4, 4);
        state.map_view.partial_regen_rect = Some(PartialRegenRect {
            min_q: 0,
            min_r: 0,
            max_q: 1,
            max_r: 1,
        });
        let coord = sectorforge::sector_model::HexCoord { q: 0, r: 0 };
        state.sector.add_system(coord, "A").unwrap();
        // No worlds catalog -> synthesize returns None.
        assert!(state.regenerate_partial().is_err());
    }

    #[test]
    fn partial_regen_skips_when_no_rect() {
        let mut state = BuilderState::new_blank("t", "T", "seed", 4, 4);
        state.data_catalogs.worlds = Some(WorldsConfig::default());
        assert!(state.regenerate_partial().is_err());
    }
}

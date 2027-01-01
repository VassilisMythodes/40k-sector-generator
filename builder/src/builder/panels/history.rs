//! HISTORY tab (§N1 / §N2) — Phase C §H1..§H8.
//!
//! §H1  Config editor (enabled / epoch_start / epoch_end + per-anchor caps).
//! §H2  Eras editor — id / label / relative_start / relative_end / weight /
//!      allowed_events.
//! §H3  Event-rule editor — when_system_state / prefer_event / minimum_events.
//! §H4  Chronicle event editor — list of [`HistoryEvent`] with per-row inline
//!      edit of date / weight / narrative / faction refs / consequences.
//! §H5  "Add event" wizard — pick anchor entity → event kind → suggested
//!      factions → prose preview, commits an event with `manual = true`.
//! §H6  "Regenerate chronicle" runs [`BuilderState::recompute_chronicle`].
//!      Manual events (flagged `manual = true`) survive.
//! §H7  Timeline list — chronological, click-to-focus the affected
//!      system / world / route / region on the corresponding inspector tab.
//! §H8  Chronicle snippets appear on the WORLD inspector — wired from
//!      `panels/world.rs`.

use egui::{RichText, Ui};

use sectorforge::history::{
    event_kind_from_str, kind_slug, EventKind, HistoryAnchor, HistoryConsequence,
    HistoryConsequenceKind, HistoryEntityKind, HistoryEntityRef, HistoryEra, HistoryEvent,
    HistoryEventRule,
};
use sectorforge::ids::{FactionId, RouteId, SystemId, WorldId};
use sectorforge::sector_model::{GeneratedSector, SystemState};
use sectorforge_gui_core::{
    card, palette,
    ui_kit::{self, labeled},
    widgets,
};

use crate::builder::command::BuilderCommand;
use crate::builder::state::{
    BuilderTab, EntityRef, HistoryAnchorKind, HistoryWizardState, ModalKind,
};
use crate::builder::BuilderState;

const DEFAULT_HISTORY_PATH: &str = "data/history.toml";

const EVENT_KINDS: &[EventKind] = &[
    EventKind::Foundation,
    EventKind::Discovery,
    EventKind::Annexation,
    EventKind::ImperialMandateGranted,
    EventKind::Consecration,
    EventKind::CommercialCharter,
    EventKind::DynasticClaim,
    EventKind::Secession,
    EventKind::Uprising,
    EventKind::Reconquest,
    EventKind::Purge,
    EventKind::CultExposed,
    EventKind::NecronAwakening,
    EventKind::TyranidContact,
    EventKind::OrkWaaagh,
    EventKind::QuarantineDeclared,
    EventKind::Blockade,
    EventKind::WarpStormSurge,
    EventKind::TauContact,
    EventKind::AeldariActivity,
    EventKind::ChaosIncursion,
];

pub(crate) fn show(ui: &mut Ui, state: &mut BuilderState) {
    // Audit finding #8: open / settle the catalog-edit coalescing session.
    state.begin_catalog_session();
    ui.heading("History");
    ui.add_space(2.0);
    ui.colored_label(
        palette::chrome_text_dim(),
        "The story of your sector — set the timeframe, shape the eras, then build a chronicle of events.",
    );
    ui.separator();

    // §COLUMNS — "Regenerate chronicle" + the event-count summary stay
    // full-width on top, then RC-2 (hand-assigned, collapse-safe): the chronicle
    // config + eras + event-rule editors go in the left column; the event list,
    // add-event wizard and timeline (which want the width) go in the right
    // column. Collapses to a single stacked column on a narrow window. Replaces
    // the single-column stack that pushed the timeline far below the fold.
    egui::ScrollArea::vertical()
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            show_header_actions(ui, state);
            ui.separator();

            ui_kit::columns_responsive(ui, 2, 460.0, |cols| {
                let n = cols.len();
                {
                    // Left: config + eras + event rules.
                    let left = &mut cols[0];
                    show_config_section(left, state);
                    left.separator();
                    show_eras_editor(left, state);
                    left.separator();
                    show_event_rules_editor(left, state);
                }
                {
                    // Right — or the same single column when collapsed to one:
                    // event list + add-event wizard + timeline + save.
                    let right = &mut cols[if n > 1 { 1 } else { 0 }];
                    if n == 1 {
                        right.separator();
                    }
                    show_events_editor(right, state);
                    right.separator();
                    show_add_event_wizard(right, state);
                    right.separator();
                    show_timeline(right, state);
                    right.separator();
                    right.label(RichText::new("Save history settings").strong());
                    super::catalog_save_row(
                        right,
                        state.data_catalogs.history.is_some(),
                        state,
                        |i| &mut i.history,
                        DEFAULT_HISTORY_PATH,
                        [
                            "💾  Save",
                            "Write the chronicle settings, eras, and rules to disk",
                            "Save history.toml failed",
                        ],
                        |ui, path| {
                            let label = path.unwrap_or_else(|| {
                                format!("will be saved to {DEFAULT_HISTORY_PATH}")
                            });
                            ui.colored_label(palette::chrome_text_dim(), label);
                        },
                    );
                }
            });
            ui_kit::follow_focus(ui);
        });
}

/// Compact inline label with a hover tooltip, for the wrapped multi-field rows
/// (eras / rules / consequences) where a fixed-width column would break the
/// side-by-side editing layout. Same intent as [`labeled`]: a human word on
/// screen, the raw schema field + note in the tooltip.
fn hint_label(ui: &mut Ui, label: &str, help: &str) {
    ui.label(RichText::new(label).color(palette::chrome_text_dim()))
        .on_hover_text(help);
}

// ── §H6 header actions ──────────────────────────────────────────────────────

fn show_header_actions(ui: &mut Ui, state: &mut BuilderState) {
    ui.horizontal_wrapped(|ui| {
        if widgets::primary_button(ui, "🔄  Regenerate chronicle")
            .on_hover_text(
                "Rebuild the chronicle from the current sector. Events you added or hand-edited are kept, and events you deleted come back.",
            )
            .clicked()
        {
            // D2/D11: undoable regenerate — lands on the command bus.
            if let Err(e) = state.recompute_chronicle_undoable(true) {
                state.feedback.last_save_error = Some(format!("chronicle regenerate failed: {e}"));
            }
        }
        ui.checkbox(&mut state.history_panel.auto_recompute, "Rebuild after every edit")
            .on_hover_text(
                "Regenerate the chronicle automatically whenever you change settings, eras, or rules.",
            );
        let total = state.sector.chronicle.events.len();
        let manual = state
            .sector
            .chronicle
            .events
            .iter()
            .filter(|e| e.manual)
            .count();
        ui.label(format!("{total} event(s)  ({manual} hand-added)"));
        if state.data_catalogs.history.is_none() {
            ui.colored_label(
                palette::warning(),
                "● using default history settings",
            )
            .on_hover_text(
                "No history settings file is loaded yet — sensible defaults apply. Editing here creates one.",
            );
        }
    });
}

// ── §H1 config ──────────────────────────────────────────────────────────────

fn show_config_section(ui: &mut Ui, state: &mut BuilderState) {
    ui.label(RichText::new("Chronicle settings").strong());
    ensure_history_catalog_if_needed(state);
    let Some(cfg) = state.data_catalogs.history.as_mut() else {
        return;
    };
    let mut changed = false;
    labeled(
        ui,
        "Save with sector",
        "Embed the generated chronicle in the exported sector (schema: enabled).",
        |ui| {
            changed |= ui
                .checkbox(&mut cfg.enabled, "Include in sector export")
                .changed();
        },
    );
    labeled(
        ui,
        "Start millennium",
        "First millennium the chronicle can place events in (schema: epoch_start). 40 = M40.",
        |ui| {
            changed |= ui
                .add(
                    egui::DragValue::new(&mut cfg.epoch_start)
                        .range(1..=99)
                        .clamp_existing_to_range(false),
                )
                .changed();
        },
    );
    labeled(
        ui,
        "End millennium",
        "Last millennium the chronicle can place events in (schema: epoch_end).",
        |ui| {
            changed |= ui
                .add(
                    egui::DragValue::new(&mut cfg.epoch_end)
                        .range(1..=99)
                        .clamp_existing_to_range(false),
                )
                .changed();
        },
    );
    labeled(
        ui,
        "Max events / world",
        "Most chronicle events kept for any single world (schema: max_events_per_world).",
        |ui| {
            changed |= ui
                .add(
                    egui::DragValue::new(&mut cfg.max_events_per_world)
                        .range(0..=99)
                        .clamp_existing_to_range(false),
                )
                .changed();
        },
    );
    labeled(
        ui,
        "Max events / system",
        "Most chronicle events kept for any single system (schema: max_events_per_system).",
        |ui| {
            changed |= ui
                .add(
                    egui::DragValue::new(&mut cfg.max_events_per_system)
                        .range(0..=99)
                        .clamp_existing_to_range(false),
                )
                .changed();
        },
    );
    labeled(
        ui,
        "Max events / route",
        "Most chronicle events kept for any single route (schema: max_events_per_route).",
        |ui| {
            changed |= ui
                .add(
                    egui::DragValue::new(&mut cfg.max_events_per_route)
                        .range(0..=99)
                        .clamp_existing_to_range(false),
                )
                .changed();
        },
    );
    labeled(
        ui,
        "Key events shown",
        "How many top-weighted events to surface as sector highlights (schema: key_events_top_n).",
        |ui| {
            changed |= ui
                .add(
                    egui::DragValue::new(&mut cfg.key_events_top_n)
                        .range(0..=200)
                        .clamp_existing_to_range(false),
                )
                .changed();
        },
    );
    labeled(
        ui,
        "Max subsector events",
        "Most chronicle events kept per subsector (schema: max_subsector_events).",
        |ui| {
            changed |= ui
                .add(
                    egui::DragValue::new(&mut cfg.max_subsector_events)
                        .range(0..=1024)
                        .clamp_existing_to_range(false),
                )
                .changed();
        },
    );
    if changed {
        on_catalog_edited(state);
    }
}

// ── §H2 eras editor ─────────────────────────────────────────────────────────

fn show_eras_editor(ui: &mut Ui, state: &mut BuilderState) {
    ui_kit::collapsing_section(ui, "hist_eras", "Eras", false, |ui| {
        ensure_history_catalog_if_needed(state);
        let Some(cfg) = state.data_catalogs.history.as_mut() else {
            return;
        };
        if cfg.eras.is_empty() {
            ui_kit::placeholder(
                ui,
                "No eras yet — add one to carve the timeline into named ages.",
            );
        }
        let mut changed = false;
        let mut remove_idx: Option<usize> = None;
        let ids: Vec<_> = cfg.eras.iter().map(|era| era.id.clone()).collect();
        for (idx, era) in cfg.eras.iter_mut().enumerate() {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("[{idx}]")).monospace());
                    hint_label(ui, "ID", "Unique identifier for this era (schema: id).");
                    ui.spacing_mut().text_edit_width = 140.0;
                    let taken = |new: &str| ids.iter().any(|id| id == new);
                    if let Some(id) = super::roster::id_field(ui, &era.id, taken) {
                        era.id = id;
                        changed = true;
                    }
                    hint_label(ui, "Name", "Display name for this era (schema: label).");
                    changed |= super::edit_text(ui, &mut era.label, |t| {
                        egui::TextEdit::singleline(t)
                            .desired_width(220.0)
                            .hint_text("e.g. Age of Discovery")
                    });
                    if ui
                        .button(RichText::new("🗑  Remove").color(palette::danger()))
                        .on_hover_text("Remove this era")
                        .clicked()
                    {
                        remove_idx = Some(idx);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    hint_label(
                        ui,
                        "Starts (years)",
                        "Era start, in years relative to the epoch (schema: relative_start).",
                    );
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut era.relative_start)
                                .range(-2000..=2000)
                                .clamp_existing_to_range(false)
                                .speed(1),
                        )
                        .changed();
                    hint_label(
                        ui,
                        "Ends (years)",
                        "Era end, in years relative to the epoch (schema: relative_end).",
                    );
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut era.relative_end)
                                .range(-2000..=2000)
                                .clamp_existing_to_range(false)
                                .speed(1),
                        )
                        .changed();
                });
                hint_label(
                    ui,
                    "Allowed event types (click to toggle)",
                    "Only these event types may occur during this era (schema: allowed_events). None selected = all allowed.",
                );
                egui::ScrollArea::horizontal()
                    .id_salt(format!("h2_era_kinds_{idx}"))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for k in EVENT_KINDS {
                                let is_in = era.allowed_events.contains(k);
                                let resp = ui
                                    .selectable_label(is_in, kind_label(*k))
                                    .on_hover_text(format!("key: {}", k.as_slug()));
                                if resp.clicked() {
                                    if is_in {
                                        era.allowed_events.retain(|x| x != k);
                                    } else {
                                        era.allowed_events.push(*k);
                                    }
                                    changed = true;
                                }
                            }
                        });
                    });
            });
        }
        if let Some(i) = remove_idx {
            cfg.eras.remove(i);
            changed = true;
        }
        ui.separator();
        if ui
            .button("➕  Era")
            .on_hover_text("Add a new era to the timeline")
            .clicked()
        {
            cfg.eras.push(HistoryEra {
                id: super::roster::free_id("era_", |id| cfg.eras.iter().any(|e| e.id == id)),
                label: "New era".into(),
                relative_start: 0,
                relative_end: 0,
                allowed_events: Vec::new(),
            });
            changed = true;
        }
        if changed {
            on_catalog_edited(state);
        }
    });
}

// ── §H3 event rules editor ──────────────────────────────────────────────────

fn show_event_rules_editor(ui: &mut Ui, state: &mut BuilderState) {
    ui_kit::collapsing_section(ui, "hist_event_rules", "Event rules", false, |ui| {
        ensure_history_catalog_if_needed(state);
        let Some(cfg) = state.data_catalogs.history.as_mut() else {
            return;
        };
        if cfg.event_rules.is_empty() {
            ui_kit::placeholder(
                ui,
                "No rules yet — add one to nudge which events appear in which systems.",
            );
        }
        let mut changed = false;
        let mut remove_idx: Option<usize> = None;
        for (idx, rule) in cfg.event_rules.iter_mut().enumerate() {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("[{idx}]")).monospace());
                    hint_label(ui, "Name", "Optional label for this rule (schema: id).");
                    changed |= super::edit_optional_text(ui, &mut rule.id, |t| {
                        egui::TextEdit::singleline(t)
                            .hint_text("optional")
                            .desired_width(140.0)
                    });
                    if ui
                        .button(RichText::new("🗑  Remove").color(palette::danger()))
                        .on_hover_text("Remove this rule")
                        .clicked()
                    {
                        remove_idx = Some(idx);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    hint_label(
                        ui,
                        "When system is",
                        "Apply this rule only to systems in this state (schema: when_system_state). (any) = always.",
                    );
                    let mut state_pick = rule
                        .when_system_state
                        .as_deref()
                        .and_then(parse_system_state);
                    let picked_before = state_pick;
                    ui_kit::combo(
                        format!("h3_when_{idx}"),
                        match state_pick {
                            Some(s) => super::system::system_state_label(s),
                            None => "(any)",
                        },
                    )
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state_pick, None, "(any)");
                        for s in super::SYSTEM_STATES {
                            ui.selectable_value(
                                &mut state_pick,
                                Some(*s),
                                super::system::system_state_label(*s),
                            )
                            .on_hover_text(format!("key: {}", s.as_slug()));
                        }
                    });
                    if state_pick != picked_before {
                        rule.when_system_state = state_pick.map(|s| s.as_slug().to_string());
                        changed = true;
                    }

                    hint_label(
                        ui,
                        "Prefer event",
                        "Favour this event type when the rule matches (schema: prefer_event).",
                    );
                    let mut kind_pick = rule.prefer_event.as_deref().and_then(event_kind_from_str);
                    let kind_before = kind_pick;
                    ui_kit::combo(
                        format!("h3_prefer_{idx}"),
                        match kind_pick {
                            Some(k) => kind_label(k),
                            None => "(none)",
                        },
                    )
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut kind_pick, None, "(none)");
                        for k in EVENT_KINDS {
                            ui.selectable_value(&mut kind_pick, Some(*k), kind_label(*k))
                                .on_hover_text(format!("key: {}", k.as_slug()));
                        }
                    });
                    if kind_pick != kind_before {
                        rule.prefer_event = kind_pick.map(|k| kind_slug(k).to_string());
                        changed = true;
                    }

                    hint_label(
                        ui,
                        "At least",
                        "Guarantee at least this many matching events (schema: minimum_events).",
                    );
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut rule.minimum_events)
                                .range(0..=99)
                                .clamp_existing_to_range(false)
                                .speed(1),
                        )
                        .changed();
                });
            });
        }
        if let Some(i) = remove_idx {
            cfg.event_rules.remove(i);
            changed = true;
        }
        ui.separator();
        if ui
            .button("➕  Event rule")
            .on_hover_text("Add a new event rule")
            .clicked()
        {
            cfg.event_rules.push(HistoryEventRule {
                id: None,
                when_system_state: None,
                prefer_event: None,
                minimum_events: 1,
            });
            changed = true;
        }
        if changed {
            on_catalog_edited(state);
        }
    });
}

// ── §H4 events editor ───────────────────────────────────────────────────────

fn show_events_editor(ui: &mut Ui, state: &mut BuilderState) {
    ui_kit::collapsing_section(ui, "hist_events", "Chronicle events", true, |ui| {
        if state.sector.chronicle.events.is_empty() {
            ui_kit::placeholder(
                ui,
                "No events yet — use Regenerate chronicle above, or add one with the wizard below.",
            );
            return;
        }

        let events = &state.sector.chronicle.events;
        let row_h = ui.spacing().interact_size.y;
        egui::ScrollArea::vertical()
            .id_salt("h4_events_scroll")
            .max_height(320.0)
            .min_scrolled_height(320.0)
            .show_rows(ui, row_h, events.len(), |ui, shown| {
                for ev in &events[shown] {
                    let is_sel = state.selection.history_event.as_ref() == Some(&ev.id);
                    let mut date_clicked = false;
                    let edit_clicked = list_row(
                        ui,
                        row_h,
                        |ui| {
                            let date = RichText::new(&ev.date).monospace();
                            date_clicked = ui.selectable_label(is_sel, date).clicked();
                            ui.label(kind_label(ev.kind));
                            ui.label(anchor_label(&ev.anchor));
                        },
                        |ui| {
                            let edit = ui
                                .button("✏  Edit")
                                .on_hover_text("Select this event to edit it below")
                                .clicked();
                            ui.label(format!("weight {}", ev.weight));
                            if ev.manual {
                                ui.colored_label(palette::success(), "hand-added")
                                    .on_hover_text(
                                        "You added or edited this event; it survives regeneration.",
                                    );
                            }
                            edit
                        },
                    );
                    if date_clicked || edit_clicked {
                        state.selection.history_event = Some(ev.id.clone());
                    }
                }
                ui_kit::follow_focus(ui);
            });

        ui.separator();
        show_selected_event_inspector(ui, state);
    });
}

fn show_selected_event_inspector(ui: &mut Ui, state: &mut BuilderState) {
    let Some(id) = state.selection.history_event.clone() else {
        ui_kit::placeholder(ui, "Select an event above to inspect / edit.");
        return;
    };
    let Some(index) = state
        .sector
        .chronicle
        .events
        .iter()
        .position(|e| e.id == id)
    else {
        state.selection.history_event = None;
        return;
    };

    // §R4: the fields edit a copy, which goes back through the command bus.
    let before = Box::new(state.sector.chronicle.events[index].clone());
    let mut ev = before.clone();
    let mut changed = false;
    let mut delete = false;
    let mut highlight = false;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("ID").strong())
                .on_hover_text("Unique identifier for this event (schema: id).");
            ui.monospace(&ev.id);
            if ev.manual {
                ui.colored_label(palette::success(), "hand-added")
                    .on_hover_text("You added or edited this event; it survives regeneration.");
            } else {
                ui.colored_label(palette::chrome_text_dim(), "generated")
                    .on_hover_text("Produced by Regenerate chronicle; editing it pins it so it is kept.");
            }
            if ui
                .button(RichText::new("🗑  Delete").color(palette::danger()))
                .on_hover_text("Remove this event from the chronicle")
                .clicked()
            {
                delete = true;
            }
            if ui
                .button("◎  Show on map")
                .on_hover_text("Jump to and highlight this event's location")
                .clicked()
            {
                highlight = true;
            }
        });

        labeled(
            ui,
            "Date",
            "When it happened (schema: date). Imperial dating, e.g. M40.500.",
            |ui| {
                changed |= super::edit_text(ui, &mut ev.date, |t| egui::TextEdit::singleline(t));
            },
        );
        labeled(
            ui,
            "Type",
            "What kind of event this is (schema: kind).",
            |ui| {
                let mut kind = ev.kind;
                let kind_before = kind;
                ui_kit::combo("h4_kind", kind_label(kind)).show_ui(ui, |ui| {
                    for k in EVENT_KINDS {
                        ui.selectable_value(&mut kind, *k, kind_label(*k))
                            .on_hover_text(format!("key: {}", k.as_slug()));
                    }
                });
                if kind != kind_before {
                    ev.kind = kind;
                    changed = true;
                }
            },
        );
        labeled(
            ui,
            "Era name",
            "Name of the era this event falls in (schema: era_label).",
            |ui| {
                changed |= super::edit_text(ui, &mut ev.era_label, |t| egui::TextEdit::singleline(t));
            },
        );
        labeled(
            ui,
            "Weight",
            "Prominence of the event (schema: weight, 0–100). Higher = more likely to be a highlight.",
            |ui| {
                changed |= ui
                    .add(egui::DragValue::new(&mut ev.weight).range(0..=100).clamp_existing_to_range(false))
                    .changed();
            },
        );
        labeled(
            ui,
            "Summary",
            "One-line summary (schema: summary).",
            |ui| {
                changed |= super::edit_text(ui, &mut ev.summary, |t| egui::TextEdit::singleline(t));
            },
        );
        labeled(
            ui,
            "Narrative",
            "Full prose for this event (schema: narrative).",
            |ui| {
                changed |= super::edit_text(ui, &mut ev.narrative, |t| {
                    egui::TextEdit::multiline(t).desired_rows(3)
                });
            },
        );

        ui.label(RichText::new("Location").strong())
            .on_hover_text("Where this event is anchored (schema: anchor).");
        ui.monospace(anchor_label(&ev.anchor));

        ui.label(RichText::new("Factions involved").strong())
            .on_hover_text("Factions taking part (schema: factions). Click a chip to remove it.");
        if ev.factions.is_empty() {
            ui_kit::placeholder(ui, "none — add one below");
        }
        let mut remove_f: Option<usize> = None;
        ui.horizontal_wrapped(|ui| {
            for (fi, f) in ev.factions.iter().enumerate() {
                let chip = format!("{f} ×");
                if ui
                    .small_button(chip)
                    .on_hover_text("Remove this faction")
                    .clicked()
                {
                    remove_f = Some(fi);
                }
            }
        });
        if let Some(i) = remove_f {
            ev.factions.remove(i);
            changed = true;
        }
    });

    // Add-faction row (after the frame to avoid borrowing `state.sector` twice).
    let factions_snapshot: Vec<(FactionId, String)> = state
        .sector
        .factions
        .iter()
        .map(|f| (f.id.clone(), f.name.to_string()))
        .collect();
    let mut to_add: Option<FactionId> = None;
    ui.horizontal_wrapped(|ui| {
        ui.label("Add faction");
        ui_kit::combo("h4_add_fac", "(pick one)").show_ui(ui, |ui| {
            for (id, name) in &factions_snapshot {
                if ui
                    .selectable_label(false, format!("{name} ({id})"))
                    .clicked()
                {
                    to_add = Some(id.clone());
                }
            }
        });
    });
    if let Some(fid) = to_add {
        if !ev.factions.iter().any(|f| f == &fid) {
            ev.factions.push(fid);
            changed = true;
        }
    }

    // Consequences sub-editor.
    ui_kit::collapsing_section(ui, "hist_consequences", "Consequences", false, |ui| {
        if ev.consequences.is_empty() {
            ui_kit::placeholder(ui, "none yet — add a lasting effect of this event below");
        }
        let mut remove_c: Option<usize> = None;
        for (ci, c) in ev.consequences.iter_mut().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("[{ci}]")).monospace());
                changed |= super::edit_text(ui, &mut c.description, |t| {
                    egui::TextEdit::singleline(t).hint_text("what changed")
                });
                hint_label(
                    ui,
                    "Severity",
                    "How serious the consequence is (schema: severity, 0–100).",
                );
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut c.severity)
                            .range(0..=100)
                            .clamp_existing_to_range(false),
                    )
                    .changed();
                if ui
                    .button(RichText::new("🗑").color(palette::danger()))
                    .on_hover_text("Remove this consequence")
                    .clicked()
                {
                    remove_c = Some(ci);
                }
            });
        }
        if let Some(i) = remove_c {
            ev.consequences.remove(i);
            changed = true;
        }
        if ui
            .button("➕  Consequence")
            .on_hover_text("Add a lasting effect of this event")
            .clicked()
        {
            ev.consequences.push(HistoryConsequence {
                kind: HistoryConsequenceKind::RegionRecorded,
                description: String::new(),
                severity: 30,
                entity_id: None,
            });
            changed = true;
        }
    });

    if highlight {
        state.focus_entity(anchor_target(&ev.anchor));
    }
    if changed {
        ev.manual = true; // so it survives a regeneration
    }
    if delete || changed {
        run_event_edit(state, index, Some(before), (!delete).then_some(ev));
    }
}

/// Adds (`before` is none), changes or removes (`after` is none) one event of the chronicle.
fn run_event_edit(
    state: &mut BuilderState,
    index: usize,
    before: Option<Box<HistoryEvent>>,
    after: Option<Box<HistoryEvent>>,
) {
    if let Err(e) = state.run(BuilderCommand::EditEvent {
        index,
        before,
        after,
    }) {
        state.feedback.modal = Some(ModalKind::Message(format!("Chronicle edit failed: {e}")));
    }
}

// ── §H5 add-event wizard ────────────────────────────────────────────────────

fn show_add_event_wizard(ui: &mut Ui, state: &mut BuilderState) {
    ui_kit::collapsing_section(ui, "hist_add_event", "Add an event", false, |ui| {
        if state.history_panel.wizard.is_none() {
            ui_kit::placeholder(
                ui,
                "Write your own chronicle event — pick where and what, then commit.",
            );
            if ui
                .button("➕  New event…")
                .on_hover_text("Open the guided event builder")
                .clicked()
            {
                state.history_panel.wizard = Some(HistoryWizardState::default());
            }
            return;
        }
        let sector = &state.sector;
        let mut close = false;
        let mut commit = false;
        {
            let w = state.history_panel.wizard.as_mut().unwrap();
            forget_what_is_gone(w, sector);
            ui.horizontal_wrapped(|ui| {
                hint_label(
                    ui,
                    "Happens to",
                    "What the event is anchored to — the whole sector, a system, world, route, or region.",
                );
                ui_kit::combo("h5_anchor_kind", w.anchor_kind.label()).show_ui(ui, |ui| {
                    for k in HistoryAnchorKind::ALL {
                        ui.selectable_value(&mut w.anchor_kind, *k, k.label());
                    }
                });
            });
            ui.horizontal_wrapped(|ui| {
                hint_label(ui, "Event type", "What kind of event this is.");
                ui_kit::combo("h5_event_kind", kind_label(w.kind)).show_ui(ui, |ui| {
                    for k in EVENT_KINDS {
                        ui.selectable_value(&mut w.kind, *k, kind_label(*k))
                            .on_hover_text(format!("key: {}", k.as_slug()));
                    }
                });
            });

            match w.anchor_kind {
                HistoryAnchorKind::Sector => {}
                HistoryAnchorKind::System => {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("System");
                        let cur = w
                            .anchor_system
                            .as_ref()
                            .map(|id| id.to_string())
                            .unwrap_or_else(|| "(pick)".into());
                        ui_kit::combo("h5_sys", cur).show_ui(ui, |ui| {
                            for s in &sector.systems {
                                if ui
                                    .selectable_label(
                                        w.anchor_system.as_ref() == Some(&s.id),
                                        format!("{} ({})", s.name, s.id),
                                    )
                                    .clicked()
                                {
                                    w.anchor_system = Some(s.id.clone());
                                }
                            }
                        });
                    });
                }
                HistoryAnchorKind::World => {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("World");
                        let cur = w
                            .anchor_world
                            .as_ref()
                            .map(|id| id.to_string())
                            .unwrap_or_else(|| "(pick)".into());
                        ui_kit::combo("h5_wld", cur).show_ui(ui, |ui| {
                            for s in &sector.systems {
                                for world in &s.worlds {
                                    if ui
                                        .selectable_label(
                                            w.anchor_world.as_ref() == Some(&world.id),
                                            format!("{} ({}, in {})", world.name, world.id, s.id),
                                        )
                                        .clicked()
                                    {
                                        w.anchor_world = Some(world.id.clone());
                                        w.anchor_system = Some(s.id.clone());
                                    }
                                }
                            }
                        });
                    });
                }
                HistoryAnchorKind::Route => {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Route");
                        let cur = w
                            .anchor_route
                            .as_ref()
                            .map(|id| id.to_string())
                            .unwrap_or_else(|| "(pick)".into());
                        ui_kit::combo("h5_route", cur).show_ui(ui, |ui| {
                            for r in &sector.routes {
                                if ui
                                    .selectable_label(
                                        w.anchor_route.as_ref() == Some(&r.id),
                                        format!(
                                            "{} ↔ {}  ({})",
                                            r.from_system_id, r.to_system_id, r.id
                                        ),
                                    )
                                    .clicked()
                                {
                                    w.anchor_route = Some(r.id.clone());
                                }
                            }
                        });
                    });
                }
                HistoryAnchorKind::Region => {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Region");
                        let cur = w.anchor_region.clone().unwrap_or_else(|| "(pick)".into());
                        ui_kit::combo("h5_region", cur).show_ui(ui, |ui| {
                            for r in sector.regions.iter() {
                                if ui
                                    .selectable_label(
                                        w.anchor_region.as_ref() == Some(&r.id),
                                        format!("{} ({})", r.name, r.id),
                                    )
                                    .clicked()
                                {
                                    w.anchor_region = Some(r.id.clone());
                                }
                            }
                        });
                    });
                }
            }

            ui.label(RichText::new("Factions involved").strong())
                .on_hover_text("Click to add or remove a faction as a participant.");
            ui.horizontal_wrapped(|ui| {
                if sector.factions.is_empty() {
                    ui_kit::placeholder(ui, "no suggestions here — add one below");
                }
                for faction in &sector.factions {
                    let fid = &faction.id;
                    let active = w.selected_factions.contains(fid);
                    let label = if active {
                        format!("✔ {fid}")
                    } else {
                        format!("+ {fid}")
                    };
                    if ui.small_button(label).clicked() {
                        if active {
                            w.selected_factions.remove(fid);
                        } else {
                            w.selected_factions.insert(fid.clone());
                        }
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Add another");
                ui_kit::combo("h5_add_fac", "(pick one)").show_ui(ui, |ui| {
                    for f in &sector.factions {
                        if ui
                            .selectable_label(
                                w.selected_factions.contains(&f.id),
                                format!("{} ({})", f.name, f.id),
                            )
                            .clicked()
                        {
                            w.selected_factions.insert(f.id.clone());
                        }
                    }
                });
            });

            ui.horizontal_wrapped(|ui| {
                hint_label(
                    ui,
                    "Date",
                    "Optional. Imperial dating — millennium then fraction, e.g. M40.500. Left blank, a default is used.",
                );
                ui.add(
                    egui::TextEdit::singleline(&mut w.date)
                        .desired_width(120.0)
                        .hint_text("M40.500"),
                );
            });

            let preview = preview_narrative(w, sector);
            ui.label(RichText::new("Narrative").strong()).on_hover_text(
                "Optional prose. Leave blank to use the auto-generated preview below.",
            );
            ui.add(
                egui::TextEdit::multiline(&mut w.narrative)
                    .desired_rows(3)
                    .hint_text(preview.clone()),
            );
            if !preview.is_empty() {
                ui.colored_label(palette::chrome_text_dim(), format!("preview: {preview}"));
            }

            ui.horizontal_wrapped(|ui| {
                let ready = wizard_anchor_ready(w);
                if ui
                    .add_enabled(ready, egui::Button::new("✔  Add event"))
                    .on_hover_text("Add this event to the chronicle")
                    .clicked()
                {
                    commit = true;
                }
                if ui
                    .button("Cancel")
                    .on_hover_text("Discard this draft and close the builder")
                    .clicked()
                {
                    close = true;
                }
            });
        }

        if commit {
            if let Some(w) = state.history_panel.wizard.take() {
                let ev = build_manual_event(&w, &state.sector);
                let events = &state.sector.chronicle.events;
                let index = events.partition_point(|e| (&e.date, &e.id) < (&ev.date, &ev.id));
                run_event_edit(state, index, None, Some(Box::new(ev)));
            }
        } else if close {
            state.history_panel.wizard = None;
        }
    });
}

/// Something can be deleted while the user writes an event about it.
fn forget_what_is_gone(w: &mut HistoryWizardState, sector: &GeneratedSector) {
    let no_route = |id: &mut RouteId| sector.routes.iter().all(|r| r.id != *id);
    let no_region = |id: &mut String| sector.regions.iter().all(|r| r.id != *id);
    w.anchor_system
        .take_if(|id| sector.get_system(id).is_none());
    w.anchor_world.take_if(|id| sector.get_world(id).is_none());
    w.anchor_route.take_if(no_route);
    w.anchor_region.take_if(no_region);
    w.selected_factions
        .retain(|id| sector.factions.iter().any(|f| f.id == *id));
}

fn wizard_anchor_ready(w: &HistoryWizardState) -> bool {
    match w.anchor_kind {
        HistoryAnchorKind::Sector => true,
        HistoryAnchorKind::System => w.anchor_system.is_some(),
        HistoryAnchorKind::World => w.anchor_world.is_some() && w.anchor_system.is_some(),
        HistoryAnchorKind::Route => w.anchor_route.is_some(),
        HistoryAnchorKind::Region => w.anchor_region.is_some(),
    }
}

fn build_manual_event(w: &HistoryWizardState, sector: &GeneratedSector) -> HistoryEvent {
    let anchor = wizard_anchor(w, sector);
    let narrative = if w.narrative.trim().is_empty() {
        preview_narrative(w, sector)
    } else {
        w.narrative.clone()
    };
    let date = if w.date.trim().is_empty() {
        "M40.500".to_string()
    } else {
        w.date.clone()
    };
    let name = format!(
        "evt-manual-{}-{:x}",
        kind_slug(w.kind),
        hash_str(&narrative)
    );
    let mut id = name.clone();
    let mut n = 2;
    while sector.chronicle.events.iter().any(|e| e.id == id) {
        id = format!("{name}-{n}");
        n += 1;
    }
    let mut entities = entities_from_anchor(&anchor);
    for f in &w.selected_factions {
        entities.push(HistoryEntityRef {
            kind: HistoryEntityKind::Faction,
            id: f.to_string(),
            role: Some("participant".into()),
        });
    }
    HistoryEvent {
        id,
        date,
        era_id: String::new(),
        era_label: String::new(),
        relative_year: 0,
        anchor,
        kind: w.kind,
        summary: narrative.clone(),
        narrative,
        factions: w.selected_factions.iter().cloned().collect(),
        entities,
        consequences: Vec::new(),
        weight: 50,
        manual: true,
    }
}

fn wizard_anchor(w: &HistoryWizardState, sector: &GeneratedSector) -> HistoryAnchor {
    match w.anchor_kind {
        HistoryAnchorKind::Sector => HistoryAnchor::Sector,
        HistoryAnchorKind::System => HistoryAnchor::System {
            system_id: w.anchor_system.clone().unwrap(),
        },
        HistoryAnchorKind::World => HistoryAnchor::World {
            system_id: w.anchor_system.clone().unwrap(),
            world_id: w.anchor_world.clone().unwrap(),
        },
        HistoryAnchorKind::Route => {
            let rid = w.anchor_route.clone().unwrap();
            let route = sector.routes.iter().find(|r| r.id == rid);
            let (from, to) = route
                .map(|r| (r.from_system_id.clone(), r.to_system_id.clone()))
                .unwrap_or_default();
            HistoryAnchor::Route {
                route_id: rid,
                from_system_id: from,
                to_system_id: to,
            }
        }
        HistoryAnchorKind::Region => HistoryAnchor::Region {
            region_id: w.anchor_region.clone().unwrap(),
        },
    }
}

fn entities_from_anchor(anchor: &HistoryAnchor) -> Vec<HistoryEntityRef> {
    match anchor {
        HistoryAnchor::Sector => vec![HistoryEntityRef {
            kind: HistoryEntityKind::Sector,
            id: "sector".into(),
            role: Some("anchor".into()),
        }],
        HistoryAnchor::System { system_id } => vec![HistoryEntityRef {
            kind: HistoryEntityKind::System,
            id: system_id.to_string(),
            role: Some("anchor".into()),
        }],
        HistoryAnchor::World {
            system_id,
            world_id,
        } => vec![
            HistoryEntityRef {
                kind: HistoryEntityKind::System,
                id: system_id.to_string(),
                role: Some("parent_system".into()),
            },
            HistoryEntityRef {
                kind: HistoryEntityKind::World,
                id: world_id.to_string(),
                role: Some("anchor".into()),
            },
        ],
        HistoryAnchor::Route { route_id, .. } => vec![HistoryEntityRef {
            kind: HistoryEntityKind::Route,
            id: route_id.to_string(),
            role: Some("anchor".into()),
        }],
        HistoryAnchor::Subsector { subsector_id } => vec![HistoryEntityRef {
            kind: HistoryEntityKind::Subsector,
            id: subsector_id.clone(),
            role: Some("anchor".into()),
        }],
        HistoryAnchor::Region { region_id } => vec![HistoryEntityRef {
            kind: HistoryEntityKind::Region,
            id: region_id.clone(),
            role: Some("anchor".into()),
        }],
        _ => vec![],
    }
}

fn preview_narrative(w: &HistoryWizardState, sector: &GeneratedSector) -> String {
    let anchor_name = match w.anchor_kind {
        HistoryAnchorKind::Sector => "the sector".to_string(),
        HistoryAnchorKind::System => w
            .anchor_system
            .as_ref()
            .and_then(|id| sector.get_system(id))
            .map(|s| s.name.to_string())
            .unwrap_or_else(|| "an unnamed system".into()),
        HistoryAnchorKind::World => w
            .anchor_world
            .as_ref()
            .and_then(|id| sector.get_world(id))
            .map(|w| w.name.to_string())
            .unwrap_or_else(|| "an unnamed world".into()),
        HistoryAnchorKind::Route => w
            .anchor_route
            .as_ref()
            .and_then(|id| sector.routes.iter().find(|r| r.id == *id))
            .map(|r| format!("{} ↔ {}", r.from_system_id, r.to_system_id))
            .unwrap_or_else(|| "an unnamed lane".into()),
        HistoryAnchorKind::Region => w
            .anchor_region
            .as_ref()
            .and_then(|id| sector.regions.iter().find(|r| r.id == *id))
            .map(|r| r.name.clone())
            .unwrap_or_else(|| "an unnamed region".into()),
    };
    let factions: Vec<String> = w.selected_factions.iter().map(|f| f.to_string()).collect();
    let actors = if factions.is_empty() {
        "Local authorities".to_string()
    } else {
        factions.join(" and ")
    };
    format!(
        "{actors} entered the chronicle around {anchor_name} as a {} event.",
        kind_label(w.kind).to_lowercase()
    )
}

// ── §H7 timeline ────────────────────────────────────────────────────────────

fn show_timeline(ui: &mut Ui, state: &mut BuilderState) {
    ui_kit::collapsing_section(ui, "hist_timeline", "Timeline", true, |ui| {
        if state.sector.chronicle.events.is_empty() {
            ui_kit::placeholder(
                ui,
                "Nothing on the timeline yet — regenerate the chronicle or add an event above.",
            );
            return;
        }
        let events = &state.sector.chronicle.events;
        let row_h = ui.spacing().interact_size.y + ui.text_style_height(&egui::TextStyle::Body);
        let mut target = None;
        egui::ScrollArea::vertical()
            .id_salt("h7_timeline_scroll")
            .max_height(280.0)
            .min_scrolled_height(280.0)
            .show_rows(ui, row_h, events.len(), |ui, shown| {
                for ev in &events[shown] {
                    let mut open = false;
                    let show = list_row(
                        ui,
                        row_h,
                        |ui| {
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&ev.date).monospace().strong());
                                    ui.label(kind_label(ev.kind));
                                    let place = format!("({})", anchor_label(&ev.anchor));
                                    ui.colored_label(palette::chrome_text_dim(), place);
                                });
                                open = sectorforge_gui_core::entity_link(ui, &ev.narrative, false)
                                    .on_hover_text(format!(
                                        "{}

Open this event",
                                        ev.narrative
                                    ))
                                    .clicked();
                            });
                        },
                        |ui| {
                            ui.small_button("◎")
                                .on_hover_text("Show this event's location on the map")
                                .clicked()
                        },
                    );
                    if open {
                        target = Some(EntityRef::HistoryEvent(ev.id.clone()));
                    } else if show {
                        target = Some(anchor_target(&ev.anchor));
                    }
                }
                ui_kit::follow_focus(ui);
            });
        if let Some(target) = target {
            state.focus_entity(target);
        }
    });
}

/// A row of a long list: always `height` high, `end` at the right edge, `text` cut off before it.
fn list_row<R>(
    ui: &mut Ui,
    height: f32,
    text: impl FnOnce(&mut Ui),
    end: impl FnOnce(&mut Ui) -> R,
) -> R {
    let size = egui::vec2(ui.available_width(), height);
    ui.allocate_ui(size, |ui| {
        ui.set_min_height(height);
        card::text_and_end(ui, text, end)
    })
    .inner
}

// ── focus / highlight ───────────────────────────────────────────────────────

fn anchor_target(anchor: &HistoryAnchor) -> EntityRef {
    match anchor.clone() {
        HistoryAnchor::System { system_id } => EntityRef::System(system_id),
        HistoryAnchor::World {
            system_id,
            world_id,
        } => EntityRef::World {
            system: system_id,
            world: world_id,
        },
        HistoryAnchor::Route { route_id, .. } => EntityRef::Route(route_id),
        HistoryAnchor::Subsector { subsector_id } => EntityRef::Subsector(subsector_id),
        HistoryAnchor::Region { region_id } => EntityRef::Region(region_id),
        _ => EntityRef::Tab(BuilderTab::Map),
    }
}

// ── shared helpers ──────────────────────────────────────────────────────────

fn ensure_history_catalog_if_needed(state: &mut BuilderState) {
    if state.data_catalogs.history.is_none() {
        state.data_catalogs.history = Some(sectorforge::history::HistoryConfig::default());
    }
}

fn on_catalog_edited(state: &mut BuilderState) {
    // Audit finding #8: arm the coalescing session so the history-config edit
    // itself is undoable. The chronicle below follows it, also at an undo.
    state.note_catalog_edit();
    state.mark_catalog_dirty(|i| &mut i.history, DEFAULT_HISTORY_PATH);
    state.mark_validation_dirty();
    if state.history_panel.auto_recompute {
        state.recompute_chronicle();
    }
}

// §R4: `on_chronicle_mutated` (dirty + mark_validation_dirty + trigger_auto_save)
// was removed — every chronicle edit now goes through
// `BuilderCommand::EditChronicle`, and `BuilderState::run` performs that exact
// bookkeeping (plus index rebuild, derivation invalidation, invariant check,
// and undo-log push). The "Regenerate chronicle" path uses
// `recompute_chronicle`, a derivation, and is intentionally not a field edit.

pub(crate) fn kind_label(k: EventKind) -> &'static str {
    match k {
        EventKind::Foundation => "Foundation",
        EventKind::Discovery => "Discovery",
        EventKind::Annexation => "Annexation",
        EventKind::ImperialMandateGranted => "Imperial mandate granted",
        EventKind::Consecration => "Consecration",
        EventKind::CommercialCharter => "Commercial charter",
        EventKind::DynasticClaim => "Dynastic claim",
        EventKind::Secession => "Secession",
        EventKind::Uprising => "Uprising",
        EventKind::Reconquest => "Reconquest",
        EventKind::Purge => "Purge",
        EventKind::CultExposed => "Cult exposed",
        EventKind::NecronAwakening => "Necron awakening",
        EventKind::TyranidContact => "Tyranid contact",
        EventKind::OrkWaaagh => "Ork Waaagh",
        EventKind::QuarantineDeclared => "Quarantine declared",
        EventKind::Blockade => "Blockade",
        EventKind::WarpStormSurge => "Warp storm surge",
        EventKind::TauContact => "Tau contact",
        EventKind::AeldariActivity => "Aeldari activity",
        EventKind::ChaosIncursion => "Chaos incursion",
        _ => "UNKNOWN",
    }
}

/// Parses a loosely-formatted system-state string (any case, punctuation
/// stripped) back into a [`SystemState`] by comparing against each
/// candidate's canonical slug — every `SYSTEM_STATES` slug is already a
/// single lowercase word, so normalizing the input the same way is enough
/// for an exact match.
fn parse_system_state(s: &str) -> Option<SystemState> {
    let key: String = s
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect();
    super::SYSTEM_STATES
        .iter()
        .find(|s| s.as_slug() == key)
        .copied()
}

fn anchor_label(a: &HistoryAnchor) -> String {
    match a {
        HistoryAnchor::Sector => "sector".into(),
        HistoryAnchor::System { system_id } => format!("system:{system_id}"),
        HistoryAnchor::World { world_id, .. } => format!("world:{world_id}"),
        HistoryAnchor::Route { route_id, .. } => format!("route:{route_id}"),
        HistoryAnchor::Subsector { subsector_id } => format!("subsector:{subsector_id}"),
        HistoryAnchor::Region { region_id } => format!("region:{region_id}"),
        _ => "unknown".into(),
    }
}

fn hash_str(s: &str) -> u64 {
    let seed = sectorforge::rng::derive_stage_seed("", "chronicle", s);
    u64::from_le_bytes(seed[..8].try_into().expect("blake3 returns 32 bytes"))
}

// ── §H8 helpers (consumed by panels/world.rs) ───────────────────────────────

/// §H8: collect every chronicle event anchored at (system, world). Returns a
/// stable date-sorted slice for the caller to render inside the WORLD
/// inspector.
pub(crate) fn world_chronicle_events<'a>(
    state: &'a BuilderState,
    sys_id: &SystemId,
    world_id: &WorldId,
) -> Vec<&'a HistoryEvent> {
    let mut events: Vec<&HistoryEvent> = state
        .sector
        .chronicle
        .events
        .iter()
        .filter(|e| match &e.anchor {
            HistoryAnchor::World {
                system_id,
                world_id: wid,
            } => system_id == sys_id && wid == world_id,
            _ => false,
        })
        .collect();
    events.sort_by(|a, b| a.date.cmp(&b.date).then_with(|| a.id.cmp(&b.id)));
    events
}

#[cfg(test)]
mod tests {
    use super::*;
    use sectorforge::sector_model::HexCoord;

    fn seed_state() -> BuilderState {
        let mut state = BuilderState::new_blank("h-test", "H", "seed", 8, 8);
        state.sector = GeneratedSector::empty("h-test", "H", "seed", 8, 8).into();
        let sid = state
            .sector
            .add_system(HexCoord { q: 0, r: 0 }, "Alpha")
            .unwrap();
        let _ = state.sector.add_world_to_system(&sid, "Alpha I").unwrap();
        state
    }

    #[test]
    fn recompute_chronicle_preserves_manual_event() {
        let mut state = seed_state();
        let manual = HistoryEvent {
            id: "evt-manual-test".into(),
            date: "M40.500".into(),
            era_id: String::new(),
            era_label: "Custom".into(),
            relative_year: 0,
            anchor: HistoryAnchor::Sector,
            kind: EventKind::Foundation,
            summary: "manual".into(),
            narrative: "manual".into(),
            factions: Vec::new(),
            entities: Vec::new(),
            consequences: Vec::new(),
            weight: 70,
            manual: true,
        };
        state.sector.chronicle.events.push(manual);
        state.recompute_chronicle();
        assert!(state
            .sector
            .chronicle
            .events
            .iter()
            .any(|e| e.id == "evt-manual-test" && e.manual));
    }

    #[test]
    fn wizard_anchor_ready_world_requires_both_ids() {
        let mut w = HistoryWizardState {
            anchor_kind: HistoryAnchorKind::World,
            ..Default::default()
        };
        assert!(!wizard_anchor_ready(&w));
        w.anchor_world = Some(WorldId::from("wrld-0001-1"));
        w.anchor_system = Some(SystemId::from("sys-0001"));
        assert!(wizard_anchor_ready(&w));
    }

    #[test]
    fn an_event_about_something_deleted_is_not_ready() {
        let mut state = seed_state();
        let system = &state.sector.systems[0];
        let mut w = HistoryWizardState {
            anchor_kind: HistoryAnchorKind::World,
            anchor_system: Some(system.id.clone()),
            anchor_world: Some(system.worlds[0].id.clone()),
            selected_factions: [FactionId::new("gone")].into(),
            ..Default::default()
        };
        forget_what_is_gone(&mut w, &state.sector);
        assert!(wizard_anchor_ready(&w) && w.selected_factions.is_empty());
        state.sector.systems.clear();
        forget_what_is_gone(&mut w, &state.sector);
        assert!(!wizard_anchor_ready(&w));
    }

    #[test]
    fn prefer_event_slug_round_trips_through_engine_parser() {
        // `EVENT_KINDS` lists every `EventKind`. The §H3 editor writes
        // `kind_slug`; generation and the reload both parse it with
        // `event_kind_from_str`. The hover's `as_slug()` key must parse too.
        for &k in EVENT_KINDS {
            assert_eq!(event_kind_from_str(kind_slug(k)), Some(k), "{k:?}");
            assert_eq!(event_kind_from_str(k.as_slug()), Some(k), "{k:?}");
        }
    }

    #[test]
    fn build_manual_event_pins_manual_flag() {
        let w = HistoryWizardState {
            anchor_kind: HistoryAnchorKind::Sector,
            kind: EventKind::Discovery,
            narrative: "test narrative".into(),
            ..HistoryWizardState::default()
        };
        let ev = build_manual_event(&w, &seed_state().sector);
        assert!(ev.manual);
        assert_eq!(ev.kind, EventKind::Discovery);
        assert!(ev.id.starts_with("evt-manual-"));
    }

    #[test]
    fn world_chronicle_events_filters_to_anchor() {
        let mut state = seed_state();
        let sid = state.sector.systems[0].id.clone();
        let wid = state.sector.systems[0].worlds[0].id.clone();
        state.sector.chronicle.events.push(HistoryEvent {
            id: "evt-w".into(),
            date: "M40.100".into(),
            era_id: String::new(),
            era_label: String::new(),
            relative_year: 0,
            anchor: HistoryAnchor::World {
                system_id: sid.clone(),
                world_id: wid.clone(),
            },
            kind: EventKind::Foundation,
            summary: "w".into(),
            narrative: "w".into(),
            factions: Vec::new(),
            entities: Vec::new(),
            consequences: Vec::new(),
            weight: 30,
            manual: true,
        });
        state.sector.chronicle.events.push(HistoryEvent {
            id: "evt-s".into(),
            date: "M40.200".into(),
            era_id: String::new(),
            era_label: String::new(),
            relative_year: 0,
            anchor: HistoryAnchor::Sector,
            kind: EventKind::Discovery,
            summary: "s".into(),
            narrative: "s".into(),
            factions: Vec::new(),
            entities: Vec::new(),
            consequences: Vec::new(),
            weight: 30,
            manual: true,
        });
        let evs = world_chronicle_events(&state, &sid, &wid);
        assert_eq!(evs.len(), 1);
        assert_eq!(evs[0].id, "evt-w");
    }
}

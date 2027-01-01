use egui::{RichText, ScrollArea, TopBottomPanel};

use super::{dashboard, palette, App, View};
use crate::editor::ui_helpers::{field_height, rows_in_view};
use crate::system_view::SystemSelection;
use crate::ui_kit::follow_focus;

impl App {
    pub(super) fn draw_dashboard_layout(&mut self, ctx: &egui::Context) {
        let Some(sector) = super::require_sector(self, ctx) else {
            return;
        };
        TopBottomPanel::top("dashboard_toolbar")
            .frame(
                egui::Frame::none()
                    .fill(palette::chrome_panel())
                    .inner_margin(6.0),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(RichText::new("RECOMPUTE"))
                        .on_hover_text("re-run analytics on the current sector")
                        .clicked()
                    {
                        self.dashboard.invalidate();
                    }
                    ui.label(
                        RichText::new("figures about the current sector")
                            .color(palette::chrome_text_dim()),
                    );
                });
            });
        super::page(ctx, |ui| {
            ScrollArea::vertical().show(ui, |ui| {
                dashboard::show(
                    ui,
                    &sector,
                    self.sector_map_cache.as_ref(),
                    &mut self.dashboard,
                );
            });
        });
    }

    pub(super) fn draw_history_layout(&mut self, ctx: &egui::Context) {
        let Some(sector) = super::require_sector(self, ctx) else {
            return;
        };

        TopBottomPanel::top("history_toolbar")
            .frame(
                egui::Frame::none()
                    .fill(palette::chrome_panel())
                    .inner_margin(6.0),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("SECTOR HISTORY")
                            .color(palette::chrome_text())
                            .strong(),
                    );
                    ui.label(
                        RichText::new("events of this sector by date")
                            .color(palette::chrome_text_dim()),
                    );
                    ui.separator();
                    ui.label(
                        RichText::new(format!("{} EVENTS", sector.chronicle.events.len()))
                            .color(palette::chrome_text_dim()),
                    );
                });
            });

        super::page(ctx, |ui| {
            let events = &sector.chronicle.events;
            let area = |name: &str| ScrollArea::vertical().id_salt(name).auto_shrink([false; 2]);
            ui.columns(2, |columns| {
                columns[0].vertical(|ui| {
                    ui.label(
                        RichText::new("TIMELINE")
                            .color(palette::chrome_text())
                            .strong(),
                    );
                    ui.add_space(6.0);
                    if events.is_empty() {
                        ui.label(
                            RichText::new("no chronicle events embedded in this sector")
                                .color(palette::chrome_text_dim()),
                        );
                    }
                    area("timeline").show(ui, |ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                        let selected = self.history_selected_event.clone();
                        rows_in_view(ui, "events", field_height(ui), events.len(), |ui, i| {
                            let e = &events[i];
                            let is_selected = selected.as_deref() == Some(e.id.as_str());
                            let kind = super::words(e.kind);
                            let label = format!("{}  {kind}  {}", e.date, e.summary);
                            if ui
                                .selectable_label(is_selected, RichText::new(label))
                                .on_hover_text(&e.summary)
                                .clicked()
                            {
                                self.history_selected_event = Some(e.id.as_str().into());
                            }
                        });
                        follow_focus(ui);
                    });
                });

                columns[1].vertical(|ui| {
                    area("detail").show(ui, |ui| {
                        let active = self
                            .history_selected_event
                            .as_ref()
                            .and_then(|id| {
                                sector
                                    .chronicle
                                    .events
                                    .iter()
                                    .find(|e| e.id.as_str() == id.as_ref())
                            })
                            .or_else(|| sector.chronicle.events.first());
                        if let Some(e) = active {
                            ui.label(
                                RichText::new("EVENT DETAIL")
                                    .color(palette::chrome_text())
                                    .strong(),
                            );
                            ui.label(RichText::new(&e.id).color(palette::chrome_text_dim()));
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(format!(
                                    "{} · {} · {}",
                                    e.date,
                                    e.era_label,
                                    super::words(e.kind)
                                ))
                                .color(palette::chrome_text()),
                            );
                            ui.label(RichText::new(&e.narrative).color(palette::chrome_text()));
                            if !e.entities.is_empty() {
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new("REFS")
                                        .color(palette::chrome_text_dim())
                                        .strong(),
                                );
                                for ent in &e.entities {
                                    let role = ent.role.as_deref().unwrap_or("");
                                    ui.label(
                                        RichText::new(format!(
                                            "{}  {}  {}",
                                            ent.kind,
                                            ent.id,
                                            super::words(role)
                                        ))
                                        .color(palette::chrome_text_dim()),
                                    );
                                }
                            }
                            if !e.consequences.is_empty() {
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new("CONSEQUENCES")
                                        .color(palette::chrome_text_dim())
                                        .strong(),
                                );
                                for c in &e.consequences {
                                    ui.label(
                                        RichText::new(format!(
                                            "{}  severity {}  {}",
                                            super::words(&c.kind),
                                            c.severity,
                                            c.description
                                        ))
                                        .color(palette::chrome_text_dim()),
                                    );
                                }
                            }
                            if let Some(sys_id) = first_system_from_event(e) {
                                ui.add_space(8.0);
                                if ui.button(RichText::new("OPEN FIRST SYSTEM")).clicked() {
                                    self.view = View::System {
                                        system_id: sys_id,
                                        selection: SystemSelection::None,
                                    };
                                }
                            }
                        }

                        ui.add_space(18.0);
                        ui.separator();
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("SNAPSHOTS / VERSIONING")
                                .color(palette::chrome_text())
                                .strong(),
                        );
                        if ui.button(RichText::new("+ CREATE SNAPSHOT")).clicked() {
                            let name = format!("Snapshot {}", self.history_snapshots.len() + 1);
                            self.history_snapshots.push((name, sector.as_ref().clone()));
                        }
                        ui.add_space(8.0);
                        let mut revert_idx: Option<usize> = None;
                        // VAPP-5: snapshot names are user-editable (was a read-only auto-generated label).
                        // Nothing keys off the name — revert uses the index — so in-place rename is safe.
                        for (i, (name, _)) in self.history_snapshots.iter_mut().enumerate() {
                            ui.horizontal(|ui| {
                                ui.text_edit_singleline(name);
                                if ui.button("REVERT").clicked() {
                                    revert_idx = Some(i);
                                }
                            });
                        }
                        if let Some(i) = revert_idx {
                            self.revert_to_snapshot(i);
                        }
                        follow_focus(ui);
                    });
                });
            });
        });
    }
}

fn first_system_from_event(
    event: &sectorforge::history::HistoryEvent,
) -> Option<sectorforge::ids::SystemId> {
    let mut systems = Vec::new();
    match &event.anchor {
        sectorforge::history::HistoryAnchor::System { system_id } => {
            systems.push(system_id.clone());
        }
        sectorforge::history::HistoryAnchor::World { system_id, .. } => {
            systems.push(system_id.clone());
        }
        sectorforge::history::HistoryAnchor::Route {
            from_system_id,
            to_system_id,
            ..
        } => {
            systems.push(from_system_id.clone());
            systems.push(to_system_id.clone());
        }
        _ => {}
    }
    for ent in &event.entities {
        if ent.kind == sectorforge::history::HistoryEntityKind::System {
            systems.push(sectorforge::ids::SystemId::new(ent.id.clone()));
        }
    }
    systems.into_iter().min()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::draw;
    use sectorforge::history::HistoryEvent;

    /// The largest sectors have tens of thousands of events.
    #[test]
    fn a_long_history_lays_out_only_what_is_in_view() {
        let event = serde_json::json!({
            "id": "e", "date": "M34.000", "anchor": { "scope": "sector" }, "kind": "foundation",
            "summary": "A long story. ".repeat(50), "narrative": "", "factions": [], "weight": 1,
        });
        let event: HistoryEvent = serde_json::from_value(event).unwrap();
        let mut sector = sectorforge::sector_model::empty_sector("t", "T", "s", 8, 8);
        sector.chronicle.events = vec![event; 2000];
        for (i, event) in sector.chronicle.events.iter_mut().enumerate() {
            event.date = format!("M34.{i:04}");
        }
        let mut app = App::new(sector);
        let (texts, widgets) = draw([1366.0, 650.0], |ctx| app.draw_history_layout(ctx));
        assert!(widgets < 200, "{widgets}");
        let in_view = |text: &str| texts.iter().any(|t| t.galley.text().starts_with(text));
        assert!(in_view("M34.0000") && !in_view("M34.0100"));
        assert!(in_view("+ CREATE SNAPSHOT"));
    }
}

use std::sync::Arc;

use camino::Utf8Path;
use egui::{RichText, ScrollArea, SidePanel};

use crate::segmentum_view::SegmentumAction;
use crate::system_view::SystemSelection;

use super::{palette, App, View};

impl App {
    pub(super) fn draw_segmentum_layout(&mut self, ctx: &egui::Context) {
        let Some(bundle) = self.segmentum.clone() else {
            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(palette::chrome_bg()))
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new("no segmentum loaded").color(palette::chrome_text_dim()),
                    );
                });
            return;
        };

        let mut action = None;
        SidePanel::right("segmentum_info")
            .resizable(true)
            .default_width(380.0)
            .min_width(300.0)
            .frame(
                egui::Frame::none()
                    .fill(palette::chrome_panel())
                    .inner_margin(14.0),
            )
            .show(ctx, |ui| {
                ScrollArea::vertical().show(ui, |ui| {
                    let next = crate::segmentum_view::show_side_panel(
                        ui,
                        &bundle,
                        self.segmentum_active_child.as_deref(),
                        &mut self.segmentum_selected_link,
                        self.route_view_mode,
                    );
                    if action.is_none() {
                        action = next;
                    }
                });
            });

        super::page(ctx, |ui| {
            ScrollArea::both().auto_shrink([false; 2]).show(ui, |ui| {
                let next = crate::segmentum_view::show_overview(
                    ui,
                    &bundle,
                    self.segmentum_active_child.as_deref(),
                    &mut self.segmentum_selected_link,
                    self.route_view_mode,
                );
                if action.is_none() {
                    action = next;
                }
            });
        });

        if let Some(action) = action {
            self.handle_segmentum_action(action);
        }
    }

    pub(super) fn set_active_segmentum_child(&mut self, child_id: &str) -> bool {
        let Some(bundle) = self.segmentum.clone() else {
            return false;
        };
        let Some(child) = bundle.child(child_id) else {
            self.export_status = format!("segmentum child '{}' not found", child_id);
            return false;
        };
        self.segmentum_active_child = Some(child_id.into());
        self.set_loaded_sector(
            child.sector.clone(),
            Some(child.sector_path.as_str().to_string()),
        );
        true
    }

    /// Called after a save, so that a child opens again as it was saved.
    pub(super) fn update_segmentum_child(&mut self) {
        let Some(bundle) = &mut self.segmentum else {
            return;
        };
        if let (Some(sector), Some(path)) = (&self.editor.sector, &self.editor.loaded_from) {
            Arc::make_mut(bundle).child_saved(Utf8Path::new(path), sector);
        }
    }

    pub(super) fn handle_segmentum_action(&mut self, action: SegmentumAction) {
        match action {
            SegmentumAction::OpenChild(child_id) => {
                if self.set_active_segmentum_child(&child_id) {
                    self.view = View::Sector;
                }
            }
            SegmentumAction::OpenSystem {
                child_id,
                system_id,
            } => {
                if self.set_active_segmentum_child(&child_id) {
                    self.sector_selected = Some(system_id.clone());
                    self.sector_selected_route = None;
                    self.view = View::System {
                        system_id,
                        selection: SystemSelection::None,
                    };
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::segmentum_view::load_segmentum_bundle;
    use sectorforge::sector_model::{empty_sector, HexCoord, SystemKind};
    use serde_json::json;

    #[test]
    fn a_child_opens_as_it_was_saved_last() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = Utf8Path::from_path(tmp.path()).unwrap();
        let child = |id: &str| {
            let folder = dir.join("children").join(id);
            std::fs::create_dir_all(&folder).unwrap();
            let sector = empty_sector(id, id, "s", 8, 8);
            sectorforge::write_sector_json(folder.join("sector.json"), &sector).unwrap();
            json!({
                "id": id, "project": id, "column": 0, "row": 0, "title": id, "sector_id": id,
                "seed": "s", "sector_digest": "", "width": 8, "height": 8,
                "system_count": 9, "world_count": 9, "route_count": 9,
            })
        };
        let segmentum = json!({
            "id": "seg", "title": "Seg", "stitch_seed": "s", "columns": 2, "rows": 1,
            "faction_mode": "shared", "generator_name": "", "generator_version": "",
            "children": [child("a"), child("b")], "inter_sector_links": [],
            "manifest": {
                "segmentum_id": "seg", "generator_name": "", "generator_version": "",
                "stitch_seed": "s", "stitch_seed_hash": "", "settings_digest": "",
                "faction_mode": "shared", "child_digests": {}, "system_count": 18,
                "world_count": 18, "route_count": 18, "inter_sector_link_count": 0,
            },
        });
        let file = dir.join("segmentum.json");
        std::fs::write(&file, segmentum.to_string()).unwrap();
        let mut app = App::new_segmentum(load_segmentum_bundle(&file).unwrap());

        for (systems, auto_save) in [(1, false), (2, true)] {
            assert!(app.set_active_segmentum_child("b"));
            let sector = app.editor.sector.as_mut().unwrap();
            assert_eq!(sector.systems.len(), systems - 1);
            let coord = HexCoord {
                q: systems as i32,
                r: 0,
            };
            let added = sector.add_system_full(coord, "New", SystemKind::Star, None);
            added.unwrap();
            app.editor.mark_dirty();
            if auto_save {
                app.editor.auto_save = true;
                app.sync_derived_sector();
            } else {
                app.save_sector_to_source();
            }
            let bundle = app.segmentum.as_ref().unwrap();
            assert_eq!(bundle.child("b").unwrap().sector.systems.len(), systems);
            assert_eq!(bundle.child_meta("b").unwrap().system_count, systems);
            assert_eq!(bundle.segmentum.manifest.system_count, systems);
        }
    }
}

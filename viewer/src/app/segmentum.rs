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
                    crate::ui_kit::follow_focus(ui);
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
                crate::ui_kit::follow_focus(ui);
            });
        });

        drop(bundle); // or `update_segmentum_child` copies all children
        if let Some(action) = action {
            self.handle_segmentum_action(action);
        }
    }

    pub(super) fn set_active_segmentum_child(&mut self, child_id: &str) -> bool {
        let bundle = self.segmentum.as_ref();
        let Some(child) = bundle.and_then(|bundle| bundle.child(child_id)) else {
            self.export_status = format!("segmentum child '{}' not found", child_id);
            return false;
        };
        let path = child.sector_path.clone();
        let is_open = |app: &Self| app.editor.loaded_from.as_deref() == Some(path.as_str());
        // The child that is open keeps its unsaved changes and its snapshots.
        if !is_open(self) {
            self.open_sector(path.clone());
            if !is_open(self) {
                return false;
            }
            self.update_segmentum_child();
        }
        self.segmentum_active_child = Some(child_id.into());
        true
    }

    /// Called when a child was read or saved, so that the overview shows it as it is now.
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

    /// An open segmentum in `dir` with the children `a` and `b`.
    fn app_with_segmentum(dir: &Utf8Path) -> App {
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
        App::new_segmentum(load_segmentum_bundle(&file).unwrap())
    }

    #[test]
    fn unsaved_changes_of_a_child_go_only_when_the_user_says_so() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app_with_segmentum(Utf8Path::from_path(tmp.path()).unwrap());
        assert!(app.set_active_segmentum_child("a"));
        let before = app.editor.sector.clone().unwrap();
        app.history_snapshots.push(("1".into(), before));
        app.editor.sector.as_mut().unwrap().title = "Changed".into();
        app.editor.mark_dirty();

        app.editor.confirm = |_| false;
        for (child, opens) in [("a", true), ("b", false)] {
            assert_eq!(app.set_active_segmentum_child(child), opens);
            assert_eq!(&*app.editor.sector.as_ref().unwrap().title, "Changed");
            assert!(app.editor.dirty);
            assert_eq!(app.history_snapshots.len(), 1);
            assert_eq!(app.segmentum_active_child.as_deref(), Some("a"));
        }

        app.editor.confirm = |_| true;
        assert!(app.set_active_segmentum_child("b"));
        assert_eq!(&*app.editor.sector.as_ref().unwrap().title, "b");
        assert!(app.history_snapshots.is_empty());
    }

    /// The Builder or another tab can change a child while the segmentum is open.
    #[test]
    fn a_child_is_read_from_its_file_when_it_opens() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = Utf8Path::from_path(tmp.path()).unwrap();
        let mut app = app_with_segmentum(dir);
        let mut sector = empty_sector("b", "From another program", "s", 8, 8);
        sector.add_system(HexCoord { q: 0, r: 0 }, "New").unwrap();
        sectorforge::write_sector_json(dir.join("children/b/sector.json"), &sector).unwrap();
        std::fs::remove_file(dir.join("children/a/sector.json")).unwrap();

        assert!(app.set_active_segmentum_child("b"));
        let title = |app: &App| app.editor.sector.as_ref().unwrap().title.to_string();
        assert_eq!(title(&app), "From another program");
        let shown = app.segmentum.as_ref().unwrap().child_meta("b").unwrap();
        assert_eq!(shown.system_count, 1);
        // The address of a web page keeps the segmentum, but its note is about the child.
        assert_eq!(app.open_file(), None);
        let watched = app.sector_file().unwrap();
        assert_eq!(Utf8Path::new(&watched), dir.join("children/b/sector.json"));

        assert!(!app.set_active_segmentum_child("a"));
        assert!(app.export_status.starts_with("load failed"));
        assert_eq!(app.segmentum_active_child.as_deref(), Some("b"));
        assert_eq!(title(&app), "From another program");
    }

    #[test]
    fn a_child_opens_as_it_was_saved_last() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app_with_segmentum(Utf8Path::from_path(tmp.path()).unwrap());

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
            let size = 8 + systems as u32;
            (sector.width, sector.height) = (size, size);
            (sector.id, sector.seed) = ("new-id".into(), "new-seed".into());
            app.editor.mark_dirty();
            if auto_save {
                app.editor.auto_save = true;
                app.sync_derived_sector();
            } else {
                app.save_sector_to_source();
            }
            let bundle = app.segmentum.as_ref().unwrap();
            assert_eq!(bundle.child("b").unwrap().sector.systems.len(), systems);
            let shown = bundle.child_meta("b").unwrap();
            assert_eq!(shown.system_count, systems);
            assert_eq!((shown.width, shown.height), (size, size));
            assert_eq!((&*shown.sector_id, &*shown.seed), ("new-id", "new-seed"));
            assert_eq!(bundle.segmentum.manifest.system_count, systems);
        }
    }
}

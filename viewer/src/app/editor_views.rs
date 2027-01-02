use egui::{RichText, ScrollArea, SidePanel, TopBottomPanel};

use super::{editor, palette, preset_gallery, App};

impl App {
    pub(super) fn draw_edit_layout(&mut self, ctx: &egui::Context) {
        TopBottomPanel::top("edit_toolbar")
            .frame(
                egui::Frame::none()
                    .fill(palette::chrome_panel())
                    .inner_margin(6.0),
            )
            .show(ctx, |ui| {
                editor::editor_toolbar(ui, &mut self.editor);
            });

        // Each tab keeps its own width, because their content is not equally wide.
        SidePanel::right(format!("edit_inspector {:?}", self.editor.tab))
            .resizable(true)
            .default_width(360.0)
            .min_width(300.0)
            .frame(
                egui::Frame::none()
                    .fill(palette::chrome_panel())
                    .inner_margin(14.0),
            )
            .show(ctx, |ui| {
                use editor::state::Selection as Sel;
                let sel = match self.editor.tab {
                    editor::state::Tab::Map => self.editor.selection.clone(),
                    _ => Sel::None,
                };
                // Each tab, system and world keeps its own scroll position.
                let place = format!("{:?} {sel:?}", self.editor.tab);
                ScrollArea::vertical().id_salt(place).show(ui, |ui| {
                    match self.editor.tab {
                        editor::state::Tab::Map => match sel {
                            Sel::World { .. } => editor::show_world_inspector(ui, &mut self.editor),
                            Sel::System(_) => editor::show_system_inspector(ui, &mut self.editor),
                            Sel::None => {
                                ui.label(
                                    RichText::new("click a hex to add or select a system")
                                        .color(palette::chrome_text_dim()),
                                );
                            }
                        },
                        editor::state::Tab::Routes => editor::show_routes(ui, &mut self.editor),
                        editor::state::Tab::Factions => editor::show_factions(ui, &mut self.editor),
                        editor::state::Tab::Settings => editor::show_settings(ui, &mut self.editor),
                    }
                    crate::ui_kit::follow_focus(ui);
                });
            });

        use editor::state::Tab;
        if matches!(self.editor.tab, Tab::Map | Tab::Routes) {
            TopBottomPanel::bottom("edit_controls")
                .frame(
                    egui::Frame::none()
                        .fill(palette::chrome_bg())
                        .inner_margin(6.0),
                )
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("HEX SIZE").color(palette::chrome_text_dim()));
                        let sizes = 20.0..=80.0;
                        let size = &mut self.editor.hex_size;
                        ui.add(egui::Slider::new(size, sizes).show_value(false));
                        ui.separator();
                        editor::show_tools(ui, &mut self.editor);
                    });
                });
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(palette::chrome_bg()))
            .show(ctx, |ui| {
                let area = ScrollArea::both().id_salt("edit_map");
                area.show(ui, |ui| match self.editor.tab {
                    editor::state::Tab::Map | editor::state::Tab::Routes => {
                        editor::show_map(ui, &mut self.editor)
                    }
                    _ => {
                        egui::Frame::none().inner_margin(14.0).show(ui, |ui| {
                            ui.label(
                                RichText::new("(switch to MAP tab to view the hex grid)")
                                    .color(palette::chrome_text_dim()),
                            );
                        });
                    }
                });
            });

        self.route_view_mode = self.editor.route_view_mode;
    }

    /// The open window of EDIT-MAP. Every view draws it, because a click on another view can be
    /// what makes a field refuse its text, and while it is open nothing is saved.
    pub(super) fn draw_editor_dialog(&mut self, ctx: &egui::Context) {
        if let Some((sector, source_path)) = editor::draw_dialog(ctx, &mut self.editor) {
            let is_new = source_path.is_none();
            if self.set_loaded_sector(sector, source_path) && is_new {
                self.editor.mark_dirty();
            }
        }
    }

    pub(super) fn draw_preset_gallery(&mut self, ctx: &egui::Context) {
        if !self.preset_gallery.open {
            return;
        }
        let mut open = !super::escape(ctx);
        egui::Window::new(RichText::new("NEW").strong())
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(560.0)
            .default_height(620.0)
            // Room for the title bar and the margins, which are not part of this height.
            .max_height(ctx.screen_rect().height() - 100.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                preset_gallery::show(ui, &mut self.preset_gallery);
            });

        if let Some(path) = self.preset_gallery.pending_open.take() {
            self.load_project_path(ctx, path);
            self.preset_gallery.open = false;
        }

        if !open {
            self.preset_gallery.open = false;
        }
    }

    pub(super) fn draw_data_layout(&mut self, ctx: &egui::Context) {
        TopBottomPanel::top("data_toolbar")
            .frame(
                egui::Frame::none()
                    .fill(palette::chrome_panel())
                    .inner_margin(6.0),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let can_reload = self.project_dir.is_some();
                    let question = "Read worlds.toml again? Your unsaved changes will be lost.";
                    if ui
                        .add_enabled(can_reload, egui::Button::new(RichText::new("RELOAD")))
                        .on_hover_text("re-read worlds.toml from disk (discards unsaved edits)")
                        .clicked()
                        && (!self.data_editor.dirty || (self.editor.confirm)(question))
                    {
                        if let Some(dir) = self.project_dir.clone() {
                            if let Err(e) = self.data_editor.load_from_project(&dir) {
                                self.data_editor.status = format!("load failed: {e}");
                            }
                        }
                    }
                    let can_save = self.data_editor.worlds_toml.is_some();
                    if ui
                        .add_enabled(can_save, egui::Button::new(RichText::new("SAVE")))
                        .clicked()
                    {
                        if let Err(e) = self.data_editor.save(self.editor.confirm) {
                            self.data_editor.status = format!("save failed: {e}");
                        }
                    }
                    if let Some(dir) = &self.project_dir {
                        ui.label(
                            RichText::new(dir.display().to_string())
                                .color(palette::chrome_text_dim()),
                        );
                    } else {
                        let hint = if cfg!(target_arch = "wasm32") {
                            "no project loaded — open one with FILES at the top of the page"
                        } else {
                            "no project loaded — pass --project <dir> when launching"
                        };
                        ui.label(RichText::new(hint).color(palette::chrome_text_dim()));
                    }
                    ui.label(
                        RichText::new(&self.data_editor.status).color(palette::chrome_text_dim()),
                    );
                });
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(palette::chrome_bg())
                    .inner_margin(8.0),
            )
            .show(ctx, |ui| {
                crate::data_editor::show(ui, &mut self.data_editor);
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::state::{Dialog, Selection, Tab};
    use crate::editor::ui_helpers::{feed, key};
    use crate::editor::{draw, find, press};
    use crate::system_view::SystemSelection;
    use egui::Key;
    use sectorforge::sector_model::{empty_faction, empty_route, empty_sector, HexCoord};
    use serde_json::json;

    /// An open sector with the system `sys-0001`.
    fn app() -> App {
        let mut sector = empty_sector("t", "T", "s", 8, 8);
        sector.add_system(HexCoord { q: 0, r: 0 }, "S").unwrap();
        App::new(sector)
    }

    /// The largest sectors have 5600 routes, and a faction in 2300 systems and on 5400 worlds.
    #[test]
    fn long_lists_lay_out_only_what_is_in_view() {
        let mut app = app();
        let sector = app.editor.sector.as_mut().unwrap();
        let id = sector.systems[0].id.clone();
        sector.routes = vec![empty_route(id.clone(), id.clone()); 2000];
        let mut faction = empty_faction(&"f".into());
        faction.system_presence = vec![id; 2000];
        faction.world_presence = vec!["w".into(); 2000];
        sector.factions = vec![faction; 2];
        for tab in [Tab::Routes, Tab::Factions] {
            app.editor.tab = tab;
            let (_, widgets) = draw([1366.0, 650.0], |ctx| app.draw_edit_layout(ctx));
            assert!(widgets < 400, "{tab:?}: {widgets}");
        }
    }

    #[test]
    fn every_list_keeps_its_own_scroll_position() {
        let mut app = app();
        let id = app.sector.as_ref().unwrap().systems[0].id.clone();
        let ctx = egui::Context::default();
        let world = |world_index| Selection::World {
            system_id: id.clone(),
            world_index,
        };
        for (tab, selection) in [
            (Tab::Routes, Selection::None),
            (Tab::Factions, Selection::None),
            (Tab::Settings, Selection::None),
            (Tab::Map, Selection::System(id.clone())),
            (Tab::Map, world(1)),
            (Tab::Map, world(2)),
        ] {
            (app.editor.tab, app.editor.selection) = (tab, selection);
            let _ = ctx.run(Default::default(), |ctx| app.draw_edit_layout(ctx));
        }
        let positions = || ctx.data(|d| d.count::<egui::scroll_area::State>());
        assert_eq!(positions(), 6 + 1); // and the map

        let _ = ctx.run(Default::default(), |ctx| app.draw_sector_layout(ctx));
        let _ = ctx.run(Default::default(), |ctx| {
            app.draw_system_layout(ctx, &id, SystemSelection::None);
        });
        assert_eq!(positions(), 7 + 2 + 1); // and the picture of the system
    }

    /// The lines of ROUTES are twice as wide as the other tabs.
    #[test]
    fn a_tab_is_as_wide_as_if_it_came_first() {
        let mut app = app();
        let sector = app.editor.sector.as_mut().unwrap();
        let id = sector.systems[0].id.clone();
        sector.routes = vec![empty_route(id.clone(), id)];
        let mut left = |first| {
            let mut tabs = [first, first, Tab::Factions, Tab::Factions].into_iter();
            let (texts, _) = draw([1366.0, 650.0], |ctx| {
                app.editor.tab = tabs.next().unwrap();
                app.draw_edit_layout(ctx);
            });
            find(&texts, "FACTIONS (0)").pos.x
        };
        assert_eq!(left(Tab::Routes), left(Tab::Factions));
    }

    #[test]
    fn escape_closes_the_windows() {
        let mut app = app();
        let mut sector = app.editor.sector.clone().unwrap();
        let region = json!([{
            "id": "r", "name": "R", "kind": "warp_storm", "hexes": [], "centre": {"q": 0, "r": 0},
        }]);
        sector.regions = serde_json::from_value(region).unwrap();
        app.sector_selected_region = Some("r".into());
        app.preset_gallery.open = true;
        app.pending_export = Some(crate::app::PendingExport::SectorPng);
        let mut open = |keys: &[egui::Event]| {
            feed(keys, |ctx| {
                app.draw_region_popup(ctx, &sector);
                app.draw_preset_gallery(ctx);
                app.draw_export_dialog(ctx);
            });
            let region = app.sector_selected_region.is_some();
            [
                region,
                app.preset_gallery.open,
                app.pending_export.is_some(),
            ]
        };
        assert_eq!(open(&[key(Key::Tab), key(Key::A)]), [true; 3]);
        assert_eq!(open(&[key(Key::Tab), key(Key::Escape)]), [false; 3]);
    }

    /// Enter presses CREATE.
    #[test]
    fn a_form_stays_when_the_user_keeps_the_open_sector() {
        let mut app = app();
        app.editor.mark_dirty();
        app.editor.dialog = Dialog::NewSector {
            name: "new".into(),
            title: String::new(),
            seed: String::new(),
            width: 8,
            height: 8,
        };
        for (answer, open) in [(false, "t"), (true, "new")] {
            app.editor.confirm = if answer { |_| true } else { |_| false };
            feed(&[egui::Event::PointerGone, key(Key::Enter)], |ctx| {
                app.draw_editor_dialog(ctx)
            });
            assert_eq!(&*app.editor.sector.as_ref().unwrap().id, open);
            let form =
                matches!(&app.editor.dialog, Dialog::NewSector { name, .. } if name == "new");
            assert_eq!(form, !answer);
        }
    }

    #[test]
    fn reload_asks_before_changes_of_data_raw_are_lost() {
        let tmp = tempfile::tempdir().unwrap();
        let config = "[inputs]\nworld_data_dir = \".\"\n";
        std::fs::write(tmp.path().join("sectorforge.toml"), config).unwrap();
        std::fs::write(tmp.path().join("worlds.toml"), "").unwrap();
        let sector = empty_sector("t", "T", "s", 8, 8);
        let mut app = App::new_with_source(sector, tmp.path().join("out/sector.json"));
        app.data_editor.dirty = true;
        for answer in [false, true] {
            app.editor.confirm = if answer { |_| true } else { |_| false };
            press(1, |ctx| app.draw_data_layout(ctx));
            assert_eq!(app.data_editor.dirty, !answer);
        }
        app.editor.confirm = |_| panic!("nothing is unsaved");
        press(1, |ctx| app.draw_data_layout(ctx));
    }

    /// On the map they would cover the first hexes, and scroll out of view with it.
    #[test]
    fn the_tools_stand_below_the_map() {
        let mut app = app();
        let (texts, _) = draw([1100.0, 650.0], |ctx| app.draw_edit_layout(ctx));
        let y = |label| find(&texts, label).pos.y;
        assert!((y("DELETE") - y("HEX SIZE")).abs() < 10.0);

        app.editor.tab = Tab::Factions;
        let (texts, _) = draw([1100.0, 650.0], |ctx| app.draw_edit_layout(ctx));
        assert!(texts.iter().all(|t| t.galley.text() != "HEX SIZE"));
    }
}

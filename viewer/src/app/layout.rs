use crate::app::palette;
use crate::app::{App, View};
use egui::{RichText, TopBottomPanel};
use sectorforge::sector_model::RouteViewMode;

pub(crate) fn draw_top_bar(app: &mut App, ctx: &egui::Context) {
    TopBottomPanel::top("top_bar")
        .frame(
            egui::Frame::none()
                .fill(palette::chrome_panel())
                .inner_margin(6.0),
        )
        .show(ctx, |ui| {
            // Narrow enough for one line each on a laptop.
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.spacing_mut().button_padding.x = 8.0;
            ui.horizontal_wrapped(|ui| {
                crate::theme::menu(ui, &mut app.theme);
                ui.separator();
                if ui
                    .selectable_label(matches!(app.view, View::Sector), "SECTOR")
                    .clicked()
                {
                    app.view = View::Sector;
                }
                let open = matches!(app.view, View::System { .. });
                let system = egui::SelectableLabel::new(open, "SYSTEM");
                if ui
                    .add_enabled(open || app.sector_selected.is_some(), system)
                    .on_disabled_hover_text("Select a system on the SECTOR map first")
                    .clicked()
                {
                    if let Some(id) = app.sector_selected.clone() {
                        app.view = View::System {
                            system_id: id,
                            selection: crate::system_view::SystemSelection::None,
                        };
                    }
                }
                if ui
                    .selectable_label(matches!(app.view, View::Segmentum), "SEGMENTUM")
                    .clicked()
                {
                    app.view = View::Segmentum;
                }
                ui.separator();
                if ui
                    .selectable_label(matches!(app.view, View::Dashboard), "DASHBOARD")
                    .clicked()
                {
                    app.view = View::Dashboard;
                }
                if ui
                    .selectable_label(matches!(app.view, View::Factions), "FACTIONS")
                    .clicked()
                {
                    app.view = View::Factions;
                }
                if ui
                    .selectable_label(matches!(app.view, View::Relations), "RELATIONS")
                    .clicked()
                {
                    app.view = View::Relations;
                }
                if ui
                    .selectable_label(matches!(app.view, View::Trade), "TRADE")
                    .clicked()
                {
                    app.view = View::Trade;
                }
                if ui
                    .selectable_label(matches!(app.view, View::History), "HISTORY")
                    .clicked()
                {
                    app.view = View::History;
                }
                if ui
                    .selectable_label(matches!(app.view, View::Regions), "REGIONS")
                    .clicked()
                {
                    app.view = View::Regions;
                }
                if ui
                    .selectable_label(matches!(app.view, View::Planner), "PLANNER")
                    .clicked()
                {
                    app.view = View::Planner;
                }

                ui.separator();
                if ui
                    .selectable_label(matches!(app.view, View::Edit), "EDIT-MAP")
                    .clicked()
                {
                    app.view = View::Edit;
                }
                if ui
                    .selectable_label(matches!(app.view, View::Data), "DATA-RAW")
                    .clicked()
                {
                    app.view = View::Data;
                }
            });

            ui.separator();

            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("ROUTE VIEW").color(palette::chrome_text_dim()));
                if ui
                    .selectable_label(app.route_view_mode == RouteViewMode::TopLevel, "TOP-LEVEL")
                    .on_hover_text("Group routes by Warp / Webway / etc.")
                    .clicked()
                {
                    app.route_view_mode = RouteViewMode::TopLevel;
                    app.editor.route_view_mode = RouteViewMode::TopLevel;
                }
                if ui
                    .selectable_label(app.route_view_mode == RouteViewMode::Detailed, "DETAILED")
                    .on_hover_text("Show all specialized route types")
                    .clicked()
                {
                    app.route_view_mode = RouteViewMode::Detailed;
                    app.editor.route_view_mode = RouteViewMode::Detailed;
                }

                ui.separator();
                if ui.button("NEW").clicked() {
                    app.preset_gallery.open = true;
                }
                let clicked = ui.button("OPEN").clicked();
                app.open_sector_dialog(clicked);
                if ui
                    .add_enabled(app.sector.is_some(), egui::Button::new("SAVE"))
                    .clicked()
                {
                    app.save_sector_to_source();
                }
                let export_ready = app.sector.is_some() && app.export_job.is_none();
                if ui
                    .add_enabled(export_ready, egui::Button::new("EXPORT PNG"))
                    .clicked()
                {
                    app.pending_export = Some(crate::app::PendingExport::SectorPng);
                }
                if ui
                    .add_enabled(export_ready, egui::Button::new("EXPORT SVG"))
                    .clicked()
                {
                    app.pending_export = Some(crate::app::PendingExport::SectorSvg);
                }
                if ui
                    .add_enabled(export_ready, egui::Button::new("EXPORT HTML"))
                    .clicked()
                {
                    app.pending_export = Some(crate::app::PendingExport::SectorHtml);
                }
                if ui
                    .add_enabled(export_ready, egui::Button::new("EXPORT SYSTEMS"))
                    .clicked()
                {
                    app.pending_export = Some(crate::app::PendingExport::AllSystemPngs);
                }
                if ui
                    .add_enabled(export_ready, egui::Button::new("SAVE & EXPORT (PNG)"))
                    .clicked()
                {
                    app.save_sector_to_source();
                    app.pending_export = Some(crate::app::PendingExport::SectorPng);
                    // VAPP-1: renamed from "SAVE & EXPORT ALL" — pending_export holds one variant
                    // drained once per frame, each format opens its own blocking file dialog, PNG
                    // needs a multi-frame resolution dialog, and only one export_job runs at a time.
                    // True multi-format export would need an async job queue; out of scope here, so
                    // the label is now honest about doing PNG only (SVG/HTML have their own buttons).
                }
                if ui
                    .add_enabled(export_ready, egui::Button::new("EXPORT BUNDLE"))
                    .clicked()
                {
                    app.request_bundle();
                }
                if app.cancellable_export_running()
                    && ui.add(egui::Button::new("CANCEL EXPORT")).clicked()
                {
                    app.cancel_export_job();
                }
                app.show_generate_job(ui);

                if !app.export_status.is_empty() {
                    ui.label(RichText::new(&app.export_status).color(palette::warning()));
                }
            });
        });
}

pub(crate) fn draw_main_view(app: &mut App, ctx: &egui::Context) {
    app.sync_derived_sector();
    match app.view.clone() {
        View::Sector => app.draw_sector_layout(ctx),
        View::System {
            system_id,
            selection,
        } => app.draw_system_layout(ctx, &system_id, selection),
        View::Edit => app.draw_edit_layout(ctx),
        View::Data => app.draw_data_layout(ctx),
        View::Planner => crate::app::planner_view::ui(app, ctx),
        View::Dashboard => app.draw_dashboard_layout(ctx),
        View::Factions => crate::app::factions_view::ui(app, ctx),
        View::Relations => crate::app::relations_view::ui(app, ctx),
        View::Regions => crate::app::regions_view::ui(app, ctx),
        View::Trade => crate::app::trade_view::ui(app, ctx),
        View::History => app.draw_history_layout(ctx),
        View::Segmentum => app.draw_segmentum_layout(ctx),
    }
    app.draw_editor_dialog(ctx);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::state::{Selection, Tab};
    use crate::editor::{draw, find};
    use crate::route_planner::{plan_route, Metric, PickTarget};
    use crate::system_view::SystemSelection;
    use crate::theme::Theme;
    use egui::epaint::ClippedShape;
    use egui::{Color32, Pos2, Rect};

    #[test]
    fn the_top_bar_has_two_lines_on_a_laptop() {
        let mut app = App::new(sectorforge::sector_model::empty_sector("t", "T", "s", 8, 8));
        let (texts, _) = draw([1366.0, 650.0], |ctx| draw_top_bar(&mut app, ctx));
        let y = |label| find(&texts, label).pos.y;
        assert_eq!(y("SECTOR"), y("DATA-RAW"));
        assert_eq!(y("NEW"), y("EXPORT BUNDLE"));
    }

    /// The colour at `at` after `shapes` were painted.
    fn color_at(shapes: &[ClippedShape], at: Pos2) -> Color32 {
        let here = shapes.iter().filter(|s| s.clip_rect.contains(at));
        let mut next: Vec<_> = here.map(|s| &s.shape).rev().collect();
        let mut color = Color32::BLACK;
        while let Some(shape) = next.pop() {
            let fill = match shape {
                egui::Shape::Vec(all) => {
                    next.extend(all.iter().rev());
                    continue;
                }
                egui::Shape::Rect(r) if r.rect.contains(at) => r.fill,
                egui::Shape::Circle(c) if c.center.distance(at) <= c.radius => c.fill,
                egui::Shape::Path(p) if p.visual_bounding_rect().contains(at) => p.fill,
                _ => continue,
            };
            color = color.lerp_to_gamma(fill.to_opaque(), f32::from(fill.a()) / 255.0);
        }
        color
    }

    /// The program with something chosen in every view.
    fn all_views() -> (App, Vec<(View, Tab)>) {
        let project = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/m42_project");
        let input = sectorforge::load_project(project).unwrap();
        let sector = sectorforge::generate_sector(input).unwrap();
        let (system_id, route) = (sector.systems[0].id.clone(), sector.routes[0].id.clone());
        let source = std::path::Path::new(project).join("out/sector.json");
        let mut app = App::new_with_source(sector.clone(), source);
        app.sector_selected = Some(system_id.clone());
        app.sector_selected_route = Some(route);
        app.sector_selected_subsector = app.subsectors.first().map(|s| s.id.clone());
        app.sector_selected_region = sector.regions.first().map(|r| r.id.to_string());
        app.editor.selection = Selection::System(system_id.clone());
        app.planner.picker = PickTarget::From;
        app.planner.plan = sector.routes.iter().find_map(|r| {
            let (from, to) = (&r.from_system_id, &r.to_system_id);
            let plan = plan_route(&sector, from, to, Metric::Shortest)?;
            plan.hazards.is_empty().then_some(plan)
        });
        assert!(app.planner.plan.is_some());
        app.segmentum = Some(crate::segmentum_view::small_bundle().into());
        app.segmentum_active_child = Some("child".into());
        app.segmentum_selected_link = Some("l1".into());
        app.editor.dirty = true;

        let world = SystemSelection::World(1);
        let views = [
            View::Sector,
            View::System {
                system_id,
                selection: world,
            },
            View::Segmentum,
            View::Dashboard,
            View::Factions,
            View::Relations,
            View::Trade,
            View::History,
            View::Regions,
            View::Planner,
            View::Data,
        ];
        let tabs = [Tab::Map, Tab::Routes, Tab::Factions, Tab::Settings];
        let views = views.map(|view| (view, Tab::Map)).into_iter();
        (
            app,
            views.chain(tabs.map(|tab| (View::Edit, tab))).collect(),
        )
    }

    /// The last of `times` pictures.
    fn pictures(
        app: &mut App,
        ctx: &egui::Context,
        height: f32,
        times: usize,
    ) -> Vec<ClippedShape> {
        let mut shapes = Vec::new();
        for _ in 0..times {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, [1366.0, height].into())),
                ..Default::default()
            };
            let draw = |ctx: &_| {
                draw_top_bar(app, ctx);
                draw_main_view(app, ctx);
            };
            shapes = ctx.run(input, draw).shapes;
        }
        shapes
    }

    /// The Tab key also reaches what is out of view.
    #[test]
    fn every_view_follows_the_keyboard() {
        let (mut app, views) = all_views();
        let ctx = egui::Context::default();
        let mut out_of_view = Vec::new();
        for (view, tab) in views {
            (app.view, app.editor.tab) = (view, tab);
            pictures(&mut app, &ctx, 260.0, 3);
            let hidden: Vec<_> = ctx.viewport(|v| {
                let all = v.this_pass.widgets.layers().flat_map(|(_, all)| all);
                let hidden = all.filter(|w| w.sense.focusable && !w.interact_rect.is_positive());
                hidden.map(|w| w.id).collect()
            });
            for id in hidden.first().into_iter().chain(hidden.last()) {
                ctx.memory_mut(|m| m.request_focus(*id));
                pictures(&mut app, &ctx, 260.0, 8);
                let shown = ctx.read_response(*id).unwrap().interact_rect;
                if !shown.is_positive() {
                    out_of_view.push(format!("{:?} {tab:?} {}", app.view, hidden.len()));
                }
            }
        }
        assert!(out_of_view.is_empty(), "{out_of_view:#?}");
    }

    #[test]
    fn lists_have_names_instead_of_ids() {
        let (mut app, _) = all_views();
        let ctx = egui::Context::default();
        for view in [View::Dashboard, View::Relations, View::Trade] {
            app.view = view;
            let shapes = pictures(&mut app, &ctx, 2000.0, 3);
            let texts = shapes.iter().filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some(t.galley.text()),
                _ => None,
            });
            // The reports have the same HEALTH FLAGS.
            let texts = texts.filter(|t| !t.starts_with("[WARN]"));
            let ids = texts.filter(|t| t.contains("sys-") || t.contains("adeptus_"));
            assert_eq!(ids.collect::<Vec<_>>(), [""; 0], "{:?}", app.view);
        }
    }

    /// Single letters and digits are signs of the map, which has its own colours.
    #[test]
    fn every_text_can_be_read_in_every_theme() {
        let _alone = crate::editor::THEME
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (mut app, views) = all_views();
        let ctx = egui::Context::default();
        sectorforge_gui_core::fonts::install(&ctx);
        let mut pale = std::collections::BTreeSet::new();
        for (view, tab) in views {
            (app.view, app.editor.tab) = (view, tab);
            for theme in Theme::ALL {
                theme.apply(&ctx);
                let shapes = pictures(&mut app, &ctx, 2000.0, 3);
                for (i, s) in shapes.iter().enumerate() {
                    let egui::Shape::Text(t) = &s.shape else {
                        continue;
                    };
                    let text = t.galley.text().trim();
                    let at = t.visual_bounding_rect().center();
                    if text.chars().count() < 2 || !s.clip_rect.contains(at) {
                        continue;
                    }
                    let below = color_at(&shapes[..i], at);
                    for section in &t.galley.job.sections {
                        let color = match section.format.color {
                            Color32::PLACEHOLDER => t.fallback_color,
                            color => t.override_text_color.unwrap_or(color),
                        };
                        let contrast = palette::contrast(color, below);
                        if contrast < palette::READABLE {
                            let view = format!("{:?}", app.view);
                            pale.insert(format!(
                                "{theme:?} {view:.9} {tab:?} {contrast:.1} {text}"
                            ));
                        }
                    }
                }
            }
        }
        assert!(pale.is_empty(), "{pale:#?}");
    }
}

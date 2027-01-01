//! Main GUI application entry point and top-level layout router.
//!
//! §1.1 NEW.md: Unified sector/system view with feature tabs.
//! §15.2 GUIDE.md: App architecture and state management.

use std::path::PathBuf;
use std::sync::Arc;

use crate::dashboard::DashboardState;
use crate::data_editor::DataEditor;
use crate::editor::state::EditorState;
use crate::heatmap::HeatmapCache;
use crate::preset_gallery::PresetGalleryState;
use crate::route_planner::RoutePlannerState;
use crate::segmentum_view::SegmentumBundle;
use camino::{Utf8Path, Utf8PathBuf};
use sectorforge::heatmap::HeatmapMode;
use sectorforge::sector_model::GeneratedSector;
use sectorforge::subsectors::Subsector;
use sectorforge_gui_core::dialogs;

use super::{dashboard, editor, info_panel, palette, preset_gallery};

mod types;
pub use types::*;

mod analytics_views;
mod editor_views;
mod layout;
mod lifecycle;
pub use lifecycle::GenerateJob;
mod planner_view;
mod sector_view;
mod segmentum;
mod system_view;

mod export_ui;
pub use export_ui::ExportJob;
mod factions_view;
mod regions_view;
mod relations_view;
mod trade_view;

/// Shared empty-state for the read-only feature views: returns the live sector
/// snapshot, or paints the "no sector loaded" panel and returns `None` so the
/// caller can early-return.
fn require_sector(app: &App, ctx: &egui::Context) -> Option<Arc<GeneratedSector>> {
    let sector = app.sector.clone();
    if sector.is_none() {
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(palette::chrome_bg()))
            .show(ctx, |ui| {
                ui.label(egui::RichText::new("no sector loaded").color(palette::chrome_text_dim()));
            });
    }
    sector
}

/// A value such as `psyker_tithe` in words.
fn words(value: impl std::fmt::Display) -> String {
    value.to_string().replace('_', " ")
}

/// Whether Escape closes the windows now. An open list takes the key for itself.
fn escape(ctx: &egui::Context) -> bool {
    !ctx.memory(|m| m.any_popup_open()) && ctx.input(|i| i.key_pressed(egui::Key::Escape))
}

/// Each place that calls this keeps its own scroll position.
#[track_caller]
fn page(ctx: &egui::Context, body: impl FnOnce(&mut egui::Ui)) {
    let tab = std::panic::Location::caller();
    egui::CentralPanel::default()
        .frame(
            egui::Frame::none()
                .fill(palette::chrome_bg())
                .inner_margin(14.0),
        )
        .show(ctx, |ui| ui.push_id(tab, body));
}

/// Limits of the zoom. At the low end the largest sector fits a small window.
const MIN_HEX_SIZE: f32 = 2.0;
const MAX_HEX_SIZE: f32 = 250.0;

/// Keep the map point under the cursor fixed while zooming, then apply drag.
fn update_map_navigation(
    ui: &egui::Ui,
    response: &egui::Response,
    rect: egui::Rect,
    hex_size: &mut f32,
    pan: &mut egui::Vec2,
) {
    let mut zoom_delta = ui.input(|i| i.zoom_delta());
    if zoom_delta == 1.0 && response.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            zoom_delta = (scroll / 400.0).exp();
        }
    }

    if zoom_delta != 1.0 {
        if let Some(mouse_pos) = response.hover_pos() {
            let old_zoom = *hex_size;
            *hex_size = (*hex_size * zoom_delta).clamp(MIN_HEX_SIZE, MAX_HEX_SIZE);
            let actual_delta = *hex_size / old_zoom;
            let map_origin = rect.min + *pan;
            *pan = (map_origin - mouse_pos) * actual_delta + (mouse_pos - rect.min);
        } else {
            *hex_size = (*hex_size * zoom_delta).clamp(MIN_HEX_SIZE, MAX_HEX_SIZE);
        }
    }

    if response.dragged() {
        *pan += response.drag_delta();
    }
}

pub struct App {
    /// Derived read snapshot of the editor's source-of-truth sector (F-S1).
    /// Rebuilt only by the frame bridge / explicit load — never mutated in place.
    /// Consumed by the App-level read views + the live map render; kept as an
    /// `Arc` so those reads clone cheaply into render closures.
    pub(super) sector: Option<Arc<GeneratedSector>>,
    /// Last `editor.revision` the derived `sector` snapshot was rebuilt from.
    pub(super) synced_revision: u64,
    /// Last `editor.revision` that [`App::follow_change`] has seen.
    pub(super) seen_revision: u64,
    pub(super) subsectors: Vec<Subsector>,
    pub(super) view: View,
    pub(super) sector_selected: Option<sectorforge::ids::SystemId>,
    pub(super) sector_selected_route: Option<sectorforge::ids::RouteId>,
    pub(super) sector_selected_subsector: Option<std::sync::Arc<str>>,
    pub(super) sector_selected_region: Option<String>,
    pub(super) map_edit_mode: bool,
    pub(super) pending_route_start: Option<sectorforge::ids::SystemId>,
    pub(super) sector_hex_size: f32,
    pub(super) sector_pan: egui::Vec2,
    /// Set while the map is being fitted to its area: the area of the last frame.
    pub(super) fitted_area: Option<egui::Vec2>,
    pub(super) info_panel_open: bool,
    pub(super) system_side: f32,
    pub(super) system_layout: crate::system_view::SystemLayout,
    pub(super) editor: EditorState,
    pub(super) data_editor: DataEditor,
    pub(super) project_dir: Option<PathBuf>,
    pub(super) planner: RoutePlannerState,
    pub(super) planner_hex_size: f32,
    pub(super) planner_pan: egui::Vec2,
    pub(super) export_status: String,
    pub(super) export_job: Option<crate::jobs::JobHandle<ExportJobResult>>,
    pub(super) export_job_revision: u64,
    pub(super) generate_job: Option<crate::jobs::JobHandle<lifecycle::GenerateJobResult>>,
    pub(super) pending_export: Option<PendingExport>,
    pub(super) sector_pick_export: bool,
    pub(super) export_scale: u32,
    pub(super) export_theme_name: String,
    pub(super) heatmap_mode: HeatmapMode,
    pub(super) heatmap_cache: HeatmapCache,
    pub(super) sector_map_cache: Option<crate::sector_view::SectorMapCache>,
    pub(super) sector_overview_cache: info_panel::SectorOverviewCache,
    pub(super) dashboard: DashboardState,
    pub(super) preset_gallery: PresetGalleryState,
    pub(super) segmentum: Option<Arc<SegmentumBundle>>,
    pub(super) segmentum_active_child: Option<std::sync::Arc<str>>,
    pub(super) segmentum_selected_link: Option<std::sync::Arc<str>>,
    pub(super) history_selected_event: Option<std::sync::Arc<str>>,
    pub(super) history_snapshots: Vec<(String, GeneratedSector)>,
    pub route_view_mode: sectorforge::sector_model::RouteViewMode,
    pub(super) theme: crate::theme::Theme,
    pub(super) applied_theme: Option<crate::theme::Theme>,
}

impl Default for App {
    fn default() -> Self {
        Self {
            sector: None,
            synced_revision: 0,
            seen_revision: 0,
            subsectors: Vec::new(),
            view: View::Sector,
            sector_selected: None,
            sector_selected_route: None,
            sector_selected_subsector: None,
            sector_selected_region: None,
            map_edit_mode: false,
            pending_route_start: None,
            sector_hex_size: 40.0,
            sector_pan: egui::Vec2::ZERO,
            fitted_area: None,
            info_panel_open: true,
            system_side: 800.0,
            system_layout: crate::system_view::SystemLayout::default(),
            editor: EditorState::default(),
            data_editor: DataEditor::default(),
            project_dir: None,
            planner: RoutePlannerState::default(),
            planner_hex_size: 40.0,
            planner_pan: egui::Vec2::ZERO,
            export_status: String::new(),
            export_job: None,
            export_job_revision: 0,
            generate_job: None,
            pending_export: None,
            sector_pick_export: false,
            export_scale: 2,
            export_theme_name: "gm_dark".into(),
            heatmap_mode: HeatmapMode::Off,
            heatmap_cache: HeatmapCache::default(),
            sector_map_cache: None,
            sector_overview_cache: info_panel::SectorOverviewCache::default(),
            dashboard: DashboardState::default(),
            preset_gallery: PresetGalleryState::default(),
            segmentum: None,
            segmentum_active_child: None,
            segmentum_selected_link: None,
            history_selected_event: None,
            history_snapshots: Vec::new(),
            route_view_mode: sectorforge::sector_model::RouteViewMode::Detailed,
            theme: crate::theme::Theme::default(),
            applied_theme: None,
        }
    }
}

impl App {
    pub fn new(sector: GeneratedSector) -> Self {
        let mut app = Self::default();
        app.set_loaded_sector(sector, None);
        app
    }

    pub fn new_with_source(sector: GeneratedSector, source_path: PathBuf) -> Self {
        let mut app = Self::default();
        app.set_loaded_sector(sector, Some(source_path.to_string_lossy().to_string()));
        app
    }

    pub fn new_segmentum(bundle: SegmentumBundle) -> Self {
        Self {
            segmentum: Some(Arc::new(bundle)),
            view: View::Segmentum,
            ..Self::default()
        }
    }

    pub fn new_empty() -> Self {
        Self::default()
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.applied_theme != Some(self.theme) {
            self.theme.apply(ctx);
            self.applied_theme = Some(self.theme);
        }

        self.handle_export_job();
        self.handle_generate_job();
        self.ask_before_closing(ctx);

        layout::draw_top_bar(self, ctx);
        layout::draw_main_view(self, ctx);
        // After the fields, because one of them can take over what was typed in it only now.
        self.handle_save_key(ctx);

        self.draw_preset_gallery(ctx);
        self.draw_export_dialog(ctx);
        crate::ui_kit::keyboard(ctx);

        self.sync_derived_sector();
    }
}

impl App {
    /// Re-derive the App read snapshot (`self.sector`) + display subsectors and
    /// caches from the editor's source-of-truth sector whenever it advances
    /// (F-S1). Gated on the revision counter so an idle unsaved sector isn't
    /// deep-cloned every frame; auto-saves the source-of-truth on the change frame
    /// if enabled. Runs before and after a view is drawn; extracted so it is
    /// unit-testable without an egui context.
    pub(super) fn sync_derived_sector(&mut self) {
        self.follow_change();
        // EDIT-MAP shows none of it. In a large sector it would hold up every letter typed there.
        if matches!(self.view, View::Edit) || self.editor.revision == self.synced_revision {
            return;
        }
        self.synced_revision = self.editor.revision;
        if let Some(sec) = &self.editor.sector {
            self.sector = Some(Arc::new(sec.clone()));
            let (subs, sub_err) = Self::build_display_subsectors(sec);
            self.subsectors = subs;
            if let Some(e) = sub_err {
                self.export_status = e;
            }
            self.sector_map_cache = Some(crate::sector_view::SectorMapCache::new(
                sec,
                &self.subsectors,
            ));
            self.dashboard.invalidate();
            self.heatmap_cache.invalidate();
            self.sector_overview_cache.invalidate();
            planner_view::recompute_plan(self);
        }
    }

    /// What every change needs at once, also in EDIT-MAP.
    fn follow_change(&mut self) {
        let Some(sec) = &self.editor.sector else {
            return;
        };
        if self.editor.revision == self.seen_revision {
            return;
        }
        self.seen_revision = self.editor.revision;
        self.sector_selected
            .take_if(|id| sec.get_system(id).is_none());
        self.sector_selected_route
            .take_if(|id| sec.routes.iter().all(|r| r.id != *id));
        if self.editor.auto_save && self.editor.dirty && self.editor.loaded_from.is_some() {
            let status = self.export_status.clone();
            self.save_sector_to_source();
            if !self.editor.dirty {
                self.export_status = status; // "saved" at every letter is no news
            }
        }
    }
}

impl App {
    fn open_sector_dialog(&mut self, clicked: bool) {
        let (dir, filter) = (self.sector_dir(), ("Sector JSON", "json"));
        let picked = dialogs::open_file("Open sector.json", filter, dir.as_deref(), clicked);
        if let Some(path) = picked {
            self.open_sector(path);
        }
    }

    /// Ctrl+S does what the SAVE in view does.
    fn handle_save_key(&mut self, ctx: &egui::Context) {
        let key = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::S);
        let pressed = ctx.input_mut(|i| i.consume_shortcut(&key));
        // A window of EDIT-MAP covers every SAVE.
        if !pressed || !matches!(self.editor.dialog, editor::state::Dialog::None) {
            return;
        }
        if !matches!(self.view, View::Data) {
            self.save_sector_to_source();
        } else if let Err(e) = self.data_editor.save(self.editor.confirm) {
            self.data_editor.status = format!("save failed: {e}");
        }
    }

    /// Keeps the window open when the user wants to keep unsaved changes. A web page has no such
    /// window: there the browser asks.
    fn ask_before_closing(&self, ctx: &egui::Context) {
        let question = "Close the Viewer? Your unsaved changes will be lost.";
        let closing = ctx.input(|i| i.viewport().close_requested());
        if closing && self.has_unsaved_changes() && !(self.editor.confirm)(question) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
    }

    /// Where to look for sector files: beside the open one, or in the project.
    fn sector_dir(&self) -> Option<Utf8PathBuf> {
        let open = self.editor.loaded_from.as_deref().map(Utf8Path::new);
        let project = || Utf8Path::from_path(self.project_dir.as_deref()?);
        let beside = open.and_then(Utf8Path::parent).map(Utf8Path::to_path_buf);
        beside.or_else(|| Some(project()?.join("out")))
    }

    /// The sector file to open again after a restart. A sector of an open segmentum is not one,
    /// because it would come back without its segmentum.
    #[must_use]
    pub fn open_file(&self) -> Option<String> {
        let alone = self.segmentum.is_none();
        self.sector_file().filter(|_| alone)
    }

    /// The file of the sector in the window.
    #[must_use]
    pub fn sector_file(&self) -> Option<String> {
        self.editor.loaded_from.clone()
    }

    /// Whether leaving now loses edits.
    #[must_use]
    pub fn has_unsaved_changes(&self) -> bool {
        self.editor.dirty || self.data_editor.dirty
    }
}

#[cfg(test)]
mod tests {
    use super::App;

    #[test]
    fn every_tab_keeps_its_own_scroll_position() {
        let mut ids = Vec::new();
        egui::__run_test_ctx(|ctx| {
            super::page(ctx, |ui| {
                ids.push(egui::ScrollArea::vertical().show(ui, |_| {}).id)
            });
            super::page(ctx, |ui| {
                ids.push(egui::ScrollArea::vertical().show(ui, |_| {}).id)
            });
        });
        assert_ne!(ids[0], ids[1]);
    }

    /// F-S1: `editor.sector` is the single source of truth; `App.sector` is a
    /// derived snapshot the bridge rebuilds only when the editor revision advances.
    #[test]
    fn editor_sector_is_single_source_of_truth() {
        use sectorforge::ids::system_id;
        use sectorforge::sector_model::{empty_sector, empty_system, HexCoord, SystemKind};
        use std::sync::Arc;

        // Loading seeds the derived snapshot and leaves the bridge in sync.
        let mut app = App::new(empty_sector("t", "T", "s", 8, 8));
        assert!(app.sector.is_some());
        assert_eq!(app.synced_revision, app.editor.revision);
        assert_eq!(app.sector.as_ref().unwrap().systems.len(), 0);
        let rev0 = app.editor.revision;

        // Mutating the source of truth bumps the revision but leaves the derived
        // snapshot untouched until the bridge runs.
        let sys = empty_system(
            system_id(1),
            1,
            "S1".into(),
            HexCoord { q: 0, r: 0 },
            SystemKind::Star,
            None,
        );
        app.editor.sector.as_mut().unwrap().systems.push(sys);
        app.editor.mark_dirty();
        assert!(app.editor.revision > rev0);
        assert_eq!(app.sector.as_ref().unwrap().systems.len(), 0);

        // The bridge re-derives the snapshot from the source of truth.
        app.sync_derived_sector();
        assert_eq!(app.sector.as_ref().unwrap().systems.len(), 1);
        assert_eq!(app.synced_revision, app.editor.revision);

        // Idle (no revision change): the snapshot Arc is not rebuilt.
        let ptr = Arc::as_ptr(app.sector.as_ref().unwrap());
        app.sync_derived_sector();
        assert!(std::ptr::eq(ptr, Arc::as_ptr(app.sector.as_ref().unwrap())));
    }

    /// A change in EDIT-MAP waits there until another tab needs it.
    #[test]
    fn every_tab_but_edit_map_shows_the_sector_as_it_is_now() {
        use super::{layout, View};
        use crate::system_view::SystemSelection;
        use sectorforge::ids::system_id;
        use sectorforge::sector_model::{empty_sector, HexCoord};

        let mut sector = empty_sector("t", "T", "s", 8, 8);
        sector.add_system(HexCoord { q: 0, r: 0 }, "Old").unwrap();
        let mut app = App::new(sector);
        let system = View::System {
            system_id: system_id(1),
            selection: SystemSelection::None,
        };
        let others = [
            View::Sector,
            system,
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
        let shown_in = |app: &mut App, view| {
            app.view = view;
            let _ = egui::Context::default()
                .run(Default::default(), |ctx| layout::draw_main_view(app, ctx));
            app.sector.as_ref().unwrap().systems[0].name.to_string()
        };
        let mut before = "Old".to_string();
        for (n, view) in others.into_iter().enumerate() {
            let name = format!("New {n}");
            app.editor.sector.as_mut().unwrap().systems[0].name = name.as_str().into();
            app.editor.mark_dirty();
            assert_eq!(shown_in(&mut app, View::Edit), before);
            before = shown_in(&mut app, view);
            assert_eq!(before, name);
        }
    }

    #[test]
    fn a_plan_does_not_lead_through_a_deleted_system() {
        use sectorforge::sector_model::{empty_sector, HexCoord, RouteStability, RouteType};

        let mut sector = empty_sector("t", "T", "s", 8, 8);
        let ids = [0, 1, 2].map(|q| sector.add_system(HexCoord { q, r: 0 }, "S").unwrap());
        for ends in ids.windows(2) {
            let kind = (RouteType::StableWarpLane, RouteStability::Stable);
            let added = sector.add_route(&ends[0], &ends[1], kind.0, kind.1);
            added.unwrap();
        }
        let mut app = App::new(sector);
        (app.planner.from, app.planner.to) = (Some(ids[0].clone()), Some(ids[2].clone()));
        super::planner_view::recompute_plan(&mut app);
        assert!(app.planner.plan.is_some());

        assert!(app.editor.delete_system(&ids[1]));
        app.sync_derived_sector();
        assert!(app.planner.plan.is_none() && app.planner.to.is_some());
        assert!(app.editor.delete_system(&ids[2]));
        app.sync_derived_sector();
        assert!(app.planner.to.is_none() && app.planner.from.is_some());
    }

    // ── Gap 226: sync_derived_sector auto-save ──────────────────────────────

    /// With `auto_save = true` and a `loaded_from` path, `sync_derived_sector`
    /// writes the source-of-truth sector to disk on the change frame and clears the
    /// dirty flag after a successful write; the derived snapshot is re-synced.
    #[test]
    fn sync_derived_sector_auto_save_writes_and_clears_dirty() {
        use sectorforge::ids::system_id;
        use sectorforge::sector_model::{
            empty_sector, empty_system, GeneratedSector, HexCoord, SystemKind,
        };

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sector.json");
        let mut app = App::new(empty_sector("t", "T", "s", 8, 8));
        app.editor.loaded_from = Some(path.to_string_lossy().to_string());
        app.editor.auto_save = true;
        app.editor
            .sector
            .as_mut()
            .unwrap()
            .systems
            .push(empty_system(
                system_id(1),
                1,
                "S".into(),
                HexCoord { q: 0, r: 0 },
                SystemKind::Star,
                None,
            ));
        app.editor.mark_dirty();

        app.sync_derived_sector();

        assert!(path.exists());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(serde_json::from_str::<GeneratedSector>(&text).is_ok());
        // successful write clears dirty; snapshot revision is synced
        assert!(!app.editor.dirty);
        assert_eq!(app.synced_revision, app.editor.revision);
    }

    /// With `auto_save = false`, `sync_derived_sector` re-derives the read snapshot
    /// but writes NO file and leaves the editor dirty.
    #[test]
    fn sync_derived_sector_no_auto_save_does_not_write() {
        use sectorforge::ids::system_id;
        use sectorforge::sector_model::{empty_sector, empty_system, HexCoord, SystemKind};

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sector.json");
        let mut app = App::new(empty_sector("t", "T", "s", 8, 8));
        app.editor.loaded_from = Some(path.to_string_lossy().to_string());
        app.editor.auto_save = false;
        app.editor
            .sector
            .as_mut()
            .unwrap()
            .systems
            .push(empty_system(
                system_id(1),
                1,
                "S".into(),
                HexCoord { q: 0, r: 0 },
                SystemKind::Star,
                None,
            ));
        app.editor.mark_dirty();

        app.sync_derived_sector();

        // no file written, editor stays dirty
        assert!(!path.exists());
        assert!(app.editor.dirty);
        // snapshot still re-derived (revision synced, system visible)
        assert_eq!(app.synced_revision, app.editor.revision);
        assert_eq!(app.sector.as_ref().unwrap().systems.len(), 1);
    }

    /// EDIT-MAP can open another sector without the top bar. SAVE used to write that sector over
    /// the file that the top bar had opened.
    #[test]
    fn save_writes_to_the_file_of_the_open_sector() {
        use sectorforge::sector_model::empty_sector;

        let dir = tempfile::tempdir().unwrap();
        let file = |name| dir.path().join(name).to_string_lossy().to_string();
        let (first, second) = (file("first.json"), file("second.json"));
        std::fs::write(&first, "first").unwrap();
        let mut app = App::new(empty_sector("t", "T", "s", 8, 8));
        app.set_loaded_sector(empty_sector("one", "One", "s", 8, 8), Some(first.clone()));
        let two = empty_sector("two", "Two", "s", 8, 8);
        app.editor.set_sector(two, Some(second.clone()));

        app.save_sector_to_source();

        assert_eq!(std::fs::read_to_string(first).unwrap(), "first");
        assert!(std::fs::read_to_string(second).unwrap().contains("two"));
    }

    fn app_with_snapshot() -> App {
        let sector = |id| sectorforge::sector_model::empty_sector(id, id, "s", 8, 8);
        let mut app = App::new(sector("now"));
        app.history_snapshots.push(("1".into(), sector("before")));
        app
    }

    #[test]
    fn a_reverted_sector_is_unsaved_and_keeps_its_snapshots() {
        let mut app = app_with_snapshot();
        app.editor.dirty = true;
        for (answer, shown) in [(false, "now"), (true, "before")] {
            app.editor.confirm = if answer { |_| true } else { |_| false };
            app.revert_to_snapshot(0);
            assert_eq!(&*app.editor.sector.as_ref().unwrap().id, shown);
        }
        assert!(app.has_unsaved_changes());
        assert_eq!(app.history_snapshots.len(), 1);
    }

    #[test]
    fn another_sector_comes_with_its_own_data_and_without_old_snapshots() {
        let mut app = app_with_snapshot();
        app.export_status = "load failed".into();
        app.sector_selected_region = Some("region-1".into());
        app.data_editor.dirty = true;
        let other = sectorforge::sector_model::empty_sector("other", "Other", "s", 8, 8);
        let project = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/m42_project");
        let file = format!("{project}/out/sector.json");
        app.set_loaded_sector(other.clone(), Some(file));
        assert!(app.history_snapshots.is_empty());
        assert_eq!(app.sector_selected_region, None);
        assert_eq!(app.export_status, "");
        assert_eq!(app.data_editor.project_dir, Some(project.into()));
        assert!(app.data_editor.worlds_toml.is_some());
        assert!(!app.has_unsaved_changes());

        app.set_loaded_sector(other, None);
        assert!(app.project_dir.is_none());
        assert!(app.data_editor.worlds_toml.is_none());
    }

    /// Every way to open something goes through `set_loaded_sector`.
    #[test]
    fn unsaved_changes_stay_when_the_user_says_so() {
        let sector = |id| sectorforge::sector_model::empty_sector(id, id, "s", 8, 8);
        let (file, other) = (Some("a.json".to_string()), Some("b.json".to_string()));
        for data_raw in [false, true] {
            let mut app = app_with_snapshot();
            app.editor.loaded_from = file.clone();
            app.editor.dirty = !data_raw;
            app.data_editor.dirty = data_raw;

            app.editor.confirm = |_| false;
            assert!(!app.set_loaded_sector(sector("new"), other.clone()));
            assert_eq!(&*app.editor.sector.as_ref().unwrap().id, "now");
            assert!(app.has_unsaved_changes());
            assert_eq!(app.history_snapshots.len(), 1);

            app.editor.confirm = |_| true;
            assert!(app.set_loaded_sector(sector("again"), file.clone()));
            assert!(!app.has_unsaved_changes());
            assert_eq!(app.history_snapshots.len(), 1, "the same file");

            app.editor.confirm = |_| panic!("nothing is unsaved");
            assert!(app.set_loaded_sector(sector("new"), other.clone()));
            assert!(app.history_snapshots.is_empty());
        }
    }

    #[test]
    fn the_window_stays_open_when_the_user_keeps_unsaved_changes() {
        let stays_open = |app: &App| {
            let mut input = egui::RawInput::default();
            let window = input.viewports.entry(egui::ViewportId::ROOT).or_default();
            window.events.push(egui::ViewportEvent::Close);
            let output = egui::Context::default().run(input, |ctx| app.ask_before_closing(ctx));
            let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
            commands.contains(&egui::ViewportCommand::CancelClose)
        };
        let mut app = App::new_empty();
        app.editor.confirm = |_| panic!("nothing is unsaved");
        assert!(!stays_open(&app));
        app.data_editor.dirty = true;
        app.editor.confirm = |_| false;
        assert!(stays_open(&app));
        app.editor.confirm = |_| true;
        assert!(!stays_open(&app));
    }

    #[test]
    fn ctrl_s_saves_what_the_save_in_view_saves() {
        use super::{editor::state::Dialog, View};

        let dir = tempfile::tempdir().unwrap();
        let config = "[inputs]\nworld_data_dir = \".\"\n";
        std::fs::write(dir.path().join("sectorforge.toml"), config).unwrap();
        std::fs::write(dir.path().join("worlds.toml"), "").unwrap();
        let sector = sectorforge::sector_model::empty_sector("s", "S", "s", 8, 8);
        let mut app = App::new_with_source(sector, dir.path().join("out/sector.json"));
        let key = egui::Event::Key {
            key: egui::Key::S,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        };
        let mut unsaved_after = |view, dialog| {
            app.editor.dirty = true;
            app.data_editor.dirty = true;
            app.view = view;
            app.editor.dialog = dialog;
            let input = egui::RawInput {
                events: vec![key.clone()],
                ..Default::default()
            };
            let _ = egui::Context::default().run(input, |ctx| app.handle_save_key(ctx));
            (app.editor.dirty, app.data_editor.dirty)
        };
        assert_eq!(unsaved_after(View::Data, Dialog::None), (true, false));
        assert_eq!(unsaved_after(View::Edit, Dialog::None), (false, true));
        let window = Dialog::Message("covers SAVE".into());
        assert_eq!(unsaved_after(View::Edit, window), (true, true));
    }

    #[test]
    fn a_refused_entry_says_so_in_every_view() {
        use super::{layout, View};
        use crate::editor::{draw, find};
        let sector = sectorforge::sector_model::empty_sector("s", "S", "s", 8, 8);
        let mut app = App::new(sector);
        app.editor.dialog = crate::editor::state::Dialog::Message("Nothing changed".into());
        for view in [View::Edit, View::Sector, View::Data] {
            app.view = view;
            let (texts, _) = draw([1366.0, 650.0], |ctx| layout::draw_main_view(&mut app, ctx));
            find(&texts, "Nothing changed");
        }
    }

    #[test]
    fn a_new_sector_in_edit_map_drops_the_snapshots() {
        let created = (1..60).find_map(|n| {
            let mut app = app_with_snapshot();
            app.editor.dialog = crate::editor::state::Dialog::NewSector {
                name: "new".into(),
                title: String::new(),
                seed: String::new(),
                width: 8,
                height: 8,
            };
            crate::editor::press(n, |ctx| app.draw_editor_dialog(ctx));
            let created = &*app.editor.sector.as_ref()?.id == "new";
            created.then_some(app)
        });
        let app = created.unwrap();
        assert!(app.history_snapshots.is_empty());
        assert!(app.has_unsaved_changes());
    }
}

//! Export UI: the PNG export dialog and the export job. Split off
//! from `app/mod.rs` for readability; operates on the parent [`App`] state
//! through `impl` blocks here.

use std::sync::Arc;

use camino::Utf8PathBuf;
use egui::RichText;
use serde::{Deserialize, Serialize};

use sectorforge::heatmap::HeatmapMode;
use sectorforge::sector_model::{GeneratedSector, RouteViewMode};
use sectorforge::{export, fs, map_theme, SectorError};
use sectorforge_gui_core::{dialogs, modal::Keys};

use super::super::palette;
use super::{App, ExportJobResult, PendingExport};
use crate::jobs::{FromJobPanic, Job, JobContext};

const ALL_SYSTEM_PNG_JOB_ID: &str = "export-all-system-pngs";

/// Writes `action` for `sector`.
#[derive(Serialize, Deserialize)]
pub struct ExportJob {
    action: PendingExport,
    sector: Arc<GeneratedSector>,
    /// The file to write, or the folder when there are several files.
    path: Utf8PathBuf,
    scale: u32,
    theme: String,
    heatmap: HeatmapMode,
    route_view_mode: RouteViewMode,
}

impl Job for ExportJob {
    const NAME: &'static str = "viewer-export";
    type Output = ExportJobResult;

    fn run(self, job_ctx: &JobContext) -> ExportJobResult {
        job_ctx.set_progress(0.05);
        let status = self.write(job_ctx);
        ExportJobResult(status.unwrap_or_else(|e| format!("export failed: {e}")))
    }
}

impl ExportJob {
    fn write(self, job_ctx: &JobContext) -> Result<String, SectorError> {
        let (sector, path) = (&*self.sector, &self.path);
        let theme = map_theme::resolve_map_theme(&map_theme::MapThemeConfig::named(&self.theme))
            .unwrap_or_else(|_| map_theme::MapTheme::gm_dark());
        let system_opts = sectorforge::system_map::SystemRenderOptions {
            faction_fill: true,
            theme: theme.clone(),
        };
        let sector_opts = sectorforge::bitmap::RenderOptions {
            heatmap: self.heatmap,
            theme,
            route_view_mode: self.route_view_mode,
        };
        let subsectors = || App::build_display_subsectors(sector).0;
        match self.action {
            PendingExport::SectorPng => {
                let subs = subsectors();
                let subs = (!subs.is_empty()).then_some(subs.as_slice());
                sectorforge::bitmap::write_sector_png_to_with(
                    sector,
                    path,
                    self.scale,
                    subs,
                    sector_opts,
                )?;
            }
            PendingExport::SectorSvg => {
                let subs = subsectors();
                let subs = (!subs.is_empty()).then_some(subs.as_slice());
                sectorforge::svg_export::write_sector_svg_to_with(
                    sector,
                    path,
                    subs,
                    &sector_opts,
                )?;
            }
            // §11 NEW.md. Uses the default [`HtmlConfig`] because the GUI does
            // not expose theme/observer pickers yet.
            PendingExport::SectorHtml => {
                sectorforge::html_export::write_html_to(sector, path, &Default::default())?;
            }
            PendingExport::SystemPng(id) => {
                let Some(sys) = sector.systems.iter().find(|s| s.id == id) else {
                    return Ok(format!("system {id} not found"));
                };
                sectorforge::system_map::write_one_system_png(
                    sys,
                    &sector.factions,
                    path,
                    self.scale,
                    system_opts,
                )?;
            }
            PendingExport::AllSystemPngs => {
                let dir = path.join("systems");
                fs::create_dir_all(&dir).map_err(|e| SectorError::io(dir.as_str(), e))?;
                let total = sector.systems.len();
                for (idx, sys) in sector.systems.iter().enumerate() {
                    if job_ctx.is_cancelled() {
                        return Ok(format!(
                            "cancelled all-system PNG export after {idx}/{total} systems"
                        ));
                    }
                    sectorforge::system_map::write_one_system_png(
                        sys,
                        &sector.factions,
                        &dir.join(format!("{}.png", export::file_stem(&sys.id))),
                        self.scale,
                        system_opts.clone(),
                    )?;
                    job_ctx.set_progress((idx + 1) as f32 / total as f32);
                }
                return Ok(format!("exported {total} system PNGs to {dir}"));
            }
            PendingExport::Bundle { data_dir } => {
                job_ctx.set_status("writing sector.json…");
                let mut on_progress = |ev: sectorforge::ExportProgress| {
                    use sectorforge::ExportProgress as E;
                    match ev {
                        E::JsonProgress { bytes_written } => {
                            job_ctx.set_progress(0.1);
                            job_ctx.set_status(format!(
                                "writing sector.json… {}",
                                sectorforge_gui_core::human_bytes(bytes_written)
                            ));
                        }
                        E::PerSystemJson { current, total } => {
                            job_ctx.set_status(format!("per-system json {current}/{total}"));
                        }
                        _ => {}
                    }
                };
                export::export_bundle_with_progress(
                    sector,
                    data_dir.as_deref(),
                    path,
                    &mut on_progress,
                )?;
                let data = match data_dir {
                    Some(_) => "incl. data folder",
                    None => "without a data folder",
                };
                let folder = path.join(export::sanitize_dir_name(&sector.id));
                return Ok(format!("exported to {folder} ({data})"));
            }
        }
        Ok(format!("exported {path}"))
    }
}

impl App {
    pub(super) fn draw_export_dialog(&mut self, ctx: &egui::Context) {
        let Some(action) = self.pending_export.clone() else {
            return;
        };
        if self.export_job.is_some() {
            self.export_status = "export already running".into();
            self.pending_export = None;
            return;
        }
        // HTML and SVG export skip the resolution dialog; vector output has
        // no scale knob, and HTML has its own self-contained renderer.
        let title = match &action {
            PendingExport::SectorPng => "Export Sector Map (PNG)".to_string(),
            PendingExport::AllSystemPngs => "Export All System Maps (PNG)".to_string(),
            PendingExport::SystemPng(id) => format!("Export System Map: {}", id),
            PendingExport::SectorHtml | PendingExport::SectorSvg | PendingExport::Bundle { .. } => {
                self.pending_export = None;
                self.execute_export(ctx, action);
                return;
            }
        };
        let mut confirm = false;
        let mut cancel = false;
        egui::Window::new(RichText::new(&title).strong())
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                let keys = Keys::new(ui);
                ui.label(RichText::new("Resolution").color(palette::chrome_text_dim()));
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.export_scale, 1, RichText::new("720p"));
                    ui.selectable_value(&mut self.export_scale, 2, RichText::new("1440p"));
                    ui.selectable_value(&mut self.export_scale, 3, RichText::new("4K"));
                    ui.selectable_value(&mut self.export_scale, 5, RichText::new("Ultra (5x)"));
                });
                ui.add_space(8.0);
                ui.label(RichText::new("Theme").color(palette::chrome_text_dim()));
                crate::ui_kit::combo("png_export_theme", RichText::new(&self.export_theme_name))
                    .show_ui(ui, |ui| {
                        for name in sectorforge::map_theme::BUILTIN_THEME_NAMES {
                            ui.selectable_value(
                                &mut self.export_theme_name,
                                (*name).to_string(),
                                RichText::new(*name),
                            );
                        }
                    });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    confirm = keys.ok(&ui.button(RichText::new("EXPORT")));
                    cancel = keys.cancel(&ui.button(RichText::new("CANCEL")));
                });
            });
        if confirm {
            self.pending_export = None;
            self.execute_export(ctx, action);
        } else if cancel {
            self.pending_export = None;
        }
    }

    pub(super) fn handle_export_job(&mut self) {
        let completed = self
            .export_job
            .as_ref()
            .and_then(|job| match job.receiver.try_recv() {
                Ok(result) => Some(result),
                Err(std::sync::mpsc::TryRecvError::Disconnected) if job.is_cancelled() => {
                    Some(ExportJobResult(format!("cancelled {}", job.description)))
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    ExportJobResult::from_job_panic("it gave no result.".into())
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
            });
        if let Some(result) = completed {
            self.export_status = result.into_status();
            self.export_job = None;
        } else if let Some(job) = self.export_job.as_ref() {
            let pct = (job.progress().clamp(0.0, 1.0) * 100.0).round();
            let detail = job.status().map(|s| format!(" — {s}")).unwrap_or_default();
            self.export_status = if job.is_cancelled() {
                format!("cancelling {} ({pct:.0}%){detail}", job.description)
            } else {
                format!("{} ({pct:.0}%){detail}", job.description)
            };
        }
    }

    pub(super) fn cancellable_export_running(&self) -> bool {
        self.export_job
            .as_ref()
            .map(|job| job.id == ALL_SYSTEM_PNG_JOB_ID && !job.is_cancelled())
            .unwrap_or(false)
    }

    pub(super) fn cancel_export_job(&mut self) {
        if let Some(job) = self.export_job.as_ref() {
            if job.id == ALL_SYSTEM_PNG_JOB_ID {
                job.cancel();
                self.export_status = "cancelling all-system PNG export".into();
            }
        }
    }

    fn execute_export(&mut self, ctx: &egui::Context, action: PendingExport) {
        let Some(sector) = &self.editor.sector else {
            self.export_status = "no sector to export".into();
            return;
        };
        let file = |kind, ext, name: String| {
            dialogs::export_file(&format!("Export {kind}"), (kind, ext), &name)
        };
        let sector_name = export::file_stem(&sector.id);
        let (id, description, path) = match &action {
            PendingExport::SectorPng => (
                "export-sector-png",
                "sector PNG export",
                file("PNG", "png", format!("{sector_name}-sector.png")),
            ),
            PendingExport::SectorSvg => (
                "export-sector-svg",
                "sector SVG export",
                file("SVG", "svg", format!("{sector_name}-sector.svg")),
            ),
            PendingExport::SectorHtml => (
                "export-sector-html",
                "sector HTML export",
                file("HTML", "html", format!("{sector_name}-sector.html")),
            ),
            PendingExport::SystemPng(system) => (
                "export-system-png",
                "system PNG export",
                file("PNG", "png", format!("{}.png", export::file_stem(system))),
            ),
            PendingExport::AllSystemPngs => (
                ALL_SYSTEM_PNG_JOB_ID,
                "all-system PNG export",
                dialogs::export_folder("Export all system maps to folder"),
            ),
            PendingExport::Bundle { .. } => (
                "export-bundle",
                "sector bundle export",
                dialogs::export_folder("Export bundle to folder"),
            ),
        };
        if let Some(path) = path {
            self.start_export(ctx, id, description, action, path);
        }
    }

    /// Exports the sector of the editor: `self.sector` is old while EDIT-MAP is in view. Asks
    /// before it writes into a folder that was there already.
    fn start_export(
        &mut self,
        ctx: &egui::Context,
        id: &str,
        description: &str,
        action: PendingExport,
        path: Utf8PathBuf,
    ) {
        let Some(sector) = self.editor.sector.clone().map(Arc::new) else {
            return;
        };
        // For a single file the dialog has asked.
        let folder = match &action {
            PendingExport::AllSystemPngs => Some(path.join("systems")),
            PendingExport::Bundle { .. } => Some(path.join(export::sanitize_dir_name(&sector.id))),
            _ => None,
        };
        if let Some(folder) = folder.filter(|folder| fs::exists(folder)) {
            if !(self.editor.confirm)(&format!("{folder} already exists. Overwrite it?")) {
                return;
            }
        }
        self.export_job_revision = self.export_job_revision.wrapping_add(1);
        self.export_status = format!("{description} queued");
        let job = ExportJob {
            action,
            sector,
            path,
            scale: self.export_scale.max(1),
            theme: self.export_theme_name.clone(),
            heatmap: self.heatmap_mode,
            route_view_mode: self.route_view_mode,
        };
        let revision = self.export_job_revision;
        self.export_job = Some(crate::jobs::start_job(id, revision, description, ctx, job));
    }

    /// Asks for a bundle: the sector, its reports and the data folder that belongs to it.
    pub(super) fn request_bundle(&mut self) {
        let worlds_toml = self.data_editor.worlds_toml_path.as_deref();
        let data_dir = worlds_toml.and_then(std::path::Path::parent);
        let data_dir = data_dir.filter(|dir| fs::is_dir(dir));
        let data_dir = data_dir.map(|dir| Utf8PathBuf::from_path_buf(dir.to_path_buf()));
        match data_dir.transpose() {
            Ok(data_dir) => self.pending_export = Some(PendingExport::Bundle { data_dir }),
            Err(_) => self.export_status = "export failed: non-UTF8 data path".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use camino::Utf8Path;

    /// A web worker receives an export as JSON and must write the same files.
    #[test]
    fn exports_are_the_same_in_a_worker() {
        let project = Utf8Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/m42_project");
        let input = sectorforge::load_project(&project).unwrap();
        let sector = Arc::new(sectorforge::generate_sector(input).unwrap());
        let data_dir = Some(project.join("data/worlds"));
        let cases = [
            (PendingExport::SectorPng, "a.png"),
            (PendingExport::SectorSvg, "a.svg"),
            (PendingExport::SectorHtml, "a.html"),
            (
                PendingExport::SystemPng(sector.systems[0].id.clone()),
                "system.png",
            ),
            (PendingExport::Bundle { data_dir }, ""),
        ];
        let tmp = tempfile::tempdir().unwrap();
        let dir = Utf8Path::from_path(tmp.path()).unwrap();
        for (action, file) in cases {
            let write = |to: &Utf8Path| {
                fs::create_dir_all(to).unwrap();
                ExportJob {
                    action: action.clone(),
                    sector: Arc::clone(&sector),
                    path: to.join(file),
                    scale: 1,
                    theme: "print_mono".into(),
                    heatmap: HeatmapMode::Threat,
                    route_view_mode: RouteViewMode::TopLevel,
                }
            };
            let job = serde_json::to_vec(&write(&dir.join("worker"))).unwrap();
            let status = crate::jobs::run_received_job::<ExportJob>(&job);
            let status: ExportJobResult = serde_json::from_slice(&status).unwrap();
            assert!(status.0.starts_with("exported "), "{}", status.0);

            let ctx = egui::Context::default();
            let direct = write(&dir.join("thread"));
            let handle = crate::jobs::start_job("test", 1, "test", &ctx, direct);
            handle.receiver.recv().unwrap();
            if !file.is_empty() {
                let read = |from: &str| fs::read(dir.join(from).join(file)).unwrap();
                assert!(read("worker") == read("thread"), "{file} differs");
            }
        }
        let bundle = dir.join("worker").join(&*sector.id);
        assert!(bundle.join("out/sector.json").is_file());
        assert!(bundle.join("data/worlds.toml").is_file());
    }

    #[test]
    fn a_project_without_data_has_a_bundle_too() {
        let tmp = tempfile::tempdir().unwrap();
        let config = "[inputs]\nworld_data_dir = \"data\"\n";
        fs::write(tmp.path().join("sectorforge.toml"), config).unwrap();
        let sector = sectorforge::sector_model::empty_sector("s", "S", "s", 8, 8);
        let mut app = App::new_with_source(sector, tmp.path().join("out/sector.json"));
        for (folder, packed) in [("out", false), ("data", true)] {
            fs::create_dir_all(tmp.path().join(folder)).unwrap();
            app.request_bundle();
            let Some(PendingExport::Bundle { data_dir }) = &app.pending_export else {
                panic!("{}", app.export_status);
            };
            assert_eq!(data_dir.is_some(), packed);
        }
    }

    #[test]
    fn an_export_holds_the_last_change_and_asks_before_it_fills_a_folder_again() {
        let mut app = App::new(sectorforge::sector_model::empty_sector(
            "my s", "", "s", 8, 8,
        ));
        app.view = crate::app::View::Edit;
        app.editor.sector.as_mut().unwrap().title = "Changed".into();
        app.editor.mark_dirty();
        let tmp = tempfile::tempdir().unwrap();
        let dir = Utf8Path::from_path(tmp.path()).unwrap();
        let bundle = PendingExport::Bundle { data_dir: None };
        for action in [bundle, PendingExport::AllSystemPngs] {
            for (answer, starts) in [(None, true), (Some(false), false), (Some(true), true)] {
                app.editor.confirm = match answer {
                    None => |_| panic!("the folder is new"),
                    Some(true) => |_| true,
                    Some(false) => |_| false,
                };
                let ctx = egui::Context::default();
                app.start_export(&ctx, "", "", action.clone(), dir.into());
                let job = app.export_job.take();
                assert_eq!(job.is_some(), starts, "{action:?} {answer:?}");
                job.map(|job| job.receiver.recv().unwrap());
            }
        }
        let exported = sectorforge::load_sector_json(dir.join("my_s/out/sector.json"));
        assert_eq!(&*exported.unwrap().title, "Changed");
    }

    /// A sector of someone else can have any id.
    #[test]
    fn an_id_does_not_lead_out_of_the_export_folder() {
        use sectorforge::sector_model::{empty_sector, HexCoord, SystemKind};

        let mut sector = empty_sector("s", "S", "s", 8, 8);
        sector
            .add_system_full(HexCoord { q: 0, r: 0 }, "One", SystemKind::Star, None)
            .unwrap();
        sector.systems[0].id = sectorforge::ids::SystemId::new("../../x");
        let tmp = tempfile::tempdir().unwrap();
        let path = Utf8Path::from_path(tmp.path()).unwrap().join("export");
        let job = ExportJob {
            action: PendingExport::AllSystemPngs,
            sector: Arc::new(sector),
            path: path.clone(),
            scale: 1,
            theme: "print_mono".into(),
            heatmap: HeatmapMode::Off,
            route_view_mode: RouteViewMode::TopLevel,
        };
        let status = crate::jobs::run_received_job::<ExportJob>(&serde_json::to_vec(&job).unwrap());
        assert!(status.starts_with(b"\"exported 1 "), "{status:?}");
        assert!(path.join("systems/.._.._x.png").is_file());
    }
}

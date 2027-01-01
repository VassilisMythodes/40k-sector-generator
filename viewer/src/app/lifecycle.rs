use std::sync::mpsc::TryRecvError;
use std::sync::Arc;

use camino::{Utf8Path, Utf8PathBuf};
use serde::{Deserialize, Serialize};

use sectorforge::sector_model::GeneratedSector;
use sectorforge::subsectors::{build_subsectors, SubsectorConfig};
use sectorforge::{fs, SectorError};
use sectorforge_gui_core::dialogs;

use super::{App, View};
use crate::data_editor::DataEditor;
use crate::editor::file_ops::{file_time, may_replace};
use crate::editor::state::Dialog;
use crate::jobs::{self, FromJobPanic, Job, JobContext};

/// Makes the sector of a project that has none yet, and saves it there.
#[derive(Serialize, Deserialize)]
pub struct GenerateJob {
    project: Utf8PathBuf,
}

/// The file with the new sector, or why there is none.
#[derive(Serialize, Deserialize)]
pub struct GenerateJobResult(Result<Utf8PathBuf, String>);

impl FromJobPanic for GenerateJobResult {
    fn from_job_panic(message: String) -> Option<Self> {
        Some(Self(Err(message)))
    }
}

impl Job for GenerateJob {
    const NAME: &'static str = "viewer-generate";
    type Output = GenerateJobResult;

    fn run(self, job_ctx: &JobContext) -> GenerateJobResult {
        GenerateJobResult(self.generate(job_ctx).map_err(|e| e.to_string()))
    }
}

impl GenerateJob {
    fn generate(&self, job_ctx: &JobContext) -> Result<Utf8PathBuf, SectorError> {
        let input = sectorforge::load_project(&self.project)?;
        let cancelled = || job_ctx.is_cancelled();
        let sector =
            sectorforge::generate_sector_with_progress_and_cancel(input, |_| {}, cancelled)?;
        let out = self.project.join("out");
        fs::create_dir_all(&out).map_err(|e| SectorError::io(out.as_str(), e))?;
        let file = out.join("sector.json");
        sectorforge::write_sector_json(&file, &sector)?;
        Ok(file)
    }
}

impl App {
    /// TF-E-2: build the display subsectors for a sector, surfacing any
    /// [`SubsectorBuildError`](sectorforge::subsectors::SubsectorBuildError) as a
    /// status string instead of silently collapsing to an empty `Vec` (the old
    /// `.unwrap_or_default()` swallow). Mirrors the builder's `last_subsector_error`
    /// slot; the viewer routes it through the shared sticky `export_status` line.
    ///
    /// Robustness (#25): a structurally-valid-but-inconsistent `sector.json`
    /// (e.g. a seed system id missing from the system index) can trip an engine
    /// `expect` *inside* `build_subsectors` — a panic the `Result` doesn't cover
    /// — which would otherwise abort the whole GUI on ingestion. We wrap the call
    /// in `catch_unwind` and turn a panic into the same `Option<String>` error
    /// channel, so a bad load becomes a surfaced status line. The
    /// `build_subsectors` signature is left untouched to avoid cross-crate ripple
    /// (`src/export`). Under release `panic = "abort"` `catch_unwind` is a no-op;
    /// the `gui-core` panic-hook crash note (#4) is the fallback there.
    pub(super) fn build_display_subsectors(
        sector: &GeneratedSector,
    ) -> (Vec<sectorforge::subsectors::Subsector>, Option<String>) {
        let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            build_subsectors(sector, SubsectorConfig::default())
        }));
        match built {
            Ok(Ok(subs)) => (subs, None),
            Ok(Err(e)) => (Vec::new(), Some(format!("subsectors: {e}"))),
            Err(payload) => (
                Vec::new(),
                Some(format!(
                    "The map has no subsectors, because they could not be made. The reason: {}",
                    panic_msg(payload.as_ref())
                )),
            ),
        }
    }

    /// Opens another sector and drops what belongs to the one before it. Returns false when the
    /// user keeps that one because of its unsaved changes.
    pub(super) fn set_loaded_sector(
        &mut self,
        sector: GeneratedSector,
        source_path: Option<String>,
    ) -> bool {
        // Before the question, which can stay open for long.
        let time = source_path.as_deref().and_then(file_time);
        let question = "Open something else? Your unsaved changes will be lost.";
        if self.has_unsaved_changes() && !(self.editor.confirm)(question) {
            return false;
        }
        self.export_status.clear();
        if source_path.is_none() || source_path != self.editor.loaded_from {
            self.history_snapshots.clear();
        }

        // The project of a sector in an "out/" folder
        let folder = source_path.as_deref().map(Utf8Path::new);
        let out = folder.and_then(Utf8Path::parent);
        let project = out.filter(|dir| dir.file_name() == Some("out"));
        self.project_dir = project.and_then(Utf8Path::parent).map(Into::into);
        self.data_editor = DataEditor::default();
        if let Some(dir) = &self.project_dir {
            if let Err(e) = self.data_editor.load_from_project(dir) {
                self.data_editor.status = format!("data load failed: {e}");
            }
        }

        self.replace_sector(sector, source_path);
        self.editor.file_time = time;
        true
    }

    /// Shows `sector` in place of the open one.
    pub(super) fn replace_sector(&mut self, sector: GeneratedSector, source_path: Option<String>) {
        let (subs, sub_err) = Self::build_display_subsectors(&sector);
        self.subsectors = subs;
        if let Some(e) = sub_err {
            self.export_status = e;
        }
        self.sector_map_cache = Some(crate::sector_view::SectorMapCache::new(
            &sector,
            &self.subsectors,
        ));
        self.sector = Some(Arc::new(sector.clone()));
        self.sector_selected = None;
        self.sector_selected_route = None;
        self.sector_selected_subsector = None;
        self.sector_selected_region = None;
        self.editor.tool = crate::editor::state::SectorEditTool::Select;
        self.pending_route_start = None;
        self.history_selected_event = None;
        self.planner.clear();
        self.dashboard.invalidate();
        self.heatmap_cache.invalidate();
        self.sector_overview_cache.invalidate();

        // Always set the sector in the editor and clear dirty flag when explicitly loading
        self.editor.set_sector(sector, source_path);
        self.editor.dirty = false;
        // `self.sector` was seeded directly above; mark the bridge in sync so it
        // doesn't redundantly re-derive the snapshot we just built.
        self.synced_revision = self.editor.revision;

        self.zoom_to_fit();
    }

    pub(super) fn revert_to_snapshot(&mut self, index: usize) {
        let question = "Go back to this snapshot? Your unsaved changes will be lost.";
        if self.editor.dirty && !(self.editor.confirm)(question) {
            return;
        }
        let (_, sector) = self.history_snapshots[index].clone();
        self.replace_sector(sector, self.editor.loaded_from.clone());
        self.editor.mark_dirty();
    }

    /// Shows the whole map as soon as it is drawn, because only then its area is known.
    pub(super) fn zoom_to_fit(&mut self) {
        self.fitted_area = Some(egui::Vec2::ZERO);
    }

    pub(super) fn save_sector_to_source(&mut self) {
        let Some(path) = self.editor.loaded_from.clone() else {
            return self.save_sector_as();
        };
        if may_replace(&path, self.editor.file_time, self.editor.confirm) {
            return self.write_sector_to_path(Utf8Path::new(&path));
        }
        self.export_status = "Not saved: the file was changed by another program or tab. \
                              SAVE AS in EDIT-MAP keeps both versions."
            .into();
        // Or it would ask again at the next letter.
        if std::mem::take(&mut self.editor.auto_save) {
            self.export_status += " AUTO-SAVE is off now.";
        }
    }

    pub(super) fn save_sector_as(&mut self) {
        if self.editor.sector.is_none() {
            self.export_status = "no sector to save".into();
            return;
        }
        let (dir, filter) = (self.sector_dir(), ("Sector JSON", "json"));
        let title = "Save sector.json";
        if let Some(path) = dialogs::save_file(title, filter, "sector.json", dir.as_deref()) {
            self.write_sector_to_path(&path);
        }
    }

    pub(super) fn open_sector(&mut self, path: Utf8PathBuf) {
        match sectorforge::load_sector_json(&path) {
            Ok(sector) => {
                let opened = self.set_loaded_sector(sector, Some(path.into_string()));
                // SEGMENTUM does not show it, and SYSTEM shows a system of the one before.
                if opened && matches!(self.view, View::Segmentum | View::System { .. }) {
                    self.view = View::Sector;
                }
            }
            Err(e) => self.export_status = format!("load failed: {e}"),
        }
    }

    /// Opens the sector of `project`. If there is none yet, [`GenerateJob`] makes it first.
    pub(super) fn load_project_path(&mut self, ctx: &egui::Context, project: Utf8PathBuf) {
        let file = project.join("out").join("sector.json");
        if fs::exists(&file) {
            return self.open_sector(file);
        }
        let description = format!("making the sector of {project}");
        let revision = self.editor.revision;
        let job = GenerateJob { project };
        let job = jobs::start_job("generate", revision, &description, ctx, job);
        self.generate_job = Some(job);
    }

    /// Opens what [`GenerateJob`] made, unless the user has gone on with something else.
    pub(super) fn handle_generate_job(&mut self) {
        let Some(job) = &self.generate_job else {
            return;
        };
        let made = match job.receiver.try_recv() {
            Ok(GenerateJobResult(made)) => made,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("it was stopped".into()),
        };
        // An open window belongs to the sector in view.
        let waiting = job.revision == self.editor.revision
            && !self.has_unsaved_changes()
            && matches!(self.editor.dialog, Dialog::None)
            && self.pending_export.is_none();
        self.generate_job = None;
        match made {
            Ok(file) if waiting => self.open_sector(file),
            Ok(file) => self.export_status = format!("{file} is ready. Choose OPEN to see it."),
            Err(e) => self.export_status = format!("making the sector failed: {e}"),
        }
    }

    /// The running [`GenerateJob`] in the top bar.
    pub(super) fn show_generate_job(&mut self, ui: &mut egui::Ui) {
        let Some(job) = &self.generate_job else {
            return;
        };
        ui.spinner();
        ui.label(&job.description);
        if ui.button("CANCEL").clicked() {
            job.cancel();
            self.generate_job = None;
            self.export_status =
                "stopped: the new project has no sector yet, the Builder can make one".into();
        }
    }

    /// Testable core of the viewer save path (G6): refresh derived manifest
    /// counts (covers editor-panel edits that mutated the sector without going
    /// through `mark_live_sector_dirty`) then pretty-print. Encode-only — the
    /// caller owns mkdir + `fs::write`.
    pub(super) fn sector_to_json_bytes(
        sector: &mut GeneratedSector,
    ) -> Result<String, serde_json::Error> {
        Self::refresh_live_manifest_counts(sector);
        serde_json::to_string_pretty(sector)
    }

    pub(super) fn write_sector_to_path(&mut self, path: &Utf8Path) {
        // Serialize the single source of truth (F-S1).
        let Some(sector) = self.editor.sector.as_mut() else {
            self.export_status = "save failed: no sector to save".into();
            return;
        };
        let text = match Self::sector_to_json_bytes(sector) {
            Ok(text) => text,
            Err(e) => {
                self.export_status = format!("save failed: encode: {e}");
                return;
            }
        };
        if let Some(parent) = path.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                self.export_status = format!("save failed: mkdir {parent}: {e}");
                return;
            }
        }
        match fs::write(path, text) {
            Ok(()) => {
                self.editor.dirty = false;
                self.editor.file_time = file_time(path);
                self.editor.loaded_from = Some(path.to_string());
                self.export_status = format!("saved {path}");
                self.update_segmentum_child();
            }
            Err(e) => {
                self.export_status = format!("save failed: write {path}: {e}");
            }
        }
    }
}

/// Best-effort message from a `catch_unwind` payload (#25). Panic payloads are
/// almost always `&str` or `String`; anything else degrades to a placeholder.
fn panic_msg(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "<non-string panic payload>".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::PendingExport;
    use sectorforge::sector_model::empty_sector;
    use std::time::Duration;

    /// A web worker receives the job as JSON.
    #[test]
    fn a_new_project_gets_its_sector_from_a_worker() {
        let presets = Utf8Path::new(env!("CARGO_MANIFEST_DIR")).join("../presets");
        let tmp = tempfile::tempdir().unwrap();
        let project = Utf8Path::from_path(tmp.path()).unwrap().join("new");
        let seed = Some("s1");
        sectorforge::presets::scaffold(&presets, "m42-classic", &project, seed).unwrap();
        let work = || {
            let job = serde_json::to_vec(&GenerateJob {
                project: project.clone(),
            });
            let made = jobs::run_received_job::<GenerateJob>(&job.unwrap());
            serde_json::from_slice::<GenerateJobResult>(&made)
                .unwrap()
                .0
        };
        let file = work().unwrap();
        assert_eq!(file, project.join("out/sector.json"));
        assert_eq!(&*sectorforge::load_sector_json(&file).unwrap().seed, "s1");

        std::fs::remove_file(project.join("sectorforge.toml")).unwrap();
        assert!(work().unwrap_err().contains("sectorforge.toml"));
    }

    #[test]
    fn a_new_project_never_replaces_what_the_user_opened_or_changed_since() {
        let tmp = tempfile::tempdir().unwrap();
        let file = Utf8Path::from_path(tmp.path()).unwrap().join("sector.json");
        sectorforge::write_sector_json(&file, &empty_sector("new", "New", "s", 8, 8)).unwrap();
        let shown_after = |meanwhile: fn(&mut App)| {
            let mut app = App::new(empty_sector("old", "Old", "s", 8, 8));
            app.view = View::Segmentum;
            let (sender, receiver) = std::sync::mpsc::channel();
            app.generate_job = Some(jobs::JobHandle {
                id: String::new(),
                revision: app.editor.revision,
                description: String::new(),
                progress: Arc::default(),
                status: Arc::default(),
                cancelled: Arc::default(),
                receiver,
            });
            app.handle_generate_job();
            assert!(app.generate_job.is_some(), "it still runs");
            meanwhile(&mut app);
            sender.send(GenerateJobResult(Ok(file.clone()))).unwrap();
            app.handle_generate_job();
            assert!(app.generate_job.is_none());
            let id = app.editor.sector.unwrap().id;
            let opened = matches!(app.view, View::Sector);
            assert_eq!(opened, &*id == "new");
            assert_eq!(app.export_status.contains("is ready"), !opened);
            id.to_string()
        };
        assert_eq!(shown_after(|_| {}), "new");
        assert_eq!(shown_after(|app| app.editor.mark_dirty()), "old");
        assert_eq!(shown_after(|app| app.data_editor.dirty = true), "old");
        let open_other = |app: &mut App| {
            app.set_loaded_sector(empty_sector("other", "Other", "s", 8, 8), None);
        };
        assert_eq!(shown_after(open_other), "other");

        let window = |app: &mut App| app.editor.dialog = Dialog::Message("open".into());
        assert_eq!(shown_after(window), "old");
        let export = |app: &mut App| app.pending_export = Some(PendingExport::SectorPng);
        assert_eq!(shown_after(export), "old");
        let system = |app: &mut App| {
            app.view = View::System {
                system_id: "sys-0091".into(),
                selection: crate::system_view::SystemSelection::None,
            };
        };
        assert_eq!(shown_after(system), "new");
    }

    /// The Builder or another tab can save the same file.
    #[test]
    fn a_file_that_changed_since_is_replaced_only_when_the_user_says_so() {
        let tmp = tempfile::tempdir().unwrap();
        let file = Utf8Path::from_path(tmp.path()).unwrap().join("sector.json");
        let somebody_writes = |title: &str, seconds_ago| {
            sectorforge::write_sector_json(&file, &empty_sector("s", title, "s", 8, 8)).unwrap();
            let time = std::time::SystemTime::now() - Duration::from_secs(seconds_ago);
            let file = std::fs::File::options().write(true).open(&file).unwrap();
            file.set_modified(time).unwrap();
        };
        let title = || sectorforge::load_sector_json(&file).unwrap().title;
        let change = |app: &mut App, title: &str| {
            app.editor.sector.as_mut().unwrap().title = title.into();
            app.editor.mark_dirty();
            app.sync_derived_sector();
        };
        somebody_writes("First", 60);
        let mut app = App::new_with_source(empty_sector("s", "First", "s", 8, 8), (&file).into());
        app.view = View::Edit;
        let before = app.editor.sector.clone().unwrap();
        app.history_snapshots.push(("1".into(), before));

        app.editor.confirm = |_| panic!("nobody else has written the file");
        change(&mut app, "Mine");
        app.save_sector_to_source();
        app.editor.auto_save = true;
        change(&mut app, "Mine too");
        assert_eq!(&*title(), "Mine too");

        somebody_writes("Other", 30);
        app.editor.confirm = |_| false;
        change(&mut app, "Mine again");
        assert!(app.editor.dirty && app.export_status.starts_with("Not saved"));
        app.editor.confirm = |_| panic!("AUTO-SAVE asks again and again");
        change(&mut app, "Still mine");
        assert_eq!(&*title(), "Other");

        app.editor.confirm = |_| true;
        app.revert_to_snapshot(0);
        app.editor.confirm = |_| false;
        app.save_sector_to_source();
        assert_eq!(&*title(), "Other");
        app.editor.confirm = |question| question.contains("was changed by another program or tab");
        app.save_sector_to_source();
        assert_eq!(&*title(), "First");
        assert!(!app.editor.dirty);
    }

    // G6: the viewer save path's testable core. Encode refreshes manifest
    // counts then pretty-prints; assert it round-trips through serde and that
    // re-encoding the decoded value is byte-identical.
    #[test]
    fn sector_to_json_bytes_round_trips_through_serde() {
        use sectorforge::ids::system_id;
        use sectorforge::sector_model::{
            empty_sector, empty_system, empty_world, GeneratedSector, HexCoord, SystemKind,
        };

        let mut sector = empty_sector("rt", "RoundTrip", "seed-1", 8, 8);
        let mut sys = empty_system(
            system_id(1),
            1,
            "S1".into(),
            HexCoord { q: 0, r: 0 },
            SystemKind::Star,
            None,
        );
        sys.worlds.push(empty_world(0, 0, "W1".into()));
        sector.systems.push(sys);

        let json = crate::app::App::sector_to_json_bytes(&mut sector).expect("encode");
        // refresh_live_manifest_counts ran: manifest reflects the pushed data.
        assert_eq!(sector.manifest.system_count, 1);
        assert_eq!(sector.manifest.world_count, 1);

        let back: GeneratedSector = serde_json::from_str(&json).expect("decode round-trip");
        assert_eq!(&*back.id, "rt");
        assert_eq!(back.width, 8);
        assert_eq!(back.height, 8);
        assert_eq!(back.systems.len(), 1);
        assert_eq!(back.manifest.system_count, 1);
        assert_eq!(back.manifest.world_count, 1);

        // GeneratedSector has no PartialEq; compare via a byte-identical re-encode.
        let mut back2 = back;
        assert_eq!(
            crate::app::App::sector_to_json_bytes(&mut back2).unwrap(),
            json
        );
    }

    // #25: `build_display_subsectors` wraps the engine call in `catch_unwind`,
    // so an inconsistent loaded sector surfaces as the `Option<String>` error
    // instead of aborting the GUI. A valid sector yields no error (the wrapper
    // is transparent on the happy path).
    #[test]
    fn build_display_subsectors_ok_on_valid_sector() {
        use sectorforge::ids::system_id;
        use sectorforge::sector_model::{empty_sector, empty_system, HexCoord, SystemKind};

        let mut sector = empty_sector("t", "T", "seed-1", 8, 8);
        sector.systems.push(empty_system(
            system_id(1),
            1,
            "S1".into(),
            HexCoord { q: 1, r: 1 },
            SystemKind::Star,
            None,
        ));
        let (_subs, err) = crate::app::App::build_display_subsectors(&sector);
        assert!(err.is_none(), "valid sector should not surface an error");
    }

    // The panic-message extractor used to populate that error string handles the
    // common payload shapes a caught engine `expect` produces.
    #[test]
    fn panic_msg_extracts_str_string_and_falls_back() {
        let s: Box<dyn std::any::Any + Send> = Box::new("missing sys");
        assert_eq!(panic_msg(s.as_ref()), "missing sys");
        let owned: Box<dyn std::any::Any + Send> = Box::new(String::from("boom"));
        assert_eq!(panic_msg(owned.as_ref()), "boom");
        let other: Box<dyn std::any::Any + Send> = Box::new(7u8);
        assert_eq!(panic_msg(other.as_ref()), "<non-string panic payload>");
    }
}

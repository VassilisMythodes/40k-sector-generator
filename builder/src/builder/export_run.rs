//! §EX1..§EX8 EXPORT runtime: the chosen output folder, the standalone-system
//! export form, the cached `render-markdown` preview, and the last result.
//!
//! The bundle, "Export everything" and a single overlay run as an [`ExportJob`].
//! The standalone system is written at once. The
//! per-format / bitmap / HTML knobs (§EX1..§EX4) are *not* duplicated here:
//! they edit the project's own [`sectorforge::config::OutputConfig`] in
//! `BuilderState::config.outputs` directly, so they round-trip to
//! `sectorforge.toml` on save and feed `export_sector` unchanged. This struct
//! only owns the transient bits the panel needs to remember between frames.

use std::sync::mpsc::TryRecvError;
use std::sync::Arc;

use camino::{Utf8Path, Utf8PathBuf};
use serde::{Deserialize, Serialize};

use sectorforge::briefing::{self, AudiencePreset};
use sectorforge::config::{AppConfig, OutputFormat};
use sectorforge::export::export_all_with_progress;
use sectorforge::sector_model::GeneratedSector;
use sectorforge::{ExportProgress, SectorError};
use sectorforge_gui_core::human_bytes;
use sectorforge_gui_core::jobs::{start_job, stopped, Job, JobContext, JobHandle};

use super::DataCatalogs;

/// Result the async bundle-export worker posts back over the channel.
#[derive(Serialize, Deserialize)]
pub enum ExportJobResult {
    /// Export succeeded; carries the success message.
    Done(String),
    /// Export failed; carries the error message.
    Failed(String),
}

impl sectorforge_gui_core::jobs::FromJobPanic for ExportJobResult {
    fn from_job_panic(message: String) -> Option<Self> {
        Some(Self::Failed(stopped("The export", &message)))
    }
}

/// §EX7 per-overlay writers, mirroring the CLI subcommands of the same name.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Overlay {
    History,
    Personae,
    Hooks,
    Prose,
    Relations,
    Regions,
    Economy,
    Interestingness,
    Briefing,
    Missions,
    Sites,
    Analyze,
}

pub const OVERLAYS: &[Overlay] = &[
    Overlay::History,
    Overlay::Personae,
    Overlay::Hooks,
    Overlay::Prose,
    Overlay::Relations,
    Overlay::Regions,
    Overlay::Economy,
    Overlay::Interestingness,
    Overlay::Briefing,
    Overlay::Missions,
    Overlay::Sites,
    Overlay::Analyze,
];

impl Overlay {
    pub fn label(self) -> &'static str {
        match self {
            Overlay::History => "history",
            Overlay::Personae => "personae",
            Overlay::Hooks => "hooks",
            Overlay::Prose => "prose (gazetteer)",
            Overlay::Relations => "relations",
            Overlay::Regions => "regions",
            Overlay::Economy => "economy",
            Overlay::Interestingness => "interestingness",
            Overlay::Briefing => "briefing",
            Overlay::Missions => "missions",
            Overlay::Sites => "sites",
            Overlay::Analyze => "analyze",
        }
    }

    /// Base name(s) the writer drops into the output folder (for the success
    /// message). Each overlay writes `<base>.md` + `<base>.json`.
    pub fn artefact(self) -> &'static str {
        match self {
            Overlay::History => "history",
            Overlay::Personae => "personae",
            Overlay::Hooks => "hooks",
            Overlay::Prose => "gazetteer",
            Overlay::Relations => "relations",
            Overlay::Regions => "regions",
            Overlay::Economy => "economy",
            Overlay::Interestingness => "interestingness",
            Overlay::Briefing => "briefing-gm_full_truth",
            Overlay::Missions => "missions",
            Overlay::Sites => "sites",
            Overlay::Analyze => "analysis",
        }
    }
}

/// Derive the requested overlay over `sector` (using the loaded catalog config, or its
/// default) and write its `.md` + `.json` into `dir`.
pub fn write_overlay(
    sector: &GeneratedSector,
    config: &AppConfig,
    cats: &DataCatalogs,
    dir: &Utf8Path,
    overlay: Overlay,
) -> Result<(), SectorError> {
    match overlay {
        Overlay::History => {
            let mut cfg = cats
                .history
                .clone()
                .unwrap_or_else(|| config.history.clone());
            cfg.enabled = true;
            // The chronicle has the events of the user too.
            if sector.chronicle.is_empty() {
                let report = sectorforge::derive_history_with(sector, &cfg);
                return sectorforge::write_history(dir, &report, &cfg);
            }
            sectorforge::write_history(dir, &sector.chronicle, &cfg)
        }
        Overlay::Personae => {
            let cfg = cats.personae.clone().unwrap_or_default();
            let report = sectorforge::derive_personae_with(sector, &cfg);
            sectorforge::write_personae(dir, &report)
        }
        Overlay::Hooks => {
            let cfg = cats.hooks.clone().unwrap_or_default();
            let report = sectorforge::derive_hooks_with(sector, &cfg);
            sectorforge::write_hooks(dir, &report, &cfg)
        }
        Overlay::Prose => {
            let cfg = cats.prose.clone().unwrap_or_default();
            let report = sectorforge::derive_prose_with(sector, &cfg);
            sectorforge::write_prose(dir, &report)
        }
        Overlay::Relations => {
            let report = sectorforge::relations::RelationsReport {
                sector_id: sector.id.to_string(),
                seed: sector.seed.to_string(),
                matrix: (*sector.relations).clone(),
            };
            sectorforge::write_relations(dir, &report)
        }
        Overlay::Regions => sectorforge::write_regions(dir, &sector.id, &sector.regions),
        Overlay::Economy => sectorforge::write_economy(dir, &sector.id, &sector.economy),
        Overlay::Interestingness => {
            let cfg = sectorforge::interestingness::InterestingnessConfig::default();
            let report = sectorforge::derive_interestingness_with(sector, &cfg);
            sectorforge::write_interestingness(dir, &report)
        }
        Overlay::Briefing => {
            let profile = briefing::preset(AudiencePreset::GmFullTruth);
            let pack = sectorforge::apply_briefing(sector, &profile);
            sectorforge::write_briefing(dir, &pack, &profile)
        }
        Overlay::Missions => {
            let cfg = cats.missions.clone().unwrap_or_default();
            let report = sectorforge::derive_missions_with(sector, &cfg);
            sectorforge::write_missions(dir, &report, &cfg)
        }
        Overlay::Sites => {
            let cfg = cats.sites.clone().unwrap_or_default();
            let report = sectorforge::derive_sites_with(sector, &cfg);
            sectorforge::write_sites(dir, &report, &cfg)
        }
        Overlay::Analyze => {
            let report = sectorforge::analyze_sector_with(sector, &config.analyze);
            sectorforge::write_analysis(dir, &report)
        }
    }
}

/// What a job says that was cancelled while it wrote into `dir`.
pub(super) fn cancelled(dir: &Utf8Path) -> String {
    format!("Cancelled. What was already written stays in {dir}")
}

/// Writes `sector` under `config.outputs` into `dir`.
#[derive(Serialize, Deserialize)]
pub struct ExportJob {
    pub sector: Arc<GeneratedSector>,
    pub config: AppConfig,
    /// §EX8: also write every overlay, derived with these catalogs.
    pub reports: Option<DataCatalogs>,
    /// §EX7: write this one overlay and nothing else.
    pub only: Option<(Overlay, DataCatalogs)>,
    pub dir: Utf8PathBuf,
}

/// The maps of the single systems take about this many times as long as one report or one
/// format, whatever the size of the sector: the time of each grows with its systems.
const SYSTEM_MAPS: f32 = 70.0;

impl Job for ExportJob {
    const NAME: &'static str = "builder-export";
    type Output = ExportJobResult;

    fn run(self, job_ctx: &JobContext) -> ExportJobResult {
        let Self { sector, config, .. } = &self;
        let (outputs, dir) = (&config.outputs, &self.dir);
        if let Some((overlay, cats)) = &self.only {
            let name = overlay.label();
            job_ctx.set_status(format!("Writing the report {name}…"));
            return match write_overlay(sector, config, cats, dir, *overlay) {
                Ok(()) => ExportJobResult::Done(format!(
                    "Exported to {dir}: {0}.md, {0}.json",
                    overlay.artefact()
                )),
                Err(e) => ExportJobResult::Failed(format!("The report {name} failed: {e}")),
            };
        }
        let maps = outputs.bitmap.render_systems && outputs.formats.contains(&OutputFormat::Bitmap);
        let reports = self.reports.as_ref().map_or(0, |_| OVERLAYS.len());
        let steps = (reports + outputs.formats.len()) as f32 + if maps { SYSTEM_MAPS } else { 0.0 };
        let show = |done: f32| job_ctx.set_progress(done / steps.max(1.0));
        let mut done = 0.0;

        // A report that fails does not stop the rest.
        let mut failures = Vec::new();
        if let Some(cats) = &self.reports {
            for (i, overlay) in OVERLAYS.iter().enumerate() {
                if job_ctx.is_cancelled() {
                    return ExportJobResult::Failed(cancelled(dir));
                }
                let name = overlay.label();
                job_ctx.set_status(format!("Writing report {} of {reports}: {name}…", i + 1));
                let written = write_overlay(sector, config, cats, dir, *overlay);
                failures.extend(written.err().map(|e| format!("{name}: {e}")));
                done += 1.0;
                show(done);
            }
        }

        let mut on_progress = |ev: ExportProgress| match ev {
            ExportProgress::FormatStarted { format } => {
                job_ctx.set_status(format!("Writing {format}…"));
            }
            ExportProgress::JsonProgress { bytes_written } => {
                job_ctx.set_status(format!("Writing json… {}", human_bytes(bytes_written)));
            }
            ExportProgress::PerSystemJson { current, total } => {
                job_ctx.set_status(format!("Writing one file per system… {current} of {total}"));
            }
            ExportProgress::FormatComplete { .. } => {
                done += 1.0;
                show(done);
            }
            ExportProgress::SystemMaps { current, total } => {
                job_ctx.set_status(format!("Drawing the system maps… {current} of {total}"));
                show(done + SYSTEM_MAPS * current as f32 / total as f32);
            }
            _ => {}
        };
        let cancel = || job_ctx.is_cancelled();
        match export_all_with_progress(sector, outputs, dir, &mut on_progress, &cancel) {
            Ok(()) => {}
            Err(SectorError::GenerationCancelled) => {
                return ExportJobResult::Failed(cancelled(dir));
            }
            Err(e) => return ExportJobResult::Failed(format!("The export failed: {e}")),
        }
        job_ctx.set_progress(1.0);
        if !failures.is_empty() {
            let (n, why) = (failures.len(), failures.join("; "));
            return ExportJobResult::Failed(format!(
                "{n} of {reports} reports failed: {why}. Everything else is in {dir}"
            ));
        }
        let formats = outputs.formats.iter().map(OutputFormat::as_slug);
        let mut written: Vec<String> = formats.map(Into::into).collect();
        if reports > 0 {
            written.push(format!("{reports} reports"));
        }
        ExportJobResult::Done(format!("Exported to {dir}: {}", written.join(", ")))
    }
}

/// Per-frame EXPORT state owned by [`crate::builder::BuilderState`]. In-memory
/// only — never serialised into `sector.json` or the `.sgforge` session.
///
/// The bundle / "everything" writers run **off-thread** through
/// [`ExportState::spawn_bundle`] so a large `sector.json` write streams live
/// byte progress instead of freezing the UI (mirrors [`super::random_run`]).
/// The standalone-system writer stays synchronous (small).
pub struct ExportState {
    /// §EX1 / §EX7 / §EX8: folder every export writes into. `None` until the
    /// user picks one; all export buttons stay disabled while it is unset.
    pub output_dir: Option<Utf8PathBuf>,
    /// §EX5: seed override for the standalone single-system export. Empty =
    /// fall back to the project's `generation.seed` (CLI parity with
    /// `generate-system` omitting `--seed`).
    pub sys_seed: String,
    /// §EX5: axial hex coordinate the standalone system is stamped at.
    pub sys_coord_q: i32,
    pub sys_coord_r: i32,
    /// §EX5: 1-based system index (mixed into the stage RNG + the `sys-NNNN`
    /// id). Must be >= 1; the generator rejects 0.
    pub sys_index: usize,
    /// §EX5: also write `<id>.md` alongside `<id>.json`.
    pub sys_markdown: bool,
    /// §EX6: the lines of `render_sector_markdown` of the live sector. `None` until
    /// the user clicks "Refresh preview".
    pub md_preview: Option<Vec<String>>,
    /// What the last export says about itself, good or bad. It stays until the next one.
    pub result: Option<Result<String, String>>,
    /// In-flight async bundle export. `Some` between dispatch and result drain.
    pub job: Option<JobHandle<ExportJobResult>>,
    /// Bumped on every dispatch; stale worker results are dropped.
    pub revision: u64,
    /// What the last bundle has written as `sector.json`. In the folder of the
    /// project that is no change from outside.
    pub exported: Option<Arc<GeneratedSector>>,
}

impl Default for ExportState {
    fn default() -> Self {
        Self {
            output_dir: None,
            sys_seed: String::new(),
            sys_coord_q: 0,
            sys_coord_r: 0,
            sys_index: 1,
            sys_markdown: true,
            md_preview: None,
            result: None,
            job: None,
            revision: 0,
            exported: None,
        }
    }
}

impl ExportState {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// True while an async bundle export is in flight.
    pub fn is_running(&self) -> bool {
        self.job.is_some()
    }

    /// Overall completion in `[0.0, 1.0]` for the progress bar.
    pub fn fraction(&self) -> f32 {
        self.job.as_ref().map_or(0.0, JobHandle::progress)
    }

    /// Latest live status line the worker posted (e.g. the `sector.json` byte
    /// counter), or `None` when idle / not yet reported.
    pub fn status_text(&self) -> Option<String> {
        let job = self.job.as_ref()?;
        if job.is_cancelled() {
            return Some("Cancelling…".into());
        }
        job.status()
    }

    /// Dispatch an async export, streaming [`ExportProgress`] so the UI stays
    /// responsive during a large `sector.json` write. Cancels any prior job first.
    pub fn spawn_bundle(&mut self, ctx: &egui::Context, job: ExportJob) {
        self.revision = self.revision.wrapping_add(1);
        self.result = None;
        if let Some(job) = self.job.take() {
            job.cancel();
        }
        if job.only.is_none() {
            self.exported = Some(job.sector.clone());
        }
        self.job = Some(start_job(
            ExportJob::NAME,
            self.revision,
            "Exporting bundle…",
            ctx,
            job,
        ));
    }

    /// Stops the in-flight job before its next file. It runs until [`Self::pump`] hears from it.
    pub fn cancel(&mut self) {
        if let Some(job) = &self.job {
            job.cancel();
        }
    }

    /// Per-frame drain: takes over the result of the job once it is there.
    pub fn pump(&mut self) {
        let drained = self
            .job
            .as_ref()
            .and_then(|job| match job.receiver.try_recv() {
                Ok(result) => Some((job.revision, result)),
                // A web worker takes its files with it.
                Err(TryRecvError::Disconnected) if job.is_cancelled() => Some((
                    job.revision,
                    ExportJobResult::Failed("Cancelled. Nothing was written.".into()),
                )),
                Err(TryRecvError::Disconnected) => Some((
                    job.revision,
                    ExportJobResult::Failed(stopped("The export", "it gave no result.")),
                )),
                Err(TryRecvError::Empty) => None,
            });
        let Some((revision, result)) = drained else {
            return;
        };
        self.job = None;
        // A newer dispatch supersedes this job; drop the result.
        if revision == self.revision {
            self.result = Some(match result {
                ExportJobResult::Done(message) => Ok(message),
                ExportJobResult::Failed(message) => Err(message),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::BuilderState;

    #[test]
    fn overlay_list_has_twelve_distinct_entries() {
        assert_eq!(OVERLAYS.len(), 12);
        for (i, a) in OVERLAYS.iter().enumerate() {
            for b in &OVERLAYS[i + 1..] {
                assert_ne!(a.label(), b.label());
            }
        }
    }

    #[test]
    fn write_overlay_emits_md_and_json_for_every_overlay() {
        let state = BuilderState::new_blank("ex", "Export Test", "seed-ex", 6, 4);
        let tmp = tempfile::tempdir().unwrap();
        let dir = Utf8Path::from_path(tmp.path()).unwrap();
        for overlay in OVERLAYS {
            write_overlay(
                &state.sector,
                &state.config,
                &state.data_catalogs,
                dir,
                *overlay,
            )
            .expect("overlay export should succeed");
            let base = overlay.artefact();
            assert!(
                dir.join(format!("{base}.json")).exists(),
                "{base}.json missing for {}",
                overlay.label()
            );
            assert!(
                dir.join(format!("{base}.md")).exists(),
                "{base}.md missing for {}",
                overlay.label()
            );
        }
    }

    #[test]
    fn defaults_are_unset_with_index_one() {
        let s = ExportState::new();
        assert!(s.output_dir.is_none());
        assert!(s.sys_seed.is_empty());
        assert_eq!(s.sys_index, 1);
        assert!(s.sys_markdown);
        assert!(s.md_preview.is_none());
        assert!(s.result.is_none());
    }

    #[test]
    fn a_report_that_fails_is_named_and_does_not_stop_the_rest() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = Utf8Path::from_path(tmp.path()).unwrap();
        std::fs::create_dir(dir.join("hooks.md")).unwrap(); // so that this file cannot be written
        let mut state = BuilderState::new_blank("ex", "Export Test", "seed-ex", 2, 2);
        state.config.outputs.formats = vec![OutputFormat::Json, OutputFormat::Bitmap];
        let mut sector = (*state.sector).clone();
        let at = sectorforge::sector_model::HexCoord { q: 0, r: 0 };
        sector.add_system(at, "Alone").unwrap();
        let job = ExportJob {
            sector: sector.into(),
            config: state.config.clone(),
            reports: Some(DataCatalogs::default()),
            only: None,
            dir: dir.into(),
        };
        let job = start_job(ExportJob::NAME, 1, "test", &egui::Context::default(), job);
        let ExportJobResult::Failed(why) = job.receiver.recv().unwrap() else {
            panic!("the export hides a failure");
        };
        assert!(why.starts_with("1 of 12 reports failed: hooks: "), "{why}");
        assert!(dir.join("analysis.json").is_file() && dir.join("sector.json").is_file());
        assert_eq!(job.progress(), 1.0);
        assert_eq!(job.status().unwrap(), "Drawing the system maps… 1 of 1");
    }
}

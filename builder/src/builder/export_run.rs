//! §EX1..§EX8 EXPORT runtime: the chosen output folder, the standalone-system
//! export form, the cached `render-markdown` preview, and the last error.
//!
//! The bundle and "Export everything" run as an [`ExportJob`]. A single overlay
//! and the standalone system are written at once. The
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
use sectorforge::sector_model::GeneratedSector;
use sectorforge::{ExportProgress, SectorError};
use sectorforge_gui_core::human_bytes;
use sectorforge_gui_core::jobs::{start_job, Job, JobContext, JobHandle};

use super::DataCatalogs;

/// Result the async bundle-export worker posts back over the channel.
#[derive(Serialize, Deserialize)]
pub enum ExportJobResult {
    /// Export succeeded; carries the success message for the completion modal.
    Done(String),
    /// Export failed; carries the error message.
    Failed(String),
}

impl sectorforge_gui_core::jobs::FromJobPanic for ExportJobResult {
    fn from_job_panic(message: String) -> Option<Self> {
        Some(Self::Failed(format!("export panicked: {message}")))
    }
}

/// §EX7 per-overlay writers, mirroring the CLI subcommands of the same name.
#[derive(Clone, Copy, PartialEq, Eq)]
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
            let report = sectorforge::derive_history_with(sector, &cfg);
            sectorforge::write_history(dir, &report, &cfg)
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

/// Writes `sector` under `config.outputs` into `dir`.
#[derive(Serialize, Deserialize)]
pub struct ExportJob {
    pub sector: Arc<GeneratedSector>,
    pub config: AppConfig,
    /// §EX8: also write every overlay, derived with these catalogs.
    pub reports: Option<DataCatalogs>,
    pub dir: Utf8PathBuf,
}

impl ExportJob {
    /// Writes every overlay and returns how that went. One that fails does not stop the rest.
    fn write_reports(&self, cats: &DataCatalogs, job_ctx: &JobContext) -> String {
        let mut failures = Vec::new();
        for overlay in OVERLAYS {
            job_ctx.set_status(format!("writing {}…", overlay.label()));
            let written = write_overlay(&self.sector, &self.config, cats, &self.dir, *overlay);
            failures.extend(written.err().map(|e| format!("{}: {e}", overlay.label())));
        }
        let written = OVERLAYS.len() - failures.len();
        match failures.first() {
            None => format!("{written} overlay group(s)"),
            Some(e) => format!("{written} overlay group(s); first overlay failure — {e}"),
        }
    }
}

impl Job for ExportJob {
    const NAME: &'static str = "builder-export";
    type Output = ExportJobResult;

    fn run(self, job_ctx: &JobContext) -> ExportJobResult {
        job_ctx.set_progress(0.02);
        let reports = self.reports.as_ref();
        let reports = reports.map(|cats| self.write_reports(cats, job_ctx));
        job_ctx.set_status("writing sector.json…");
        let mut on_progress = |ev: ExportProgress| match ev {
            ExportProgress::FormatStarted { format } => {
                job_ctx.set_status(format!("writing {format}…"));
            }
            ExportProgress::JsonProgress { bytes_written } => {
                job_ctx.set_progress(0.1);
                job_ctx.set_status(format!(
                    "writing sector.json… {}",
                    human_bytes(bytes_written)
                ));
            }
            ExportProgress::PerSystemJson { current, total } => {
                job_ctx.set_status(format!("per-system json {current}/{total}"));
            }
            ExportProgress::FormatComplete { format, bytes } => {
                job_ctx.set_status(format!("wrote {format} ({})", human_bytes(bytes)));
            }
            _ => {}
        };
        match sectorforge::export_sector_with_progress(
            &self.sector,
            &self.config.outputs,
            &self.dir,
            &mut on_progress,
        ) {
            Ok(()) => {
                job_ctx.set_progress(1.0);
                let formats = self.config.outputs.formats.iter();
                let formats: Vec<_> = formats.map(OutputFormat::as_slug).collect();
                let (formats, dir) = (formats.join(", "), &self.dir);
                ExportJobResult::Done(match reports {
                    None => format!("Wrote bundle ({formats}) to {dir}"),
                    Some(n) => format!("Exported everything ({n} + bundle: {formats}) to {dir}"),
                })
            }
            Err(e) => ExportJobResult::Failed(format!("Bundle export failed: {e}")),
        }
    }
}

/// Per-frame EXPORT state owned by [`crate::builder::BuilderState`]. In-memory
/// only — never serialised into `sector.json` or the `.sgforge` session.
///
/// The bundle / "everything" writers run **off-thread** through
/// [`ExportState::spawn_bundle`] so a large `sector.json` write streams live
/// byte progress instead of freezing the UI (mirrors [`super::random_run`]).
/// The per-overlay and standalone-system writers stay synchronous (small).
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
    /// §EX6: cached `render_sector_markdown` of the live sector. `None` until
    /// the user clicks "Refresh preview".
    pub md_preview: Option<String>,
    /// Human-readable error from the most recent export / preview attempt.
    /// Cleared on the next success.
    pub error: Option<String>,
    /// In-flight async bundle export. `Some` between dispatch and result drain.
    pub job: Option<JobHandle<ExportJobResult>>,
    /// Bumped on every dispatch / cancel; stale worker results are dropped.
    pub revision: u64,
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
            error: None,
            job: None,
            revision: 0,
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
        self.job.as_ref().and_then(JobHandle::status)
    }

    /// Dispatch an async export, streaming [`ExportProgress`] so the UI stays
    /// responsive during a large `sector.json` write. Cancels any prior job first.
    pub fn spawn_bundle(&mut self, ctx: &egui::Context, job: ExportJob) {
        self.revision = self.revision.wrapping_add(1);
        self.error = None;
        if let Some(job) = self.job.take() {
            job.cancel();
        }
        self.job = Some(start_job(
            ExportJob::NAME,
            self.revision,
            "Exporting bundle…",
            ctx,
            job,
        ));
    }

    /// Detach the in-flight job (the worker keeps running; its result is dropped
    /// on the next [`Self::pump`] because the revision no longer matches).
    pub fn cancel(&mut self) {
        if let Some(job) = self.job.take() {
            job.cancel();
        }
        self.revision = self.revision.wrapping_add(1);
    }

    /// Per-frame drain. Returns a fresh, current-revision result the tick it
    /// lands (so the panel can pop the completion modal / surface the error), or
    /// `None` while the worker is still running or no job exists.
    pub fn pump(&mut self) -> Option<ExportJobResult> {
        let drained = self
            .job
            .as_ref()
            .and_then(|job| match job.receiver.try_recv() {
                Ok(result) => Some((job.revision, result)),
                Err(TryRecvError::Disconnected) => Some((
                    job.revision,
                    ExportJobResult::Failed("export worker disconnected".to_string()),
                )),
                Err(TryRecvError::Empty) => None,
            });
        let (revision, result) = drained?;
        self.job = None;
        if revision != self.revision {
            // A newer dispatch / cancel superseded this job; drop the result.
            return None;
        }
        if let ExportJobResult::Failed(message) = &result {
            self.error = Some(message.clone());
        }
        Some(result)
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
        assert!(s.error.is_none());
    }
}

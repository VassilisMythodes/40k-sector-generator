//! RANDOM.md §7.4 random-sector generation runtime: an off-thread
//! synthesise-generate-derive job with a live progress snapshot, mirroring
//! [`super::search_run`] / [`super::segmentum_run`].
//!
//! The worker runs [`sectorforge::random_sector::generate_random_sector_from_with_progress`],
//! posting every [`RandomProgress`] event as the job's progress and status, then
//! persists the generated sector to `out/sector.json` (so the project can be
//! reopened fully wired). It posts a [`RandomJobResult`] back over the channel;
//! the §7.3 wizard panel pumps the channel each frame and — on success —
//! replaces the active [`crate::builder::BuilderState`] by reopening `dest` (a
//! session boundary, like the new-project / new-from-preset wizards).
//!
//! Cancellation detaches the in-flight job (the worker runs to completion in the
//! background, its result is dropped on revision mismatch and it removes its
//! folder again); generation has no early-out hook.

use std::sync::mpsc::TryRecvError;

use camino::Utf8PathBuf;
use serde::{Deserialize, Serialize};

use sectorforge::config::OutputFormat;
use sectorforge::random_sector::{
    generate_random_sector_from_with_progress, RandomPhase, RandomProgress, SectorSize,
};
use sectorforge_gui_core::jobs::{start_job, stopped, Job, JobContext, JobHandle};

/// Result the random-generation worker posts back over the channel.
#[derive(Serialize, Deserialize)]
pub enum RandomJobResult {
    /// Generation + export succeeded; `dest` is the project root the host
    /// reopens to install the fully-wired sector.
    Done { dest: Utf8PathBuf },
    /// Generation, export, or scaffolding failed.
    Failed(String),
}

impl sectorforge_gui_core::jobs::FromJobPanic for RandomJobResult {
    fn from_job_panic(message: String) -> Option<Self> {
        Some(Self::Failed(stopped("Creating the sector", &message)))
    }
}

/// Synthesises, generates, derives and exports a random sector into `dest`.
#[derive(Serialize, Deserialize)]
pub struct RandomJob {
    pub size: SectorSize,
    pub baseline: String,
    pub seed: String,
    pub dest: Utf8PathBuf,
}

impl Job for RandomJob {
    const NAME: &'static str = "builder-random";
    type Output = RandomJobResult;

    fn run(self, job_ctx: &JobContext) -> RandomJobResult {
        let mut show = |p: RandomProgress| {
            job_ctx.set_progress(p.fraction);
            job_ctx.set_status(p.label());
        };
        let result = generate_random_sector_from_with_progress(
            self.size,
            Some(self.seed),
            &self.baseline,
            &sectorforge::presets::default_presets_dir(),
            &self.dest,
            &mut show,
        );
        let report = match result {
            Ok(report) => report,
            Err(e) => return RandomJobResult::Failed(format!("Random generation failed: {e}")),
        };

        // Persist the generated sector to out/sector.json so the host can
        // reopen `dest` as a fully-wired project (the synthesised config
        // turns on every format; here we only need JSON to reopen).
        let mut out_cfg = report.input.config.outputs.clone();
        out_cfg.formats = vec![OutputFormat::Json];
        let out_dir = self.dest.join(&out_cfg.directory);
        show(RandomProgress {
            phase: RandomPhase::Prose,
            fraction: 0.98,
            detail: Some("Writing sector.json".to_string()),
        });
        let written = sectorforge::export_sector(&report.sector, &out_cfg, &out_dir);
        if job_ctx.is_cancelled() {
            let _ = sectorforge::fs::remove_dir_all(&self.dest); // it was made here
        }
        if let Err(e) = written {
            return RandomJobResult::Failed(format!("Writing sector.json failed: {e}"));
        }
        job_ctx.set_progress(1.0);
        RandomJobResult::Done { dest: self.dest }
    }
}

/// Per-frame random-generation state owned by [`crate::builder::BuilderState`].
#[derive(Default)]
pub struct RandomGenState {
    /// In-flight job. `Some` between dispatch and result drain.
    pub job: Option<JobHandle<RandomJobResult>>,
    /// Bumped on every dispatch / cancel; stale worker results are dropped.
    pub revision: u64,
}

impl RandomGenState {
    /// True while a generation worker is in flight.
    pub fn is_running(&self) -> bool {
        self.job.is_some()
    }

    /// Overall completion in `[0.0, 1.0]` for the progress bar.
    pub fn fraction(&self) -> f32 {
        self.job.as_ref().map_or(0.0, JobHandle::progress)
    }

    /// What the worker is doing now, or `None` before its first report.
    pub fn status_text(&self) -> Option<String> {
        self.job.as_ref().and_then(JobHandle::status)
    }

    /// Dispatch a generation. Cancels any prior job, then runs the
    /// synthesise→generate→derive→export pipeline ([`RandomJob`]) off-thread.
    pub fn spawn(
        &mut self,
        ctx: &egui::Context,
        size: SectorSize,
        baseline: String,
        seed: String,
        dest: Utf8PathBuf,
    ) {
        self.revision = self.revision.wrapping_add(1);
        if let Some(job) = self.job.take() {
            job.cancel();
        }
        self.job = Some(start_job(
            RandomJob::NAME,
            self.revision,
            "Generating random sector…",
            ctx,
            RandomJob {
                size,
                baseline,
                seed,
                dest,
            },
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

    /// Per-frame drain. Returns a fresh, current-revision result when one landed
    /// this tick (so the host can reopen the project / surface the error), or
    /// `None` while the worker is still running or no job exists.
    pub fn pump(&mut self) -> Option<RandomJobResult> {
        let drained = self
            .job
            .as_ref()
            .and_then(|job| match job.receiver.try_recv() {
                Ok(result) => Some((job.revision, result)),
                Err(TryRecvError::Disconnected) => Some((
                    job.revision,
                    RandomJobResult::Failed(stopped("Creating the sector", "it gave no result.")),
                )),
                Err(TryRecvError::Empty) => None,
            });

        let (revision, result) = drained?;
        self.job = None;
        if revision != self.revision {
            // A newer dispatch / cancel superseded this job; drop the result.
            return None;
        }
        // RND-1: failures are surfaced by the caller (it routes
        // `RandomJobResult::Failed` to a `ModalKind::Message`), so there is no
        // separate `error` field to populate here.
        Some(result)
    }
}

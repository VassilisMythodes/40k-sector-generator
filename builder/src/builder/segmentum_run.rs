//! §SG1..§SG5 SEGMENTUM compose runtime: the editable `segmentum.toml`
//! document, the off-thread compose job plus its per-child progress snapshot,
//! and the most recently composed [`Segmentum`] (super-manifest + inter-sector
//! links) used by the SG3 preview / SG4 link editor / SG5 in-tab view.
//!
//! Mirrors the [`super::search_run::SearchState`] lifecycle — a single
//! in-flight job, a revision counter that discards stale results, and a
//! per-frame [`SegmentumState::pump`]. Composition itself runs in
//! [`sectorforge::compose_segmentum_with_progress`], which loads + generates
//! every child sector sequentially, so this module only owns the result
//! channel.
//!
//! A cancelled job stops before its next file and then says so, see [`SegmentumState::pump`].

use std::sync::mpsc::TryRecvError;

use camino::{Utf8Path, Utf8PathBuf};
use serde::{Deserialize, Serialize};

use sectorforge::sector_model::{RouteStability, RouteType};
use sectorforge::segmentum::{
    FactionMode, InterSectorLink, Segmentum, SegmentumConfig, SegmentumFile, SegmentumProgress,
    StitchConfig,
};
use sectorforge::{ExportProgress, SectorError, Stage};
use sectorforge_gui_core::jobs::{start_job, stopped, Job, JobContext, JobHandle};

use super::export_run::cancelled;
use super::state::iterative_gen::preview_progress_fraction;

/// Result the compose worker posts back over the channel.
#[derive(Serialize, Deserialize)]
pub enum ComposeJobResult {
    Done(Box<Segmentum>),
    Failed(String),
}

impl sectorforge_gui_core::jobs::FromJobPanic for ComposeJobResult {
    fn from_job_panic(message: String) -> Option<Self> {
        Some(Self::Failed(stopped("Composing", &message)))
    }
}

/// Generates the children of `file` and composes them in `output_dir`.
#[derive(Serialize, Deserialize)]
pub struct ComposeJob {
    pub file: SegmentumFile,
    pub base_dir: Utf8PathBuf,
    pub output_dir: Utf8PathBuf,
}

impl Job for ComposeJob {
    const NAME: &'static str = "builder-segmentum-compose";
    type Output = ComposeJobResult;

    fn run(self, job_ctx: &JobContext) -> ComposeJobResult {
        let result = sectorforge::compose_segmentum_with_progress(
            &self.file,
            &self.base_dir,
            &self.output_dir,
            |p| {
                if let Some((done, what)) = progress_of(&p) {
                    job_ctx.set_progress(done);
                    job_ctx.set_status(what);
                }
            },
            &|| job_ctx.is_cancelled(),
        );
        match result {
            Ok(seg) => ComposeJobResult::Done(Box::new(seg)),
            Err(SectorError::GenerationCancelled) => {
                ComposeJobResult::Failed(cancelled(&self.output_dir))
            }
            Err(err) => ComposeJobResult::Failed(format!("Composing failed: {err}")),
        }
    }
}

/// §SG4 scratch row for the "add inter-sector link" form. Held outside the
/// composed [`Segmentum`] so the form survives even when no segmentum is
/// composed yet.
pub struct NewLinkDraft {
    pub from_child_id: String,
    pub to_child_id: String,
    pub from_system_id: String,
    pub to_system_id: String,
    pub route_type: RouteType,
    pub stability: RouteStability,
}

impl Default for NewLinkDraft {
    fn default() -> Self {
        Self {
            from_child_id: String::new(),
            to_child_id: String::new(),
            from_system_id: String::new(),
            to_system_id: String::new(),
            route_type: RouteType::ChartedPassage,
            stability: RouteStability::Unstable,
        }
    }
}

/// Per-frame SEGMENTUM state owned by [`crate::builder::BuilderState`].
/// In-memory only; the `segmentum.toml` document round-trips to disk
/// separately via [`SegmentumState::file_path`].
#[derive(Default)]
pub struct SegmentumState {
    /// §SG1 editable config. `None` until the user creates / loads one.
    pub file: Option<SegmentumFile>,
    /// `file` as it was created, opened or saved.
    pub saved_file: Option<SegmentumFile>,
    /// On-disk path of the edited `segmentum.toml`. Used for Save and as the
    /// base dir for resolving relative child project paths. `None` until the
    /// document is first saved to or was loaded from disk.
    pub file_path: Option<Utf8PathBuf>,
    /// §SG2 output directory for the next compose run.
    pub output_dir: Option<Utf8PathBuf>,
    /// The folder that the last compose run wrote to.
    pub written: Option<Utf8PathBuf>,
    /// §SG2 in-flight compose job. `Some` between dispatch and result drain.
    pub job: Option<JobHandle<ComposeJobResult>>,
    /// §SG3 / §SG5 most recently composed segmentum (super-manifest + links).
    /// `None` until a compose finishes or a `segmentum.json` is loaded.
    pub composed: Option<Segmentum>,
    /// The links of `composed` as they were composed, opened or exported.
    pub saved_links: Vec<InterSectorLink>,
    /// The folder with the sectors of `composed`. Its `segmentum.json` belongs there too.
    pub composed_dir: Option<Utf8PathBuf>,
    /// What the last compose / load / save says about itself, good or bad.
    pub result: Option<Result<String, String>>,
    /// Bumped on every dispatch; stale worker results are dropped.
    pub revision: u64,
    /// §SG4 transient "add link" form.
    pub new_link: NewLinkDraft,
}

impl SegmentumState {
    /// True while a compose worker is in flight.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.job.is_some()
    }

    /// Whether links were changed since they were composed, opened or exported.
    #[must_use]
    pub fn has_unsaved_links(&self) -> bool {
        let composed = self.composed.as_ref();
        composed.is_some_and(|seg| seg.inter_sector_links != self.saved_links)
    }

    #[must_use]
    pub fn has_unsaved_changes(&self) -> bool {
        self.file != self.saved_file || self.has_unsaved_links()
    }

    /// §SG1: a blank `segmentum.toml` document — a 2×1 super-grid with no
    /// children and the library's default stitch policy.
    #[must_use]
    pub fn blank_file(id: &str, title: &str, stitch_seed: &str) -> SegmentumFile {
        SegmentumFile {
            segmentum: SegmentumConfig {
                id: id.to_string(),
                title: title.to_string(),
                stitch_seed: stitch_seed.to_string(),
                columns: 2,
                rows: 1,
                faction_mode: FactionMode::Shared,
            },
            stitch: StitchConfig::default(),
            children: Vec::new(),
        }
    }

    /// Whether `dir` holds something else than what the open segmentum has written.
    #[must_use]
    pub fn would_replace(&self, dir: &Utf8Path) -> bool {
        self.written.as_deref() != Some(dir) && sectorforge::fs::exists(dir)
    }

    /// Directory that relative child `project` paths resolve against — the
    /// directory holding the edited `segmentum.toml`, falling back to `fallback`
    /// (typically the open project's parent) and finally to `.`.
    #[must_use]
    pub fn base_dir(&self, fallback: Option<&Utf8PathBuf>) -> Utf8PathBuf {
        if let Some(path) = &self.file_path {
            if let Some(parent) = path.parent() {
                return parent.to_path_buf();
            }
        }
        fallback.cloned().unwrap_or_else(|| Utf8PathBuf::from("."))
    }

    /// §SG2 dispatch. Cancels any prior job, clears the previous result, then
    /// runs [`sectorforge::compose_segmentum_with_progress`] ([`ComposeJob`])
    /// off-thread.
    pub fn spawn(
        &mut self,
        ctx: &egui::Context,
        file: SegmentumFile,
        base_dir: Utf8PathBuf,
        output_dir: Utf8PathBuf,
    ) {
        self.revision = self.revision.wrapping_add(1);
        self.result = None;
        self.composed = None;
        self.composed_dir = Some(output_dir.clone());
        if let Some(job) = self.job.take() {
            job.cancel();
        }
        self.job = Some(start_job(
            ComposeJob::NAME,
            self.revision,
            "Composing segmentum…",
            ctx,
            ComposeJob {
                file,
                base_dir,
                output_dir,
            },
        ));
    }

    /// Stops the in-flight job before its next file. It runs until [`Self::pump`] hears from it.
    pub fn cancel(&mut self) {
        if let Some(job) = &self.job {
            job.cancel();
        }
    }

    /// Per-frame drain. Returns `true` when a fresh, current-revision result
    /// landed this tick so the caller can request a repaint.
    pub fn pump(&mut self) -> bool {
        let drained = self
            .job
            .as_ref()
            .and_then(|job| match job.receiver.try_recv() {
                Ok(result) => Some((job.revision, result)),
                // A web worker takes its files with it.
                Err(TryRecvError::Disconnected) if job.is_cancelled() => Some((
                    job.revision,
                    ComposeJobResult::Failed("Cancelled. Nothing was written.".into()),
                )),
                Err(TryRecvError::Disconnected) => Some((
                    job.revision,
                    ComposeJobResult::Failed(stopped("Composing", "it gave no result.")),
                )),
                Err(TryRecvError::Empty) => None,
            });

        if let Some((revision, result)) = drained {
            self.job = None;
            if revision != self.revision {
                return false;
            }
            match result {
                ComposeJobResult::Done(seg) => {
                    self.result = Some(Ok(format!(
                        "Composed. Sectors: {}, links: {}. Export it below to keep it and to \
                         open it in the Viewer.",
                        seg.children.len(),
                        seg.inter_sector_links.len()
                    )));
                    self.saved_links = seg.inter_sector_links.clone();
                    self.composed = Some(*seg);
                }
                ComposeJobResult::Failed(message) => {
                    self.result = Some(Err(message));
                }
            }
            return true;
        }
        false
    }
}

/// How far the run is (0.0..=1.0) and what it does, in words. `None` when `p` tells nothing new.
fn progress_of(p: &SegmentumProgress) -> Option<(f32, String)> {
    use SegmentumProgress as P;
    // `within` is the done part of this sector. Most of its time goes into the system maps.
    let (index, total, id, within, what) = match p {
        P::ChildLoading {
            index, total, id, ..
        } => (index, total, id, 0.0, "reading its project…".into()),
        P::ChildSectorProgress {
            index,
            total,
            id,
            event,
        } => {
            let within = 0.1 * preview_progress_fraction(event, Stage::LAST)?;
            (index, total, id, within, "generating it…".into())
        }
        P::ChildExporting {
            index, total, id, ..
        } => (index, total, id, 0.1, "writing its files…".into()),
        P::ChildExportProgress {
            index,
            total,
            id,
            event:
                ExportProgress::SystemMaps {
                    current,
                    total: maps,
                },
        } => {
            let within = 0.2 + 0.8 * *current as f32 / *maps as f32;
            (
                index,
                total,
                id,
                within,
                format!("drawing its system maps… {current} of {maps}"),
            )
        }
        P::Stitching { .. } => return Some((0.97, "Linking the sectors…".into())),
        _ => return None,
    };
    let done = 0.95 * (*index as f32 - 1.0 + within) / *total as f32;
    Some((done, format!("Sector {index} of {total}, {id}: {what}")))
}

#[cfg(test)]
mod tests {
    use sectorforge::config::OutputFormat;
    use sectorforge::segmentum::ChildEntry;

    use super::*;

    #[test]
    fn blank_file_is_an_empty_2x1_grid() {
        let f = SegmentumState::blank_file("seg", "Seg", "stitch-1");
        assert_eq!(f.segmentum.columns, 2);
        assert_eq!(f.segmentum.rows, 1);
        assert!(f.children.is_empty());
        assert_eq!(f.segmentum.faction_mode, FactionMode::Shared);
    }

    #[test]
    fn composing_reports_every_step_and_goes_forward() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = Utf8Path::from_path(tmp.path()).unwrap();
        let example = Utf8Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/m42_project");
        let mut child = crate::builder::open_project(&example).unwrap();
        child.config.generation.system_count = 3;
        child.config.outputs.formats = vec![OutputFormat::Bitmap];
        child.config.outputs.bitmap.system_scale = 1;
        crate::builder::save_project_as(&mut child, &dir.join("child")).unwrap();
        let mut file = SegmentumState::blank_file("seg", "Seg", "stitch-1");
        file.children.push(ChildEntry {
            id: "a".into(),
            project: "child".into(),
            column: 0,
            row: 0,
            seed: None,
            title: None,
        });

        let (mut said, out) = (Vec::new(), dir.join("out"));
        let on_progress = |p| said.extend(progress_of(&p));
        sectorforge::compose_segmentum_with_progress(&file, dir, &out, on_progress, &|| false)
            .unwrap();
        let done = [
            "Sector 1 of 1, a: reading its project…",
            "Sector 1 of 1, a: generating it…",
            "Sector 1 of 1, a: drawing its system maps… 1 of 3",
            "Sector 1 of 1, a: drawing its system maps… 3 of 3",
            "Linking the sectors…",
        ]
        .map(|step| said.iter().find(|(_, what)| what == step).expect(step).0);
        assert!(done.is_sorted_by(|a, b| a < b), "{done:?}");
    }

    #[test]
    fn only_a_folder_of_its_own_is_replaced_without_a_question() {
        let dir = tempfile::TempDir::new().unwrap();
        let dir = Utf8Path::from_path(dir.path()).unwrap();
        let mut s = SegmentumState::default();
        assert!(!s.would_replace(&dir.join("free")));
        assert!(s.would_replace(dir));
        s.written = Some(dir.into());
        assert!(!s.would_replace(dir));
    }

    #[test]
    fn base_dir_prefers_file_parent_then_fallback() {
        let mut s = SegmentumState::default();
        let fallback = Utf8PathBuf::from("/projects");
        assert_eq!(s.base_dir(Some(&fallback)), fallback);
        s.file_path = Some(Utf8PathBuf::from("/seg/segmentum.toml"));
        assert_eq!(s.base_dir(Some(&fallback)), Utf8PathBuf::from("/seg"));
    }
}

//! A web worker shares no memory with its page, so a job and its result travel as JSON.
//! These tests send every job of the builder on that trip.

use std::collections::BTreeMap;

use camino::{Utf8Path, Utf8PathBuf};
use sectorforge::config::OutputFormat;
use sectorforge::random_sector::SectorSize;
use sectorforge::search::{Constraint, SearchConfig, WishesFile};
use sectorforge::segmentum::SegmentumFile;
use sectorforge::{ProjectInput, RerollNonces, Stage};
use sectorforge_gui_core::jobs::{run_received_job, start_job, Job};

use super::export_run::{ExportJob, ExportJobResult, ExportState};
use super::preview::{PreviewJob, PreviewJobResult};
use super::random_run::RandomJob;
use super::search_run::{SearchJob, SearchJobResult};
use super::segmentum_run::{ComposeJob, ComposeJobResult, SegmentumState};
use super::state::{IterativeJobResult, PrefixJob};
use super::DataCatalogs;

fn examples() -> Utf8PathBuf {
    Utf8Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples")
}

fn project() -> ProjectInput {
    sectorforge::load_project(examples().join("m42_project")).unwrap()
}

/// Runs `job` as a worker does and returns what the page receives.
fn in_worker<J: Job>(job: &J) -> J::Output {
    let sent = run_received_job::<J>(&serde_json::to_vec(job).unwrap());
    let received: J::Output = serde_json::from_slice(&sent).unwrap();
    let again = serde_json::to_vec(&received).unwrap();
    assert!(
        again == sent,
        "the result of {} changed on the way",
        J::NAME
    );
    received
}

/// Like [`in_worker`], and compares the result with that of a thread.
fn same_everywhere<J: Job>(job: J) -> J::Output {
    let received = in_worker(&job);
    let ctx = egui::Context::default();
    let handle = start_job(J::NAME, 1, "test", &ctx, job);
    let direct = serde_json::to_vec(&handle.receiver.recv().unwrap()).unwrap();
    let received_json = serde_json::to_vec(&received).unwrap();
    assert!(
        direct == received_json,
        "a worker runs {} differently",
        J::NAME
    );
    received
}

#[test]
fn a_preview_of_impossible_settings_does_not_stop_the_program() {
    let mut input = project();
    input.config.generation.sector_width = u32::MAX;
    let PreviewJobResult::Failed(reason) = in_worker(&PreviewJob { input }) else {
        panic!("generated a sector that is too large");
    };
    assert!(reason.contains("4294967295"), "{reason}");

    let mut input = project();
    input.config.generation.min_worlds_per_system = 5;
    input.config.generation.max_worlds_per_system = 2;
    let PreviewJobResult::Ready(sector) = in_worker(&PreviewJob { input }) else {
        panic!("generated nothing");
    };
    assert!(sector.systems.iter().all(|s| s.worlds.len() == 5));
}

#[test]
fn generating_jobs_give_the_same_sector_in_a_worker() {
    let input = project();
    let preview = same_everywhere(PreviewJob {
        input: input.clone(),
    });
    assert!(matches!(preview, PreviewJobResult::Ready(s) if !s.systems.is_empty()));

    let mut nonces = RerollNonces::default();
    nonces.bump(Stage::Systems);
    let prefix = same_everywhere(PrefixJob {
        input,
        through: Stage::LAST,
        nonces,
    });
    assert!(
        matches!(prefix, IterativeJobResult::Done { sector, .. } if !sector.systems.is_empty())
    );
}

#[test]
fn a_search_gives_the_same_seeds_in_a_worker() {
    let wishes = WishesFile {
        search: SearchConfig {
            base_seed: Some("worker".into()),
            budget: 3,
            report_top: 3,
        },
        constraints: vec![Constraint::FactionShareMin {
            faction_id: "imperial_administration".into(),
            min: 0.99,
        }],
    };
    let input = project();
    let result = same_everywhere(SearchJob { input, wishes });
    assert!(matches!(result, SearchJobResult::Done(o) if o.near_misses.len() == 3));
}

#[test]
fn writing_jobs_write_their_files_in_a_worker() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = Utf8Path::from_path(tmp.path()).unwrap();

    let sector = sectorforge::generate_sector(project()).unwrap().into();
    let mut config = project().config;
    config.outputs.formats = vec![OutputFormat::Markdown];
    let export = in_worker(&ExportJob {
        sector,
        config,
        reports: Some(DataCatalogs::default()),
        only: None,
        dir: dir.join("export"),
    });
    assert!(matches!(export, ExportJobResult::Done(s) if s.ends_with(": markdown, 12 reports")));
    assert!(dir.join("export/sector.md").is_file());
    assert!(dir.join("export/personae.json").is_file());

    let text = std::fs::read_to_string(examples().join("segmentum_example.toml")).unwrap();
    let mut file: SegmentumFile = toml::from_str(&text).unwrap();
    file.children.truncate(1);
    let compose = in_worker(&ComposeJob {
        file,
        base_dir: examples(),
        output_dir: dir.join("segmentum"),
    });
    assert!(matches!(compose, ComposeJobResult::Done(s) if s.children.len() == 1));
    assert!(dir.join("segmentum/children").is_dir());
}

/// This job finds its presets only when it runs in the folder of the workspace.
#[test]
fn a_random_sector_job_arrives_unchanged() {
    let job = RandomJob {
        size: SectorSize::Custom { dim: 4 },
        baseline: "_full".into(),
        seed: "worker".into(),
        dest: "/Projects/random".into(),
    };
    let sent = serde_json::to_vec(&job).unwrap();
    let received: RandomJob = serde_json::from_slice(&sent).unwrap();
    assert!(serde_json::to_vec(&received).unwrap() == sent);
}

#[test]
fn a_cancelled_random_sector_leaves_no_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = Utf8Path::from_path(tmp.path()).unwrap();
    for (name, cancel) in [("kept", false), ("cancelled", true)] {
        let dest = dir.join(name);
        let job = RandomJob {
            size: SectorSize::Custom { dim: 4 },
            // An absolute path, because the tests do not run in the folder of the workspace.
            baseline: concat!(env!("CARGO_MANIFEST_DIR"), "/../presets/_full").into(),
            seed: "cancel".into(),
            dest: dest.clone(),
        };
        let handle = start_job(RandomJob::NAME, 1, "test", &egui::Context::default(), job);
        if cancel {
            handle.cancel();
        }
        assert!(handle.receiver.recv().is_ok());
        assert_eq!(dest.join("out/sector.json").exists(), !cancel);
        assert_eq!(dest.exists(), !cancel);
    }
}

/// A web worker is gone at once. A thread looks before each file whether it should go on.
#[test]
fn a_cancelled_export_or_segmentum_writes_no_more_files() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = Utf8Path::from_path(tmp.path()).unwrap();
    let ctx = egui::Context::default();
    let mut config = project().config;
    config.outputs.formats = vec![OutputFormat::Bitmap];
    let sector = sectorforge::generate_sector(project()).unwrap();
    let systems = sector.systems.len();
    let job = ExportJob {
        sector: sector.into(),
        config,
        reports: None,
        only: None,
        dir: dir.join("export"),
    };
    let mut export = ExportState::default();
    export.spawn_bundle(&ctx, job);
    while export.is_running() {
        if export.status_text().is_some_and(|s| s.contains("maps")) {
            export.cancel();
        }
        export.pump();
    }
    let said = export.result.unwrap().unwrap_err();
    assert!(said.starts_with("Cancelled."), "{said}");
    let maps = std::fs::read_dir(dir.join("export/systems")).unwrap();
    assert!(maps.count() < systems);

    let text = std::fs::read_to_string(examples().join("segmentum_example.toml")).unwrap();
    let mut segmentum = SegmentumState::default();
    let file = toml::from_str(&text).unwrap();
    segmentum.spawn(&ctx, file, examples(), dir.join("segmentum"));
    segmentum.cancel();
    while segmentum.is_running() {
        segmentum.pump();
    }
    let said = segmentum.result.unwrap().unwrap_err();
    assert!(said.starts_with("Cancelled."), "{said}");
}

/// `run_job` in `builder/src/page.rs` tells the jobs apart by name.
#[test]
fn every_job_has_its_own_name() {
    let names = [
        ComposeJob::NAME,
        ExportJob::NAME,
        PrefixJob::NAME,
        PreviewJob::NAME,
        RandomJob::NAME,
        SearchJob::NAME,
    ];
    let distinct: BTreeMap<_, _> = names.iter().map(|n| (n, ())).collect();
    assert_eq!(distinct.len(), names.len());
}

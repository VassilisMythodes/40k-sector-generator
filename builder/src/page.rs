//! The builder on a web page: `web/site/app.js` calls [`start`], `web/site/worker.js` calls
//! [`run_job`].

use clap::Parser as _;
use eframe::web_sys::HtmlCanvasElement;
use sectorforge_builder::builder::{
    export_run::ExportJob, preview::PreviewJob, random_run::RandomJob, search_run::SearchJob,
    segmentum_run::ComposeJob, state::PrefixJob,
};
use sectorforge_gui_core::jobs::{run_received_job, Job};
use sectorforge_gui_core::{diagnostics, web};
use wasm_bindgen::prelude::*;

/// Shows the builder in `canvas` and returns the page title. `args` are those of the program.
#[wasm_bindgen]
pub fn start(canvas: HtmlCanvasElement, args: Vec<String>) -> Result<String, String> {
    diagnostics::install_panic_hook("builder");
    let args = std::iter::once("sectorforge-builder".to_string()).chain(args);
    let cli = crate::Cli::try_parse_from(args).map_err(|e| e.to_string())?;
    web::start(canvas, crate::open(&cli)?, |app| web::Status {
        unsaved: app.typing
            || app
                .workspace
                .iter()
                .any(|(_, s)| s.unsaved_work().is_some()),
        project: app.workspace.active().open_folder(),
    });
    Ok(crate::TITLE.into())
}

/// Runs the job `name` in a worker.
#[wasm_bindgen]
pub fn run_job(name: &str, input: &[u8]) -> Vec<u8> {
    diagnostics::install_panic_hook("builder");
    let run = match name {
        ComposeJob::NAME => run_received_job::<ComposeJob>,
        ExportJob::NAME => run_received_job::<ExportJob>,
        PrefixJob::NAME => run_received_job::<PrefixJob>,
        PreviewJob::NAME => run_received_job::<PreviewJob>,
        RandomJob::NAME => run_received_job::<RandomJob>,
        SearchJob::NAME => run_received_job::<SearchJob>,
        _ => panic!("the builder has no job {name}"),
    };
    run(input)
}

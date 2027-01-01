//! The viewer on a web page: `web/site/app.js` calls [`start`], `web/site/worker.js` calls
//! [`run_job`].

use clap::Parser as _;
use eframe::web_sys::HtmlCanvasElement;
use sectorforge_gui_core::jobs::{run_received_job, Job};
use sectorforge_gui_core::{diagnostics, web};
use sectorforge_viewer::app::{ExportJob, GenerateJob};
use wasm_bindgen::prelude::*;

/// Shows the viewer in `canvas` and returns the page title. `args` are those of the program.
#[wasm_bindgen]
pub fn start(canvas: HtmlCanvasElement, args: Vec<String>) -> Result<String, String> {
    diagnostics::install_panic_hook("viewer");
    let args = std::iter::once("sectorforge-viewer".to_string()).chain(args);
    let cli = crate::Cli::try_parse_from(args).map_err(|e| e.to_string())?;
    let (app, title) = crate::open(&cli)?;
    web::start(canvas, app, |app| web::Status {
        unsaved: app.has_unsaved_changes(),
        project: app.open_file(),
        file: app.sector_file(),
    });
    Ok(title)
}

/// Runs the job `name` in a worker.
#[wasm_bindgen]
pub fn run_job(name: &str, input: &[u8]) -> Vec<u8> {
    diagnostics::install_panic_hook("viewer");
    let run = match name {
        ExportJob::NAME => run_received_job::<ExportJob>,
        GenerateJob::NAME => run_received_job::<GenerateJob>,
        _ => panic!("the viewer has no job {name}"),
    };
    run(input)
}

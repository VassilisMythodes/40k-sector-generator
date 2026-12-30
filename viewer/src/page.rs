//! The viewer on a web page: `web/site/app.js` calls [`start`], `web/site/worker.js` calls
//! [`run_job`].

use clap::Parser as _;
use eframe::web_sys::HtmlCanvasElement;
use sectorforge_gui_core::jobs::run_received_job;
use sectorforge_gui_core::{diagnostics, web};
use sectorforge_viewer::app::ExportJob;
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
    });
    Ok(title)
}

/// Runs a job in a worker. The viewer has only one kind.
#[wasm_bindgen]
pub fn run_job(_name: &str, input: &[u8]) -> Vec<u8> {
    diagnostics::install_panic_hook("viewer");
    run_received_job::<ExportJob>(input)
}

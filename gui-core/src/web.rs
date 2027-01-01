//! Runs an egui app on a web page. The other half is `web/site/app.js`.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use eframe::web_sys::HtmlCanvasElement;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    /// Shows why the program stopped or could not start.
    #[wasm_bindgen(js_namespace = page)]
    pub(crate) fn crashed(message: &str);
    /// Stores the files that changed. See [`Status`].
    #[wasm_bindgen(js_namespace = page)]
    fn after_frame(unsaved: bool, project: Option<String>, file: Option<String>);
    #[wasm_bindgen(js_namespace = page)]
    fn start_job(key: u32, name: &str, input: Vec<u8>);
    #[wasm_bindgen(js_namespace = page)]
    fn stop_job(key: u32);
    /// Called inside a worker. The page passes it on to [`job_progress`].
    #[wasm_bindgen(js_namespace = page)]
    pub(crate) fn report_progress(fraction: f32, status: Option<String>);
}

thread_local! {
    static CONTEXT: RefCell<Option<egui::Context>> = const { RefCell::new(None) };
    static JOBS: RefCell<BTreeMap<u32, Running>> = const { RefCell::new(BTreeMap::new()) };
    static LAST_KEY: Cell<u32> = const { Cell::new(0) };
}

pub(crate) fn repaint() {
    CONTEXT.with_borrow(|ctx| ctx.iter().for_each(egui::Context::request_repaint));
}

/// What the page wants to know after every frame.
pub struct Status {
    /// Whether leaving the page needs a question.
    pub unsaved: bool,
    /// What a reload should open again, as the value of `--project`.
    pub project: Option<String>,
    /// The file in the window, if it is not `project`. The page says when another tab changes it.
    pub file: Option<String>,
}

struct Page<A> {
    app: A,
    status: fn(&A) -> Status,
}

impl<A: eframe::App> eframe::App for Page<A> {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.app.update(ctx, frame);
        let status = (self.status)(&self.app);
        after_frame(status.unsaved, status.project, status.file);
    }
}

/// Shows `app` in `canvas`.
pub fn start<A: eframe::App + 'static>(
    canvas: HtmlCanvasElement,
    app: A,
    status: fn(&A) -> Status,
) {
    let create: eframe::AppCreator<'static> = Box::new(move |cc| {
        crate::fonts::install(&cc.egui_ctx);
        // Firefox counts one notch of the wheel as three lines. On the desktop it is 40 points.
        cc.egui_ctx
            .options_mut(|o| o.line_scroll_speed = 40.0 / 3.0);
        CONTEXT.set(Some(cc.egui_ctx.clone()));
        Ok(Box::new(Page { app, status }))
    });
    wasm_bindgen_futures::spawn_local(async move {
        let runner = eframe::WebRunner::new();
        if let Err(e) = runner.start(canvas, Default::default(), create).await {
            crashed(&e.as_string().unwrap_or_else(|| format!("{e:?}")));
        }
    });
}

// ── Jobs in workers (see `jobs.rs`) ─────────────────────────────────────────

/// The page's side of a job that runs in a worker.
pub(crate) struct Running {
    pub progress: Arc<AtomicU32>,
    pub status: Arc<Mutex<Option<String>>>,
    /// Receives the result as JSON, or why there is none.
    pub done: Box<dyn FnOnce(Result<Vec<u8>, String>)>,
}

/// Returns the key for [`stop`].
pub(crate) fn run_in_worker(name: &str, input: Vec<u8>, job: Running) -> u32 {
    let key = LAST_KEY.get() + 1;
    LAST_KEY.set(key);
    JOBS.with_borrow_mut(|jobs| jobs.insert(key, job));
    start_job(key, name, input);
    key
}

pub(crate) fn stop(key: u32) {
    if JOBS.with_borrow_mut(|jobs| jobs.remove(&key)).is_some() {
        stop_job(key);
        repaint();
    }
}

#[wasm_bindgen]
pub fn job_progress(key: u32, fraction: f32, status: Option<String>) {
    JOBS.with_borrow(|jobs| {
        if let Some(job) = jobs.get(&key) {
            job.progress.store(fraction.to_bits(), Ordering::Relaxed);
            *job.status.lock().unwrap() = status;
        }
    });
    repaint();
}

#[wasm_bindgen]
pub fn job_done(key: u32, output: Vec<u8>) {
    finish(key, Ok(output));
}

#[wasm_bindgen]
pub fn job_failed(key: u32, message: String) {
    finish(key, Err(message));
}

fn finish(key: u32, result: Result<Vec<u8>, String>) {
    if let Some(job) = JOBS.with_borrow_mut(|jobs| jobs.remove(&key)) {
        (job.done)(result);
        repaint();
    }
}

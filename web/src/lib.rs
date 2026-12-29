//! The engine behind one browser call. Presets are embedded, nothing touches a disk.
use std::io;

use camino::Utf8Path;
use sectorforge::input::load_project_with;
use sectorforge::random_sector::{load_random_project, SectorSize};
use wasm_bindgen::prelude::*;

include!(concat!(env!("OUT_DIR"), "/presets.rs"));

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console, js_name = error)]
    fn console_error(s: &str);
}

fn file(path: &str) -> Option<&'static str> {
    FILES.iter().find(|(p, _)| *p == path).map(|(_, t)| *t)
}

/// A preset's own file, else the file of the preset it inherits from.
fn read(preset: &str, path: &Utf8Path) -> io::Result<String> {
    let path = path.as_str().replace('\\', "/");
    let base = file(&format!("{preset}/preset.toml"))
        .and_then(|t| toml::from_str::<sectorforge::presets::PresetMeta>(t).ok())
        .and_then(|m| m.inherits);
    file(&format!("{preset}/{path}"))
        .or_else(|| file(&format!("{}/{path}", base?)))
        .map(str::to_string)
        .ok_or_else(|| io::ErrorKind::NotFound.into())
}

/// Returns `[html, json, markdown]`. `size` 0 keeps the preset's own layout,
/// any other value rolls a random sector of that side from the preset's data.
#[wasm_bindgen]
pub fn generate(preset: &str, size: u32, seed: &str) -> Result<Vec<String>, String> {
    std::panic::set_hook(Box::new(|info| console_error(&info.to_string())));
    let reader = |p: &Utf8Path| read(preset, p);
    let mut input = match size {
        0 => load_project_with(Utf8Path::new(""), &reader),
        dim => load_random_project(SectorSize::Custom { dim }, seed, &reader),
    }
    .map_err(|e| e.to_string())?;
    input.config.generation.seed = seed.to_string();
    let report = sectorforge::validate_project(&input).map_err(|e| e.to_string())?;
    if !report.ok {
        return Err(format!("{:?}", report.errors));
    }
    let html = input.config.outputs.html.clone();
    let sector = sectorforge::generate_sector(input).map_err(|e| e.to_string())?;
    Ok(vec![
        sectorforge::html_export::render_html(&sector, &html).map_err(|e| e.to_string())?,
        serde_json::to_string_pretty(&sector).map_err(|e| e.to_string())?,
        sectorforge::render_sector_markdown(&sector),
    ])
}

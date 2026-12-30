//! What a web page calls to fill the disk, keep it, and move files in and out.

use js_sys::{Map, Uint8Array};
use serde_json::json;
use wasm_bindgen::prelude::*;

use super::memory;

type Records = Vec<(String, Option<Vec<u8>>)>;

/// Path to record, in order, ready to be stored or sent to a worker as it is.
fn to_map(records: Records) -> Map {
    let map = Map::new();
    for (path, record) in records {
        let record = record.map_or(JsValue::NULL, |r| Uint8Array::from(&r[..]).into());
        map.set(&path.into(), &record);
    }
    map
}

/// Everything on the disk.
#[wasm_bindgen]
pub fn disk_records() -> Map {
    let all = memory::records().into_iter();
    to_map(all.map(|(path, record)| (path, Some(record))).collect())
}

/// What changed since the last call, with `null` for what is gone.
#[wasm_bindgen]
pub fn disk_changes() -> Map {
    to_map(memory::take_changes())
}

/// Puts back what [`disk_records`] or [`disk_changes`] returned, here or in another page.
#[wasm_bindgen]
pub fn disk_put(path: &str, record: Option<Vec<u8>>, report: bool) {
    memory::put_record(path, record.as_deref(), report);
}

/// `[{path, dir, size, time}]`
#[wasm_bindgen]
pub fn disk_list() -> String {
    let entry = |(path, meta): (String, memory::Metadata)| json!({"path": path, "dir": meta.is_dir(), "size": meta.len(), "time": meta.millis()});
    let list: Vec<_> = memory::list().into_iter().map(entry).collect();
    json!(list).to_string()
}

fn text<T>(result: std::io::Result<T>) -> Result<T, String> {
    result.map_err(|e| e.to_string())
}

#[wasm_bindgen]
pub fn disk_read(path: &str) -> Result<Vec<u8>, String> {
    text(memory::read(path))
}

#[wasm_bindgen]
pub fn disk_write(path: &str, bytes: &[u8]) -> Result<(), String> {
    text(memory::write(path, bytes))
}

#[wasm_bindgen]
pub fn disk_remove(path: &str) -> Result<(), String> {
    text(memory::remove_dir_all(path))
}

#[wasm_bindgen]
pub fn disk_zip(path: &str) -> Result<Vec<u8>, String> {
    text(memory::zip(path))
}

#[wasm_bindgen]
pub fn disk_unzip(bytes: &[u8], into: &str) -> Result<(), String> {
    text(memory::unzip(bytes, into))
}

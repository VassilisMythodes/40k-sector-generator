//! Disk-I/O parity for the export writers: the in-memory render must equal the
//! bytes written to disk, byte-for-byte.
//!
//! INVARIANTS exercised here:
//! - Output writers are byte-stable: same sector + cfg ⇒ identical bytes.
//! - No FxHashMap/FxHashSet iteration is asserted on; equality is over full
//!   serialised byte streams (HTML strings / PNG byte buffers), which the
//!   producers already emit in deterministic (BTreeMap / grid) order.

use sectorforge::config::HtmlConfig;
use sectorforge::sector_model::{empty_sector, empty_system, HexCoord, SystemKind};

use crate::shared::{fixture_sector, tempdir_utf8};

#[test]
fn a_bundle_can_go_into_the_data_folder_it_copies() {
    let (_tmp, root) = tempdir_utf8();
    let data = root.join("data");
    std::fs::create_dir_all(data.join("names")).unwrap();
    std::fs::write(data.join("names/a.toml"), "a = 1").unwrap();
    std::fs::write(data.join("names/map.png"), "").unwrap();
    let sector = empty_sector("s", "S", "s", 4, 4);
    for folder in [&data, &data, &data.join("names")] {
        let export = sectorforge::export::export_bundle_with_progress;
        export(&sector, Some(&data), folder, &mut |_| {}).unwrap();
        let bundle = folder.join("s");
        assert!(bundle.join("out/sector.json").is_file());
        assert!(bundle.join("data/names/a.toml").is_file());
        assert!(!bundle.join("data/names/map.png").exists());
        assert!(!data.join("s/data/s").exists(), "the copy holds itself");
    }
}

#[test]
fn a_system_id_cannot_lead_out_of_the_export_folder() {
    let (_tmp, root) = tempdir_utf8();
    let out = root.join("a/b");
    let mut sector = empty_sector("s", "S", "s", 8, 8);
    let place = HexCoord { q: 0, r: 0 };
    let id = sectorforge::ids::SystemId::new("../../x");
    let system = empty_system(id, 1, "One".into(), place, SystemKind::Star, None);
    sector.systems.push(system);
    for each in [true, false] {
        let config = serde_json::json!({
            "directory": "out", "formats": ["json", "bitmap"], "write_per_system_files": each,
        });
        let config = serde_json::from_value(config).unwrap();
        sectorforge::export_sector(&sector, &config, &out).unwrap();
        assert_eq!(out.join("systems/.._.._x.json").is_file(), each);
        assert!(out.join("systems/.._.._x.png").is_file());
    }
}

// GAP 145: `write_html` returns `output_dir/"sector.html"` and writes exactly the
// `render_html` bytes; `write_html_to` is deterministic across paths.
#[test]
fn write_html_matches_render_html_and_is_path_stable() {
    let sector = fixture_sector();
    let cfg = HtmlConfig::default();

    let (_tmp, out_dir) = tempdir_utf8();

    // write_html returns the path it wrote.
    let p = sectorforge::html_export::write_html(sector, &out_dir, &cfg).unwrap();
    assert_eq!(
        p,
        out_dir.join("sector.html"),
        "write_html must write sector.html under output_dir"
    );

    // On-disk bytes == in-memory render.
    let on_disk = std::fs::read_to_string(p.as_std_path()).unwrap();
    let in_mem = sectorforge::html_export::render_html(sector, &cfg).unwrap();
    assert_eq!(on_disk, in_mem, "file bytes must equal render_html output");

    // write_html_to twice (to two distinct paths) yields identical bytes.
    let p1 = out_dir.join("a.html");
    let p2 = out_dir.join("b.html");
    sectorforge::html_export::write_html_to(sector, &p1, &cfg).unwrap();
    sectorforge::html_export::write_html_to(sector, &p2, &cfg).unwrap();
    assert_eq!(
        std::fs::read(p1.as_std_path()).unwrap(),
        std::fs::read(p2.as_std_path()).unwrap(),
        "two write_html_to calls must produce byte-identical files"
    );
}

// GAP 146: `encode_png_bytes` (in-memory) vs `write_sector_png_to_with` (disk).
// Both use the same fast/no-filter PNG encoder, so for the same image
// (rendered with the same scale + `RenderOptions::default()`) the byte
// streams are identical.
#[test]
fn in_memory_png_equals_on_disk_png() {
    let sector = fixture_sector();
    let scale = 2u32;

    // In-memory: render then encode with default options (what the disk writer
    // uses internally).
    let img = sectorforge::bitmap::render_sector_image(
        sector,
        scale,
        None,
        sectorforge::bitmap::RenderOptions::default(),
    );
    let mem_png = sectorforge::bitmap::encode_png_bytes(&img).unwrap();

    // On-disk: write_sector_png_to_with, same scale + default RenderOptions.
    let (_tmp, dir) = tempdir_utf8();
    let path = dir.join("s.png");
    sectorforge::bitmap::write_sector_png_to_with(
        sector,
        &path,
        scale,
        None,
        sectorforge::bitmap::RenderOptions::default(),
    )
    .unwrap();
    let disk_png = std::fs::read(path.as_std_path()).unwrap();

    assert_eq!(
        blake3::hash(&mem_png),
        blake3::hash(&disk_png),
        "in-memory PNG must equal the on-disk PNG for the same image"
    );
    // Stronger: exact byte equality.
    assert_eq!(mem_png, disk_png, "PNG byte streams must be identical");
}

//! §14 NEW.md — segmentum composition integration tests.

use camino::Utf8PathBuf;
use sectorforge::segmentum::{
    ChildEntry, FactionMode, SegmentumConfig, SegmentumFile, StitchConfig,
};

use crate::shared::tempdir_utf8;

pub(crate) fn base_file(id: &str, title: &str, stitch_seed: &str) -> SegmentumFile {
    SegmentumFile {
        segmentum: SegmentumConfig {
            id: id.into(),
            title: title.into(),
            stitch_seed: stitch_seed.into(),
            columns: 2,
            rows: 1,
            faction_mode: FactionMode::Shared,
        },
        stitch: StitchConfig {
            max_links_per_pair: 2,
            border_depth: 2,
            ..Default::default()
        },
        // Relative, because the path ends up in the committed goldens.
        children: vec![
            ChildEntry {
                id: "alpha".into(),
                project: "examples/m42_project".into(),
                column: 0,
                row: 0,
                seed: Some("alpha-seed".into()),
                title: Some("Alpha".into()),
            },
            ChildEntry {
                id: "beta".into(),
                project: "examples/m42_project".into(),
                column: 1,
                row: 0,
                seed: Some("beta-seed".into()),
                title: Some("Beta".into()),
            },
        ],
    }
}

#[test]
#[ignore = "slow: full m42 composition; run with `cargo test --test it segmentum -- --ignored`"]
fn compose_produces_children_and_links() {
    let (_tmp, out) = tempdir_utf8();
    let file = base_file("seg-test", "Test Segmentum", "stitch-test");
    let base = Utf8PathBuf::from(".");
    let seg = sectorforge::compose_segmentum(&file, &base, &out).expect("compose");
    assert_eq!(seg.children.len(), 2);
    assert!(seg.manifest.system_count > 0);
    // East-west adjacency with both children at q-border systems should yield
    // at least one link with the m42 fixture (24 systems on 8x10 grid).
    assert!(!seg.inter_sector_links.is_empty());
    // Per-child outputs exist.
    let alpha_sector = out.join("children/alpha/sector.json");
    assert!(alpha_sector.exists(), "{} not written", alpha_sector);
}

#[test]
#[ignore = "slow: full m42 composition; run with `cargo test --test it segmentum -- --ignored`"]
fn compose_is_byte_deterministic() {
    let (_tmp_a, out_a) = tempdir_utf8();
    let (_tmp_b, out_b) = tempdir_utf8();
    let file = base_file("seg-test", "Test Segmentum", "stitch-test");
    let base = Utf8PathBuf::from(".");
    let a = sectorforge::compose_segmentum(&file, &base, &out_a).unwrap();
    let b = sectorforge::compose_segmentum(&file, &base, &out_b).unwrap();
    assert_eq!(
        serde_json::to_string(&a).unwrap(),
        serde_json::to_string(&b).unwrap(),
        "byte-stable composition expected for identical config"
    );
}

#[test]
#[ignore = "slow: full m42 composition; run with `cargo test --test it segmentum -- --ignored`"]
fn different_stitch_seed_can_change_links() {
    let (_tmp_a, out_a) = tempdir_utf8();
    let (_tmp_b, out_b) = tempdir_utf8();
    let mut file_a = base_file("seg-test", "Test Segmentum", "stitch-test");
    let mut file_b = base_file("seg-test", "Test Segmentum", "stitch-test");
    file_a.segmentum.stitch_seed = "stitch-A".into();
    file_b.segmentum.stitch_seed = "stitch-B".into();
    let base = Utf8PathBuf::from(".");
    let a = sectorforge::compose_segmentum(&file_a, &base, &out_a).unwrap();
    let b = sectorforge::compose_segmentum(&file_b, &base, &out_b).unwrap();
    // Children identical (seeds the same), only the stitch derivation differs.
    assert_eq!(a.manifest.child_digests, b.manifest.child_digests);
    // Manifest differs by stitch_seed_hash.
    assert_ne!(a.manifest.stitch_seed_hash, b.manifest.stitch_seed_hash);
}

#[test]
fn segmentum_example_parses_and_children_fit_grid() {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    let path = Utf8PathBuf::from(manifest_dir).join("examples/segmentum_example.toml");
    let text =
        std::fs::read_to_string(path.as_std_path()).unwrap_or_else(|e| panic!("read {path}: {e}"));
    let file: SegmentumFile = toml::from_str(&text).expect("segmentum_example.toml must parse");

    assert!(
        !file.children.is_empty(),
        "segmentum example has no children"
    );
    assert_eq!(
        file.children.len(),
        4,
        "segmentum example has four children"
    );

    let (cols, rows) = (file.segmentum.columns, file.segmentum.rows);
    assert_eq!(cols, 2);
    assert_eq!(rows, 2);
    for c in &file.children {
        assert!(
            c.column < cols,
            "child {} column {} >= columns {}",
            c.id,
            c.column,
            cols
        );
        assert!(
            c.row < rows,
            "child {} row {} >= rows {}",
            c.id,
            c.row,
            rows
        );
    }
}

/// A composed `segmentum.json` with one child.
fn segmentum_json(columns: u32, rows: u32, child: &str) -> String {
    serde_json::json!({
        "id": "seg", "title": "Seg", "stitch_seed": "s", "columns": columns, "rows": rows,
        "faction_mode": "shared", "generator_name": "", "generator_version": "",
        "children": [{
            "id": child, "project": "p", "column": 0, "row": 0, "title": "A", "sector_id": "a",
            "seed": "s", "sector_digest": "", "width": 8, "height": 8,
            "system_count": 0, "world_count": 0, "route_count": 0,
        }],
        "inter_sector_links": [],
        "manifest": {
            "segmentum_id": "seg", "generator_name": "", "generator_version": "",
            "stitch_seed": "s", "stitch_seed_hash": "", "settings_digest": "",
            "faction_mode": "shared", "child_digests": {}, "system_count": 0,
            "world_count": 0, "route_count": 0, "inter_sector_link_count": 0,
        },
    })
    .to_string()
}

#[test]
fn a_grid_too_large_to_draw_is_refused() {
    let (_tmp, dir) = tempdir_utf8();
    let (made, composed) = (dir.join("segmentum.toml"), dir.join("segmentum.json"));
    for (columns, rows, opens) in [
        (100, 100, true),
        (500, 500, false),
        (0, !0, false),
        (!0, !0, false),
    ] {
        let mut file = base_file("seg", "Seg", "s");
        (file.segmentum.columns, file.segmentum.rows) = (columns, rows);
        std::fs::write(&made, toml::to_string(&file).unwrap()).unwrap();
        std::fs::write(&composed, segmentum_json(columns, rows, "a")).unwrap();
        let read = sectorforge::segmentum::load_segmentum_file(&made);
        assert_eq!(read.is_ok(), opens, "{columns} x {rows}");
        let read = sectorforge::load_segmentum_json(&composed);
        assert_eq!(read.is_ok(), opens, "{columns} x {rows}");
    }
}

#[test]
fn a_composed_child_id_cannot_leave_the_folder() {
    let (_tmp, dir) = tempdir_utf8();
    let file = dir.join("segmentum.json");
    std::fs::write(&file, segmentum_json(1, 1, "../../x")).unwrap();
    let error = sectorforge::load_segmentum_json(&file).unwrap_err();
    assert!(error.to_string().contains("escapes"), "{error}");
}

#[test]
fn duplicate_child_slot_is_rejected() {
    let mut file = base_file("seg-test", "Test Segmentum", "stitch-test");
    file.children[1].column = 0; // collide with alpha
    let (_tmp, out) = tempdir_utf8();
    let err = sectorforge::compose_segmentum(&file, &Utf8PathBuf::from("."), &out)
        .expect_err("expected error");
    let msg = format!("{err}");
    assert!(msg.contains("super-grid"), "{msg}");
}

#[test]
fn a_child_id_cannot_leave_the_folder() {
    for id in ["../../other/out", "/other/out", "..\\..\\other\\out"] {
        let mut file = base_file("seg-test", "Test Segmentum", "stitch-test");
        file.children[0].id = id.into();
        let (_tmp, out) = tempdir_utf8();
        let err = sectorforge::compose_segmentum(&file, &Utf8PathBuf::from("."), &out).unwrap_err();
        assert!(err.to_string().contains("escapes"), "{id}: {err}");
    }
}

#[test]
#[ignore = "slow: full m42 composition; run with `cargo test --test it segmentum -- --ignored`"]
fn writers_emit_expected_artifacts() {
    let (_tmp, out) = tempdir_utf8();
    let file = base_file("seg-test", "Test Segmentum", "stitch-test");
    let base = Utf8PathBuf::from(".");
    let seg = sectorforge::compose_segmentum(&file, &base, &out).unwrap();
    sectorforge::write_segmentum(&out, &seg).unwrap();
    for name in ["segmentum.md", "segmentum.json", "super_manifest.json"] {
        let p = out.join(name);
        assert!(p.exists(), "{} missing", p);
    }
}

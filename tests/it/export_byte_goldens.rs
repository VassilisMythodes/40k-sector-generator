//! #28: pinned byte-stability goldens for four export writers that previously
//! lacked them — `heatmap`, `system_map`, `html_export`, and `segmentum`.
//!
//! These mirror the self-blessing pattern already used by `golden_png.rs` /
//! `svg_export_tests.rs` (blake3 hash committed under `tests/goldens/`) and
//! `golden_generation.rs` (full committed file). On first run under the
//! per-writer `UPDATE_GOLDEN_*` env var the golden is (re)written; thereafter
//! the test asserts the bytes have not drifted.
//!
//! INVARIANT (CLAUDE.md "Output writers must be byte-stable"): each writer below
//! is rendered from a single fixed-seed sector (the shared m42 fixture, or the
//! segmentum example children) and must produce byte-identical output run to
//! run. None of these iterate an `FxHashMap`/`FxHashSet` for emission — the
//! producers already emit in deterministic (grid / BTreeMap) order.

use camino::Utf8PathBuf;

use crate::shared::{assert_blake3_golden, assert_content_golden, fixture_sector, tempdir_utf8};

// ── heatmap ──────────────────────────────────────────────────────────────────
//
// The heatmap writer surface has two byte-stable faces, both pinned here:
//   1. the pure-data `score_sector` reduction (serialised JSON), which is the
//      direct output of the `heatmap` module; and
//   2. the heatmap *rendered into a PNG* via the bitmap pipeline (the consumer
//      of `compute_rgb`), which is what actually reaches disk for a heatmap
//      export. `HeatmapMode::Control` is used so the heat branch is live (the
//      default `Off` would make this identical to the plain PNG golden).

#[test]
fn heatmap_score_sector_matches_pinned_blake3_hash() {
    use std::fmt::Write as _;
    let sector = fixture_sector();
    let scores =
        sectorforge::heatmap::score_sector(sector, sectorforge::heatmap::HeatmapMode::Control);
    // `score_sector` walks `sector.systems` in order, so the Vec is already
    // deterministic. `SystemScore` is not `Serialize` (a production type we must
    // not modify in an additive test), so format each row by hand into a stable
    // line-oriented byte string — capturing ordering, the f32 score, and the
    // dominant-faction payload. `{:.6}` pins the float text deterministically.
    let mut blob = String::new();
    for s in &scores {
        let _ = writeln!(
            blob,
            "{}|{:.6}|{}",
            s.system_id,
            s.score,
            s.dominant.as_deref().unwrap_or("-")
        );
    }
    assert_blake3_golden(
        "heatmap_score_m42_control.blake3",
        "UPDATE_GOLDEN_HEATMAP",
        blob.as_bytes(),
    );
}

#[test]
fn heatmap_png_matches_pinned_blake3_hash() {
    let sector = fixture_sector();
    let opts = sectorforge::bitmap::RenderOptions {
        heatmap: sectorforge::heatmap::HeatmapMode::Control,
        ..Default::default()
    };
    let img = sectorforge::bitmap::render_sector_image(sector, 2, None, opts);
    let png = sectorforge::bitmap::encode_png_bytes(&img).unwrap();
    assert_blake3_golden(
        "heatmap_png_m42_control.blake3",
        "UPDATE_GOLDEN_HEATMAP_PNG",
        &png,
    );
}

// ── system_map ───────────────────────────────────────────────────────────────
//
// `render_system` rasterises a single system to RGBA; `encode_png_bytes` is the
// same fast/no-filter encoder the on-disk `write_one_system_png` uses, so the
// hashed bytes equal what would land on disk. Pinned on the first fixture
// system with the default `SystemRenderOptions` (faction_fill on, gm_dark).

#[test]
fn system_map_png_matches_pinned_blake3_hash() {
    let sector = fixture_sector();
    let sys = sector
        .systems
        .first()
        .expect("m42 fixture must place at least one system");
    let img = sectorforge::system_map::render_system(
        sys,
        &sector.factions,
        2,
        sectorforge::system_map::SystemRenderOptions::default(),
    );
    let png = sectorforge::bitmap::encode_png_bytes(&img).unwrap();
    assert_blake3_golden(
        "system_map_png_m42_first.blake3",
        "UPDATE_GOLDEN_SYSTEM_MAP",
        &png,
    );
}

// ── html_export ──────────────────────────────────────────────────────────────
//
// `render_html` is the pure transform behind `write_html`/`write_html_to`
// (which write exactly its bytes — see `export_parity_tests.rs`). With the
// default `HtmlConfig` (`player_observer: None`, no timestamp) it is fully
// determined by the sector, so pinning the byte hash guards the embedded JSON,
// faction palette, and theme CSS against drift.

#[test]
fn html_export_matches_pinned_blake3_hash() {
    let sector = fixture_sector();
    let html =
        sectorforge::html_export::render_html(sector, &sectorforge::config::HtmlConfig::default())
            .expect("render_html");
    assert_blake3_golden(
        "html_m42_default.blake3",
        "UPDATE_GOLDEN_HTML",
        html.as_bytes(),
    );
}

// The pin above cannot tell whether the script works. This runs the exported file in
// Node, with `page` as a stand-in for the browser, and returns what it prints.
fn run_html_map(sector: &sectorforge::sector_model::GeneratedSector, page: &str) -> Option<String> {
    let (_tmp, dir) = tempdir_utf8();
    let html = sectorforge::html_export::write_html(sector, &dir, &Default::default()).unwrap();
    // shortcut: passes unchecked where Node is missing, fail instead once the tests require Node
    let out = std::process::Command::new("node")
        .args(["-e", page, html.as_str()])
        .output()
        .ok()?;
    let errors = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{errors}");
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

// The stand-in page prints each label the map draws. `add_system` leaves `star` null,
// which the generator never does.
#[test]
fn html_map_draws_a_system_without_a_star() {
    const PAGE: &str = r#"
const page = new Proxy(() => {}, {
  get: (_, key) => key === "fillText" ? text => console.log(text) : key === Symbol.toPrimitive ? () => 1 : page,
  apply: () => page,
  set: () => true,
});
globalThis.document = globalThis.window = page;
eval(require("fs").readFileSync(process.argv[1], "utf8").split(/<\/?script>/)[1]);
"#;
    use sectorforge::sector_model::{empty_sector, HexCoord};
    let mut sector = empty_sector("s", "S", "seed", 2, 2);
    sector.add_system(HexCoord { q: 1, r: 1 }, "Added").unwrap();
    let Some(labels) = run_html_map(&sector, PAGE) else {
        return;
    };
    assert_eq!(labels, "ADDED\n");
}

// The stand-in page keeps the script's event handlers and the numbers it last drew with.
#[test]
fn html_map_follows_the_window_and_sideways_swipes() {
    const PAGE: &str = r#"
const { deepEqual } = require("assert"), on = {}, retries = new Set();
let size, fill, x, y, by;
const known = {
  addEventListener: (type, run) => { on[type] = run; },
  getBoundingClientRect: () => size,
  fillRect: (...area) => { fill = area; },
  translate: (...to) => { [x, y] = to; },
  scale: to => { by = to; },
  requestAnimationFrame: () => { const id = {}; retries.add(id); return id; },
  cancelAnimationFrame: id => { retries.delete(id); },
  [Symbol.toPrimitive]: () => 1,
};
const page = new Proxy(() => {}, { get: (_, key) => known[key] ?? page, apply: () => page, set: () => true });
globalThis.document = globalThis.window = page;
const script = require("fs").readFileSync(process.argv[1], "utf8").split(/<\/?script>/)[1];
const window_is = (width, height) => { size = { width, height, left: 0, top: 0 }; };
const wheel = (deltaX, deltaY) => on.wheel({ deltaX, deltaY, clientX: 90, clientY: 70, preventDefault() {} });
const round = numbers => numbers.map(n => +n.toFixed(6));
const middle = () => round([(size.width / 2 - x) / by, (size.height / 2 - y) / by]);
const limit_is_here = (step, text) => {
  const here = round([by]);
  wheel(0, step); wheel(0, -step); wheel(0, step);
  deepEqual(round([by]), here, text);
};

window_is(400, 800); eval(script);
const whole_sector = round([x, y, by]);
deepEqual(round([x, ...middle()]), [16, 129.324972, 112.5], "the first view shows the whole sector");
window_is(1000, 500); eval(script);
window_is(400, 800); on.resize();
deepEqual(round([x, y, by]), whole_sector, "a turned phone still shows the whole sector");
deepEqual(fill, [0, 0, 400, 800], "the background covers the window");

wheel(0, -1);
const zoomed = middle();
window_is(800, 300); on.resize();
deepEqual(middle(), zoomed, "a zoomed map keeps its middle");

const swiped = round([x - 30, y, by]);
wheel(30, -1);
deepEqual(round([x, y, by]), swiped, "a sideways swipe moves the map and does not zoom");

for (let i = 0; i < 30; i++) wheel(0, -1);
window_is(1600, 600); on.resize();
limit_is_here(-1, "a larger window raises the upper zoom limit");
window_is(10, 800); eval(script);
limit_is_here(1, "a very small window lowers the lower zoom limit");

window_is(1600, 0); on.resize(); on.resize();
deepEqual(retries.size, 1, "a window without room for the map waits with one redraw");
"#;
    let sector = sectorforge::sector_model::empty_sector("s", "S", "seed", 4, 4);
    run_html_map(&sector, PAGE);
}

// ── segmentum ────────────────────────────────────────────────────────────────
//
// `compose_segmentum` runs full per-child generation, so — exactly like the
// other composition tests in `segmentum_tests.rs` — this is gated behind
// `#[ignore]` (slow). The serialised `Segmentum` is byte-deterministic for a
// fixed config (proven by `compose_is_byte_deterministic`, which compares two
// runs from *different* output dirs, so the serialised form carries no absolute
// paths). The base directory is empty because `.` would put the system's own
// path separator into the output. A full committed JSON golden (mirroring
// `sector_m42_default.json`) surfaces the exact field that drifted under
// `git diff tests/goldens/`.

fn segmentum_base_file() -> sectorforge::segmentum::SegmentumFile {
    crate::segmentum_tests::base_file("seg-golden", "Golden Segmentum", "stitch-golden")
}

#[test]
#[ignore = "slow: full m42 composition; run with `cargo test --test it export_byte_goldens -- --ignored`"]
fn segmentum_composition_matches_committed_golden() {
    let (_tmp, out) = tempdir_utf8();
    let file = segmentum_base_file();
    let base = Utf8PathBuf::new();
    let seg = sectorforge::compose_segmentum(&file, &base, &out).expect("compose");
    let json = serde_json::to_string_pretty(&seg).unwrap();
    assert_content_golden("segmentum_golden.json", "UPDATE_GOLDEN_SEGMENTUM", &json);
}

// The human-readable Markdown super-map (`segmentum::render_markdown`) is the
// exact byte string `write_segmentum`'s `.md` writer puts on disk, and is fully
// determined by the composed `Segmentum`. It is pinned here as a committed file
// golden (so `git diff tests/goldens/segmentum.md` shows any drift verbatim)
// over the SAME fixed-seed children as the JSON golden above. Same `#[ignore]`
// gating because it shares the slow full-composition step.
#[test]
#[ignore = "slow: full m42 composition; run with `cargo test --test it export_byte_goldens -- --ignored`"]
fn segmentum_markdown_matches_committed_golden() {
    let (_tmp, out) = tempdir_utf8();
    let file = segmentum_base_file();
    let base = Utf8PathBuf::new();
    let seg = sectorforge::compose_segmentum(&file, &base, &out).expect("compose");
    let md = sectorforge::segmentum::render_markdown(&seg);
    assert_content_golden("segmentum.md", "UPDATE_GOLDEN_SEGMENTUM_MD", &md);
}

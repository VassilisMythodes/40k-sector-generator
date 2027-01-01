//! Project-loading guards: `read_relative` path-escape security (driven via
//! `load_project`) and the large `big_test` / `big_sparse_test` example parse.

use camino::Utf8PathBuf;
use sectorforge::{load_project, ProjectInput, SectorError};

use crate::shared::{copy_dir_all, fixture_dir, tempdir_utf8};

/// Copy the canonical m42 fixture into a fresh tempdir, inject a chosen
/// `theme_file` value under the existing `[outputs.bitmap]` table, and return
/// the load result. `theme_file` is read by `read_relative` (input.rs) *before*
/// the worlds load, so an escaping value trips the guard first.
fn load_m42_with_bitmap_theme_file(theme_file_value: &str) -> Result<ProjectInput, SectorError> {
    let (_tmp, tmp_path) = tempdir_utf8();
    let dest = tmp_path.join("proj");
    copy_dir_all(fixture_dir().as_std_path(), dest.as_std_path());

    let toml_path = dest.join("sectorforge.toml");
    let original = std::fs::read_to_string(toml_path.as_std_path()).unwrap();
    // m42 already carries `[outputs.bitmap]` (verified). Inject the field right
    // after that header so it lands inside the bitmap table, not a later one.
    let injected = original.replace(
        "[outputs.bitmap]\n",
        &format!("[outputs.bitmap]\ntheme_file = \"{theme_file_value}\"\n"),
    );
    assert_ne!(
        injected, original,
        "expected to find [outputs.bitmap] header to inject into"
    );
    std::fs::write(toml_path.as_std_path(), injected).unwrap();

    load_project(&dest)
}

#[test]
fn read_relative_rejects_escaping_paths() {
    for value in ["../escape.toml", "/abs/escape.toml"] {
        let err = load_m42_with_bitmap_theme_file(value)
            .expect_err("an escaping theme_file path must be rejected by the escape guard");
        assert!(
            matches!(err, SectorError::ConfigParse { .. }),
            "{value}: expected ConfigParse, got: {err:?}"
        );
        let msg = format!("{err}");
        assert!(
            msg.contains("escapes project root"),
            "{value}: error message should name the escape: {msg}"
        );
        assert!(
            msg.contains(value),
            "{value}: error message should echo the offending path: {msg}"
        );
    }
}

#[test]
fn read_relative_allows_benign_nested_paths() {
    // The unmodified m42 fixture loads every `[inputs]` file via nested relative
    // paths (e.g. `data/names/system_names.toml`) — none contain `..` and none
    // are absolute, so they pass the guard. A clean load is the positive arm.
    assert!(
        load_project(fixture_dir()).is_ok(),
        "benign nested relative input paths must load cleanly"
    );
}

#[test]
fn event_rules_that_would_fill_the_memory_are_refused() {
    let (_tmp, dir) = tempdir_utf8();
    copy_dir_all(fixture_dir().as_std_path(), dir.as_std_path());
    let file = dir.join("data/history.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    for (events, opens) in [(200_000, true), (300_000, false), (u32::MAX, false)] {
        let rule = format!("\n[[history.event_rules]]\nminimum_events = {events}\n");
        std::fs::write(&file, format!("{text}{rule}")).unwrap();
        assert_eq!(load_project(&dir).is_ok(), opens, "{events}");
    }
}

fn example_dir(name: &str) -> Utf8PathBuf {
    Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("examples")
        .join(name)
}

#[test]
fn big_examples_load_with_expected_dims() {
    for (name, systems) in [("big_test", 200), ("big_sparse_test", 80)] {
        let input = load_project(example_dir(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        let g = &input.config.generation;
        assert_eq!(
            (g.sector_width, g.sector_height, g.system_count),
            (32, 32, systems),
            "{name}: (width, height, system_count)"
        );
        assert!(
            !input.catalogs.world_rows.is_empty(),
            "{name}: empty world rows"
        );
        assert!(
            !input.catalogs.factions.is_empty(),
            "{name}: empty factions"
        );
    }
}

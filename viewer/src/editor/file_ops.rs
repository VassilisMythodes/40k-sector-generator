//! Disk operations for the editor: list projects under `examples/`, load and
//! save sector JSON.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sectorforge::fs;
use thiserror::Error;

use super::state::EditorState;

#[derive(Debug, Error)]
pub(crate) enum EditorFileError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid project name: {0}")]
    InvalidProjectName(String),
}

const EXAMPLES_DIR: &str = "examples";

/// Discover project directories that contain `out/sector.json`.
pub(crate) fn list_projects() -> Vec<String> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(EXAMPLES_DIR) else {
        return out;
    };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else { continue };
        if !ft.is_dir() {
            continue;
        }
        let json = entry.path().join("out").join("sector.json");
        if fs::exists(&json) {
            if let Some(name) = entry.file_name().to_str() {
                out.push(name.to_string());
            }
        }
    }
    out.sort_unstable();
    out
}

/// A web page has no current folder but the root.
fn current_folder() -> PathBuf {
    std::env::current_dir().unwrap_or("/".into())
}

/// A full path, because a web page compares it with those of the files that other tabs change.
pub(crate) fn project_sector_path(name: &str) -> PathBuf {
    current_folder()
        .join(EXAMPLES_DIR)
        .join(name)
        .join("out")
        .join("sector.json")
}

/// When the file at `path` was written, or `None` if there is none.
pub(crate) fn file_time(path: impl AsRef<Path>) -> Option<SystemTime> {
    fs::metadata(path).and_then(|file| file.modified()).ok()
}

/// Whether a save may write to the file at `path`, whose time was `known` when it was read or
/// written here. Asks when it has another time now.
pub(crate) fn may_replace(
    path: impl AsRef<Path>,
    known: Option<SystemTime>,
    confirm: fn(&str) -> bool,
) -> bool {
    let path = path.as_ref();
    let now = file_time(path);
    let question = format!(
        "{} was changed by another program or tab since you opened it. \
         Replace it with your version?",
        path.display()
    );
    now.is_none() || now == known || confirm(&question)
}

pub(crate) fn load_project_sector(
    name: &str,
) -> Result<(sectorforge::sector_model::GeneratedSector, String), EditorFileError> {
    let path = project_sector_path(name);
    let text = fs::read_to_string(&path)?;
    let sector: sectorforge::sector_model::GeneratedSector = serde_json::from_str(&text)?;
    Ok((sector, path.to_string_lossy().to_string()))
}

/// Saves `sector` as the project `name`. `None` when the user keeps the file that is there.
pub(crate) fn save_project_sector(
    name: &str,
    sector: &sectorforge::sector_model::GeneratedSector,
    state: &EditorState,
) -> Result<Option<String>, EditorFileError> {
    if name.trim().is_empty() {
        return Err(EditorFileError::InvalidProjectName(
            "project name is empty".to_string(),
        ));
    }
    if name.contains('/') || name.contains('\\') || name == "." || name == ".." {
        return Err(EditorFileError::InvalidProjectName(
            "project name contains forbidden characters".to_string(),
        ));
    }
    let path = project_sector_path(name);
    // The open file can have a short path, if the program was started with one.
    let open = state.loaded_from.as_ref();
    let replace = if open.is_some_and(|open| current_folder().join(open) == path) {
        may_replace(&path, state.file_time, state.confirm)
    } else {
        let question = format!("{} already exists. Overwrite it?", path.display());
        !fs::exists(&path) || (state.confirm)(&question)
    };
    if !replace {
        return Ok(None);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(sector)?;
    fs::write(&path, text)?;
    Ok(Some(path.to_string_lossy().to_string()))
}

#[cfg(test)]
mod tests {
    use super::super::{draw_dialog, press, state::Dialog};
    use super::*;
    use sectorforge::sector_model::{empty_sector, GeneratedSector};
    use std::path::Path;
    use std::sync::Mutex;

    // The process CWD is global and shared across all tests in the binary.
    // `list_projects` / `load_project_sector` / `save_project_sector` resolve
    // `examples/` RELATIVE to CWD, so any test that drives the happy path must
    // `set_current_dir` into a private scratch dir. Two such tests running
    // concurrently would corrupt each other, so every CWD-mutating test holds
    // this lock for its whole body. (`unwrap_or_else(into_inner)` tolerates a
    // poisoned lock from an unrelated panicking test so failures don't cascade.)
    static CWD_LOCK: Mutex<()> = Mutex::new(());

    // RAII CWD guard: capture current dir, switch to `new`, restore on drop
    // (restores even on panic, so the lock-holder always leaves CWD as it found
    // it for the next lock-holder).
    struct CwdGuard {
        prev: PathBuf,
    }

    impl CwdGuard {
        fn enter(new: &Path) -> Self {
            let prev = std::env::current_dir().expect("cwd readable");
            std::env::set_current_dir(new).expect("set_current_dir into scratch");
            CwdGuard { prev }
        }
    }

    impl Drop for CwdGuard {
        fn drop(&mut self) {
            let _ = std::env::set_current_dir(&self.prev);
        }
    }

    // Gap 222: name guard — empty / contains-separator / dot-dot all rejected
    // with InvalidProjectName. These take the early-return path and touch NO
    // disk, so they need neither the scratch dir nor the CWD lock.
    #[test]
    fn save_project_sector_rejects_empty_name() {
        let sector = empty_sector("p", "P", "s", 8, 8);
        let err = save_project_sector("", &sector, &EditorState::default()).unwrap_err();
        assert!(matches!(err, EditorFileError::InvalidProjectName(_)));
        let msg = err.to_string();
        assert!(msg.contains("invalid project name"));
        assert!(msg.contains("empty"));
    }

    #[test]
    fn save_project_sector_rejects_forbidden_chars() {
        let sector = empty_sector("p", "P", "s", 8, 8);
        for name in ["a/b", "a\\b", ".", ".."] {
            let err = save_project_sector(name, &sector, &EditorState::default()).unwrap_err();
            assert!(
                matches!(err, EditorFileError::InvalidProjectName(_)),
                "name {name:?} should be rejected"
            );
            let msg = err.to_string();
            assert!(msg.starts_with("invalid project name: "), "msg was {msg:?}");
            assert!(msg.contains("forbidden"), "msg was {msg:?}");
        }
    }

    // Gaps 222 (happy path) + 228 (list_projects + load_project_sector +
    // save→load round-trip). All CWD-relative I/O lives in ONE locked test so
    // there is exactly one CWD-holding code path — no inter-test CWD race.
    #[test]
    fn save_list_load_round_trip_under_examples() {
        let _lock = CWD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let scratch = tempfile::tempdir().unwrap();
        let _cwd = CwdGuard::enter(scratch.path());

        // --- discovery filtering: alpha/beta valid, gamma has no out/sector.json ---
        let ex = scratch.path().join(EXAMPLES_DIR);
        for name in ["alpha", "beta"] {
            let out = ex.join(name).join("out");
            fs::create_dir_all(&out).unwrap();
            let text = serde_json::to_string_pretty(&empty_sector(name, name, "s", 8, 8)).unwrap();
            fs::write(out.join("sector.json"), text).unwrap();
        }
        fs::create_dir_all(ex.join("gamma")).unwrap(); // no out/sector.json -> skipped

        let projects = list_projects();
        assert_eq!(projects, vec!["alpha".to_string(), "beta".to_string()]);

        // --- load an existing project ---
        let (sector, path) = load_project_sector("alpha").unwrap();
        assert_eq!(&*sector.id, "alpha");
        let full = Path::new(&path);
        assert!(full.is_absolute(), "path was {path}");
        assert!(
            full.ends_with("examples/alpha/out/sector.json"),
            "path was {path}"
        );

        // --- happy-path save writes parseable JSON under examples/<name> ---
        let mut state = EditorState {
            confirm: |_| false,
            ..Default::default()
        };
        let save = |title, state: &EditorState| {
            save_project_sector("delta", &empty_sector("delta", title, "s", 8, 8), state).unwrap()
        };
        let saved = save("D", &state).unwrap();
        assert!(Path::new(&saved).exists());

        // --- a file is replaced only when the user says so, or when it is the open one ---
        let title = || load_project_sector("delta").unwrap().0.title;
        assert_eq!(save("E", &state), None);
        assert_eq!(&*title(), "D");
        for open in [&saved, "examples/delta/out/sector.json"] {
            state.loaded_from = Some(open.into());
            state.file_time = file_time(&saved);
            assert!(save("E", &state).is_some());
            // --- and nobody else has written it since ---
            state.file_time = Some(SystemTime::UNIX_EPOCH);
            assert_eq!(save("F", &state), None);
            assert_eq!(&*title(), "E");
        }
        state.loaded_from = None;
        state.confirm = |question| question.contains("delta");
        assert!(save("F", &state).is_some());
        assert_eq!(&*title(), "F");

        // --- after SAVE AS the other views show the new name ---
        state.sector = Some(empty_sector("old", "Old", "s", 8, 8));
        let revision = state.revision;
        for button in 1..9 {
            state.dialog = Dialog::SaveAs {
                name: "epsilon".into(),
                error: None,
            };
            press(button, |ctx| {
                draw_dialog(ctx, &mut state);
            });
        }
        assert_eq!(&*state.sector.as_ref().unwrap().id, "epsilon");
        assert!(state.revision > revision && !state.dirty);
        assert!(state.file_time.is_some());
        assert_eq!(state.file_time, state.loaded_from.and_then(file_time));
        let text = fs::read_to_string(&saved).unwrap();
        assert!(serde_json::from_str::<GeneratedSector>(&text).is_ok());

        // --- save → list → load round-trip: delta now discoverable + loadable ---
        let projects = list_projects();
        assert!(projects.contains(&"delta".to_string()));
        let (delta, _path) = load_project_sector("delta").unwrap();
        assert_eq!(&*delta.id, "delta");
    }
}

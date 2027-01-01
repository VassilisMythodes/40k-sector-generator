//! §P5: watcher for the project directory.
//!
//! The spec lists `notify` as the preferred backend ("propose addition" if
//! not present). R9 forbids new crates, so we instead poll mtimes. The cost is
//! one `stat` per tracked file per [`POLL_INTERVAL`] — cheap for project trees
//! with O(dozens) of TOML files, so it needs no thread, which a web page would
//! not have.
//!
//! The UI thread takes [`FileWatcher::next_change`] each frame and:
//!
//!   * silently reloads catalogs when the in-memory buffer is clean, or
//!   * raises [`crate::builder::ModalKind::ConflictResolver`] when the
//!     in-memory buffer is dirty so the user can choose between reload and
//!     keep.

use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, SystemTime};

use camino::{Utf8Path, Utf8PathBuf};
use web_time::Instant;

const POLL_INTERVAL: Duration = Duration::from_millis(1000);

/// One changed file. `mtime` lets the consumer
/// update its mtime baseline without a second `stat`.
#[derive(Debug, Clone)]
pub struct FileChange {
    /// Project-relative path of the file that changed.
    pub rel_path: String,
    /// New mtime as observed by the watcher.
    pub mtime: SystemTime,
}

/// Polling watcher rooted at a project directory.
pub struct FileWatcher {
    root: Utf8PathBuf,
    baseline: BTreeMap<String, SystemTime>,
    next_scan: Instant,
    pending: VecDeque<FileChange>,
}

impl FileWatcher {
    /// Watches the files in `baseline`, the mtime map taken at open time.
    pub fn new(root: Utf8PathBuf, baseline: BTreeMap<String, SystemTime>) -> Self {
        Self {
            root,
            baseline,
            next_scan: Instant::now() + POLL_INTERVAL,
            pending: VecDeque::new(),
        }
    }

    /// The next change, if any. Looks at the disk at most once per
    /// [`POLL_INTERVAL`], so it is safe to call in every frame.
    pub fn next_change(&mut self) -> Option<FileChange> {
        if self.pending.is_empty() && Instant::now() >= self.next_scan {
            self.next_scan = Instant::now() + POLL_INTERVAL;
            self.pending = scan_once(&self.root, &mut self.baseline).into();
        }
        self.pending.pop_front()
    }
}

/// Pure pass over `baseline`: returns the files with another mtime and
/// updates `baseline` in-place with the new values. An older file from a
/// backup counts too.
pub(crate) fn scan_once(
    root: &Utf8Path,
    baseline: &mut BTreeMap<String, SystemTime>,
) -> Vec<FileChange> {
    // Read-only scan first — we can't mutate `baseline` while iterating it —
    // then write the advances back. A tick with no changes (the common case)
    // allocates nothing and clones no keys.
    let mut updates: Vec<(String, SystemTime)> = Vec::new();
    for (rel, last) in baseline.iter() {
        let abs = root.join(rel);
        let Ok(meta) = sectorforge::fs::metadata(&abs) else {
            continue;
        };
        let Ok(now) = meta.modified() else { continue };
        if now != *last {
            updates.push((rel.clone(), now));
        }
    }
    let mut out = Vec::with_capacity(updates.len());
    for (rel, now) in updates {
        if let Some(slot) = baseline.get_mut(&rel) {
            *slot = now;
        }
        out.push(FileChange {
            rel_path: rel,
            mtime: now,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn scan_once_reports_changed_file_and_advances_baseline() {
        let dir = tempfile::TempDir::new().unwrap();
        let root = Utf8PathBuf::from_path_buf(dir.path().to_path_buf()).unwrap();
        let target = root.join("sectorforge.toml");
        fs::write(target.as_std_path(), b"a = 1\n").unwrap();
        // Baseline set to UNIX_EPOCH guarantees the on-disk mtime is newer
        // without sleeping past filesystem mtime resolution.
        let mut baseline = BTreeMap::new();
        baseline.insert("sectorforge.toml".to_string(), SystemTime::UNIX_EPOCH);

        let events = scan_once(&root, &mut baseline);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].rel_path, "sectorforge.toml");
        // Second pass with the advanced baseline returns nothing.
        let again = scan_once(&root, &mut baseline);
        assert!(again.is_empty());
    }

    #[test]
    fn scan_once_skips_files_with_no_baseline_entry() {
        let dir = tempfile::TempDir::new().unwrap();
        let root = Utf8PathBuf::from_path_buf(dir.path().to_path_buf()).unwrap();
        fs::write(root.join("untracked.toml").as_std_path(), b"x = 1\n").unwrap();
        let mut baseline: BTreeMap<String, SystemTime> = BTreeMap::new();
        assert!(scan_once(&root, &mut baseline).is_empty());
    }

    #[test]
    fn scan_once_skips_missing_files() {
        let dir = tempfile::TempDir::new().unwrap();
        let root = Utf8PathBuf::from_path_buf(dir.path().to_path_buf()).unwrap();
        let mut baseline = BTreeMap::new();
        baseline.insert("never_existed.toml".to_string(), SystemTime::UNIX_EPOCH);
        assert!(scan_once(&root, &mut baseline).is_empty());
    }
}

//! The files that every program works on.
//!
//! On the desktop this is `std::fs`. A web page has no disk, so there the same calls
//! work on a tree in memory ([`memory`]), which the page keeps in the browser's own
//! storage. Use this module instead of `std::fs`, and [`exists`], [`is_dir`] and
//! [`is_file`] instead of the path methods of the same name: those compile for the
//! browser but always fail there.

use std::path::Path;

use camino::{Utf8Path, Utf8PathBuf};

use crate::errors::SectorError;

#[cfg(any(target_arch = "wasm32", test))]
pub mod memory;
#[cfg(target_arch = "wasm32")]
mod page;

#[cfg(target_arch = "wasm32")]
pub use memory::*;
#[cfg(not(target_arch = "wasm32"))]
pub use std::fs::*;

pub fn exists(path: impl AsRef<Path>) -> bool {
    metadata(path).is_ok()
}

pub fn is_dir(path: impl AsRef<Path>) -> bool {
    metadata(path).is_ok_and(|m| m.is_dir())
}

pub fn is_file(path: impl AsRef<Path>) -> bool {
    metadata(path).is_ok_and(|m| m.is_file())
}

/// Whether two paths lead to the same place, also when only one of them is relative.
pub(crate) fn same_place(a: &Utf8Path, b: &Utf8Path) -> bool {
    let full = |p: &Utf8Path| std::path::absolute(p).unwrap_or_else(|_| p.into());
    full(a) == full(b)
}

/// Copies the folder `from` to `to`, without what `skip(path, is_dir)` picks.
pub(crate) fn copy_dir(
    from: &Utf8Path,
    to: &Utf8Path,
    skip: impl Fn(&Utf8Path, bool) -> bool,
) -> Result<(), SectorError> {
    // A file that is copied onto itself is emptied before it is read.
    if same_place(from, to) {
        return Ok(());
    }
    // Listed in full before anything is written, because `to` can be inside `from`.
    let mut found = vec![(from.to_path_buf(), true)];
    let mut next = 0;
    while let Some((folder, is_dir)) = found.get(next).cloned() {
        next += 1;
        if !is_dir {
            continue;
        }
        let failed = |e| SectorError::io(folder.as_str(), e);
        for entry in read_dir(&folder).map_err(failed)? {
            let entry = entry.map_err(failed)?;
            let kind = entry.file_type().map_err(failed)?;
            let Ok(path) = Utf8PathBuf::from_path_buf(entry.path()) else {
                continue;
            };
            if (kind.is_dir() || kind.is_file()) && !skip(&path, kind.is_dir()) {
                found.push((path, kind.is_dir()));
            }
        }
    }
    for (path, is_dir) in &found {
        let Ok(inside) = path.strip_prefix(from) else {
            continue;
        };
        let new = to.join(inside);
        if *is_dir {
            create_dir_all(&new).map_err(|e| SectorError::io(new.as_str(), e))?;
        } else {
            copy(path, &new).map_err(|e| SectorError::io(path.as_str(), e))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_that_is_copied_onto_itself_keeps_its_files() {
        let here = std::env::current_dir().unwrap();
        let here = Utf8Path::from_path(&here).unwrap();
        assert!(same_place("src".into(), &here.join("src")));
        let dir = tempfile::tempdir().unwrap();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        write(root.join("worlds.toml"), "mine").unwrap();
        copy_dir(root, root, |_, _| false).unwrap();
        assert_eq!(read_to_string(root.join("worlds.toml")).unwrap(), "mine");
    }
}

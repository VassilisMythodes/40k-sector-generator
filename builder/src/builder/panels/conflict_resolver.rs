//! §P5: dialog raised when the file watcher detects an external change to a
//! buffer the user has been editing. Two outcomes:
//!
//!   * "Reload from disk" — re-reads the affected catalog and clears its
//!     per-file dirty flag. A text with lines of its own stays open and unsaved.
//!   * "Keep in-memory edits" — leaves the buffer alone so the next save
//!     will overwrite the on-disk file.
//!
//! The modal lives in [`crate::builder::ModalKind::ConflictResolver`].

use crate::builder::{project_io, BuilderState, ModalKind};
use sectorforge_gui_core::modal;

pub fn show(ui: &mut egui::Ui, state: &mut BuilderState) -> bool {
    let Some(ModalKind::ConflictResolver { rel_path }) = state.feedback.modal.clone() else {
        return false;
    };
    let keys = modal::Keys::new(ui);
    ui.heading("External change detected");
    ui.label(format!(
        "The file `{rel_path}` changed on disk while you had unsaved edits."
    ));
    ui.add_space(4.0);

    let mut close = false;
    ui.horizontal(|ui| {
        if ui.button("Reload from disk").clicked() {
            project_io::refresh_watcher_baseline(state, &rel_path);
            reload(state, &rel_path);
            close = true;
        }
        if keys.cancel(&ui.button("Keep in-memory edits")) {
            project_io::refresh_watcher_baseline(state, &rel_path);
            close = true;
        }
    });
    if close {
        state.feedback.modal = None;
    }
    close
}

pub(super) fn reload(state: &mut BuilderState, rel: &str) {
    let root = state.project_path.as_ref();
    let text = root.and_then(|root| sectorforge::fs::read_to_string(root.join(rel)).ok());
    let Some(text) = text else {
        return;
    };
    match project_io::reload_catalog(state, rel, &text) {
        Ok(()) => {
            state.feedback.last_catalog_error = None;
            state.dirty_files.remove(rel);
            project_io::refresh_open_texts(state);
        }
        Err(e) => state.feedback.last_catalog_error = Some(e.to_string()),
    }
}

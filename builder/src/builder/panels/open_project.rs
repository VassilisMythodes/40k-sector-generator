//! Open-project picker (§P2).
//!
//! Asks for a folder, then calls
//! [`crate::builder::project_io::open_project`]. Parse errors are routed into
//! [`ModalKind::Message`] so they appear in the standard modal-message slot.

use camino::{Utf8Path, Utf8PathBuf};
use sectorforge_gui_core::{dialogs, modal, palette};

use crate::builder::project_io::open_project;
use crate::builder::state::ConfirmAction;
use crate::builder::{BuilderState, ModalKind};

pub fn show(ui: &mut egui::Ui, state: &mut BuilderState) -> bool {
    let mut close = false;
    let keys = modal::Keys::new(ui);
    ui.heading("Open project");
    ui.label("Pick a directory containing sectorforge.toml.");
    if let Some(warning) = super::lost_work(state) {
        ui.colored_label(palette::warning(), warning);
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let clicked = keys.ok(&ui.button("Choose folder…"));
        if let Some(path) = dialogs::open_folder("Open project directory", clicked) {
            open(state, &path);
            return;
        }
        if keys.cancel(&ui.button("Cancel")) {
            close = true;
        }
    });
    if close {
        state.feedback.modal = None;
    }
    close
}

/// Opens `path` in the place of the open project, without a question.
pub(crate) fn open(state: &mut BuilderState, path: &Utf8Path) {
    match open_project(path) {
        Ok(new_state) => *state = new_state,
        Err(e) => state.feedback.modal = Some(ModalKind::Message(format!("Open failed: {e}"))),
    }
}

/// [`open`], but asks first when something would be lost.
pub(crate) fn ask_to_open(state: &mut BuilderState, path: Utf8PathBuf) {
    let Some(body) = super::lost_work(state) else {
        return open(state, &path);
    };
    state.feedback.modal = Some(ModalKind::ConfirmDestructive {
        title: "Open project?".into(),
        body,
        action: ConfirmAction::OpenProject(path),
    });
}

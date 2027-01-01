//! Open-project picker (§P2).
//!
//! Asks for a folder, then calls
//! [`crate::builder::project_io::open_project`]. Parse errors are routed into
//! [`ModalKind::Message`] so they appear in the standard modal-message slot.

use sectorforge_gui_core::{dialogs, modal};

use crate::builder::project_io::open_project;
use crate::builder::{BuilderState, ModalKind};

pub fn show(ui: &mut egui::Ui, state: &mut BuilderState) -> bool {
    let mut close = false;
    let keys = modal::Keys::new(ui);
    ui.heading("Open project");
    ui.label("Pick a directory containing sectorforge.toml.");
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let clicked = keys.ok(&ui.button("Choose folder…"));
        if let Some(path) = dialogs::open_folder("Open project directory", clicked) {
            match open_project(&path) {
                Ok(new_state) => {
                    *state = new_state;
                    close = true;
                }
                Err(e) => {
                    state.feedback.modal = Some(ModalKind::Message(format!("Open failed: {e}")));
                    return;
                }
            }
        }
        if keys.cancel(&ui.button("Cancel")) {
            close = true;
        }
    });
    if close && !matches!(state.feedback.modal, Some(ModalKind::Message(_))) {
        state.feedback.modal = None;
    }
    close
}

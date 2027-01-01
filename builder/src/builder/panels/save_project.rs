//! Save-project actions (§P3).
//!
//! Emits two buttons directly into the caller's `ui`:
//!
//!  * "Save" — writes the current project back to `state.project_path`.
//!  * "Save as…" — asks for a folder and writes to the chosen path,
//!    updating `state.project_path` on success.
//!
//! §COLUMNS overlap fix: this used to wrap its buttons in its own
//! `ui.horizontal` and append a "clean / ● unsaved" status label. Inside the
//! PROJECT Actions `horizontal_wrapped` strip that nested non-wrapping row
//! became a single unbreakable atom wider than the column, so it bled past the
//! left column's frame and painted over the right column. The buttons now emit
//! straight into the parent so each wraps independently; the dirty status is
//! already shown in the Metadata card, so the redundant label is gone.
//!
//! Errors land in [`crate::builder::ModalKind::Message`] alongside the rest of
//! the builder's transient diagnostics.
//!
//! [`save_everything`] is what `Ctrl-S` and the command palette do.

use camino::Utf8Path;
use sectorforge::fs;
use sectorforge_gui_core::dialogs;

use crate::builder::project_io::{save_project, save_project_as};
use crate::builder::{BuilderState, ModalKind};

use super::files;

pub fn show(ui: &mut egui::Ui, state: &mut BuilderState) {
    let save_enabled = state.project_path.is_some();
    if ui
        .add_enabled(save_enabled, egui::Button::new("Save"))
        .on_hover_text("Save the project in its folder (Ctrl+S)")
        .clicked()
    {
        if let Err(e) = save_project(state) {
            state.feedback.modal = Some(ModalKind::Message(format!("Save failed: {e}")));
        }
    }
    if ui.button("Save as…").clicked() {
        save_as(state);
    }
}

fn save_as(state: &mut BuilderState) {
    let name = state.config.project.id.clone();
    let Some(path) = dialogs::save_folder("Save project to folder", &name) else {
        return;
    };
    // A web page has asked already, together with the name.
    let ask = cfg!(not(target_arch = "wasm32")) && would_replace(state, &path);
    if ask && !dialogs::confirm(&format!("{path} already holds a project. Overwrite it?")) {
        return;
    }
    if let Err(e) = save_project_as(state, &path) {
        state.feedback.modal = Some(ModalKind::Message(format!("Save-as failed: {e}")));
    }
}

/// Whether saving in `folder` destroys another project.
fn would_replace(state: &BuilderState, folder: &Utf8Path) -> bool {
    let own = state.project_path.as_deref() == Some(folder);
    !own && fs::exists(folder.join("sectorforge.toml"))
}

/// Saves the project and the files that are open as text. A project that has no
/// folder yet is asked for one.
pub fn save_everything(state: &mut BuilderState) {
    // The last edit of a table may still wait for the next one.
    let settled = state.flush_catalog_session().map_err(|e| e.to_string());
    if state.project_path.is_none() {
        save_as(state);
    } else if let Err(e) = settled.and_then(|()| files::save_all(state)) {
        state.feedback.modal = Some(ModalKind::Message(format!("Save failed: {e}")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_another_project_needs_a_question_before_it_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        let (own, other) = (root.join("own"), root.join("other"));
        let mut state = BuilderState::new_blank("t", "T", "seed", 8, 8);
        save_project_as(&mut state, &other).unwrap();
        save_project_as(&mut state, &own).unwrap();
        assert!(would_replace(&state, &other));
        assert!(!would_replace(&state, &own));
        assert!(!would_replace(&state, root));
    }
}

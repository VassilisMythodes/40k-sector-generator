//! New-project wizard (§P1).
//!
//! Renders a small modal for the wizard parameters captured in
//! [`crate::builder::ModalKind::NewProject`]. On confirm, it scaffolds a fresh
//! project directory on disk and replaces the host [`BuilderState`] with the
//! freshly loaded one. The wizard purposefully does NOT mutate the sector via
//! the command bus — a new project is a session boundary, not a single
//! undo-able command.

use egui::RichText;

use sectorforge::export::file_stem;
use sectorforge_gui_core::ui_kit::labeled;
use sectorforge_gui_core::{dialogs, modal, palette};

use crate::builder::project_io::{new_project, NewProjectOptions};
use crate::builder::{BuilderError, BuilderState, ModalKind};

/// Render the wizard. Returns `true` when the modal consumed the close click
/// (e.g. user pressed Cancel) so the caller can drop it from
/// `BuilderState::feedback.modal`.
pub fn show(ui: &mut egui::Ui, state: &mut BuilderState) -> bool {
    let ModalKind::NewProject {
        name,
        title,
        seed,
        width,
        height,
        error,
    } = state.feedback.modal.clone().unwrap_or_else(default_modal())
    else {
        return false;
    };

    let mut name = name;
    let mut title = title;
    let mut seed = seed;
    let mut width = width;
    let mut height = height;
    let mut error = error;
    let mut close = false;
    let mut create = false;
    let keys = modal::Keys::new(ui);

    ui.heading("New project");
    ui.add_space(4.0);
    let tutorial_match = name == "tutorial-sector"
        && title == "Tutorial Sector"
        && seed == "walkthrough-1"
        && width == 8
        && height == 8;
    let mut tutorial = tutorial_match;
    if ui
        .checkbox(&mut tutorial, "Start from the tutorial example")
        .on_hover_text(
            "Fills every field below with the guided walkthrough's starter values \
             so you can follow along step by step.",
        )
        .changed()
        && tutorial
    {
        name = "tutorial-sector".to_string();
        title = "Tutorial Sector".to_string();
        seed = "walkthrough-1".to_string();
        width = 8;
        height = 8;
    }
    ui.add_space(4.0);
    labeled(
        ui,
        "Project id",
        "Short folder-safe name for the project. Lowercase, no spaces — used for the project folder and files.",
        |ui| {
            keys.first_field(
                &ui.add(
                    egui::TextEdit::singleline(&mut name)
                        .hint_text("e.g. my-sector")
                        .desired_width(200.0),
                ),
            );
        },
    );
    labeled(
        ui,
        "Title",
        "Friendly display name for the sector, shown in headings and exports.",
        |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut title)
                    .hint_text("e.g. My Sector")
                    .desired_width(200.0),
            );
        },
    );
    labeled(
        ui,
        "Seed",
        "Any text — it makes generation repeatable. The same seed and settings always produce the same sector.",
        |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut seed)
                    .hint_text("any text")
                    .desired_width(200.0),
            );
        },
    );
    // Sectors must be square: editing either dimension mirrors it into the
    // other so width and height stay locked equal.
    labeled(
        ui,
        "Width",
        "Sector size in grid cells. Sectors are always square, so this stays locked equal to Height.",
        |ui| {
            if ui
                .add(egui::DragValue::new(&mut width).range(1..=64))
                .changed()
            {
                height = width;
            }
        },
    );
    labeled(
        ui,
        "Height",
        "Sector size in grid cells. Sectors are always square, so this stays locked equal to Width.",
        |ui| {
            if ui
                .add(egui::DragValue::new(&mut height).range(1..=64))
                .changed()
            {
                width = height;
            }
        },
    );
    ui.label(
        RichText::new("🔒 square — width & height locked equal")
            .small()
            .weak(),
    )
    .on_hover_text("Sectors must be square, so changing one side updates the other automatically.");
    if let Some(error) = &error {
        ui.colored_label(palette::danger(), error);
    }
    if let Some(warning) = super::lost_work(state) {
        ui.colored_label(palette::warning(), warning);
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let create_button = ui
            .button(dialogs::CREATE_LABEL)
            .on_hover_text("Create the project in a new folder and open it");
        if keys.ok(&create_button) {
            let id = project_id(&name);
            if id.is_empty() {
                error = Some("Type a project id first, for example my-sector.".into());
            } else if let Some(parent) = dialogs::new_project_parent("New project folder") {
                let opts = NewProjectOptions {
                    dest: parent.join(&id),
                    id,
                    title: title.clone(),
                    seed: seed.clone(),
                    width,
                    height,
                    preset: None,
                };
                match new_project(opts) {
                    Ok(new_state) => {
                        *state = new_state;
                        create = true;
                        close = true;
                    }
                    Err(e @ BuilderError::FolderTaken(_)) => {
                        error = Some(format!("Choose another project id: {e}."));
                    }
                    Err(e) => error = Some(format!("New project failed: {e}")),
                }
            }
        }
        let cancel = ui
            .button("Cancel")
            .on_hover_text("Close without creating a project");
        if keys.cancel(&cancel) {
            close = true;
        }
    });

    if !close {
        state.feedback.modal = Some(ModalKind::NewProject {
            name,
            title,
            seed,
            width,
            height,
            error,
        });
    } else if !create {
        state.feedback.modal = None;
    }
    close
}

/// The id is also the name of the project's folder: that one must stay in the chosen
/// folder, and the list of files on the page leaves out names that begin with a dot.
fn project_id(typed: &str) -> String {
    let name = file_stem(typed.trim());
    name.trim_start_matches('.').to_string()
}

fn default_modal() -> impl FnOnce() -> ModalKind {
    || ModalKind::NewProject {
        name: "new-sector".to_string(),
        title: "New Sector".to_string(),
        seed: "seed-1".to_string(),
        width: 8,
        height: 8,
        error: None,
    }
}

#[cfg(test)]
mod tests {
    use super::project_id;

    #[test]
    fn a_project_id_names_a_visible_folder_inside_the_chosen_one() {
        for (typed, id) in [
            ("my-sector", "my-sector"),
            (" Vögel 2 ", "Vögel 2"),
            ("../x", "_x"),
            ("/tmp/x", "_tmp_x"),
            ("C:\\x", "C__x"),
            (".hidden", "hidden"),
            ("..", ""),
            (" ", ""),
        ] {
            assert_eq!(project_id(typed), id, "{typed}");
        }
    }
}

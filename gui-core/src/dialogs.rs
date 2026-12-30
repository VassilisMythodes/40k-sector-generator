//! Questions about files and folders.
//!
//! On the desktop each of these opens the system's own window and waits for the answer. A web
//! page can neither wait nor look into the visitor's folders, so there:
//!
//! - exports go to `/Downloads`, which the page hands over as a download,
//! - new projects go to `/Projects`, which the browser keeps,
//! - [`open_folder`] and [`open_file`] return their answer in a later frame. Call them in every
//!   frame, with a title that no other question has.

use camino::{Utf8Path, Utf8PathBuf};

/// What the files are called, and how their names end.
pub type Filter = (&'static str, &'static str);

/// The button that asks for [`new_project_parent`] and then creates the project there.
pub const CREATE_LABEL: &str = if cfg!(target_arch = "wasm32") {
    "📁  Create"
} else {
    "📁  Choose folder & create…"
};

/// The button that picks the folder of an export and stores it in `dir`. On a web page the
/// export always goes to `web_dir`, so there is nothing to pick.
pub fn export_folder_button(
    ui: &mut egui::Ui,
    dir: &mut Option<Utf8PathBuf>,
    web_dir: &str,
    label: &str,
    hint: &str,
    title: &str,
) {
    if cfg!(target_arch = "wasm32") {
        dir.get_or_insert_with(|| web_dir.into());
    } else if ui.button(label).on_hover_text(hint).clicked() {
        if let Some(folder) = export_folder(title) {
            *dir = Some(folder);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod platform {
    use super::{Filter, Utf8Path, Utf8PathBuf};
    use rfd::{FileDialog, MessageDialog};

    fn utf8(picked: Option<std::path::PathBuf>) -> Option<Utf8PathBuf> {
        let path = Utf8PathBuf::from_path_buf(picked?);
        if let Err(path) = &path {
            let why = "has a name that is not valid Unicode text, so it cannot be used.";
            MessageDialog::new()
                .set_title("Cannot use this path")
                .set_description(format!("{} {why}", path.display()))
                .show();
        }
        path.ok()
    }

    fn dialog(title: &str, filter: Filter, dir: Option<&Utf8Path>) -> FileDialog {
        let dialog = FileDialog::new()
            .set_title(title)
            .add_filter(filter.0, &[filter.1]);
        match dir {
            Some(dir) => dialog.set_directory(dir),
            None => dialog,
        }
    }

    /// A folder to write an export into.
    pub fn export_folder(title: &str) -> Option<Utf8PathBuf> {
        utf8(FileDialog::new().set_title(title).pick_folder())
    }

    /// The folder in which a new project gets a folder of its own.
    pub fn new_project_parent(title: &str) -> Option<Utf8PathBuf> {
        export_folder(title)
    }

    /// The folder to save a project in. `name` is what a web page suggests.
    pub fn save_folder(title: &str, _name: &str) -> Option<Utf8PathBuf> {
        export_folder(title)
    }

    /// Asks which folder to open when `clicked` is set.
    pub fn open_folder(title: &str, clicked: bool) -> Option<Utf8PathBuf> {
        clicked.then(|| export_folder(title)).flatten()
    }

    /// Asks which file to open when `clicked` is set, starting in `dir`.
    pub fn open_file(
        title: &str,
        filter: Filter,
        dir: Option<&Utf8Path>,
        clicked: bool,
    ) -> Option<Utf8PathBuf> {
        let pick = || utf8(dialog(title, filter, dir).pick_file());
        clicked.then(pick).flatten()
    }

    /// Where to save a file that the user goes on working with, starting in `dir`.
    pub fn save_file(
        title: &str,
        filter: Filter,
        name: &str,
        dir: Option<&Utf8Path>,
    ) -> Option<Utf8PathBuf> {
        utf8(dialog(title, filter, dir).set_file_name(name).save_file())
    }

    /// Where to write an export that is one file.
    pub fn export_file(title: &str, filter: Filter, name: &str) -> Option<Utf8PathBuf> {
        save_file(title, filter, name, None)
    }
}

#[cfg(target_arch = "wasm32")]
mod platform {
    use std::cell::RefCell;

    use super::{Filter, Utf8Path, Utf8PathBuf};
    use wasm_bindgen::prelude::*;

    const DOWNLOADS: &str = "/Downloads";
    const PROJECTS: &str = "/Projects";

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = page)]
        fn ask_path(title: &str, suggested: &str) -> Option<String>;
        #[wasm_bindgen(js_namespace = page)]
        fn confirm(question: &str) -> bool;
        /// Opens the page's own list of files. The answer arrives in [`chosen`].
        #[wasm_bindgen(js_namespace = page)]
        fn choose(title: &str, extension: Option<&str>);
    }

    thread_local! {
        static CHOSEN: RefCell<Option<(String, Utf8PathBuf)>> = const { RefCell::new(None) };
    }

    #[wasm_bindgen]
    pub fn chosen(title: String, path: String) {
        CHOSEN.set(Some((title, path.into())));
        crate::web::repaint();
    }

    fn answer(title: &str, extension: Option<&str>, clicked: bool) -> Option<Utf8PathBuf> {
        if clicked {
            choose(title, extension);
        }
        let mine = |c: &mut Option<(String, _)>| c.take_if(|(asked, _)| asked == title);
        CHOSEN.with_borrow_mut(mine).map(|(_, path)| path)
    }

    fn ask(title: &str, suggested: &Utf8Path) -> Option<Utf8PathBuf> {
        let typed = ask_path(title, suggested.as_str())?;
        let name = Some(typed.trim()).filter(|name| !name.is_empty())?;
        let path = Utf8Path::new(PROJECTS).join(name);
        let free = !sectorforge::fs::exists(&path);
        (free || confirm(&format!("{path} already exists. Overwrite it?"))).then_some(path)
    }

    pub fn export_folder(_title: &str) -> Option<Utf8PathBuf> {
        Some(DOWNLOADS.into())
    }

    pub fn new_project_parent(_title: &str) -> Option<Utf8PathBuf> {
        Some(PROJECTS.into())
    }

    pub fn save_folder(title: &str, name: &str) -> Option<Utf8PathBuf> {
        ask(title, &Utf8Path::new(PROJECTS).join(name))
    }

    pub fn open_folder(title: &str, clicked: bool) -> Option<Utf8PathBuf> {
        answer(title, None, clicked)
    }

    pub fn open_file(
        title: &str,
        filter: Filter,
        _dir: Option<&Utf8Path>,
        clicked: bool,
    ) -> Option<Utf8PathBuf> {
        answer(title, Some(filter.1), clicked)
    }

    pub fn save_file(
        title: &str,
        _filter: Filter,
        name: &str,
        dir: Option<&Utf8Path>,
    ) -> Option<Utf8PathBuf> {
        ask(title, &dir.unwrap_or(Utf8Path::new(PROJECTS)).join(name))
    }

    pub fn export_file(_title: &str, _filter: Filter, name: &str) -> Option<Utf8PathBuf> {
        Some(Utf8Path::new(DOWNLOADS).join(name))
    }
}

pub use platform::*;

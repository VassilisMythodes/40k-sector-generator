//! §P6: Preferences panel — exposes the recent-projects MRU as a click-to-open
//! list. Reads `~/.config/sectorforge/preferences.toml` each frame (cheap; the
//! file is tiny). Selecting an entry opens it in the place of the open project,
//! see [`super::open_project::ask_to_open`].

use camino::Utf8PathBuf;
use egui::RichText;
use sectorforge_gui_core::palette;

use crate::builder::preferences::Preferences;
use crate::builder::BuilderState;

pub fn show(ui: &mut egui::Ui, state: &mut BuilderState) {
    ui.heading("Preferences");
    ui.label(
        Preferences::default_path()
            .map(|p| p.to_string())
            .unwrap_or_else(|| "(no home folder — recent projects are not kept)".into()),
    );
    ui.separator();
    ui.label(RichText::new("Recent projects").strong());

    let mut prefs = Preferences::load();
    let mut remove_idx: Option<usize> = None;
    let mut open_path: Option<Utf8PathBuf> = None;
    if prefs.recent_projects.is_empty() {
        ui.colored_label(palette::chrome_text_dim(), "(no recent projects)");
    }
    for (idx, path) in prefs.recent_projects.iter().enumerate() {
        ui.horizontal(|ui| {
            if ui.button(path.as_str()).clicked() {
                open_path = Some(path.clone());
            }
            if ui.small_button("✖").clicked() {
                remove_idx = Some(idx);
            }
        });
    }
    if let Some(i) = remove_idx {
        prefs.recent_projects.remove(i);
        let _ = prefs.save();
    }
    if let Some(path) = open_path {
        super::open_project::ask_to_open(state, path);
    }
}

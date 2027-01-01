//! Shared helpers for the catalog **roster** panels (the list-on-the-left +
//! detail-on-the-right manual-entry editors).
//!
//! §E-S2 proportionate dedup. The review's full master-detail shell did **not**
//! hold across the five catalog panels: RELATIONS is a matrix/cell editor,
//! ECONOMY's override editors key off the *shared* `selected_world_id` /
//! `selected_system_id`, the roster panels' list rendering is panel-specific
//! (`card::selectable_plate` rails sourced from a derived report), and there is
//! no add-row scratch buffer (rows are appended blank via `cfg.manual.push`).
//! What *is* byte-identical across MISSIONS and HOOKS is folded here; PERSONAE's
//! detail (selection-only, no edit-target) and its edit-target-scroll id field
//! diverge and stay hand-written.

use std::fmt::Display;

use egui::{ScrollArea, TextEdit, Ui};

use sectorforge_gui_core::palette;

use super::text_field;

/// Resolve which roster entry the detail card should show: the explicit
/// edit-target (set by a focus / "edit" deep-link) when present, otherwise the
/// current selection. Both are transient view-state ids.
pub(crate) fn detail_target(
    edit_target: &Option<String>,
    selected_id: &Option<String>,
) -> Option<String> {
    edit_target.clone().or_else(|| selected_id.clone())
}

/// A long list with rows of one height, which fills the room that is left. A text that is too long
/// is cut off, and the mouse shows all of it. Only the rows in view are laid out, so no row may
/// hold a text field: it would lose its text out of view.
pub(crate) fn long_list(ui: &mut Ui, rows: usize, mut row: impl FnMut(&mut Ui, usize)) {
    let key = ui.id().with("row height");
    let height = ui.data(|d| d.get_temp(key)).unwrap_or(40.0);
    ScrollArea::vertical()
        .auto_shrink([false; 2])
        .show_rows(ui, height, rows, |ui, shown| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            let (top, drawn) = (ui.cursor().top(), shown.len() as f32);
            shown.for_each(|i| row(ui, i));
            let real = (ui.cursor().top() - top) / drawn - ui.spacing().item_spacing.y;
            if (real - height).abs() > 0.1 {
                ui.data_mut(|d| d.insert_temp(key, real));
                ui.ctx().request_repaint();
            }
        });
}

/// An entry of a long list whose entries differ in height. Out of view it only takes the room
/// that it had the last time; like a row of [`long_list`] it may not hold a text field.
pub(crate) fn in_view(ui: &mut Ui, id: impl std::hash::Hash, add: impl FnOnce(&mut Ui)) {
    let key = ui.id().with(("height", id));
    if let Some(height) = ui.data(|d| d.get_temp::<f32>(key)) {
        let size = egui::vec2(ui.available_width(), height);
        if !ui.is_rect_visible(egui::Rect::from_min_size(ui.cursor().min, size)) {
            ui.allocate_space(size);
            return;
        }
    }
    let height = ui.scope(add).response.rect.height();
    ui.data_mut(|d| d.insert_temp(key, height));
}

/// Field for the id of an entry. Returns the new id when the field is left. An empty id and one
/// that is already `taken` are refused, and the reason stays below the field.
pub(crate) fn id_field(ui: &mut Ui, id: &str, taken: impl Fn(&str) -> bool) -> Option<String> {
    ui.vertical(|ui| {
        let field = text_field(ui, id, |text| TextEdit::singleline(text));
        let key = field.response.id.with("refused");
        if field.response.has_focus() {
            ui.data_mut(|d| d.remove::<(String, String)>(key));
        }
        let new = field.inner.map(|text| text.trim().to_owned());
        if let Some(new) = new.filter(|new| new != id) {
            let why = if new.is_empty() {
                "An ID cannot be empty.".to_owned()
            } else if taken(&new) {
                format!("“{new}” is already in use. Choose another ID.")
            } else {
                return Some(new);
            };
            ui.data_mut(|d| d.insert_temp(key, (id.to_owned(), why)));
        }
        let refused = ui.data(|d| d.get_temp::<(String, String)>(key));
        if let Some((_, why)) = refused.filter(|(of, _)| of == id) {
            ui.colored_label(palette::danger(), why);
        }
        None
    })
    .inner
}

/// The selection stays on an entry that got another id.
pub(crate) fn follow_id(selected: &mut Option<String>, old: &str, new: &str) {
    if selected.as_deref() == Some(old) {
        *selected = Some(new.to_owned());
    }
}

/// The first of `<prefix>0000`, `<prefix>0001`, … that is not `taken`.
pub(crate) fn free_id(prefix: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut ids = (0..).map(|n: u64| format!("{prefix}{n:04}"));
    ids.find(|id| !taken(id)).unwrap_or_default()
}

/// Field for a list: shows `values` joined by `sep`. When the field is left, the text is split at
/// the first letter of `sep`. Returns `true` when the list changed.
pub(crate) fn list_field<T>(
    ui: &mut Ui,
    values: &mut Vec<T>,
    sep: &str,
    field: impl for<'t> FnOnce(&'t mut String) -> TextEdit<'t>,
) -> bool
where
    T: Display + PartialEq + for<'a> From<&'a str>,
{
    let text = values
        .iter()
        .map(T::to_string)
        .collect::<Vec<_>>()
        .join(sep);
    let Some(text) = text_field(ui, &text, field).inner else {
        return false;
    };
    let new: Vec<T> = text
        .split(&sep[..1])
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(T::from)
        .collect();
    let changed = new != *values;
    *values = new;
    changed
}

/// Single-line [`list_field`] for ids or tags, separated by commas.
pub(crate) fn csv_field<T>(ui: &mut Ui, values: &mut Vec<T>, sep: &str, hint: &str) -> bool
where
    T: Display + PartialEq + for<'a> From<&'a str>,
{
    list_field(ui, values, sep, |text| {
        TextEdit::singleline(text).hint_text(hint)
    })
}

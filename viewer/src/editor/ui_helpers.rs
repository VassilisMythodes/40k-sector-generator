//! Small egui helpers shared across editor panels.

use std::ops::RangeInclusive;

use egui::{Response, RichText, Ui};
use sectorforge::ids::{SystemId, WorldId};

use crate::palette;

pub(crate) fn section(ui: &mut Ui, s: &str) {
    ui.label(RichText::new(s).color(palette::chrome_text()).strong());
}

pub(crate) fn dim(ui: &mut Ui, s: &str) {
    ui.label(RichText::new(s).color(palette::chrome_text_dim()));
}

pub(crate) fn label(ui: &mut Ui, s: &str) {
    ui.label(RichText::new(s).color(palette::chrome_text()));
}

/// Dropdown over `&[&str]`; writes selected value into `current`. Returns true
/// if the value changed.
pub(crate) fn combo_str(ui: &mut Ui, id: &str, current: &mut String, options: &[&str]) -> bool {
    let mut changed = false;
    // §UO P4: route through the shared `ui_kit::combo` so editor dropdowns get
    // the same width floor / styling as the rest of both apps.
    crate::ui_kit::combo(id, RichText::new(current.as_str())).show_ui(ui, |ui| {
        for opt in options {
            if ui
                .selectable_label(current == opt, RichText::new(*opt))
                .clicked()
                && current != opt
            {
                *current = (*opt).to_string();
                changed = true;
            }
        }
    });
    changed
}

/// Dropdown over `(value, label)` tuples. `current` holds the value string;
/// label is what user sees.
pub(crate) fn combo_kv(
    ui: &mut Ui,
    id: &str,
    current: &mut String,
    options: &[(&str, &str)],
) -> bool {
    let mut changed = false;
    let shown: &str = options
        .iter()
        .find(|(v, _)| *v == current.as_str())
        .map_or(current.as_str(), |(_, l)| *l);
    crate::ui_kit::combo(id, RichText::new(shown)).show_ui(ui, |ui| {
        for (v, l) in options {
            if ui
                .selectable_label(current == v, RichText::new(*l))
                .clicked()
                && current != v
            {
                *current = (*v).to_string();
                changed = true;
            }
        }
    });
    changed
}

/// A long list in a scroll area: lays out only the rows in view, and two more on each side for the
/// keyboard to move to. Each row has to fit into `height`.
pub(crate) fn rows_in_view(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    height: f32,
    count: usize,
    mut row: impl FnMut(&mut Ui, usize),
) {
    if count == 0 {
        return;
    }
    ui.push_id(id_salt, |ui| {
        let step = height + ui.spacing().item_spacing.y;
        let (start, width) = (ui.cursor().min, ui.available_width());
        let rect = |i: usize| {
            let min = start + egui::vec2(0.0, i as f32 * step);
            egui::Rect::from_min_size(min, egui::vec2(width, height))
        };
        let row_at = |y: f32| ((y - start.y) / step) as usize; // 0 if it lies above the list
        let view = ui.clip_rect();
        let first = row_at(view.top()).saturating_sub(2).min(count);
        let last = row_at(view.bottom()).saturating_add(3).clamp(first, count);
        // A row keeps its ids while the list scrolls.
        ui.skip_ahead_auto_ids(first);
        for i in first..last {
            let row = ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect(i)), |ui| row(ui, i));
            debug_assert!(row.response.rect.height() < height + 1.0);
        }
        ui.advance_cursor_after_rect(rect(count - 1).with_max_x(start.x));
    });
}

/// Height of a dropdown or a button, and so of a row that holds them.
pub(crate) fn field_height(ui: &Ui) -> f32 {
    let text = ui.text_style_height(&egui::TextStyle::Button);
    (text + 2.0 * ui.spacing().button_padding.y).max(ui.spacing().interact_size.y)
}

/// Scrolls to the widget that the keyboard moved to. Goes to the end of a scroll area.
pub(crate) fn follow_focus(ui: &Ui) {
    let focused = ui.memory(|m| m.focused());
    let before = ui.data_mut(|d| std::mem::replace(d.get_temp_mut_or_default(ui.id()), focused));
    if focused == before {
        return;
    }
    let Some(widget) = focused.and_then(|id| ui.ctx().read_response(id)) else {
        return;
    };
    // Only the widgets of this scroll area are cut off at its edges.
    if widget.interact_rect == widget.rect.intersect(ui.clip_rect()) {
        widget.scroll_to_me_animation(None, egui::style::ScrollAnimation::none());
    }
}

/// Draws `window` once for each event.
#[cfg(test)]
pub(crate) fn feed(events: &[egui::Event], mut window: impl FnMut(&egui::Context)) {
    let ctx = egui::Context::default();
    for event in events {
        let mut input = egui::RawInput {
            events: vec![event.clone()],
            ..Default::default()
        };
        if let egui::Event::Key { modifiers, .. } = event {
            input.modifiers = *modifiers;
        }
        let _ = ctx.run(input, &mut window);
    }
}

#[cfg(test)]
pub(crate) fn key(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    }
}

/// Draws `window` and presses its `n`th button, counted with the Tab key.
#[cfg(test)]
pub(crate) fn press(n: usize, window: impl FnMut(&egui::Context)) {
    let mut keys = vec![key(egui::Key::Tab); n];
    keys.push(key(egui::Key::Space));
    feed(&keys, window);
}

/// Draws `window` in this size, as the program looks. Returns the texts that are in view and how
/// many widgets were laid out.
#[cfg(test)]
pub(crate) fn draw(
    size: [f32; 2],
    mut window: impl FnMut(&egui::Context),
) -> (Vec<egui::epaint::TextShape>, usize) {
    let ctx = egui::Context::default();
    sectorforge_gui_core::fonts::install(&ctx);
    crate::theme::Theme::default().apply(&ctx);
    let mut shapes = Vec::new();
    // The panels find their sizes in the first pictures.
    for _ in 0..4 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size.into())),
            ..Default::default()
        };
        shapes = ctx.run(input, &mut window).shapes;
    }
    let in_view = |s: egui::epaint::ClippedShape| match s.shape {
        egui::Shape::Text(t) if s.clip_rect.contains_rect(t.visual_bounding_rect()) => Some(t),
        _ => None,
    };
    let widgets = ctx.viewport(|v| v.prev_pass.widgets.layers().map(|(_, w)| w.len()).sum());
    (shapes.into_iter().filter_map(in_view).collect(), widgets)
}

/// The text `label` among those in view.
#[cfg(test)]
pub(crate) fn find<'a>(
    texts: &'a [egui::epaint::TextShape],
    label: &str,
) -> &'a egui::epaint::TextShape {
    let text = texts.iter().find(|t| t.galley.text() == label);
    text.unwrap_or_else(|| panic!("{label} is not in view"))
}

pub(crate) fn text_field(ui: &mut Ui, value: &mut String, hint: &str) -> Response {
    ui.add(egui::TextEdit::singleline(value).hint_text(hint))
}

/// Returns true if the user changed `value`. Only then it is pulled into `range`.
pub(crate) fn number_field<N: egui::emath::Numeric + Ord>(
    ui: &mut Ui,
    value: &mut N,
    range: RangeInclusive<N>,
) -> bool {
    let (min, max) = range.into_inner();
    let field = egui::DragValue::new(value).range(min..=max);
    let changed = ui.add(field.clamp_existing_to_range(false)).changed();
    if changed {
        *value = (*value).clamp(min, max);
    }
    changed
}

/// Text-edit + dropdown helpers that operate on the strongly-typed ID
/// newtypes from [`sectorforge::ids`]. The newtype is round-tripped through a
/// [`String`] buffer for the duration of the call so we can keep using
/// `egui::TextEdit::singleline` (which wants `&mut String`).
pub(crate) fn text_field_id<T>(ui: &mut Ui, value: &mut T, hint: &str) -> Response
where
    T: AsRef<str> + From<String>,
{
    let mut buf = value.as_ref().to_string();
    let resp = ui.add(egui::TextEdit::singleline(&mut buf).hint_text(hint));
    if resp.changed() {
        *value = T::from(buf);
    }
    resp
}

pub(crate) fn combo_str_id(ui: &mut Ui, id: &str, current: &mut WorldId, options: &[&str]) -> bool {
    let mut buf = current.as_ref().to_string();
    let changed = combo_str(ui, id, &mut buf, options);
    if changed {
        *current = WorldId::from(buf);
    }
    changed
}

pub(crate) fn combo_kv_id(
    ui: &mut Ui,
    id: &str,
    current: &mut SystemId,
    options: &[(&str, &str)],
) -> bool {
    let mut buf = current.as_ref().to_string();
    let changed = combo_kv(ui, id, &mut buf, options);
    if changed {
        *current = SystemId::from(buf);
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Key;

    /// Only the rows in view are laid out, and the keyboard still reaches the others.
    #[test]
    fn the_keyboard_reaches_rows_out_of_view() {
        let (tab, mut back) = (key(Key::Tab), key(Key::Tab));
        if let egui::Event::Key { modifiers, .. } = &mut back {
            modifiers.shift = true;
        }
        let keys = [vec![tab; 100], vec![back; 60], vec![key(Key::Space)]];
        let (mut most, mut pressed) = (0, None);
        feed(&keys.concat(), |ctx| {
            let list = egui::ScrollArea::vertical().max_height(200.0);
            egui::CentralPanel::default().show(ctx, |ui| {
                list.show(ui, |ui| {
                    let mut laid_out = 0;
                    rows_in_view(ui, "rows", field_height(ui), 1000, |ui, i| {
                        laid_out += 1;
                        if ui.button("row").clicked() {
                            pressed = Some(i);
                        }
                    });
                    follow_focus(ui);
                    most = most.max(laid_out);
                })
            });
        });
        assert_eq!(pressed, Some(39));
        assert!(most < 20, "{most} rows");
    }
}

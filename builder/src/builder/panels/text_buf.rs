//! Text fields for the document, and what a field needs from one picture to the next.
//!
//! egui keeps no text of its own: a field that is filled from the document in every picture
//! forgets the typed letters, and one that writes every letter into the document renames,
//! splits and trims half a word.

use egui::text_edit::TextEditState;
use egui::{Context, Id, InnerResponse, Key, Memory, TextEdit, Ui};

/// A field for `source`, a text of the document. The typed text stays in the field until the
/// cursor leaves it; then it comes back if it says something new.
pub fn text_field(
    ui: &mut Ui,
    source: &str,
    field: impl for<'t> FnOnce(&'t mut String) -> TextEdit<'t>,
) -> InnerResponse<Option<String>> {
    let id = ui.next_auto_id();
    let key = id.with("typed");
    // Escape and a save by key take the cursor away before the field is drawn.
    let active = ui.memory(|m| m.has_focus(id) || m.had_focus_last_frame(id));
    let mut text = ui
        .data_mut(|d| d.remove_temp::<(String, String)>(key))
        .filter(|(from, _)| active && from == source)
        .map_or_else(|| source.to_owned(), |(_, typed)| typed);
    let response = ui.add(field(&mut text).id(id));
    let mut new = (text != source).then_some(text);
    if response.has_focus() {
        if let Some(typed) = new.take() {
            ui.data_mut(|d| d.insert_temp(key, (source.to_owned(), typed)));
        }
    }
    InnerResponse::new(new, response)
}

/// A [`text_field`] that puts what was typed into `value`. Returns `true` when that changed.
pub fn edit_text(
    ui: &mut Ui,
    value: &mut String,
    field: impl for<'t> FnOnce(&'t mut String) -> TextEdit<'t>,
) -> bool {
    let new = text_field(ui, value, field).inner;
    let changed = new.is_some();
    if let Some(new) = new {
        *value = new;
    }
    changed
}

/// As [`edit_text`], for a text that there may be none of: that is an empty field.
pub fn edit_optional_text(
    ui: &mut Ui,
    value: &mut Option<String>,
    field: impl for<'t> FnOnce(&'t mut String) -> TextEdit<'t>,
) -> bool {
    let new = text_field(ui, value.as_deref().unwrap_or_default(), field).inner;
    let changed = new.is_some();
    if let Some(new) = new {
        *value = Some(new.trim().to_owned()).filter(|new| !new.is_empty());
    }
    changed
}

/// A field for the name of a new entry: the typed text stays in it until Enter.
pub fn new_entry_field(ui: &mut Ui, key: Id, hint: &str) -> Option<String> {
    let mut text = ui
        .data_mut(|d| d.remove_temp::<String>(key))
        .unwrap_or_default();
    let field = ui.add(TextEdit::singleline(&mut text).hint_text(hint));
    if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !text.trim().is_empty() {
        return Some(text.trim().to_owned());
    }
    ui.data_mut(|d| d.insert_temp(key, text));
    None
}

/// Whether the cursor was in a text that can be edited when the last picture was finished.
pub fn is_writing(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp(Id::new("is writing")))
        .unwrap_or(false)
}

/// Call this when everything is drawn. Returns whether the cursor is in a [`text_field`] with a
/// new text, which the document does not have yet.
pub fn after_picture(ctx: &Context) -> bool {
    let writing = ctx.output(|o| o.ime.is_some());
    ctx.data_mut(|d| d.insert_temp(Id::new("is writing"), writing));

    let key = Id::new("field with the cursor");
    let field = ctx.memory(Memory::focused);
    let (last, mut untouched) = ctx
        .data_mut(|d| d.remove_temp::<(Option<Id>, Option<String>)>(key))
        .unwrap_or_default();
    if last != field {
        untouched = None;
        // The next entry that is shown here must not get back the texts of this one.
        if let Some((last, mut state)) =
            last.and_then(|id| Some((id, TextEditState::load(ctx, id)?)))
        {
            state.clear_undoer();
            state.store(ctx, last);
        }
    }
    // egui writes the text of a number field back when Tab leaves it, rounded and clamped, even
    // if nothing was typed. Without a text it leaves the number alone. The text is a `String`
    // under the id of the field, so no other field may keep one there.
    if let Some(id) = field {
        if let Some(text) = ctx.data(|d| d.get_temp::<String>(id)) {
            if *untouched.get_or_insert_with(|| text.clone()) == text {
                ctx.data_mut(|d| d.remove::<String>(id));
            }
        }
    }
    ctx.data_mut(|d| d.insert_temp(key, (field, untouched)));
    let typed = |id: Id| ctx.data(|d| d.get_temp::<(String, String)>(id.with("typed")));
    field.and_then(typed).is_some()
}

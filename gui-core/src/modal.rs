//! §BEAUTY §6.7 — modal scrim + entrance motion.
//!
//! Stock egui `Window` modals float over live, undimmed content with no backdrop
//! (recon confirmed no scrim anywhere). This adds the two things that make a
//! modal read as *modal*: a translucent backdrop that dims and inerts the page,
//! and an eased entrance the caller fades the dialog content in with. [`Keys`]
//! gives every window the same keyboard.
//!
//! `&mut`-free, `BuilderState`-free — both apps call it from their dialog router.

use egui::text_edit::TextEditState;
use egui::{Area, Color32, Context, Id, Key, LayerId, Order, Pos2, Response, Sense, Ui};

use crate::design;

/// Paint a fading translucent backdrop for a modal and return the eased entrance
/// factor `t` in `[0,1]`.
///
/// Call **every frame** from the dialog router, passing whether a modal is
/// currently open. While `open`, the scrim sits in [`Order::Middle`] — above the
/// [`Order::Background`] panels it dims, and below the modal window, **which the
/// caller MUST place in [`Order::Foreground`]** (`Window::new(..).order(Order::Foreground)`).
/// egui's default `Window` order is also `Order::Middle`, and any newly-shown or
/// clicked `Area` auto-bubbles to the top of its order tier, so a `Middle` window
/// loses the z-fight to this scrim and ends up buried under an (invisible, during
/// fade-in) backdrop; `Foreground` is immune because the order enum is the primary
/// z-sort key. The scrim swallows pointer input so the page is
/// inert, and `t` ramps 0→1; when the modal closes it ramps back to 0 and fades
/// out, so the next open animates afresh. Drive the dialog's content opacity with
/// the returned `t` — `ui.set_opacity(t)` at the top of the `Window::show`
/// closure — for a fade-in entrance.
///
/// egui 0.29 has no blur, so this is a flat low-alpha black wash: restrained, not
/// a full black-out.
pub fn scrim(ctx: &Context, open: bool) -> f32 {
    let t = design::ease_in_out_cubic(ctx.animate_bool_with_time(
        Id::new("gui_core_modal_scrim"),
        open,
        design::MOTION_SLOW,
    ));
    if t <= 0.004 {
        return 0.0;
    }
    let alpha = (150.0 * t) as u8;
    Area::new(scrim_layer().id)
        .order(scrim_layer().order)
        // Capture clicks only while genuinely open, so a brief fade-out doesn't
        // swallow the click that follows closing the dialog.
        .interactable(open)
        .fixed_pos(Pos2::ZERO)
        .show(ctx, |ui| {
            let screen = ctx.screen_rect();
            ui.painter()
                .rect_filled(screen, 0.0, Color32::from_black_alpha(alpha));
            if open {
                let _ = ui.allocate_rect(screen, Sense::click());
            }
        });
    t
}

/// It holds something to click on while a window is open.
pub(crate) fn scrim_layer() -> LayerId {
    LayerId::new(Order::Middle, Id::new("gui_core_modal_scrim_area"))
}

/// The keyboard of a window with buttons: the cursor starts in the first field,
/// Enter presses the button that the window is there for, Escape the one that
/// closes it. Leave [`Keys::ok`] out for a button that deletes something.
pub struct Keys {
    opened: bool,
    enter: bool,
    escape: bool,
}

impl Keys {
    /// Call it before the content of the window is drawn.
    pub fn new(ui: &Ui) -> Self {
        // Neither the key that opened this window nor one that closes a list in it is meant for
        // its buttons.
        let (opened, list) = ui.memory(|m| {
            let seen = m.areas().visible_last_frame(&ui.layer_id());
            (!seen, m.any_popup_open())
        });
        let pressed = |key| !opened && !list && ui.input(|i| i.key_pressed(key));
        Self {
            opened,
            enter: pressed(Key::Enter),
            escape: pressed(Key::Escape),
        }
    }

    pub fn first_field(&self, field: &Response) {
        if self.opened {
            // Otherwise the cursor stands where it was when the window was last open.
            TextEditState::default().store(&field.ctx, field.id);
            field.request_focus();
        }
    }

    pub fn ok(&self, button: &Response) -> bool {
        // While another button has the focus, Enter presses that one.
        let free = button.ctx.memory(|m| m.focused().is_none());
        button.clicked() || (self.enter && free && button.enabled())
    }

    pub fn cancel(&self, button: &Response) -> bool {
        button.clicked() || self.escape
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, RawInput};

    /// A window with a field, a list and two buttons, drawn once per call. The
    /// answer is what the keys did: 'o' for OK, 'c' for Cancel.
    struct Asking {
        ctx: Context,
        text: String,
        cancel: Option<Id>,
    }

    impl Asking {
        fn press(&mut self, keys: &[Key]) -> String {
            let event = |&key| Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            };
            self.frame(keys.iter().map(event).collect())
        }

        fn frame(&mut self, events: Vec<Event>) -> String {
            let input = RawInput {
                events,
                ..Default::default()
            };
            let mut did = String::new();
            let _ = self.ctx.clone().run(input, |ctx| {
                egui::Window::new("Name").show(ctx, |ui| {
                    let keys = Keys::new(ui);
                    keys.first_field(&ui.text_edit_singleline(&mut self.text));
                    egui::ComboBox::from_id_salt("list").show_ui(ui, |ui| ui.label("one"));
                    if keys.ok(&ui.button("OK")) {
                        did.push('o');
                    }
                    let cancel = ui.button("Cancel");
                    self.cancel = Some(cancel.id);
                    if keys.cancel(&cancel) {
                        did.push('c');
                    }
                });
            });
            did
        }
    }

    #[test]
    fn enter_confirms_and_escape_cancels_but_only_in_this_window() {
        let mut window = Asking {
            ctx: Context::default(),
            text: "Name".into(),
            cancel: None,
        };
        // This Enter opened the window.
        assert_eq!(window.press(&[Key::Enter]), "");
        // The cursor is in the field, behind its text.
        assert_eq!(window.frame(vec![Event::Text("s".into())]), "");
        assert_eq!(window.text, "Names");
        assert_eq!(window.press(&[Key::Enter]), "o");
        assert_eq!(window.press(&[Key::Escape]), "c");

        // Enter on Cancel is no OK.
        let cancel = window.cancel.unwrap();
        window.ctx.memory_mut(|m| m.request_focus(cancel));
        assert_eq!(window.press(&[Key::Enter]), "c");

        // Escape closes an open list first, then the window.
        window.ctx.memory_mut(|m| {
            m.surrender_focus(cancel);
            m.open_popup(Id::new("any list"));
        });
        assert_eq!(window.press(&[Key::Escape]), "");
        window.ctx.memory_mut(egui::Memory::close_popup);
        assert_eq!(window.press(&[Key::Escape]), "c");
    }
}

//! Global keyboard shortcuts for the builder (§U2 + §LINK3).
//!
//! Call [`handle`] once per frame from the top-level builder loop. It consumes
//! the matching key combos so other widgets do not see them:
//!
//! * `Ctrl-Z` / `Cmd-Z` → [`BuilderState::undo`]
//! * `Ctrl-Y` / `Cmd-Y` → [`BuilderState::redo`]
//! * `Ctrl-Shift-Z` / `Cmd-Shift-Z` → [`BuilderState::redo`] (mac-style alias)
//!   (a text field with the cursor keeps these three for its own text)
//! * `Alt-←` → [`BuilderState::nav_back`] (§LINK3)
//! * `Alt-→` → [`BuilderState::nav_forward`] (§LINK3)
//! * `Ctrl-K` / `Cmd-K` → toggle the §41 (N5) command palette
//!   ([`crate::builder::ModalKind::CommandPalette`])
//! * `Ctrl-S` / `Cmd-S` → [`save_everything`]
//!
//! Errors from `undo` / `redo` are surfaced via [`crate::builder::ModalKind::Message`]
//! so the user sees the failure instead of it being silently dropped.

use egui::{Event, Key, Modifiers};

use super::is_writing;
use super::map::prompt_is_open;
use super::save_project::save_everything;
use crate::builder::{BuilderState, ModalKind};

/// What has to wait until every field has stored its text.
pub type Later = fn(&mut BuilderState);

/// Leaves a save and a change of the tab to the caller.
#[must_use]
pub fn handle(ctx: &egui::Context, state: &mut BuilderState) -> Option<Later> {
    let ctrl = Modifiers::COMMAND;
    let writing = is_writing(ctx);
    let [undo, redo, redo_shift, nav_back, nav_forward, palette, save] = [
        (ctrl, Key::Z),
        (ctrl, Key::Y),
        (ctrl | Modifiers::SHIFT, Key::Z),
        (Modifiers::ALT, Key::ArrowLeft),
        (Modifiers::ALT, Key::ArrowRight),
        (ctrl, Key::K),
        (ctrl, Key::S),
    ]
    .map(|(modifiers, key)| {
        !(writing && matches!(key, Key::Z | Key::Y)) && consume(ctx, modifiers, key)
    });
    let asking = prompt_is_open(ctx);
    // §41 (N5): Ctrl-K toggles the command palette. Opening only when no other
    // modal is in the way; re-pressing while it is open closes it. Both writes
    // are transient UI state (the palette never lands in `sector.json`), so they
    // bypass the command bus per the §R4 carve-out.
    if palette {
        match &state.feedback.modal {
            Some(ModalKind::CommandPalette { .. }) => state.feedback.modal = None,
            None if !asking => {
                state.feedback.modal = Some(ModalKind::CommandPalette {
                    query: String::new(),
                    selected: 0,
                });
            }
            // Some other window owns the screen — leave it be.
            _ => {}
        }
    }
    // Nothing changes behind an open window or in the middle of a drag.
    let dragging = ctx.input(|i| i.pointer.any_down());
    if state.feedback.modal.is_some() || asking || dragging {
        return None;
    }
    if undo {
        if let Err(e) = state.undo() {
            state.feedback.modal = Some(ModalKind::Message(format!("undo failed: {e}")));
        }
    }
    if redo || redo_shift {
        if let Err(e) = state.redo() {
            state.feedback.modal = Some(ModalKind::Message(format!("redo failed: {e}")));
        }
    }
    if save {
        Some(save_everything)
    } else if nav_back {
        Some(BuilderState::nav_back)
    } else if nav_forward {
        Some(BuilderState::nav_forward)
    } else {
        None
    }
}

/// Takes the key out of the input when it was pressed with exactly these modifiers:
/// Ctrl+Shift+S is "save as" elsewhere, and AltGr, which Windows reports as Ctrl+Alt,
/// writes letters.
fn consume(ctx: &egui::Context, modifiers: Modifiers, wanted: Key) -> bool {
    let is_it = |e: &Event| {
        matches!(e, Event::Key { key, pressed: true, modifiers: held, .. }
            if *key == wanted && held.matches_exact(modifiers))
    };
    ctx.input_mut(|i| {
        let before = i.events.len();
        i.events.retain(|e| !is_it(e));
        i.events.len() < before
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::BuilderCommand;
    use sectorforge::sector_model::HexCoord;

    fn one_system() -> BuilderState {
        let mut state = BuilderState::new_blank("t", "T", "s", 8, 8);
        state
            .run(BuilderCommand::AddSystem {
                coord: HexCoord { q: 0, r: 0 },
                name: "One".into(),
                result_id: None,
            })
            .unwrap();
        state
    }

    /// Returns how many systems there are afterwards.
    fn press_z(state: &mut BuilderState, modifiers: egui::Modifiers) -> usize {
        let key = egui::Event::Key {
            key: egui::Key::Z,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        let input = egui::RawInput {
            events: vec![key],
            modifiers,
            ..Default::default()
        };
        let _ = egui::Context::default().run(input, |ctx| {
            let _ = handle(ctx, state);
        });
        state.sector.systems.len()
    }

    #[test]
    fn an_extra_shift_turns_undo_into_redo() {
        let mut state = one_system();
        assert_eq!(press_z(&mut state, egui::Modifiers::COMMAND), 0);
        let with_shift = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
        assert_eq!(press_z(&mut state, with_shift), 1);
        // AltGr+Z writes a letter in Polish.
        let alt_gr = egui::Modifiers::COMMAND | egui::Modifiers::ALT;
        assert_eq!(press_z(&mut state, alt_gr), 1);
    }

    #[test]
    fn an_open_popup_keeps_undo_away() {
        let mut state = one_system();
        state.feedback.modal = Some(ModalKind::CommitIterative);
        assert_eq!(press_z(&mut state, egui::Modifiers::COMMAND), 1);
        state.feedback.modal = None;
        assert_eq!(press_z(&mut state, egui::Modifiers::COMMAND), 0);
    }
}

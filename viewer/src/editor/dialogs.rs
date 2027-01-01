//! Modal dialogs for the editor. Each dialog reads/mutates state in place,
//! returns a side-effect when confirmed.

use egui::{Context, Key, Modifiers, RichText};

use sectorforge::random_sector::MAX_CUSTOM_DIM;
use sectorforge::sector_model::{GeneratedSector, SystemKind};
use sectorforge_gui_core::modal::{self, Keys};

use super::state::{Dialog, EditorState};
use super::ui_helpers::{combo_str, label, number_field, section, text_field};

const SYSTEM_KINDS: &[SystemKind] = &[
    SystemKind::Star,
    SystemKind::SpecialLocation,
    SystemKind::BlackHole,
    SystemKind::WarpAnomaly,
    SystemKind::SpaceStation,
];

/// Returns the sector that the user opened or created, and the file it came from. Its window stays
/// until that sector is in the editor, because the user can still decide to keep the one before.
pub(crate) fn draw_dialog(
    ctx: &Context,
    state: &mut EditorState,
) -> Option<(GeneratedSector, Option<String>)> {
    let mut opened = None;
    // §BEAUTY §6.7: dim + inert the page behind any open dialog. Called every
    // frame so the scrim animates out on close.
    let open = !matches!(state.dialog, Dialog::None);
    let _ = modal::scrim(ctx, open);
    let dialog = std::mem::replace(&mut state.dialog, Dialog::None);
    match dialog {
        Dialog::None => {}
        Dialog::Message(msg) => {
            let mut open = true;
            let mut ok = false;
            egui::Window::new(RichText::new("INFO"))
                // Foreground: sit above the Order::Middle scrim — see modal::scrim.
                .order(egui::Order::Foreground)
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    let keys = Keys::new(ui);
                    label(ui, &msg);
                    let button = ui.button(RichText::new("OK"));
                    ok = keys.ok(&button) || keys.cancel(&button);
                });
            if open && !ok {
                state.dialog = Dialog::Message(msg);
            }
        }
        Dialog::OpenProject {
            mut projects,
            mut selected,
        } => {
            let mut load: Option<String> = None;
            let mut cancel = false;
            egui::Window::new(RichText::new("OPEN PROJECT"))
                // Foreground: sit above the Order::Middle scrim — see modal::scrim.
                .order(egui::Order::Foreground)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    let keys = Keys::new(ui);
                    if projects.is_empty() {
                        label(ui, "no projects with out/sector.json under examples/");
                    } else {
                        section(ui, "PROJECT");
                        let current = selected.clone().unwrap_or_default();
                        let mut current_s = current;
                        let opts: Vec<&str> = projects.iter().map(|s| s.as_str()).collect();
                        if combo_str(ui, "open_project_combo", &mut current_s, &opts) {
                            selected = Some(current_s);
                        }
                    }
                    ui.horizontal(|ui| {
                        if keys.ok(&ui.add_enabled(
                            selected.is_some(),
                            egui::Button::new(RichText::new("LOAD")),
                        )) {
                            load = selected.clone();
                        }
                        if ui.button(RichText::new("REFRESH")).clicked() {
                            projects = super::file_ops::list_projects();
                        }
                        cancel = keys.cancel(&ui.button(RichText::new("CANCEL")));
                    });
                });
            if let Some(name) = load {
                match super::file_ops::load_project_sector(&name) {
                    Ok((sec, path)) => opened = Some((sec, Some(path))),
                    Err(e) => state.dialog = Dialog::Message(e.to_string()),
                }
            }
            if !cancel && matches!(state.dialog, Dialog::None) {
                state.dialog = Dialog::OpenProject { projects, selected };
            }
        }
        Dialog::NewSector {
            mut name,
            mut title,
            mut seed,
            mut width,
            mut height,
        } => {
            let mut create = false;
            let mut cancel = false;
            egui::Window::new(RichText::new("NEW SECTOR"))
                // Foreground: sit above the Order::Middle scrim — see modal::scrim.
                .order(egui::Order::Foreground)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    let keys = Keys::new(ui);
                    section(ui, "ID (folder name)");
                    keys.first_field(&text_field(ui, &mut name, "my-sector"));
                    section(ui, "TITLE");
                    text_field(ui, &mut title, "My Sector");
                    section(ui, "SEED");
                    text_field(ui, &mut seed, "seed");

                    ui.add_space(8.0);

                    ui.horizontal(|ui| {
                        label(ui, "WIDTH");
                        let width_changed = number_field(ui, &mut width, 1..=MAX_CUSTOM_DIM);
                        label(ui, "HEIGHT");
                        let height_changed = number_field(ui, &mut height, 1..=MAX_CUSTOM_DIM);

                        // Geometry invariant: sectors must be square. Mirror
                        // width <-> height unconditionally so the viewer cannot
                        // construct a non-square sector.
                        if width_changed {
                            height = width;
                        } else if height_changed {
                            width = height;
                        }
                    });

                    ui.horizontal(|ui| {
                        create = keys.ok(&ui.add_enabled(
                            !name.trim().is_empty(),
                            egui::Button::new(RichText::new("CREATE")),
                        ));
                        cancel = keys.cancel(&ui.button(RichText::new("CANCEL")));
                    });
                });
            if create {
                let display_title = if title.trim().is_empty() {
                    &name
                } else {
                    &title
                };
                let sector = sectorforge::sector_model::empty_sector(
                    name.trim(),
                    display_title.trim(),
                    seed.trim(),
                    width,
                    height,
                );
                opened = Some((sector, None));
            }
            if !cancel {
                state.dialog = Dialog::NewSector {
                    name,
                    title,
                    seed,
                    width,
                    height,
                };
            }
        }
        Dialog::SaveAs { mut name, error } => {
            let mut save = false;
            let mut cancel = false;
            egui::Window::new(RichText::new("SAVE AS"))
                // Foreground: sit above the Order::Middle scrim — see modal::scrim.
                .order(egui::Order::Foreground)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    let keys = Keys::new(ui);
                    section(ui, "PROJECT NAME");
                    keys.first_field(&text_field(ui, &mut name, "my-sector"));
                    label(ui, "→ examples/<name>/out/sector.json");
                    if let Some(e) = error.as_ref() {
                        ui.colored_label(crate::palette::danger(), e);
                    }
                    ui.horizontal(|ui| {
                        save = keys.ok(&ui.add_enabled(
                            !name.trim().is_empty(),
                            egui::Button::new(RichText::new("SAVE")),
                        ));
                        cancel = keys.cancel(&ui.button(RichText::new("CANCEL")));
                    });
                });
            if save {
                if let Some(mut renamed) = state.sector.clone() {
                    refresh_manifest_counts(&mut renamed, name.trim());
                    match super::file_ops::save_project_sector(name.trim(), &renamed, state) {
                        Ok(None) => state.dialog = Dialog::SaveAs { name, error: None },
                        Ok(Some(path)) => {
                            state.sector = Some(renamed);
                            state.file_time = super::file_ops::file_time(&path);
                            state.loaded_from = Some(path);
                            state.mark_dirty(); // so that the other views show the new name
                            state.dirty = false;
                            state.dialog = Dialog::Message(format!("saved {}", name.trim()));
                        }
                        Err(e) => {
                            state.dialog = Dialog::SaveAs {
                                name: name.to_string(),
                                error: Some(e.to_string()),
                            };
                        }
                    }
                } else {
                    state.dialog = Dialog::Message("no sector to save".into());
                }
            } else if !cancel {
                state.dialog = Dialog::SaveAs { name, error };
            }
        }
        Dialog::PlaceSystem {
            coord,
            mut name,
            mut kind,
            mut has_star,
        } => {
            let mut create = false;
            let mut cancel = false;
            egui::Window::new(RichText::new("ADD SYSTEM"))
                // Foreground: sit above the Order::Middle scrim — see modal::scrim.
                .order(egui::Order::Foreground)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    let keys = Keys::new(ui);
                    label(ui, &format!("AT Q{:+} R{:+}", coord.q, coord.r));
                    section(ui, "NAME");
                    keys.first_field(&text_field(ui, &mut name, "system name"));

                    ui.add_space(6.0);
                    ui.checkbox(&mut has_star, "HAS STAR");

                    section(ui, "KIND");
                    let mut kind_opt = Some(kind);
                    let kind_changed = crate::widgets::enum_combo(
                        ui,
                        "place_sys_kind",
                        &mut kind_opt,
                        SYSTEM_KINDS,
                        |k| format!("{k:?}"),
                        |_| None,
                        None,
                    );
                    if kind_changed {
                        if let Some(v) = kind_opt {
                            kind = v;
                        }
                        if kind == SystemKind::Star {
                            has_star = true;
                        }
                    }

                    ui.horizontal(|ui| {
                        create = keys.ok(&ui.add_enabled(
                            !name.trim().is_empty(),
                            egui::Button::new(RichText::new("CREATE")),
                        ));
                        cancel = keys.cancel(&ui.button(RichText::new("CANCEL")));
                    });
                });
            if create {
                let star = if has_star {
                    Some(sectorforge::sector_model::GeneratedStar {
                        colour_code: "A".into(),
                        colour_name: "white".into(),
                        spectral_type: Some("A".into()),
                        source_row_index: None,
                    })
                } else {
                    None
                };
                // F11: index/id assignment + insert lives once in the shared
                // `add_system_full`, which also carries the chosen kind + star.
                let new_id = state
                    .sector
                    .as_mut()
                    .and_then(|sec| sec.add_system_full(coord, name.trim(), kind, star).ok());
                if let Some(id) = new_id {
                    state.mark_dirty();
                    state.selection = super::state::Selection::System(id);
                }
            } else if !cancel {
                state.dialog = Dialog::PlaceSystem {
                    coord,
                    name,
                    kind,
                    has_star,
                };
            }
        }
    }
    if open {
        // The windows of NEW and EXPORT PNG can be open below this one.
        ctx.input_mut(|i| {
            i.consume_key(Modifiers::NONE, Key::Enter);
            i.consume_key(Modifiers::NONE, Key::Escape);
        });
    }
    opened
}

fn refresh_manifest_counts(sector: &mut sectorforge::sector_model::GeneratedSector, name: &str) {
    sector.id = name.into();
    sector.manifest.project_id = name.into();
    sector.manifest.system_count = sector.systems.len();
    sector.manifest.world_count = sector.systems.iter().map(|s| s.worlds.len()).sum();
    sector.manifest.route_count = sector.routes.len();
}

#[cfg(test)]
mod tests {
    use super::super::ui_helpers::{feed, key, press};
    use super::*;
    use sectorforge::ids::system_id;
    use sectorforge::sector_model::{
        empty_route, empty_sector, empty_system, empty_world, HexCoord, SystemKind,
    };

    /// The editor after `pressed` in the window `dialog`, and whether that gave it a sector to
    /// open. A list in the window can be open.
    fn after(dialog: Dialog, pressed: Key, list: bool) -> (EditorState, bool) {
        let mut state = EditorState::default();
        state.set_sector(empty_sector("old", "Old", "s", 8, 8), None);
        state.dialog = dialog;
        let mut opened = false;
        // A window takes no key in its first picture.
        feed(&[egui::Event::PointerGone, key(pressed)], |ctx| {
            if list {
                ctx.memory_mut(|m| m.open_popup("list".into()));
            }
            opened |= draw_dialog(ctx, &mut state).is_some();
            let left = ctx.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Escape));
            assert!(!left, "a window below this one takes the key too");
        });
        (state, opened)
    }

    #[test]
    fn every_window_takes_enter_and_escape() {
        let info = Dialog::Message("saved".into());
        let open = Dialog::OpenProject {
            projects: vec!["gone".into()],
            selected: Some("gone".into()),
        };
        let new = Dialog::NewSector {
            name: "x".into(),
            title: String::new(),
            seed: String::new(),
            width: 8,
            height: 8,
        };
        let save_as = Dialog::SaveAs {
            name: "a/b".into(),
            error: None,
        };
        let place = Dialog::PlaceSystem {
            coord: HexCoord { q: 0, r: 0 },
            name: "x".into(),
            kind: SystemKind::Star,
            has_star: true,
        };
        for dialog in [&info, &open, &new, &save_as, &place] {
            let closes = |pressed, list| {
                let (state, _) = after(dialog.clone(), pressed, list);
                matches!(state.dialog, Dialog::None)
            };
            assert!(closes(Key::Escape, false), "{dialog:?}");
            assert!(!closes(Key::Escape, true), "{dialog:?}");
            assert!(!closes(Key::A, false), "{dialog:?}");
        }

        let enter = |dialog| after(dialog, Key::Enter, false);
        assert!(matches!(enter(info).0.dialog, Dialog::None));
        assert!(matches!(enter(open).0.dialog, Dialog::Message(_))); // there is no such project
        assert!(enter(new).1);
        let refused = enter(save_as).0.dialog;
        assert!(matches!(refused, Dialog::SaveAs { error: Some(_), .. }));
        assert_eq!(enter(place).0.sector.unwrap().systems.len(), 1);
    }

    #[test]
    fn ok_closes_the_message() {
        let closes = |n| {
            let mut state = EditorState {
                dialog: Dialog::Message("saved".into()),
                ..Default::default()
            };
            press(n, |ctx| {
                draw_dialog(ctx, &mut state);
            });
            matches!(state.dialog, Dialog::None)
        };
        // The button after OK is the cross in the title.
        assert!((1..9).any(|ok| closes(ok) && closes(ok + 1)));
    }

    #[test]
    fn a_refused_name_does_not_rename_the_sector() {
        let refused = (1..9).find_map(|n| {
            let mut state = EditorState::default();
            state.set_sector(empty_sector("old", "Old", "s", 8, 8), None);
            state.dialog = Dialog::SaveAs {
                name: "a/b".into(),
                error: None,
            };
            press(n, |ctx| {
                draw_dialog(ctx, &mut state);
            });
            let refused = matches!(state.dialog, Dialog::SaveAs { error: Some(_), .. });
            state.sector.filter(|_| refused)
        });
        assert_eq!(&*refused.unwrap().id, "old");
    }

    // Gap 221: the SAVE-AS rename rewrites `sector.id` + `manifest.project_id` and
    // recounts systems/worlds/routes from the live vecs. (Distinct from
    // `App::refresh_live_manifest_counts`, which does NOT rewrite the id.)
    #[test]
    fn refresh_manifest_counts_rewrites_id_and_recounts() {
        let mut sector = empty_sector("old-id", "Title", "seed", 8, 8);
        let mut s1 = empty_system(
            system_id(1),
            1,
            "S1".into(),
            HexCoord { q: 0, r: 0 },
            SystemKind::Star,
            None,
        );
        s1.worlds.push(empty_world(1, 1, "W1".into()));
        s1.worlds.push(empty_world(1, 2, "W2".into()));
        sector.systems.push(s1);
        sector.systems.push(empty_system(
            system_id(2),
            2,
            "S2".into(),
            HexCoord { q: 1, r: 0 },
            SystemKind::Star,
            None,
        ));
        sector.routes.push(empty_route(system_id(1), system_id(2)));

        refresh_manifest_counts(&mut sector, "renamed-project");

        assert_eq!(&*sector.id, "renamed-project");
        assert_eq!(&*sector.manifest.project_id, "renamed-project");
        assert_eq!(sector.manifest.system_count, 2);
        assert_eq!(sector.manifest.world_count, 2); // 2 on s1, 0 on s2
        assert_eq!(sector.manifest.route_count, 1);
    }

    // Empty sector → all counts zero, id still rewritten.
    #[test]
    fn refresh_manifest_counts_on_empty_sector() {
        let mut sector = empty_sector("x", "X", "s", 8, 8);
        refresh_manifest_counts(&mut sector, "fresh");
        assert_eq!(&*sector.id, "fresh");
        assert_eq!(&*sector.manifest.project_id, "fresh");
        assert_eq!(sector.manifest.system_count, 0);
        assert_eq!(sector.manifest.world_count, 0);
        assert_eq!(sector.manifest.route_count, 0);
    }
}

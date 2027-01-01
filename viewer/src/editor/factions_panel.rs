//! Factions list editor. Edit id, name, kind, disposition; assign systems and
//! worlds for each faction. Includes filter / sort / pin controls (§14) and a
//! visual style chip (§8) so faction colour + glyph match the sector map.

use std::collections::BTreeSet;

use egui::{Key, RichText, Ui};

use sectorforge::sector_model::empty_faction;

use super::state::{may_delete, EditorState, FactionSort};
use super::ui_helpers::{
    combo_kv_id, combo_str_id, dim, field_height, label, rows_in_view, section, text_field,
};
use crate::palette::{draw_faction_chip, faction_style};
use sectorforge::ids::FactionId;

pub(crate) fn show_factions(ui: &mut Ui, state: &mut EditorState) {
    let Some(sector) = state.sector.as_mut() else {
        dim(ui, "no sector loaded");
        return;
    };

    section(ui, &format!("FACTIONS ({})", sector.factions.len()));

    // ── Filter / sort row (§14) ────────────────────────────────────────────
    let kinds: BTreeSet<String> = sector.factions.iter().map(|f| f.kind.to_string()).collect();
    let dispositions: BTreeSet<String> = sector
        .factions
        .iter()
        .map(|f| f.disposition.to_string())
        .collect();
    let line = field_height(ui);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().interact_size.y = line;
        // A label that wraps like text leaves no gap between the lines.
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        label(ui, "KIND");
        filter_combo(
            ui,
            "fac_filter_kind",
            &mut state.faction_filter_kind,
            kinds.iter(),
        );
        label(ui, "DISP");
        filter_combo(
            ui,
            "fac_filter_disp",
            &mut state.faction_filter_disposition,
            dispositions.iter(),
        );
        label(ui, "SORT");
        crate::ui_kit::combo("fac_sort", RichText::new(state.faction_sort.label())).show_ui(
            ui,
            |ui| {
                for s in FactionSort::ALL {
                    if ui
                        .selectable_label(state.faction_sort == s, RichText::new(s.label()))
                        .clicked()
                    {
                        state.faction_sort = s;
                    }
                }
            },
        );
        if (state.faction_filter_kind.is_some()
            || state.faction_filter_disposition.is_some()
            || state.faction_sort != FactionSort::default())
            && ui.small_button(RichText::new("clear")).clicked()
        {
            state.faction_filter_kind = None;
            state.faction_filter_disposition = None;
            state.faction_sort = FactionSort::default();
        }
    });
    if !state.faction_pinned.is_empty() {
        dim(
            ui,
            &format!("{} pinned (shown first)", state.faction_pinned.len()),
        );
    }
    ui.separator();

    let system_kv: Vec<(&str, &str)> = sector
        .systems
        .iter()
        .map(|s| (s.id.as_str(), &*s.name))
        .collect();
    let worlds = sector.systems.iter().flat_map(|s| &s.worlds);
    let world_refs: Vec<&str> = worlds.map(|w| w.id.as_str()).collect();

    // Build visible-index list. Filter by kind/disposition, then sort with
    // pinned ids floated to the top regardless of secondary sort.
    let mut visible: Vec<usize> = (0..sector.factions.len())
        .filter(|&i| {
            let f = &sector.factions[i];
            state
                .faction_filter_kind
                .as_deref()
                .is_none_or(|k| f.kind.as_slug() == k)
                && state
                    .faction_filter_disposition
                    .as_deref()
                    .is_none_or(|d| f.disposition.as_ref() == d)
        })
        .collect();
    let pinned = &state.faction_pinned;
    let sort_mode = state.faction_sort;
    visible.sort_by(|&a, &b| {
        let fa = &sector.factions[a];
        let fb = &sector.factions[b];
        let pa = pinned.contains(&fa.id);
        let pb = pinned.contains(&fb.id);
        // Pinned first; both pinned or both unpinned fall through.
        match (pa, pb) {
            (true, false) => return std::cmp::Ordering::Less,
            (false, true) => return std::cmp::Ordering::Greater,
            _ => {}
        }
        match sort_mode {
            FactionSort::PowerDesc => fb
                .power
                .total_projection()
                .total_cmp(&fa.power.total_projection()),
            FactionSort::PowerAsc => fa
                .power
                .total_projection()
                .total_cmp(&fb.power.total_projection()),
            FactionSort::NameAsc => fa.name.cmp(&fb.name),
        }
    });

    // What is typed or clicked goes to a place in the list, so a new name or kind moves its
    // faction only when the keyboard and the mouse are at rest.
    let order = ui.id().with("order");
    let busy = ui.memory(|m| m.focused().is_some())
        || ui.input(|i| i.pointer.any_down() || i.pointer.any_released());
    let asked = egui::Id::new((
        sort_mode.label(),
        &state.faction_filter_kind,
        &state.faction_filter_disposition,
        pinned.len(),
        sector.factions.len(),
    ));
    match ui.data(|d| d.get_temp::<(egui::Id, Vec<usize>)>(order)) {
        Some((before, list)) if busy && before == asked => visible = list,
        _ => ui.data_mut(|d| d.insert_temp(order, (asked, visible.clone()))),
    }

    if visible.is_empty() && !sector.factions.is_empty() {
        dim(ui, "(no factions match current filters)");
    }

    let mut dirty = false;
    let mut new_id = None;
    let mut remove: Option<usize> = None;
    let mut toggle_pin: Option<FactionId> = None;

    // Walk in display order. We need the real index `i` to call `iter_mut`
    // safely, so split the borrow per-entry instead of using a `for` loop
    // over `factions.iter_mut()`.
    for &i in &visible {
        let fac = &mut sector.factions[i];
        let style = faction_style(fac.kind.as_slug(), &fac.id, &fac.disposition);
        let pinned_now = pinned.contains(&fac.id);

        // Header row: chip + name + power + pin + delete.
        ui.horizontal(|ui| {
            draw_faction_chip(ui, style);
            ui.label(RichText::new(fac.name.to_uppercase()).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button(RichText::new("x"))
                    .on_hover_text("delete faction")
                    .clicked()
                {
                    remove = Some(i);
                }
                let pin_glyph = if pinned_now { "★" } else { "☆" };
                if ui
                    .small_button(RichText::new(pin_glyph))
                    .on_hover_text("pin to top")
                    .clicked()
                {
                    toggle_pin = Some(fac.id.clone());
                }
                ui.label(
                    RichText::new(format!("pwr {:.0}", fac.power.total_projection()))
                        .color(crate::palette::chrome_text_dim()),
                );
            });
        });

        ui.horizontal(|ui| {
            label(ui, "ID");
            // Only when the field is left, because half an id can be that of another faction.
            let typed = ui.id().with(("faction_id", i));
            let id = ui.data_mut(|d| d.remove_temp::<String>(typed));
            let mut id = id.unwrap_or_else(|| fac.id.to_string());
            let field = text_field(ui, &mut id, "faction_id");
            let pressed = |key| ui.input(|i| i.key_pressed(key));
            let save = pressed(Key::S) && ui.input(|i| i.modifiers.command);
            let left = field.lost_focus() && !pressed(Key::Escape);
            if (left || save) && id.trim() != &*fac.id {
                new_id = Some((i, FactionId::from(id.trim())));
            } else if field.has_focus() {
                ui.data_mut(|d| d.insert_temp(typed, id));
            }
        });
        ui.horizontal(|ui| {
            label(ui, "NAME");
            let mut name = fac.name.to_string();
            if text_field(ui, &mut name, "name").changed() {
                fac.name = name.into();
                dirty = true;
            }
        });
        ui.horizontal(|ui| {
            label(ui, "KIND");
            let mut kind = fac.kind.to_string();
            if text_field(ui, &mut kind, "imperial / xenos / chaos…").changed() {
                fac.kind = kind.into();
                dirty = true;
            }
        });
        ui.horizontal(|ui| {
            label(ui, "DISPOSITION");
            let mut disposition = fac.disposition.to_string();
            if text_field(ui, &mut disposition, "neutral / hostile…").changed() {
                fac.disposition = disposition.into();
                dirty = true;
            }
        });

        ui.label(RichText::new(format!(
            "SYSTEMS ({})",
            fac.system_presence.len()
        )));
        let mut remove_sys: Option<usize> = None;
        let systems = &mut fac.system_presence;
        rows_in_view(ui, ("systems", i), line, systems.len(), |ui, j| {
            ui.horizontal(|ui| {
                if combo_kv_id(ui, &format!("f_{i}_sys_{j}"), &mut systems[j], &system_kv) {
                    dirty = true;
                }
                if ui.small_button(RichText::new("x")).clicked() {
                    remove_sys = Some(j);
                }
            });
        });
        if let Some(j) = remove_sys {
            fac.system_presence.remove(j);
            dirty = true;
        }
        if !system_kv.is_empty() && ui.button(RichText::new("+ ADD SYSTEM")).clicked() {
            fac.system_presence.push(system_kv[0].0.into());
            dirty = true;
        }

        ui.label(RichText::new(format!(
            "WORLDS ({})",
            fac.world_presence.len()
        )));
        let mut remove_w: Option<usize> = None;
        let worlds = &mut fac.world_presence;
        rows_in_view(ui, ("worlds", i), line, worlds.len(), |ui, j| {
            ui.horizontal(|ui| {
                if combo_str_id(ui, &format!("f_{i}_w_{j}"), &mut worlds[j], &world_refs) {
                    dirty = true;
                }
                if ui.small_button(RichText::new("x")).clicked() {
                    remove_w = Some(j);
                }
            });
        });
        if let Some(j) = remove_w {
            fac.world_presence.remove(j);
            dirty = true;
        }
        if !world_refs.is_empty() && ui.button(RichText::new("+ ADD WORLD")).clicked() {
            fac.world_presence.push(world_refs[0].into());
            dirty = true;
        }
        ui.separator();
    }

    let renamed = new_id.map(|(i, id)| {
        let old = sector.factions[i].id.clone();
        sector.set_faction_id(i, id.clone())?;
        if state.faction_pinned.remove(&old) {
            state.faction_pinned.insert(id);
        }
        Ok(())
    });
    if let Some(i) = remove {
        let (id, name) = (sector.factions[i].id.clone(), &sector.factions[i].name);
        let what = format!("the faction {name} with its presence, claims and relations");
        if may_delete(state.confirm, &what) {
            let _ = sector.remove_faction(i); // `i` is a live index
            state.faction_pinned.remove(&id);
            dirty = true;
        }
    }
    if let Some(id) = toggle_pin {
        if state.faction_pinned.contains(&id) {
            state.faction_pinned.remove(&id);
        } else {
            state.faction_pinned.insert(id);
        }
    }

    if ui.button(RichText::new("+ ADD FACTION")).clicked() {
        let id = (sector.factions.len() + 1..)
            .map(|n| FactionId::new(format!("faction_{n}")))
            .find(|id| sector.factions.iter().all(|f| f.id != *id));
        sector.factions.extend(id.as_ref().map(empty_faction));
        dirty = true;
    }

    if dirty {
        state.mark_dirty();
    }
    if let Some(renamed) = renamed {
        state.finish(renamed);
    }
}

fn filter_combo<'a, I: IntoIterator<Item = &'a String>>(
    ui: &mut Ui,
    id: &str,
    value: &mut Option<String>,
    options: I,
) {
    let label = value.as_deref().unwrap_or("(any)").to_string();
    crate::ui_kit::combo(id, RichText::new(label)).show_ui(ui, |ui| {
        if ui
            .selectable_label(value.is_none(), RichText::new("(any)"))
            .clicked()
        {
            *value = None;
        }
        for opt in options {
            let sel = value.as_deref() == Some(opt.as_str());
            if ui.selectable_label(sel, RichText::new(opt)).clicked() {
                *value = Some(opt.clone());
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::state::Dialog;
    use crate::editor::ui_helpers::{feed, key};
    use egui::{Event, Modifiers};

    #[test]
    fn a_new_faction_gets_an_id_of_its_own() {
        let mut sector = sectorforge::sector_model::empty_sector("t", "T", "s", 8, 8);
        sector.factions = vec![empty_faction(&"faction_2".into())]; // faction_1 was deleted
        let mut state = EditorState::default();
        state.set_sector(sector, None);
        // Three filters and six fields come before "+ ADD FACTION".
        crate::editor::press(10, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| show_factions(ui, &mut state));
        });
        let ids = state.sector.unwrap().factions;
        assert_eq!(ids.len(), 2);
        assert_ne!(ids[0].id, ids[1].id);
    }

    #[test]
    fn a_new_id_counts_when_the_field_is_left() {
        let after = |keys: &[Event]| {
            let mut sector = sectorforge::sector_model::empty_sector("t", "T", "s", 8, 8);
            sector.factions = ["ork", "or"].map(|id| empty_faction(&id.into())).to_vec();
            let mut state = EditorState::default();
            state.set_sector(sector, None);
            state.faction_pinned.insert("ork".into());
            // The filters, "x" and the star come before the id.
            let keys = [&vec![key(Key::Tab); 6], keys].concat();
            feed(&keys, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| show_factions(ui, &mut state));
            });
            let ids = state.sector.unwrap().factions;
            let ids = ids.iter().map(|f| f.id.to_string()).collect::<Vec<_>>();
            let pinned = state.faction_pinned.first().unwrap().to_string();
            (ids, pinned, matches!(state.dialog, Dialog::Message(_)))
        };
        let is = |ids: [&str; 2], message| (ids.map(String::from).to_vec(), ids[0].into(), message);
        let (s, tab) = (Event::Text("s".into()), key(Key::Tab));
        assert_eq!(after(std::slice::from_ref(&s)), is(["ork", "or"], false));
        assert_eq!(after(&[s.clone(), tab.clone()]), is(["orks", "or"], false));
        let save = Event::Key {
            key: Key::S,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        };
        assert_eq!(after(&[s.clone(), save]), is(["orks", "or"], false));
        assert_eq!(after(&[s, key(Key::Escape)]), is(["ork", "or"], false));
        assert_eq!(after(&[key(Key::Backspace), tab]), is(["ork", "or"], true));
    }

    /// Each letter can change the order of the list, or take the faction out of the filter.
    #[test]
    fn the_keyboard_stays_in_its_faction() {
        let mut sector = sectorforge::sector_model::empty_sector("t", "T", "s", 8, 8);
        sector.factions = ["a", "ab"].map(|id| empty_faction(&id.into())).to_vec();
        let coord = sectorforge::sector_model::HexCoord { q: 0, r: 0 };
        sector.add_system(coord, "S").unwrap();
        let mut state = EditorState::default();
        state.set_sector(sector, None);
        state.faction_sort = FactionSort::NameAsc;
        state.faction_filter_kind = Some("imperial".into());
        // The filters, "clear", "x", the star and the id come before the name.
        let mut keys = vec![key(Key::Tab); 8];
        keys.extend(["c", "d"].map(|t| Event::Text(t.into())));
        keys.push(key(Key::Tab));
        keys.extend(["x", "y"].map(|t| Event::Text(t.into())));
        // After the kind comes the disposition, and then "+ ADD SYSTEM".
        keys.extend([Key::Tab, Key::Tab, Key::Space].map(key));
        feed(&keys, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| show_factions(ui, &mut state));
        });
        let all = state.sector.unwrap().factions;
        let all = all
            .iter()
            .map(|f| (&*f.name, f.kind.as_slug(), f.system_presence.len()));
        let all: Vec<_> = all.collect();
        assert_eq!(all, [("acd", "imperialxy", 1), ("ab", "imperial", 0)]);
    }

    #[test]
    fn filters_and_fields_fit_into_a_narrow_panel() {
        let mut sector = sectorforge::sector_model::empty_sector("t", "T", "s", 8, 8);
        let mut faction = empty_faction(&"f".into());
        faction.disposition = "opportunistic".into();
        sector.factions = vec![faction];
        let mut state = EditorState::default();
        state.set_sector(sector, None);
        let (texts, _) = crate::editor::draw([300.0, 650.0], |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| show_factions(ui, &mut state));
        });
        let y = |label| crate::editor::find(&texts, label).pos.y;
        assert!(y("opportunistic") > y("SORT"));
        assert!(y("SORT") - y("DISP") > 35.0, "{}", y("SORT") - y("DISP"));
    }
}

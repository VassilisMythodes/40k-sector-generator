//! Inspector panel for the selected system. Edits name/coord/star/worlds.

use egui::{RichText, Ui};

use sectorforge::generation::renew_tags;
use sectorforge::ids::WorldId;
use sectorforge::sector_model::empty_world;

use crate::palette;

use super::enums::{star_colour_name, STAR_COLOUR_CODES};
use super::state::{EditorState, Selection};
use super::ui_helpers::{combo_str, dim, label, number_field, section, text_field};

pub(crate) fn show_system_inspector(ui: &mut Ui, state: &mut EditorState) {
    let Selection::System(id) = state.selection.clone() else {
        return;
    };
    let Some(sector) = state.sector.as_mut() else {
        return;
    };
    let last_hex = sector.width.saturating_sub(1) as i32;
    let Some(sys) = sector.systems.iter_mut().find(|s| s.id == id) else {
        state.selection = Selection::None;
        return;
    };

    let mut dirty = false;
    let mut delete_system = false;
    let mut add_world = false;
    let mut select_world: Option<usize> = None;
    let mut delete_world: Option<WorldId> = None;

    ui.label(
        RichText::new(format!("SYSTEM {}", sys.id.to_uppercase())).color(palette::chrome_text()),
    );

    section(ui, "NAME");
    let mut name = sys.name.to_string();
    if text_field(ui, &mut name, "name").changed() {
        sys.name = name.into();
        dirty = true;
    }

    let mut coord = sys.coord;
    let mut moved = false;
    ui.horizontal(|ui| {
        label(ui, "COORD Q");
        moved |= number_field(ui, &mut coord.q, 0..=last_hex);
        label(ui, "R");
        moved |= number_field(ui, &mut coord.r, 0..=last_hex);
    });

    ui.add_space(6.0);
    section(ui, "STAR");
    let mut has_star = sys.star.is_some();
    if ui.checkbox(&mut has_star, "HAS STAR").changed() {
        if has_star {
            sys.star = Some(sectorforge::sector_model::GeneratedStar {
                colour_code: "W".into(),
                colour_name: "white".into(),
                spectral_type: Some("W".into()),
                source_row_index: None,
            });
            sys.kind = sectorforge::sector_model::SystemKind::Star;
        } else {
            sys.star = None;
            sys.kind = sectorforge::sector_model::SystemKind::SpecialLocation;
        }
        dirty = true;
    }

    if let Some(star) = &mut sys.star {
        ui.horizontal(|ui| {
            label(ui, "COLOUR");
            let mut star_code = star.colour_code.to_string();
            if combo_str(ui, "sys_star_colour", &mut star_code, STAR_COLOUR_CODES) {
                star.colour_code = star_code.into();
                star.colour_name = star_colour_name(&star.colour_code).into();
                star.spectral_type = Some(star.colour_code.clone());
                dirty = true;
            }
        });
        dim(ui, &format!("({})", star.colour_name));
    } else {
        ui.horizontal(|ui| {
            label(ui, "KIND");
            // I'll skip a combo for Kind for now to keep it simple, but at least show it.
            ui.label(RichText::new(format!("{}", sys.kind).to_uppercase()));
        });
    }

    ui.add_space(6.0);
    section(ui, &format!("WORLDS ({})", sys.worlds.len()));
    for w in &sys.worlds {
        ui.horizontal(|ui| {
            if ui
                .selectable_label(
                    matches!(&state.selection, Selection::World { system_id, world_index }
                        if *system_id == sys.id && *world_index == w.index),
                    RichText::new(format!(
                        "{:>2}  {}  {}",
                        w.orbit,
                        truncate(&w.name, 18),
                        truncate(&w.world.world_type.to_string(), 14)
                    )),
                )
                .clicked()
            {
                select_world = Some(w.index);
            }
            if ui.small_button(RichText::new("x")).clicked() {
                delete_world = Some(w.id.clone());
            }
        });
    }
    if ui.button(RichText::new("+ ADD WORLD")).clicked() {
        add_world = true;
    }

    ui.add_space(8.0);
    ui.separator();
    if ui.button(RichText::new("DELETE SYSTEM")).clicked() {
        delete_system = true;
    }

    // Mutations after the borrow ends.
    let sys_index = sys.index;
    let sys_id = sys.id.clone();
    if add_world {
        let next = sys.worlds.iter().map(|w| w.index).max().unwrap_or(0) + 1;
        let mut w = empty_world(sys_index, next, format!("World {next}"));
        // Two worlds on one orbit would cover each other in the picture.
        let outermost = sys.worlds.iter().map(|w| w.orbit).max().unwrap_or(0);
        w.orbit = outermost.saturating_add(1);
        let old = w.world.clone();
        if let Some(star) = &sys.star {
            w.world.star_colour = star
                .colour_code
                .parse()
                .unwrap_or(sectorforge::worlds::StarColour::White);
        } else {
            w.world.star_colour = sectorforge::worlds::StarColour::White;
        }
        renew_tags(&mut w, &old);
        sys.worlds.push(w);
        dirty = true;
        state.selection = Selection::World {
            system_id: sys_id.clone(),
            world_index: next,
        };
    }
    if moved {
        // Refuses a hex that another system is on. So does the map.
        dirty |= sector.move_system(&sys_id, coord).is_ok();
    }
    if let Some(world_id) = delete_world {
        state.delete_world(&world_id);
    }
    if let Some(idx) = select_world {
        state.selection = Selection::World {
            system_id: sys_id.clone(),
            world_index: idx,
        };
    }
    if delete_system {
        state.delete_system(&sys_id);
    }
    if dirty {
        state.mark_dirty();
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('.');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::ui_helpers::{feed, key, press};
    use super::*;
    use egui::Key;
    use sectorforge::sector_model::{empty_faction, empty_sector, HexCoord, SystemKind};
    use sectorforge::sector_model::{RouteStability, RouteType};

    #[test]
    fn a_typed_coordinate_moves_the_ends_of_the_routes() {
        let mut sector = empty_sector("s", "S", "s", 8, 8);
        let mut add = |q| sector.add_system(HexCoord { q, r: 0 }, "S").unwrap();
        let (system, other, _) = (add(0), add(1), add(3));
        let (kind, stability) = (RouteType::StableWarpLane, RouteStability::Stable);
        sector.add_route(&system, &other, kind, stability).unwrap();
        // Q is the second field. Another system is on 3.
        for (typed, distance) in [("5", 4), ("3", 1)] {
            let mut state = EditorState::default();
            state.set_sector(sector.clone(), None);
            state.selection = Selection::System(system.clone());
            let keys = [
                key(Key::Tab),
                key(Key::Tab),
                egui::Event::Text(typed.into()),
            ];
            feed(&keys, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| show_system_inspector(ui, &mut state));
            });
            let sector = state.sector.unwrap();
            assert_eq!(sector.routes[0].distance, distance, "{typed}");
            assert!(sectorforge::validate_sector(&sector).ok);
        }
    }

    #[test]
    fn a_new_world_has_the_colour_of_its_star_also_as_a_tag() {
        let mut sector = empty_sector("s", "S", "s", 8, 8);
        let system = sector.add_system(HexCoord { q: 0, r: 0 }, "S").unwrap();
        sector.systems[0].star = Some(sectorforge::sector_model::GeneratedStar {
            colour_code: "M".into(),
            colour_name: "red".into(),
            spectral_type: None,
            source_row_index: None,
        });
        sector.add_world_to_system(&system, "Old").unwrap();
        let mut state = EditorState::default();
        state.set_sector(sector, None);
        state.selection = Selection::System(system);
        // The name, two coordinates, two fields of the star and two of the old world come before
        // "+ ADD WORLD".
        press(8, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| show_system_inspector(ui, &mut state));
        });
        let world = &state.sector.as_ref().unwrap().systems[0].worlds[1];
        assert_eq!(world.orbit, 2);
        let tags = world.tags.iter().filter(|t| t.starts_with("star:"));
        assert_eq!(tags.map(|t| &**t).collect::<Vec<_>>(), ["star:red_dwarf"]);
    }

    #[test]
    fn a_deleted_world_leaves_the_factions() {
        let mut sector = empty_sector("s", "S", "s", 8, 8);
        let coord = HexCoord { q: 0, r: 0 };
        let system = sector.add_system_full(coord, "One", SystemKind::Star, None);
        let system = system.unwrap();
        let world = sector.add_world_to_system(&system, "World").unwrap();
        let mut faction = empty_faction(&"f".into());
        faction.world_presence.push(world);
        sector.factions.push(faction);

        let still_named = (1..20).find_map(|n| {
            let mut state = EditorState::default();
            state.set_sector(sector.clone(), None);
            state.selection = Selection::System(system.clone());
            press(n, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| show_system_inspector(ui, &mut state));
            });
            let sector = state.sector.unwrap();
            let deleted = sector.systems.first()?.worlds.is_empty();
            deleted.then(|| sector.factions[0].world_presence.len())
        });

        assert_eq!(still_named, Some(0));
    }

    #[test]
    fn nothing_is_deleted_without_a_yes() {
        let mut sector = empty_sector("s", "S", "s", 8, 8);
        let system = sector.add_system(HexCoord { q: 0, r: 0 }, "One").unwrap();
        sector.add_world_to_system(&system, "World").unwrap();
        let deletes = |confirm| {
            (1..20).any(|n| {
                let mut state = EditorState::default();
                state.set_sector(sector.clone(), None);
                state.selection = Selection::System(system.clone());
                state.confirm = confirm;
                press(n, |ctx| {
                    egui::CentralPanel::default()
                        .show(ctx, |ui| show_system_inspector(ui, &mut state));
                });
                state.sector.unwrap().all_worlds().next().is_none()
            })
        };
        assert!(deletes(|_| true));
        assert!(!deletes(|_| false));
    }
}

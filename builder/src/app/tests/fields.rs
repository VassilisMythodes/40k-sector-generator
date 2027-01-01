//! The fields, lists and buttons of the tabs: when the document takes over what was typed, what a
//! mere visit leaves alone, and what a long list costs.

use super::*;
use crate::builder::smoke_test::filled;
use crate::builder::state::{SectorContextMenu, SectorMenuTarget};
use crate::builder::BuilderCommand;
use sectorforge::personae::PersonaAnchor;
use sectorforge::sector_model::DominanceState;
use sectorforge_gui_core::ui_kit;

const TALL: [f32; 2] = [1366.0, 2000.0];

/// Puts the cursor behind `text`, which stands in the row of `label`.
fn click_into(screen: &mut Screen, label: &str, text: &str) {
    let row = screen.find(label);
    let field = (screen.texts.iter())
        .filter(|t| t.text == text && (t.rect.center().y - row.center().y).abs() < 8.0)
        .map(|t| t.rect)
        .find(|r| r.left() > row.right());
    let field = field.unwrap_or_else(|| panic!("no {text:?} beside {label:?}"));
    screen.click(pos2(field.right() + 2.0, field.center().y));
    assert!(screen.ctx.memory(|m| m.focused().is_some()));
}

/// A new project with systems of these names; the first one is open in SYSTEM.
fn systems(names: &[&str]) -> BuilderState {
    let mut state = BuilderState::new_blank("s", "S", "seed", 8, 8);
    for (q, name) in (0..).zip(names) {
        let add = BuilderCommand::AddSystem {
            coord: HexCoord { q, r: 0 },
            name: (*name).into(),
            result_id: None,
        };
        state.run(add).unwrap();
    }
    let first = state.sector.systems[0].id.clone();
    state.focus_entity(EntityRef::System(first));
    state
}

#[test]
fn a_name_field_shows_what_the_open_project_says_now() {
    let mut screen = Screen::new(systems(&["Alpha"]), BuilderTab::System, TALL);
    click_into(&mut screen, "Name", "Alpha");
    screen.write(" Prime");
    screen.press(Modifiers::NONE, Key::Enter);
    assert_eq!(name_in(screen.state()), "Alpha Prime");
    screen.press(Modifiers::COMMAND, Key::Z);
    click_into(&mut screen, "Name", "Alpha");
    screen.press(Modifiers::NONE, Key::Tab);
    assert_eq!(name_in(screen.state()), "Alpha");

    screen.app.workspace.push(systems(&["Kronos"]));
    screen.state().set_active_tab(BuilderTab::System);
    screen.settle();
    click_into(&mut screen, "Name", "Kronos");
    screen.press(Modifiers::NONE, Key::Tab);
    assert_eq!(name_in(screen.state()), "Kronos");
}

#[test]
fn a_move_on_the_map_reaches_the_coordinate_fields() {
    let mut screen = Screen::new(systems(&["Alpha"]), BuilderTab::System, TALL);
    let id = screen.state().sector.systems[0].id.clone();
    let (from, to) = (HexCoord { q: 0, r: 0 }, HexCoord { q: 5, r: 3 });
    let step = BuilderCommand::MoveSystem {
        id,
        from,
        to,
        lengths: Vec::new(),
    };
    screen.state().run(step).unwrap();
    screen.settle();
    screen.click(screen.find("Apply coordinate").center());
    assert_eq!(screen.state().sector.systems[0].coord, to);
}

#[test]
fn a_new_region_takes_a_free_hex_and_a_grown_one_is_one_step() {
    let blank = BuilderState::new_blank("s", "S", "seed", 8, 8);
    let mut screen = Screen::new(blank, BuilderTab::Regions, TALL);
    screen.click_on("🌱  Grow");
    assert_eq!(screen.state().command_log.len(), 1);
    for _ in 0..3 {
        screen.click_on("➕  New region");
    }
    assert_eq!(screen.state().sector.regions.len(), 4);
    assert_eq!(screen.state().export_block_reason(), None);
}

#[test]
fn a_deleted_system_is_no_longer_selected() {
    let mut screen = Screen::new(systems(&["Alpha"]), BuilderTab::Map, LAPTOP);
    assert!(screen.says("Selected: 1 system(s)"));
    let step = BuilderCommand::RemoveSystem {
        id: screen.state().sector.systems[0].id.clone(),
        before: None,
        removed_routes: Vec::new(),
    };
    screen.state().run(step).unwrap();
    screen.settle();
    assert!(!screen.says("Selected:") && !screen.says("Focused:"));
}

#[test]
fn a_new_orbital_asset_never_gets_an_id_that_is_taken() {
    let mut screen = Screen::new(systems(&["Alpha"]), BuilderTab::System, TALL);
    ui_kit::open_section(&screen.ctx, &["orb_root"]);
    screen.settle();
    for _ in 0..2 {
        screen.click_on("➕  Add orbital asset");
    }
    screen.state().sector.systems[0].orbital_assets.remove(0);
    screen.settle();
    screen.click_on("➕  Add orbital asset");
    let assets = &screen.state().sector.systems[0].orbital_assets;
    assert_eq!(assets.len(), 2);
    assert_ne!(assets[0].id, assets[1].id);
}

/// What a click does must not depend on the text that it ends.
#[test]
fn the_first_click_after_typing_is_not_lost() {
    let mut state = filled(None);
    let pair = state.sector.relations.pairs[0].clone();
    state.relations_panel.selected_pair = Some((pair.a.clone(), pair.b.clone()));
    let mut screen = Screen::new(state, BuilderTab::Relations, TALL);
    screen.click_on("why is this pair pinned?");
    screen.write("An old debt");
    screen.click_on(&format!("Open {}", pair.b));
    assert_eq!(screen.state().active_tab, BuilderTab::Factions);
    assert_eq!(screen.state().selection.faction_id, Some(pair.b));

    let config = screen.state().config.clone();
    let session = IterativeGenSession::new(config, "seed".into(), SectorSize::Small);
    screen.state().iterative_gen = Some(session);
    screen.state().set_active_tab(BuilderTab::IterativeGen);
    screen.settle();
    click_into(&mut screen, "Seed", "seed");
    screen.write("s");
    screen.click_on("▶  Next");
    let session = screen.state().iterative_gen.as_ref().unwrap();
    assert_eq!(session.current_step, GenStep::Placement);
}

#[test]
fn undo_in_a_field_takes_back_its_own_text() {
    let mut screen = Screen::new(systems(&["Alpha", "Beta"]), BuilderTab::System, TALL);
    click_into(&mut screen, "Name", "Alpha");
    screen.write("!");
    screen.press(Modifiers::COMMAND, Key::Z);
    assert!(screen.says("Alpha") && !screen.says("Alpha!"));
    assert_eq!(screen.state().sector.systems.len(), 2);
    screen.press(Modifiers::COMMAND, Key::Y);
    screen.press(Modifiers::NONE, Key::Enter);
    assert_eq!(name_in(screen.state()), "Alpha!");

    // Outside of a text, it is the project that goes back.
    screen.press(Modifiers::COMMAND, Key::Z);
    assert_eq!(name_in(screen.state()), "Alpha");

    // The next system gets its own history, however the program came to it.
    let both = [0, 1].map(|i| screen.state().sector.systems[i].id.clone());
    for by_key in [false, true] {
        for id in &both {
            let place = EntityRef::System(id.clone());
            screen.state().focus_entity(place);
        }
        screen.settle();
        click_into(&mut screen, "Name", "Beta");
        if by_key {
            screen.press(Modifiers::ALT, Key::ArrowLeft);
        } else {
            screen.click(screen.find("Alpha").center());
            click_into(&mut screen, "Name", "Alpha");
        }
        assert_eq!(screen.state().selection.system_id.as_ref(), Some(&both[0]));
        screen.press(Modifiers::COMMAND, Key::Z);
        screen.press(Modifiers::NONE, Key::Tab);
        assert_eq!(name_in(screen.state()), "Alpha");
    }
}

#[test]
fn an_id_is_taken_over_at_the_end_and_never_twice() {
    let mut state = BuilderState::new_blank("s", "S", "seed", 8, 8);
    let faction = |id: &str| {
        let text = format!("id = \"{id}\"\nname = \"N\"\nkind = \"ork\"\nweight = 1.0");
        toml::from_str(&text).unwrap()
    };
    state.data_catalogs.factions = Some(sectorforge::factions::FactionsFile {
        factions: vec![faction("ork"), faction("orks")],
    });
    state.selection.faction_id = Some("orks".into());
    let mut screen = Screen::new(state, BuilderTab::Factions, TALL);
    let ids = |screen: &mut Screen| {
        let factions = &screen.state().data_catalogs.factions.as_ref().unwrap();
        let ids = factions.factions.iter().map(|f| f.id.to_string());
        ids.collect::<Vec<_>>()
    };

    click_into(&mut screen, "ID", "orks");
    screen.press(Modifiers::NONE, Key::Backspace); // now it says "ork"
    screen.write("boys");
    screen.press(Modifiers::NONE, Key::Tab);
    assert_eq!(ids(&mut screen), ["ork", "orkboys"]);
    assert_eq!(screen.state().selection.faction_id, Some("orkboys".into()));

    click_into(&mut screen, "ID", "orkboys");
    for _ in "boys".chars() {
        screen.press(Modifiers::NONE, Key::Backspace);
    }
    screen.press(Modifiers::NONE, Key::Enter);
    assert_eq!(ids(&mut screen), ["ork", "orkboys"]);
    assert!(screen.says("“ork” is already in use"), "{:?}", screen.texts);
}

#[test]
fn lists_and_names_keep_their_commas_spaces_and_lines() {
    let mut state = filled(None);
    state.sector.systems[0].tags.clear();
    state.selection.system_id = Some(state.sector.systems[0].id.clone());
    let missions = state.data_catalogs.missions.as_mut().unwrap();
    missions.manual[0].route_ids.clear();
    missions.manual[0].secondary_location = None;
    let hooks = state.data_catalogs.hooks.as_mut().unwrap();
    hooks.manual[0].complications.clear();
    let mut screen = Screen::new(state, BuilderTab::Missions, TALL);
    for (tab, hint, lines) in [
        (BuilderTab::Missions, "route-1, route-2…", vec!["aa, bb"]),
        (BuilderTab::Missions, "sys or sys/world", vec![" sys-0001 "]),
        (
            BuilderTab::Hooks,
            "one per line",
            vec!["one two", "three four"],
        ),
    ] {
        screen.state().set_active_tab(tab);
        screen.settle();
        screen.click(screen.find(hint).center());
        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                screen.press(Modifiers::NONE, Key::Enter);
            }
            for letter in line.chars() {
                screen.write(&letter.to_string());
            }
        }
        screen.press(Modifiers::NONE, Key::Tab);
    }
    let catalogs = &screen.state().data_catalogs;
    let mission = &catalogs.missions.as_ref().unwrap().manual[0];
    assert_eq!(mission.route_ids, ["aa", "bb"]);
    assert_eq!(mission.secondary_location.as_deref(), Some("sys-0001"));
    let hook = &catalogs.hooks.as_ref().unwrap().manual[0];
    assert_eq!(hook.complications, ["one two", "three four"]);
}

/// A field may show less than the document says: fewer decimals, or its own limits.
#[test]
fn a_visit_of_every_field_changes_nothing() {
    let mut screen = Screen::new(filled(Some(false)), BuilderTab::System, TALL);
    for section in [
        "sys_regen",
        "orb_root",
        "world_tags_notes",
        "world_environment",
        "route_tags",
        "route_control",
    ] {
        ui_kit::open_section(&screen.ctx, &[section]);
    }
    for tab in [
        BuilderTab::System,
        BuilderTab::World,
        BuilderTab::Control,
        BuilderTab::Routes,
        BuilderTab::Missions,
    ] {
        screen.state().set_active_tab(tab);
        screen.settle();
        screen.state().dirty = false;
        let steps = screen.state().command_cursor;
        let fields: Vec<egui::Id> = screen.ctx.viewport(|v| {
            let widgets = &v.prev_pass.widgets;
            let all = widgets.layer_ids().flat_map(|l| widgets.get_layer(l));
            let fields = all.filter(|w| w.enabled && w.sense.focusable && w.sense.drag);
            fields.map(|w| w.id).collect()
        });
        for field in fields {
            screen.ctx.memory_mut(|m| m.request_focus(field));
            screen.frame(Vec::new());
            screen.frame(vec![key_event(Modifiers::NONE, Key::Tab)]);
        }
        screen.settle();
        let state = screen.state();
        let now = (state.command_cursor, state.dirty);
        assert_eq!(now, (steps, false), "{}", tab.label());
    }
}

/// Otherwise a longer text pushes all other steps out of the history.
#[test]
fn a_typed_text_is_one_step() {
    let mut state = filled(None);
    state.sector.chronicle.events[0].summary = "Mark".into();
    state.data_catalogs.hooks.as_mut().unwrap().manual[0].title = "Mark".into();
    state.data_catalogs.missions.as_mut().unwrap().manual[0].title = "Mark".into();
    let mut screen = Screen::new(state, BuilderTab::History, TALL);
    for tab in [BuilderTab::History, BuilderTab::Hooks, BuilderTab::Missions] {
        screen.state().set_active_tab(tab);
        screen.settle();
        let field = screen.texts.iter().rev().find(|t| t.text == "Mark");
        let field = field.expect("the field").rect;
        screen.click(pos2(field.right() + 2.0, field.center().y));
        let steps = screen.state().command_cursor;
        for letter in ["a", "b", "c"] {
            screen.write(letter);
            screen.frame(Vec::new());
        }
        assert!(screen.app.typing);
        screen.press(Modifiers::NONE, Key::Tab);
        assert!(!screen.app.typing);
        assert_eq!(screen.state().command_cursor, steps + 1, "{}", tab.label());
    }
}

/// Otherwise Ctrl+Z takes back the text together with the click.
#[test]
fn a_click_right_after_a_text_is_its_own_step() {
    let mut state = filled(None);
    let mut events = state.sector.chronicle.events.iter_mut();
    let event = events.find(|e| !e.factions.is_empty()).unwrap();
    event.summary = "Mark".into();
    let (id, factions) = (event.id.clone(), event.factions.len());
    state.selection.history_event = Some(id.clone());
    let mut screen = Screen::new(state, BuilderTab::History, TALL);
    let now = |screen: &mut Screen| {
        let mut events = screen.state().sector.chronicle.events.iter();
        let event = events.find(|e| e.id == id).unwrap();
        (event.summary.clone(), event.factions.len())
    };
    let field = screen.texts.iter().rev().find(|t| t.text == "Mark");
    let field = field.expect("the field").rect;
    screen.click(pos2(field.right() + 2.0, field.center().y));
    screen.write(" of my own");
    let chip = screen.texts.iter().find(|t| t.text.ends_with(" ×"));
    screen.click(chip.expect("a faction").rect.center());
    let text = String::from("Mark of my own");
    assert_eq!(now(&mut screen), (text.clone(), factions - 1));
    screen.press(Modifiers::COMMAND, Key::Z);
    assert_eq!(now(&mut screen), (text, factions));
}

/// An unfinished line is an error, and the line that says so moves the field.
#[test]
fn a_file_that_is_open_as_text_keeps_the_cursor() {
    let dir = tempfile::tempdir().unwrap();
    let root = Utf8PathBuf::from_path_buf(dir.path().to_path_buf()).unwrap();
    let mut state = new_project_in(&root, "p");
    state.selected_file = Some("sectorforge.toml".into());
    let mut screen = Screen::new(state, BuilderTab::Project, TALL);
    ui_kit::open_section(&screen.ctx, &["proj_files"]);
    screen.settle();
    let text = screen.texts.iter().find(|t| t.text.contains("[project]"));
    screen.click(text.unwrap().rect.left_top() + egui::vec2(5.0, 8.0));
    for letter in ["x", "y", " ", "=", " ", "1"] {
        screen.write(letter);
        screen.frame(Vec::new());
    }
    let open = &screen.state().toml_editor.open["sectorforge.toml"];
    assert!(open.buffer.contains("xy = 1"), "{}", open.buffer);
}

/// Otherwise letting go of the mouse puts back what the key has just taken back.
#[test]
fn no_shortcut_works_in_the_middle_of_a_drag() {
    let mut state = systems(&["Alpha"]);
    let id = state.sector.systems[0].id.clone();
    state
        .edit_system(id, |s| s.tags.push("mine".into()))
        .unwrap();
    let mut screen = Screen::new(state, BuilderTab::Map, TALL);
    let steps = screen.state().command_cursor;
    let mut events = tap(pos2(700.0, 500.0));
    let up = events.pop().unwrap();
    screen.frame(events);
    screen.press(Modifiers::COMMAND, Key::Z);
    assert_eq!(screen.state().command_cursor, steps);
    screen.frame(vec![up]);
    screen.press(Modifiers::COMMAND, Key::Z);
    assert_eq!(screen.state().command_cursor, steps - 1);
}

/// Clicks the list that shows `now` below or beside `near`, and then `entry` in it.
fn choose(screen: &mut Screen, near: &str, now: &str, entry: &str) {
    let near = screen.find(near);
    let button = (screen.texts.iter())
        .filter(|t| t.text == now && t.rect.bottom() > near.top() && t.visible().is_positive())
        .map(|t| t.rect.center())
        .next();
    let button = button.unwrap_or_else(|| panic!("no list {now:?}: {:?}", screen.texts));
    screen.click(button);
    let entry = (screen.texts.iter().rev())
        .find(|t| t.text == entry && t.visible().is_positive())
        .map(|t| t.rect.center());
    screen.click(entry.unwrap_or_else(|| panic!("not in the list: {:?}", screen.texts)));
}

#[test]
fn a_pin_gets_the_factions_that_were_chosen() {
    let mut state = filled(None);
    let factions: Vec<_> = state.sector.factions.iter().map(|f| f.id.clone()).collect();
    let relations = state.data_catalogs.relations.get_or_insert_default();
    relations.pair_overrides.clear();
    let mut screen = Screen::new(state, BuilderTab::Relations, [1366.0, 4000.0]);
    screen.click(screen.find("0 pinned").center());
    choose(&mut screen, "Add a pin", &factions[0], &factions[2]);
    choose(&mut screen, "Add a pin", &factions[1], &factions[3]);
    choose(&mut screen, "Add a pin", "Neutral", "Hostile");
    screen.click(screen.find("➕  Add").center());
    let relations = screen.state().data_catalogs.relations.as_ref().unwrap();
    let pins = relations.pair_overrides.iter();
    let pins: Vec<_> = pins.map(|p| (&*p.a, &*p.b, p.stance.as_slug())).collect();
    assert_eq!(pins, [(&*factions[2], &*factions[3], "hostile")]);
}

#[test]
fn an_own_text_of_the_overview_can_be_emptied_and_written_anew() {
    let mut screen = Screen::new(filled(None), BuilderTab::Prose, TALL);
    screen.click(screen.find("Write my own").center());
    screen.click(screen.find("Type the sector overview here").center());
    screen.write("Old");
    screen.press(Modifiers::NONE, Key::Tab);
    screen.click(screen.find("Old").center());
    screen.press(Modifiers::COMMAND, Key::A);
    screen.press(Modifiers::NONE, Key::Backspace);
    screen.press(Modifiers::NONE, Key::Tab);
    assert!(!screen.says("Hand-written"));
    screen.click(screen.find("Type the sector overview here").center());
    screen.write("New");
    screen.press(Modifiers::NONE, Key::Tab);
    let prose = screen.state().data_catalogs.prose.as_ref().unwrap();
    assert_eq!(prose.overrides.overview.as_deref(), Some("New"));
    assert!(screen.says("Hand-written"));
}

/// The fields of a world keep one tag of each kind, and a world loses none of them by typing.
#[test]
fn own_tags_stay_beside_those_of_the_fields() {
    let mut screen = Screen::new(filled(None), BuilderTab::World, [1366.0, 4000.0]);
    ui_kit::open_section(&screen.ctx, &["world_tags_notes"]);
    screen.settle();
    let id = screen.state().selection.world_id.clone().unwrap();
    let tags = |screen: &mut Screen| -> Vec<String> {
        let mut worlds = screen.state().sector.systems.iter().flat_map(|s| &s.worlds);
        let world = worlds.find(|w| w.id == id).unwrap();
        world.tags.iter().map(|t| t.to_string()).collect()
    };
    let fixed = tags(&mut screen);
    screen.click_on("your own tags");
    screen.write("mine, yours");
    screen.press(Modifiers::NONE, Key::Tab);
    let now = tags(&mut screen);
    assert!(fixed.iter().all(|t| now.contains(t)), "{now:?}");
    assert_eq!(now.len(), fixed.len() + 2);
    assert!(screen.says("mine,yours"));
}

/// The factions of a sector are groups of the entries in FACTIONS.
#[test]
fn a_link_to_a_faction_opens_its_first_entry_with_its_worlds() {
    let mut screen = Screen::new(filled(None), BuilderTab::Map, TALL);
    ui_kit::open_section(&screen.ctx, &["fac_presence"]);
    let state = screen.state();
    state.focus_entity(EntityRef::Faction("merchant".into()));
    screen.settle();
    let state = screen.state();
    assert_eq!(state.selection.faction_id.as_deref(), Some("free_traders"));
    let subfactions = state.sector.factions.iter().flat_map(|f| &f.subfactions);
    let mut forces = subfactions.flat_map(|s| &s.forces);
    let force = forces.find(|f| f.id == "free_traders").unwrap();
    let (systems, worlds) = (force.system_presence.len(), force.world_presence.len());
    assert!(worlds > 0);
    let text = format!("On the map: {systems} system(s), {worlds} world(s).");
    assert!(screen.says(&text), "{text}");
}

#[test]
fn a_greyed_entry_of_a_menu_says_why() {
    let mut screen = Screen::new(systems(&["Alpha"]), BuilderTab::Map, LAPTOP);
    let state = screen.state();
    let (id, coord) = {
        let system = &state.sector.systems[0];
        (system.id.clone(), system.coord)
    };
    state.pinned_systems.insert(id.clone());
    state.map_view.sector_context_menu = Some(SectorContextMenu {
        screen_pos: pos2(600.0, 100.0),
        target: SectorMenuTarget::System { id, coord },
        bulk_delete_confirm: false,
    });
    screen.settle();
    let entry = screen.find("REGENERATE SYSTEM").center();
    screen.frame(vec![Event::PointerMoved(entry)]);
    (0..3).for_each(|_| screen.settle());
    assert!(screen.says("Unpin first."));
}

#[test]
fn own_personae_come_from_a_copy_and_types_from_a_name() {
    let mut screen = Screen::new(filled(None), BuilderTab::Personae, [1366.0, 4000.0]);
    screen.click(screen.find("✏  Copy to hand-written persona").center());
    screen.click(screen.find("type id, then Enter").center());
    for letter in "rogue trader".chars() {
        screen.write(&letter.to_string());
    }
    screen.press(Modifiers::NONE, Key::Enter);
    let shown = screen.state().selection.persona_id.clone().unwrap();
    let report = screen.state().personae_report.clone().unwrap();
    let original = report.personae.iter().find(|p| p.id == shown).unwrap();
    let personae = screen.state().data_catalogs.personae.as_ref().unwrap();
    let copy = personae.manual.last().unwrap();
    assert_eq!(
        (&copy.name, &copy.agenda),
        (&original.name, &original.agenda)
    );
    assert_ne!(copy.id, original.id);
    assert!(personae.kinds.contains_key("rogue trader"));

    screen.click(screen.find("type id, then Enter").center());
    screen.write("chaos");
    screen.press(Modifiers::NONE, Key::Enter);
    assert!(screen.says("“chaos” is already in the list."));
    assert!(!screen.says("type id, then Enter"), "the text is gone");
}

#[test]
fn an_own_persona_gets_a_place_from_the_list() {
    let mut state = filled(None);
    state.data_catalogs.personae = None;
    let mut screen = Screen::new(state, BuilderTab::Personae, TALL);
    screen.click(screen.find("➕  Add persona").center());
    choose(&mut screen, "Place", "pick…", "sys-0001/sys-0001-w01");
    let personae = screen.state().data_catalogs.personae.as_ref().unwrap();
    let place = PersonaAnchor::World {
        system_id: "sys-0001".into(),
        world_id: "sys-0001-w01".into(),
    };
    assert_eq!(personae.manual[0].anchor, place);
}

#[test]
fn own_entries_never_share_an_id() {
    let mut screen = Screen::new(filled(None), BuilderTab::Hooks, [1366.0, 4000.0]);
    ui_kit::open_section(&screen.ctx, &["hist_eras"]);
    for (n, list, tab, add) in [
        (0, "manual", BuilderTab::Hooks, "➕  Add manual hook"),
        (1, "manual", BuilderTab::Missions, "➕  Add mission"),
        (2, "manual", BuilderTab::Personae, "➕  Add persona"),
        (3, "manual", BuilderTab::Sites, "➕  Add site"),
        (4, "eras", BuilderTab::History, "➕  Era"),
    ] {
        screen.state().set_active_tab(tab);
        screen.settle();
        let add = |screen: &mut Screen| screen.click(screen.find(add).center());
        add(&mut screen);
        add(&mut screen);
        let c = &mut screen.state().data_catalogs;
        let all = (&c.hooks, &c.missions, &c.personae, &c.sites, &c.history);
        let mut all = serde_json::to_value(all).unwrap();
        let own = all[n][list].as_array_mut().unwrap();
        own.remove(own.len() - 2);
        let all = serde_json::from_value(all).unwrap();
        (c.hooks, c.missions, c.personae, c.sites, c.history) = all;
        screen.settle();
        add(&mut screen);
        let c = &screen.state().data_catalogs;
        let all = (&c.hooks, &c.missions, &c.personae, &c.sites, &c.history);
        let all = serde_json::to_value(all).unwrap();
        let own = all[n][list].as_array().unwrap();
        let ids: std::collections::BTreeSet<_> = own.iter().map(|o| o["id"].as_str()).collect();
        assert_eq!(ids.len(), own.len(), "{}: {ids:?}", tab.label());
    }
}

#[test]
fn an_own_entry_stays_selected_when_its_id_changes() {
    fn selected(state: &mut BuilderState) -> [&mut Option<String>; 6] {
        let s = &mut state.selection;
        [
            &mut state.hooks_panel.edit_target,
            &mut state.missions_panel.edit_target,
            &mut s.hook_id,
            &mut s.mission_id,
            &mut s.persona_id,
            &mut s.site_id,
        ]
    }
    let mut state = filled(None);
    let persona = state.personae_report.as_ref().unwrap().personae[0].clone();
    let site = state.sites_report.as_ref().unwrap().sites[0].clone();
    let c = &mut state.data_catalogs;
    c.personae.get_or_insert_default().manual = vec![persona];
    c.sites.get_or_insert_default().manual = vec![site];
    c.hooks.as_mut().unwrap().manual[0].id = "mine".into();
    c.missions.as_mut().unwrap().manual[0].id = "mine".into();
    c.personae.as_mut().unwrap().manual[0].id = "mine".into();
    c.sites.as_mut().unwrap().manual[0].id = "mine".into();
    for id in selected(&mut state) {
        *id = Some("mine".into());
    }
    let mut screen = Screen::new(state, BuilderTab::Hooks, [1366.0, 4000.0]);
    for tab in [
        BuilderTab::Hooks,
        BuilderTab::Missions,
        BuilderTab::Personae,
        BuilderTab::Sites,
    ] {
        screen.state().set_active_tab(tab);
        screen.settle();
        let field = screen.texts.iter().rev().find(|t| t.text == "mine");
        let field = field.expect("the field").rect;
        screen.click(pos2(field.right() + 2.0, field.center().y));
        screen.write("s");
        screen.press(Modifiers::NONE, Key::Tab);
    }
    for id in selected(screen.state()) {
        assert_eq!(id.as_deref(), Some("mines"));
    }
}

#[test]
fn a_route_gets_only_an_end_that_makes_it_new() {
    let mut state = systems(&["Alpha", "Beta", "Gamma", "Delta"]);
    let ids: Vec<_> = state.sector.systems.iter().map(|s| s.id.clone()).collect();
    for to in &ids[1..3] {
        let add = BuilderCommand::AddRoute {
            from: ids[0].clone(),
            to: to.clone(),
            route_type: sectorforge::sector_model::RouteType::StableWarpLane,
            stability: sectorforge::sector_model::RouteStability::Stable,
            result_id: None,
        };
        state.run(add).unwrap();
    }
    let (before, mut after) = (Vec::new(), state.sector.routes.clone());
    for (route, ending) in after.iter_mut().zip(["smuggling", "webway"]) {
        route.id = format!("{}-{ending}", route.id).into();
    }
    state
        .run(BuilderCommand::ReplaceRoutes {
            before,
            after,
            links: None,
        })
        .unwrap();
    state.selection.route_id = Some(state.sector.routes[0].id.clone());
    let mut screen = Screen::new(state, BuilderTab::Routes, TALL);
    let to = screen.texts.iter().find(|t| t.text == "sys-0002");
    screen.click(to.expect("the list").rect.center());
    assert!(!screen.says("Alpha") && !screen.says("Gamma"));
    screen.click(screen.find("sys-0004 — Delta").center());
    let id = screen.state().selection.route_id.clone().unwrap();
    assert_eq!(id, "route-sys-0001-sys-0004-smuggling");
}

#[test]
fn a_click_that_changes_nothing_is_no_step() {
    let mut screen = Screen::new(filled(None), BuilderTab::Control, TALL);
    for (tab, section, button) in [
        (BuilderTab::Control, "ctrl_system_control", "↺ Re-derive"),
        (
            BuilderTab::System,
            "sys_archetype_auto",
            "▶ Run on whole sector",
        ),
        (BuilderTab::Relations, "", "🔄  Regenerate matrix"),
        (BuilderTab::History, "", "🔄  Regenerate chronicle"),
    ] {
        screen.state().set_active_tab(tab);
        ui_kit::open_section(&screen.ctx, &[section]);
        screen.settle();
        screen.click(screen.find(button).center());
        screen.state().dirty = false;
        let steps = screen.state().command_cursor;
        screen.click(screen.find(button).center());
        let state = screen.state();
        assert_eq!(
            (state.command_cursor, state.dirty),
            (steps, false),
            "{button}"
        );
    }
    screen.state().set_active_tab(BuilderTab::Map);
    screen.settle();
    screen.click(screen.find("Map theme").center());
    // The first choice would drop the theme settings of this project, so it asks. The second one
    // has nothing to do.
    for asks in [true, false] {
        screen.state().dirty = false;
        choose(&mut screen, "Map theme", "GM dark", "GM dark");
        assert!(!screen.state().dirty);
        assert_eq!(screen.state().feedback.modal.is_some(), asks);
        if asks {
            screen.click_on("Replace my theme");
            assert!(screen.state().dirty);
        }
    }
}

#[test]
fn the_checks_start_by_hand_and_lead_to_the_place() {
    let mut screen = Screen::new(systems(&["Alpha"]), BuilderTab::Invariants, TALL);
    let state = screen.state();
    state.invariant_report = None;
    state.feedback.validation_dirty_since = None; // else they start by themselves a moment later
    screen.settle();
    screen.click(screen.find("🔄  Run checks").center());
    let report = screen.state().invariant_report.as_mut().unwrap();
    report.violations = vec![sectorforge::invariants::InvariantViolation {
        code: "X".into(),
        message: "Something is wrong".into(),
        path: Some("systems.sys-0001".into()),
    }];
    screen.settle();
    screen.click(screen.find("Something is wrong").center());
    assert_eq!(screen.state().active_tab, BuilderTab::Invariants);
    screen.click(screen.find("▸  Jump to entity").center());
    assert_eq!(screen.state().active_tab, BuilderTab::System);
}

#[test]
fn a_long_list_shows_only_what_is_in_view() {
    fn many<T: Clone>(list: &mut Vec<T>, number: usize, name: impl Fn(&mut T, &str)) {
        *list = list.iter().cycle().take(number).cloned().collect();
        name(&mut list[0], "The first one");
        name(&mut list[number - 50], &"The long one ".repeat(9));
        name(&mut list[number - 1], "The last one");
    }
    let mut state = filled(None);
    let hooks = &mut state.hooks_report.as_mut().unwrap().hooks;
    many(hooks, 4000, |h, name| h.title = name.into());
    let missions = &mut state.missions_report.as_mut().unwrap().missions;
    many(missions, 4000, |m, name| m.title = name.into());
    let personae = &mut state.personae_report.as_mut().unwrap().personae;
    many(personae, 4000, |p, name| p.name = name.into());
    many(&mut state.sector.routes, 4000, |r, name| {
        r.to_system_id = name.into()
    });
    state.sector.systems.retain(|s| !s.worlds.is_empty());
    many(&mut state.sector.systems, 200, |s, name| {
        s.worlds.truncate(1);
        s.worlds[0].name = name.into();
    });
    for (n, s) in state.sector.systems.iter_mut().enumerate() {
        s.id = format!("s{n}").into();
        for (m, w) in s.worlds.iter_mut().enumerate() {
            w.id = format!("s{n}-w{m}").into();
        }
    }
    let mut screen = Screen::new(state, BuilderTab::Hooks, TALL);
    ui_kit::open_section(&screen.ctx, &["ctrl_per_world_claims"]);
    for tab in [
        BuilderTab::Hooks,
        BuilderTab::Missions,
        BuilderTab::Personae,
        BuilderTab::Routes,
        BuilderTab::World,
        BuilderTab::Sites,
        BuilderTab::Control,
    ] {
        screen.state().set_active_tab(tab);
        screen.settle();
        let widgets = screen.ctx.viewport(|v| v.prev_pass.used_ids.len());
        assert!(widgets < 1000, "{}: {widgets} widgets", tab.label());

        let first = (screen.texts.iter())
            .filter(|t| t.text.contains("The first one"))
            .map(|t| t.rect.center())
            .min_by(|a, b| a.x.total_cmp(&b.x)); // the list, not the details beside it
        let first = first.unwrap_or_else(|| panic!("{}: {:?}", tab.label(), screen.texts));
        let wheel = |y| Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, y),
            modifiers: Modifiers::NONE,
        };
        screen.frame(vec![Event::PointerMoved(first), wheel(-1e6)]);
        (0..3).for_each(|_| screen.settle()); // egui spreads the way over many pictures
        assert!(screen.says("The last one"), "{}", tab.label());

        // A row with a long text must not move the others while nobody touches the list.
        let found = (0..1000).any(|_| {
            screen.frame(vec![wheel(150.0)]);
            screen.says("The long one")
        });
        assert!(found, "{}", tab.label());
        screen.frame(vec![Event::PointerGone]);
        screen.settle();
        let before = format!("{:?}", screen.texts);
        screen.frame(Vec::new());
        let after = format!("{:?}", screen.texts);
        assert!(before == after, "{} jumps", tab.label());
    }
}

#[test]
fn the_picture_of_a_system_follows_an_edit() {
    let mut screen = Screen::new(systems(&["Alpha"]), BuilderTab::System, TALL);
    ui_kit::open_section(&screen.ctx, &["sys_bitmap_preview"]);
    let picture = |screen: &mut Screen| {
        screen.settle();
        let picture = screen.state().system_bitmap_preview.as_ref();
        picture.unwrap().texture.id()
    };
    let old = picture(&mut screen);
    assert_eq!(picture(&mut screen), old);
    let id = screen.state().sector.systems[0].id.clone();
    let rename = screen.state().edit_system(id, |s| s.name = "Omega".into());
    rename.unwrap();
    assert_ne!(picture(&mut screen), old);
}

/// Two parts of one faction can be on a world.
#[test]
fn a_lock_holds_only_its_own_entry() {
    let mut state = filled(None);
    let world = state.selection.world_id.clone().unwrap();
    let (at, w) = state.find_world_indices(&world).unwrap();
    let here = &mut state.sector.systems[at].worlds[w].factions;
    here.truncate(1);
    here[0].dimensions = Default::default();
    here[0].dominance = DominanceState::Stronghold;
    here.push(here[0].clone());
    here[1].subfaction_id = Some("another part".into());
    let mut screen = Screen::new(state, BuilderTab::Control, TALL);
    let list = screen.find("Military").center();
    let scroll = |screen: &mut Screen| {
        let down = Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -200.0),
            modifiers: Modifiers::NONE,
        };
        screen.frame(vec![Event::PointerMoved(list), down]);
        screen.settle();
    };
    scroll(&mut screen);
    screen.click_on("Lock");
    scroll(&mut screen);
    let of_the_second = screen.find("Administrative");
    let slider = pos2(of_the_second.right() + 60.0, of_the_second.center().y);
    screen.click(slider);
    let here = &screen.state().sector.systems[at].worlds[w].factions;
    assert!(here[1].dimensions.admin > 0.0);
    assert_eq!(here[0].dominance, DominanceState::Stronghold);
    assert_ne!(here[1].dominance, DominanceState::Stronghold);
}

/// A pause is not its end, and neither is the next letter.
#[test]
fn a_drag_or_a_visit_of_a_number_is_one_step() {
    let mut state = filled(None);
    state.project_path = Some("a folder that is not read".into());
    let mut screen = Screen::new(state, BuilderTab::Project, [4200.0, 2000.0]);
    for section in ["proj_world_data", "route_rules"] {
        ui_kit::open_section(&screen.ctx, &[section]);
    }
    for (tab, label) in [
        (BuilderTab::Project, "Weight"),
        (BuilderTab::World, "Orbit"),
        (BuilderTab::Regions, "How many"),
        (BuilderTab::Routes, "Max length (hops)"),
        (BuilderTab::Economy, "Foodstuffs"),
        (BuilderTab::History, "Key events shown"),
        (BuilderTab::History, "Weight"),
        (BuilderTab::Personae, "Max per world"),
        (BuilderTab::Hooks, "Drama weight"),
        (BuilderTab::Sites, "Max per world"),
        (BuilderTab::Missions, "Digest length"),
    ] {
        screen.state().set_active_tab(tab);
        screen.settle();
        let name = screen.texts.iter().rev().find(|t| t.text == label);
        let name = name.expect("the name").rect.center();
        let number = (screen.texts.iter())
            .filter(|t| t.text.parse::<f32>().is_ok())
            .map(|t| t.rect.center() - name)
            .filter(|d| (d.y.abs() < 8.0 && d.x > 0.0) || (d.x.abs() < 40.0 && d.y > 0.0))
            .min_by(|a, b| a.length().total_cmp(&b.length()));
        let mut pos = name + number.expect("a number beside or below");
        let mut visit = tap(pos);
        visit.extend(["1", "2"].map(|letter| Event::Text(letter.into())));
        visit.push(key_event(Modifiers::NONE, Key::Tab));
        let mut drag = tap(pos)[..2].to_vec();
        for _ in 0..3 {
            pos.x -= 40.0;
            drag.push(Event::PointerMoved(pos));
        }
        drag.extend(tap(pos).pop());

        let mut steps = screen.state().command_cursor;
        for events in [drag, visit] {
            for event in events {
                screen.frame(vec![event]);
                screen.frame(Vec::new());
            }
            steps += 1;
            let now = screen.state().command_cursor;
            assert_eq!(now, steps, "{label} in {}", tab.label());
        }
    }
}

//! Headless GUI smoke test (T6 / §40).
//!
//! Drives the core builder tabs through one off-screen egui frame each, with no
//! GPU and no display server. This is a crash-only test: egui tessellates into
//! shapes in software (texture uploads are deferred to the absent renderer), so
//! a clean `ctx.run` over each panel proves the paint path doesn't panic on a
//! freshly-constructed state. It is deterministic and fast (<1s) so it stays
//! CI-safe.

use crate::builder::command::BuilderCommand;
use crate::builder::index::BuilderIndex;
use crate::builder::panels::nav::show_active_panel;
use crate::builder::state::{BuilderState, BuilderTab, ConfirmAction, ModalKind};
use sectorforge::sector_model::DominanceState;
use sectorforge_gui_core::{fonts, theme::Theme};

/// Render one headless egui frame whose central panel paints the active tab.
fn paint_one_frame(state: &mut BuilderState) {
    let ctx = egui::Context::default();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            show_active_panel(ui, state);
        });
    });
}

/// The example project with a small sector. A fresh checkout has no generated one.
pub(super) fn generated() -> BuilderState {
    let dir = camino::Utf8Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/m42_project");
    let mut state = crate::builder::open_project(&dir).unwrap();
    let generation = &mut state.config.generation;
    (generation.sector_width, generation.sector_height) = (12, 12);
    generation.system_count = 30;
    let input = state.synthesize_project_input().unwrap();
    state.sector = sectorforge::generate_sector(input).unwrap().into();
    state.index = BuilderIndex::rebuild(&state.sector);
    state.derivations = Default::default(); // not every checkout has a sector to derive from
    state.adopt_stored_derivations();
    state
}

#[test]
fn builder_smoke_paints_core_tabs_and_saves() {
    // Small square sector (§ square-geometry invariant: width == height).
    let mut state = BuilderState::new_blank("smoke", "Smoke Sector", "smoke-seed", 30, 30);

    // §40 / T6: every core tab must survive a headless paint without panicking.
    for tab in [
        BuilderTab::Project,
        BuilderTab::Map,
        BuilderTab::System,
        BuilderTab::World,
    ] {
        // Transient view state — selecting the active tab is not a document
        // mutation, so it is written directly (never lands in sector.json).
        state.active_tab = tab;
        paint_one_frame(&mut state);
    }
}

/// The three lists with a button in each row: a row that asks for more width than
/// there is makes its list grow until the details are out of the window.
#[test]
fn lists_with_a_button_in_each_row_keep_their_width() {
    let mut state = generated();
    state.recompute_hooks();
    state.recompute_missions();
    assert!(!state.hooks_report.as_ref().unwrap().hooks.is_empty());
    assert!(!state.missions_report.as_ref().unwrap().missions.is_empty());
    for (tab, panel) in [
        (BuilderTab::Factions, "factions_roster_panel"),
        (BuilderTab::Hooks, "hooks_list"),
        (BuilderTab::Missions, "missions_list"),
    ] {
        state.active_tab = tab;
        let ctx = egui::Context::default();
        fonts::install(&ctx);
        Theme::default().apply(&ctx); // its buttons are wider than egui's own
        for _ in 0..30 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| show_active_panel(ui, &mut state));
            });
        }
        let panel = egui::panel::PanelState::load(&ctx, egui::Id::new(panel));
        let width = panel.unwrap().rect.width();
        assert!(width <= 520.0, "{}: {width}", tab.label());
    }
}

/// Gives every number a value outside of the limits of its field. The numbers that
/// count or place something keep theirs.
fn spoil<T: serde::Serialize + serde::de::DeserializeOwned>(document: &mut T, low: bool) {
    fn spoil(value: &mut serde_json::Value, low: bool) {
        use serde_json::Value::{Array, Number, Object};
        const SHAPE: [&str; 7] = [
            "width",
            "height",
            "sector_width",
            "sector_height",
            "q",
            "r",
            "index",
        ];
        match value {
            Array(list) => list.iter_mut().for_each(|v| spoil(v, low)),
            Object(map) => {
                let free = |(key, _): &(&String, _)| !SHAPE.contains(&key.as_str());
                map.iter_mut().filter(free).for_each(|(_, v)| spoil(v, low));
            }
            Number(n) if n.is_f64() => *value = if low { -1234.567 } else { 1234.567 }.into(),
            Number(_) => *value = if low { 0 } else { 127 }.into(),
            _ => {}
        }
    }
    let mut value = serde_json::to_value(&*document).unwrap();
    spoil(&mut value, low);
    *document = serde_json::from_value(value).unwrap();
}

/// A project that has something in every tab, and all of it selected.
pub(crate) fn filled(low: Option<bool>) -> BuilderState {
    let mut state = generated();
    state.sector.chronicle.events[0].manual = true;
    state.search.wishes =
        toml::from_str(include_str!("../../../examples/wishes_example.toml")).ok();
    state.segmentum.file =
        toml::from_str(include_str!("../../../examples/segmentum_example.toml")).ok();
    state.data_catalogs.prose.get_or_insert_default();
    // Long lists take seconds to draw and to compare.
    let worlds = state.data_catalogs.worlds.as_mut().unwrap();
    worlds.generation.truncate(5);
    let factions = state.data_catalogs.factions.as_mut().unwrap();
    factions.factions.truncate(5);
    state.recompute_hooks();
    state.recompute_missions();
    state.recompute_sites();
    state.recompute_personae();
    let hook = state.hooks_report.as_ref().unwrap().hooks[0].clone();
    let mission = state.missions_report.as_ref().unwrap().missions[0].clone();
    let site = state.sites_report.as_ref().unwrap().sites[0].clone();
    let persona = state.personae_report.as_ref().unwrap().personae[0].clone();
    let systems = state.sector.systems.iter();
    let system = systems.max_by_key(|s| s.orbital_assets.len()).unwrap();
    let worlds = system.worlds.iter();
    let world = worlds.max_by_key(|w| w.factions.len()).unwrap();
    let (system, world) = (system.id.clone(), world.id.clone());
    let mut economy = state.sector.economy.worlds.iter();
    let economy = economy.find(|w| w.world_id == world).unwrap();
    let (vector, output) = (economy.vector.clone(), economy.strategic_output);
    state.world_economy_overrides.insert(world.clone(), vector);
    state
        .world_strategic_overrides
        .insert(world.clone(), output);
    let pair = &state.sector.relations.pairs[0];
    state.relations_panel.selected_pair = Some((pair.a.clone(), pair.b.clone()));

    let select = &mut state.selection;
    select.route_id = Some(state.sector.routes[0].id.clone());
    select.region_id = Some(state.sector.regions[0].id.clone());
    select.history_event = Some(state.sector.chronicle.events[0].id.clone());
    select.faction_id = Some(state.sector.factions[0].id.clone());
    select.subsector_id = Some("A".into());
    select.hook_id = Some(hook.id.to_string());
    select.mission_id = Some(mission.id.to_string());
    select.site_id = Some(site.id.to_string());
    select.persona_id = Some(persona.id.to_string());
    select.prose_system_id = Some(system.clone());
    select.world_id = Some(world);
    select.system_id = Some(system.clone());

    let hooks = state.data_catalogs.hooks.get_or_insert_default();
    hooks.manual.push(hook);
    let missions = state.data_catalogs.missions.get_or_insert_default();
    missions.manual.push(mission);
    if let Some(low) = low {
        spoil(&mut *state.sector, low);
        spoil(&mut state.config, low);
        spoil(&mut state.search.wishes, low);
        spoil(&mut state.segmentum.file, low);
        let mut catalogs = state.snapshot_catalogs();
        spoil(&mut catalogs, low);
        state.restore_catalogs(catalogs);
        state.system_conflict_override.insert(system);
    } else {
        let mut systems = state.sector.systems.iter_mut();
        let system = systems.find(|s| s.id == system).unwrap();
        system.conflict.intensity = 77; // by hand, its worlds say something else
    }
    state
}

/// Looking is not an edit, also at numbers that a field rounds or limits.
#[test]
fn showing_a_number_does_not_change_it() {
    for low in [None, Some(true), Some(false)] {
        let mut state = filled(low);
        for q in 0..2 {
            let mut column = (0..).map(|r| sectorforge::sector_model::HexCoord { q, r });
            let free = |c: &_| state.sector.systems.iter().all(|s| s.coord != *c);
            let coord = column.find(free).unwrap();
            let (name, result_id) = ("new".into(), None);
            let add = BuilderCommand::AddSystem {
                coord,
                name,
                result_id,
            };
            state.run(add).unwrap();
        }
        state.undo().unwrap();
        state.dirty = false;
        state.dirty_files.clear();
        let written = |s: &BuilderState| {
            let documents = (&s.sector, &s.config, s.snapshot_catalogs());
            let others = (&s.search.wishes, &s.segmentum.file);
            let log = (&s.command_log, s.command_cursor, s.dirty, &s.dirty_files);
            serde_json::to_string(&(documents, others, log)).unwrap()
        };
        let before = written(&state);
        for tab in BuilderTab::ALL {
            state.active_tab = *tab;
            let ctx = egui::Context::default();
            ctx.memory_mut(|m| m.set_everything_is_visible(true)); // the folded sections too
            for _ in 0..2 {
                let _ = ctx.run(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| show_active_panel(ui, &mut state));
                });
            }
            let after = written(&state);
            let same = before.bytes().zip(after.bytes());
            let same = same.take_while(|(a, b)| a == b).count();
            let around = |s: &str| {
                let bytes = s.as_bytes();
                let part = same.saturating_sub(150)..(same + 50).min(bytes.len());
                String::from_utf8_lossy(&bytes[part]).into_owned()
            };
            assert!(
                before == after,
                "drawing {} (low: {low:?}) changes\n{}\ninto\n{}",
                tab.label(),
                around(&before),
                around(&after)
            );
        }
    }
}

fn draw(
    ctx: &egui::Context,
    state: &mut BuilderState,
    events: Vec<egui::Event>,
) -> Vec<egui::epaint::ClippedShape> {
    let input = egui::RawInput {
        events,
        ..Default::default()
    };
    let output = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| show_active_panel(ui, state));
    });
    output.shapes
}

fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    }
}

/// Clicks on the first place in the active tab that shows exactly this text.
fn click(ctx: &egui::Context, state: &mut BuilderState, text: &str) {
    draw(ctx, state, Vec::new());
    let shapes = draw(ctx, state, Vec::new());
    let pos = shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Text(t) if t.galley.text() == text => Some(t.visual_bounding_rect().center()),
        _ => None,
    });
    let pos = pos.unwrap_or_else(|| panic!("{text:?} is not shown"));
    for pressed in [true, false] {
        let moved = egui::Event::PointerMoved(pos);
        draw(ctx, state, vec![moved, button(pos, pressed)]);
    }
}

#[test]
fn the_dominance_that_the_user_picks_stays() {
    let mut state = generated();
    let worlds = &state.sector.systems[0].worlds;
    let world = worlds.iter().find(|w| w.factions.len() == 1).unwrap();
    let (id, p) = (world.id.clone(), &world.factions[0]);
    let lock = (id.clone(), p.faction_id.clone(), p.subfaction_id.clone());
    let set = |w: &mut sectorforge::sector_model::GeneratedWorld| {
        w.factions[0].dominance = DominanceState::Influence;
    };
    state.edit_world(id.clone(), set).unwrap();
    state.selection.world_id = Some(id.clone());
    state.active_tab = BuilderTab::Control;
    let ctx = egui::Context::default();
    click(&ctx, &mut state, "Influence");
    click(&ctx, &mut state, "Stronghold");
    paint_one_frame(&mut state);
    let world = state.sector.all_worlds().find(|w| w.id == id).unwrap();
    assert_eq!(world.factions[0].dominance, DominanceState::Stronghold);
    assert!(state.dominance_locked.contains(&lock));
}

#[test]
fn a_conflict_set_by_hand_is_rolled_up_again_when_asked() {
    let mut state = generated();
    state.selection.system_id = Some(state.sector.systems[0].id.clone());
    state.sector.systems[0].conflict.intensity = 77;
    state.active_tab = BuilderTab::System;
    let ctx = egui::Context::default();
    click(&ctx, &mut state, "Conflict");
    click(&ctx, &mut state, "↺  Roll up from worlds");
    let system = &state.sector.systems[0];
    let worlds = sectorforge::conflict::derive_system_conflict(system);
    assert_eq!(system.conflict, worlds);
    state.undo().unwrap();
    assert_eq!(state.sector.systems[0].conflict.intensity, 77);
}

#[test]
fn route_rules_and_world_data_can_be_taken_back() {
    let mut state = generated();
    let catalogs = |s: &BuilderState| serde_json::to_string(&s.snapshot_catalogs()).unwrap();
    for (tab, section, button) in [
        (
            BuilderTab::Routes,
            "How routes are generated",
            "➕  Add modifier",
        ),
        (BuilderTab::Project, "World data", "➕"),
    ] {
        state.active_tab = tab;
        let before = catalogs(&state);
        let ctx = egui::Context::default();
        click(&ctx, &mut state, section);
        click(&ctx, &mut state, button);
        assert_ne!(before, catalogs(&state), "{section}");
        state.undo().unwrap();
        assert_eq!(before, catalogs(&state), "{section}");
    }
}

/// Else a few seconds of dragging push everything before them out of the undo list.
#[test]
fn a_drag_is_one_undo_step() {
    for (tab, label) in [
        (BuilderTab::System, "Count"),
        (BuilderTab::World, "Momentum"),
        (BuilderTab::History, "Severity"),
    ] {
        let mut state = filled(None);
        state.active_tab = tab;
        let ctx = egui::Context::default();
        ctx.memory_mut(|m| m.set_everything_is_visible(true)); // the folded sections too
        let pictures = (0..3).map(|_| draw(&ctx, &mut state, vec![]));
        let shapes = pictures.last().unwrap();
        let mut texts = shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t),
            _ => None,
        });
        texts.find(|t| t.galley.text() == label).unwrap();
        let number = texts.find(|t| t.galley.text().parse::<f32>().is_ok());
        let start = number.unwrap().visual_bounding_rect().center();

        let before = serde_json::to_string(&state.sector).unwrap();
        for drags in 1..=2 {
            draw(&ctx, &mut state, vec![button(start, true)]);
            let mut pos = start;
            for _ in 0..4 {
                pos.x += 10.0;
                draw(&ctx, &mut state, vec![egui::Event::PointerMoved(pos)]);
            }
            draw(&ctx, &mut state, vec![button(pos, false)]);
            draw(&ctx, &mut state, vec![egui::Event::PointerMoved(start)]);
            assert_eq!(state.command_log.len(), drags, "{label}");
        }
        state.undo().unwrap();
        state.undo().unwrap();
        let after = serde_json::to_string(&state.sector).unwrap();
        assert!(after == before, "{label}");
    }
}

#[test]
fn a_preview_replaces_edits_only_after_a_question() {
    let mut state = generated();
    state.active_tab = BuilderTab::Project;
    let ctx = egui::Context::default();
    click(&ctx, &mut state, "Generation");
    for (seed, edited) in [("first", false), ("second", true)] {
        if edited {
            state
                .edit_system(state.sector.systems[0].id.clone(), |s| {
                    s.tags.push("mine".into())
                })
                .unwrap();
        }
        let mut preview = (*state.sector).clone();
        preview.seed = seed.into();
        state.generation.preview.sector = Some(preview);
        click(&ctx, &mut state, "✅  Apply preview");
        assert_eq!(&*state.sector.seed == seed, !edited);
    }
    assert!(matches!(
        state.feedback.modal,
        Some(ModalKind::ConfirmDestructive {
            action: ConfirmAction::ApplyPreview,
            ..
        })
    ));
    crate::builder::panels::generation::apply_preview(&mut state);
    assert_eq!(&*state.sector.seed, "second");
}

#[test]
fn a_long_chronicle_is_only_laid_out_where_it_is_in_view() {
    let mut state = generated();
    let event = state.sector.chronicle.events[0].clone();
    let number = |n| {
        let mut event = event.clone();
        event.id = format!("event {n}");
        event
    };
    state.sector.chronicle.events = (0..5000).map(number).collect();
    state.active_tab = BuilderTab::History;
    let ctx = egui::Context::default();
    click(&ctx, &mut state, "✏  Edit");
    assert_eq!(state.selection.history_event.as_deref(), Some("event 0"));
    let widgets = ctx.viewport(|v| v.prev_pass.used_ids.len());
    assert!(widgets < 1000, "{widgets} widgets");

    click(&ctx, &mut state, "🗑  Delete");
    assert_eq!(state.sector.chronicle.events.len(), 4999);
    state.undo().unwrap();
    assert_eq!(state.sector.chronicle.events[0].id, "event 0");
}

//! What a low window shows of the tabs SEARCH, ITERATIVE, SEGMENTUM and EXPORT, and what long
//! names and long lists do to the others.

use std::time::Duration;

use camino::{Utf8Path, Utf8PathBuf};
use egui::{collapsing_header::CollapsingState, epaint::ClippedShape, Event, Pos2, Rect};
use sectorforge::config::OutputFormat;
use sectorforge::factions::FactionDef;
use sectorforge::random_sector::{build_random_config, SectorSize};
use sectorforge::search::{CandidateReport, SearchOutcome, WishesFile};
use sectorforge::sector_model::{GeneratedSector, HexCoord};
use sectorforge_gui_core::{fonts, theme::Theme};

use super::nav::show_active_panel;
use crate::builder::command::BuilderCommand;
use crate::builder::preview::PreviewJobResult;
use crate::builder::search_run::NewConstraintKind;
use crate::builder::state::{BuilderTab, GenStep, IterativeGenSession, ModalKind};
use crate::builder::BuilderState;

/// What the navigation leaves of a window of 1366 x 650 and of one of 1100 x 650.
const WIDTHS: [f32; 2] = [1120.0, 864.0];
const HEIGHT: f32 = 480.0;

struct Window {
    ctx: egui::Context,
    screen: Rect,
}

impl Window {
    fn new(width: f32) -> Self {
        let ctx = egui::Context::default();
        fonts::install(&ctx);
        Theme::default().apply(&ctx);
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(width, HEIGHT));
        Self { ctx, screen }
    }

    /// Draws the open tab. Returns the texts in view, none of them cut off at its side.
    fn show(&self, state: &mut BuilderState, events: Vec<Event>) -> Vec<(String, Rect)> {
        self.texts(self.draw(state, events))
    }

    /// Draws the open tab until it is still.
    fn draw(&self, state: &mut BuilderState, mut events: Vec<Event>) -> Vec<ClippedShape> {
        let mut shapes = Vec::new();
        for _ in 0..20 {
            let input = egui::RawInput {
                screen_rect: Some(self.screen),
                events: std::mem::take(&mut events),
                ..Default::default()
            };
            let output = self.ctx.run(input, |ctx| {
                let panel = egui::CentralPanel::default().frame(egui::Frame::none());
                panel.show(ctx, |ui| match state.feedback.modal.clone() {
                    Some(ModalKind::ApplySeed { seed, commit }) => {
                        super::search::show_applying(ui, state, &seed, commit);
                    }
                    Some(ModalKind::CommitIterative) => {
                        super::iterative_gen::show_committing(ui, state);
                    }
                    Some(ModalKind::GenerateRandom { .. }) => {
                        super::generate_random::show(ui, state);
                    }
                    _ => show_active_panel(ui, state),
                });
            });
            let still = output.shapes == shapes;
            shapes = output.shapes;
            if still {
                break;
            }
        }
        shapes
    }

    fn texts(&self, shapes: Vec<ClippedShape>) -> Vec<(String, Rect)> {
        let mut texts = Vec::new();
        for shape in shapes {
            let egui::Shape::Text(text) = shape.shape else {
                continue;
            };
            let (rect, view) = (text.visual_bounding_rect(), shape.clip_rect.expand(1.0));
            let (text, view) = (text.galley.text(), view.intersect(self.screen));
            if view.y_range().contains(rect.top()) && view.y_range().contains(rect.bottom()) {
                let field = view.height() < 40.0; // scrolls its text
                let whole = field || rect.right() <= view.right();
                assert!(whole, "“{text}” is cut off: {rect} in {view}");
                texts.push((text.to_string(), rect));
            }
        }
        texts
    }

    /// Opens each folded section, and those in it. None of them is wider than the window or lies
    /// on another one.
    fn unfold(&self, state: &mut BuilderState) -> Vec<ClippedShape> {
        let mut shapes = Vec::new();
        for _ in 0..2 {
            let back = egui::LayerId::background();
            let ids: Vec<_> = self.ctx.viewport(|v| {
                let widgets = v.prev_pass.widgets.get_layer(back);
                widgets.map(|w| w.id).collect()
            });
            for id in ids {
                if let Some(mut section) = CollapsingState::load(&self.ctx, id) {
                    section.set_open(true);
                    section.store(&self.ctx);
                }
            }
            shapes = self.draw(state, vec![]);
        }
        let mut sections = Vec::<Rect>::new();
        for shape in &shapes {
            // A shadow and the box.
            let egui::Shape::Vec(parts) = &shape.shape else {
                continue;
            };
            let Some(egui::Shape::Rect(new)) = parts.last() else {
                continue;
            };
            let (new, view) = (new.rect, shape.clip_rect);
            assert!(new.right() <= view.right() + 1.0, "{new} in {view}");
            let new = new.intersect(view);
            for old in &sections {
                let apart = !old.shrink(2.0).intersects(new.shrink(2.0));
                let inside = |a: &Rect, b: &Rect| a.expand(2.0).contains_rect(*b);
                let right = apart || inside(old, &new) || inside(&new, old);
                assert!(right, "one section lies on another: {old} {new}");
            }
            sections.push(new);
        }
        shapes
    }

    fn click(&self, state: &mut BuilderState, text: &str) -> Vec<(String, Rect)> {
        let texts = self.show(state, vec![]);
        let at = texts.iter().find(|(t, _)| t == text);
        let pos = at.unwrap_or_else(|| panic!("{text} {texts:#?}")).1.center();
        let button = |pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        self.show(state, vec![Event::PointerMoved(pos)]);
        self.show(state, vec![button(true), button(false)])
    }

    fn scroll(&self, state: &mut BuilderState, x: f32, down: f32) -> Vec<(String, Rect)> {
        let wheel = Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -down),
            modifiers: egui::Modifiers::default(),
        };
        let over = Event::PointerMoved(Pos2::new(x, HEIGHT - 100.0));
        self.show(state, vec![over, wheel]);
        self.show(state, vec![])
    }
}

/// Whether one of `texts` begins with `start`.
fn seen(texts: &[(String, Rect)], start: &str) -> bool {
    texts.iter().any(|(t, _)| t.starts_with(start))
}

fn example(tab: BuilderTab) -> BuilderState {
    let dir = Utf8Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/m42_project");
    let mut state = crate::builder::open_project(&dir).unwrap();
    // The folder holds a sector only where somebody has generated it.
    state.sector = GeneratedSector::empty("example", "Example", "seed", 24, 24).into();
    state.active_tab = tab;
    state
}

fn four_hits() -> SearchOutcome {
    let hit = |n, passed| CandidateReport {
        n,
        seed: format!("seed-{n}"),
        passed,
        total_miss: 1.0,
        constraints: vec![],
    };
    SearchOutcome {
        base_seed: "seed".into(),
        budget: 9,
        candidates_evaluated: 4,
        winning: Some(hit(3, true)),
        near_misses: (0..3).map(|n| hit(n, false)).collect(),
        preflight_errors: vec![],
    }
}

#[test]
fn a_found_seed_replaces_unsaved_work_only_after_a_question() {
    let mut state = example(BuilderTab::Search);
    state.search.wishes = Some(WishesFile {
        search: Default::default(),
        constraints: vec![],
    });
    state.search.outcome = Some(four_hits());
    state.sector.seed = "mine".into();
    state.dirty = true;

    let window = Window::new(WIDTHS[1]);
    let finish = |state: &mut BuilderState, seed: &str| {
        let (done, receiver) = std::sync::mpsc::channel();
        let mut found = (*state.sector).clone();
        found.seed = seed.into();
        done.send(PreviewJobResult::Ready(found)).unwrap();
        state.search.applying.as_mut().unwrap().receiver = receiver;
        window.show(state, vec![])
    };
    window.click(&mut state, "👁  View on map");
    let texts = finish(&mut state, "seed-3");
    assert!(seen(&texts, "Your unsaved changes will be lost."));
    assert_eq!(&*state.sector.seed, "mine");
    window.click(&mut state, "Replace my sector");
    assert_eq!(&*state.sector.seed, "seed-3");
    assert_eq!(state.active_tab, BuilderTab::Map);

    // A look at the next one takes no question, until something is edited.
    let look = |state: &mut BuilderState, seed| {
        state.start_search_seed(&window.ctx, seed, false).unwrap();
        finish(state, seed)
    };
    look(&mut state, "seed-4");
    assert_eq!(&*state.sector.seed, "seed-4");
    let add = BuilderCommand::AddSystem {
        coord: HexCoord { q: 0, r: 0 },
        name: "mine".into(),
        result_id: None,
    };
    state.run(add).unwrap();
    let texts = look(&mut state, "seed-5");
    assert!(seen(&texts, "Your unsaved changes will be lost."));
    state.dirty = false; // saved
    let texts = window.show(&mut state, vec![]);
    assert!(seen(&texts, "Your undo history will be lost."));
    assert_eq!(&*state.sector.seed, "seed-4");
}

#[test]
fn the_comparison_takes_the_snapshot_that_was_just_made() {
    let mut state = example(BuilderTab::Diff);
    let window = Window::new(WIDTHS[1]);
    let button = "📸  Snapshot as 'before'";
    window.click(&mut state, button);
    window.click(&mut state, button);
    state.snapshots.remove(0);
    window.click(&mut state, button);
    let [older, newer] = &state.snapshots[..] else {
        panic!("{}", state.snapshots.len());
    };
    assert_ne!(older.name, newer.name);
    assert_eq!(state.diff.before_snapshot.as_ref(), Some(&newer.name));
}

#[test]
fn a_computed_diff_comes_into_view() {
    for width in WIDTHS {
        let mut state = example(BuilderTab::Diff);
        let window = Window::new(width);
        window.scroll(&mut state, 100.0, 300.0);
        window.click(&mut state, "▶  Compute diff");
        let texts = window.show(&mut state, vec![]);
        for text in ["What changed", "Systems  (", "Economy"] {
            assert!(seen(&texts, text), "{width}: {text} {texts:#?}");
        }
    }
}

#[test]
fn a_new_sector_replaces_unsaved_work_only_after_a_warning() {
    let lost = "Your unsaved changes will be lost";
    let tmp = tempfile::tempdir().unwrap();
    let dest = Utf8Path::from_path(tmp.path()).unwrap().join("new");
    let window = Window::new(WIDTHS[1]);

    let mut state = example(BuilderTab::IterativeGen);
    for unsaved in [false, true] {
        state.dirty = unsaved;
        state.feedback.modal = Some(ModalKind::GenerateRandom {
            size: "small".into(),
            custom_w: 8,
            custom_h: 8,
            seed: "seed".into(),
            baseline: "_full".into(),
            error: None,
        });
        assert_eq!(seen(&window.show(&mut state, vec![]), lost), unsaved);
    }
    state.feedback.modal = None;

    let config = state.config.clone();
    let mut session = IterativeGenSession::new(config, "seed".into(), SectorSize::Small);
    session.dest = Some(dest.clone());
    state.iterative_gen = Some(session);
    let before = state.project_path.clone();
    assert!(seen(&window.click(&mut state, "✔  Commit…"), lost));
    window.click(&mut state, "Cancel");
    assert!(state.feedback.modal.is_none() && state.project_path == before);
    window.click(&mut state, "✔  Commit…");
    window.click(&mut state, "Replace my sector");
    while state.feedback.modal.is_some() {
        std::thread::sleep(Duration::from_millis(20));
        window.show(&mut state, vec![]);
    }
    assert_eq!(state.project_path, Some(dest));
    assert_eq!(state.config.project.title, "Random Sector seed");
}

#[test]
fn the_wizard_goes_back_and_forth_and_asks_when_it_has_no_factions() {
    let mut state = example(BuilderTab::IterativeGen);
    state.data_catalogs.factions = None;
    let config = state.config.clone();
    let mut session = IterativeGenSession::new(config, "seed".into(), SectorSize::Small);
    session.dest = Some("never written".into());
    session.current_step = GenStep::Factions;
    session.accepted_through = Some(GenStep::Systems);
    state.iterative_gen = Some(session);
    let window = Window::new(WIDTHS[0]);
    let step = |s: &BuilderState| s.iterative_gen.as_ref().unwrap().current_step;
    fn faction(state: &mut BuilderState) -> &mut FactionDef {
        let session = state.iterative_gen.as_mut().unwrap();
        let catalogs = session.catalogs_override.as_mut().unwrap();
        &mut catalogs.factions.as_mut().unwrap().factions[0]
    }
    let idle = |s: &mut BuilderState| {
        while s.iterative_gen.as_ref().unwrap().is_running() {
            std::thread::sleep(Duration::from_millis(20));
            window.show(s, vec![]);
        }
    };

    window.click(&mut state, "✔  Size & seed");
    assert_eq!(step(&state), GenStep::Size);
    idle(&mut state);
    window.click(&mut state, "○  Factions");
    assert_eq!(step(&state), GenStep::Factions);
    idle(&mut state);

    let asked = window.click(&mut state, "✔  Commit…");
    assert!(seen(&asked, "It has no factions."), "{asked:#?}");
    assert!(!seen(&asked, "Your unsaved changes"));
    window.click(&mut state, "Cancel");

    window.click(&mut state, "✏  Custom faction");
    idle(&mut state);
    let custom = faction(&mut state);
    (custom.default_disposition, custom.weight) = ("".into(), 101.0);
    let whole_list = |style: &mut egui::Style| style.spacing.combo_height = 300.0;
    window.ctx.style_mut(whole_list);
    window.click(&mut state, "(unset)");
    window.click(&mut state, "custom disposition"); // the text field in the list
    window.show(&mut state, vec![Event::Text("wary".into())]);
    let custom = faction(&mut state);
    assert_eq!(&*custom.default_disposition, "wary");
    assert_eq!(custom.weight, 101.0, "looking is not an edit");
}

#[test]
fn a_search_with_every_kind_of_wish_stays_in_view() {
    let mut state = example(BuilderTab::Search);
    let wishes = NewConstraintKind::ALL.iter().map(|k| k.make("orks"));
    state.search.wishes = Some(WishesFile {
        search: Default::default(),
        constraints: wishes.collect(),
    });
    state.search.outcome = Some(four_hits());
    for width in WIDTHS {
        let window = Window::new(width);
        let texts = window.show(&mut state, vec![]);
        for text in [
            "▶  Run search",
            "➕  Add constraint",
            "★ WINNER #3",
            "✅  Apply seed",
            "👁  View on map",
            "#2 · seed-2",
        ] {
            assert!(seen(&texts, text), "{width}: {text} {texts:#?}");
        }
        let texts = window.scroll(&mut state, 100.0, -9000.0);
        assert!(seen(&texts, "Starting seed"), "{width}");
    }
}

#[test]
fn every_step_of_the_wizard_shows_its_fields_and_buttons() {
    let mut state = example(BuilderTab::IterativeGen);
    // The most systems that the largest sector can get.
    let mut config = build_random_config("seed", SectorSize::Custom { dim: 80 });
    config.generation.system_count = 2560;
    let before = toml::to_string(&config.generation).unwrap();
    let size = SectorSize::Custom { dim: 80 };
    state.iterative_gen = Some(IterativeGenSession::new(config, "seed".into(), size));
    state.iterative_gen.as_mut().unwrap().config.generation = toml::from_str(&before).unwrap();
    // A file can hold more than the fields let you enter.
    let regions = state.data_catalogs.regions.as_mut().unwrap();
    (regions.count, regions.mean_size) = (65, 201);
    regions.conditions[0].weight = 101.0;
    for width in WIDTHS {
        let window = Window::new(width);
        for (step, last_field) in [
            (GenStep::Size, "Seed"),
            (GenStep::Placement, "Minimum distance"),
            (GenStep::Regions, "Apply to routes"),
            (GenStep::Systems, "Avoid duplicate types"),
            (GenStep::Factions, "✏  Custom faction"),
            (GenStep::Routes, "Target a mix"),
            (GenStep::Finalize, "Min world presence"),
        ] {
            state.iterative_gen.as_mut().unwrap().current_step = step;
            let texts = window.show(&mut state, vec![]);
            for text in [
                last_field,
                "Preview",
                "◀  Back",
                "▶  Next",
                "✔  Commit…",
                "✖  Cancel",
            ] {
                assert!(seen(&texts, text), "{width}, {step:?}: {text}");
            }
        }
    }
    let session = state.iterative_gen.as_ref().unwrap();
    assert_eq!(
        toml::to_string(&session.config.generation).unwrap(),
        before,
        "looking is not an edit"
    );
    assert!(session.regions_override.is_none());
}

#[test]
fn a_file_of_the_project_tree_opens_as_text_and_is_saved() {
    let tmp = tempfile::tempdir().unwrap();
    let root = Utf8Path::from_path(tmp.path()).unwrap();
    let mut state = example(BuilderTab::Project);
    crate::builder::save_project_as(&mut state, root).unwrap();
    let window = Window::new(WIDTHS[0]);
    for name in ["data", "factions", "relations.toml"] {
        window.click(&mut state, name);
    }
    let mut open = state.toml_editor.open.values_mut();
    let mine = "[relations]\nfeed_conflict = false\n";
    open.next().expect("no text in view").buffer = mine.into();
    super::files::save_all(&mut state).unwrap();
    let saved = std::fs::read_to_string(root.join("data/factions/relations.toml")).unwrap();
    assert_eq!(saved, mine);
}

#[test]
fn a_changed_segmentum_closes_only_after_a_question() {
    let mut state = example(BuilderTab::Segmentum);
    let window = Window::new(WIDTHS[1]);
    window.click(&mut state, "➕  New segmentum…");
    window.click(&mut state, "➕  New segmentum…");
    assert!(state.unsaved_work().is_none() && state.feedback.modal.is_none());
    window.click(&mut state, "➕  Add child");
    window.click(&mut state, "➕  New segmentum…");
    assert!(state.feedback.modal.is_some());
    assert_eq!(state.unsaved_work(), Some("unsaved changes in SEGMENTUM"));
    assert_eq!(state.segmentum.file.unwrap().children.len(), 1);
}

#[test]
fn a_huge_grid_of_a_segmentum_is_not_drawn() {
    let mut state = example(BuilderTab::Segmentum);
    let window = Window::new(WIDTHS[1]);
    window.click(&mut state, "➕  New segmentum…");
    state.segmentum.file.as_mut().unwrap().segmentum.columns = 400;
    let texts = window.scroll(&mut state, 100.0, 9000.0);
    assert!(seen(&texts, "A grid of more than 64"), "{texts:?}");
}

#[test]
fn a_segmentum_is_composed_exported_and_opened_again() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = Utf8Path::from_path(tmp.path()).unwrap();
    let mut child = example(BuilderTab::Segmentum);
    child.config.generation.system_count = 4;
    child.config.outputs.formats = vec![OutputFormat::Json];
    crate::builder::save_project_as(&mut child, &dir.join("child")).unwrap();

    let (json, export) = (
        dir.join("out/segmentum.json"),
        "💾  Export segmentum.json + .md",
    );
    let mut state = example(BuilderTab::Segmentum);
    let window = Window::new(WIDTHS[1]);
    window.click(&mut state, "➕  New segmentum…");
    for n in 0..2 {
        window.click(&mut state, "➕  Add child");
        state.segmentum.file.as_mut().unwrap().children[n].project = dir.join("child");
        window.scroll(&mut state, 100.0, if n == 0 { 300.0 } else { -9000.0 });
    }
    state.segmentum.output_dir = Some(dir.join("out"));
    window.click(&mut state, "▶  Compose");
    while state.segmentum.is_running() {
        std::thread::sleep(Duration::from_millis(20));
        window.show(&mut state, vec![]);
    }
    let texts = window.show(&mut state, vec![]);
    assert!(seen(&texts, "Composed. Sectors: 2"), "{texts:?}");
    super::segmentum::delete_link(&mut state, 0);
    assert!(state.segmentum.has_unsaved_links());
    assert!(seen(&window.click(&mut state, export), "Exported to "));
    assert!(json.is_file() && !state.segmentum.has_unsaved_links());

    // Without its document.
    let mut state = example(BuilderTab::Segmentum);
    super::segmentum::load_composed_json(&mut state, &json);
    let window = Window::new(WIDTHS[1]);
    std::fs::remove_file(&json).unwrap();
    assert!(seen(&window.click(&mut state, export), "Exported to "));
    assert!(json.is_file());
    let texts = window.scroll(&mut state, 100.0, 9000.0);
    assert!(seen(&texts, "➕  Add link"), "{texts:?}");
}

#[test]
fn the_result_of_an_export_stays_in_view_until_the_next_one() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = Utf8Path::from_path(tmp.path()).unwrap();
    std::fs::write(dir.join("file"), "").unwrap();

    let mut state = example(BuilderTab::Export);
    let window = Window::new(WIDTHS[1]);
    let export = |state: &mut BuilderState, dir: Utf8PathBuf| {
        state.export.output_dir = Some(dir);
        window.click(state, "⬇  Export everything");
        while state.export.is_running() {
            std::thread::sleep(Duration::from_millis(20));
            window.show(state, vec![]);
        }
        window.scroll(state, 100.0, 9000.0)
    };
    let texts = export(&mut state, dir.join("file/below"));
    assert!(seen(&texts, "The export failed"), "{texts:?}");
    let texts = export(&mut state, dir.join("good"));
    assert!(seen(&texts, "Exported to "), "{texts:?}");
    assert!(!seen(&texts, "The export failed"));
}

#[test]
fn the_markdown_preview_draws_only_the_lines_in_view() {
    let mut state = example(BuilderTab::Export);
    state.export.md_preview = Some((0..50_000).map(|n| format!("line {n}")).collect());
    let window = Window::new(WIDTHS[0]);
    assert!(seen(
        &window.click(&mut state, "Markdown preview"),
        "line 3"
    ));
    let drawn = window.ctx.fonts(|f| f.num_galleys_in_cache());
    assert!(drawn < 1_000, "{drawn} texts");
}

/// A full sector whose names are longer than any window is wide.
fn long_names() -> BuilderState {
    let mut state = crate::builder::smoke_test::filled(None);
    let long =
        |what: &str| format!("{what} of the Most Holy and Undivided Saint Aurelia ").repeat(4);
    for system in &mut state.sector.systems {
        system.name = long("System").as_str().into();
        for world in &mut system.worlds {
            world.name = long("World").as_str().into();
            world.claims = world.claims.iter().cycle().take(3).cloned().collect();
        }
    }
    for faction in &mut state.sector.factions {
        faction.name = long("Faction").as_str().into();
    }
    for faction in &mut state.data_catalogs.factions.as_mut().unwrap().factions {
        faction.name = long("Faction").as_str().into();
    }
    // "Re-roll" draws a seed of this length.
    state.config.generation.seed = "f".repeat(64);
    state.recompute_hooks();
    state.recompute_missions();
    state.recompute_personae();
    state.recompute_prose();
    let sector = &state.sector;
    let report = sectorforge::derive_interestingness_with(sector, &Default::default());
    state.interestingness_panel.report = Some(report);
    state.analytics.report = Some(sectorforge::analyze_sector(sector));
    state
}

#[test]
fn long_names_push_nothing_out_of_the_window() {
    let mut state = long_names();
    for &tab in BuilderTab::ALL {
        state.active_tab = tab;
        let widths = match tab {
            // A map, a table that scrolls sideways, and slanted text that leans over the edge.
            BuilderTab::Map | BuilderTab::Economy | BuilderTab::Sites => continue,
            BuilderTab::Briefing => continue,
            BuilderTab::Relations => &WIDTHS[..1],
            // The last one gives SYSTEM its narrowest two columns.
            _ => &[WIDTHS[0], WIDTHS[1], 1180.0][..],
        };
        for width in widths {
            let mut window = Window::new(*width);
            window.screen.max.y = 30_000.0;
            window.show(&mut state, vec![]);
            let unfolded = window.unfold(&mut state);
            // Their wide tables scroll sideways.
            if !matches!(
                tab,
                BuilderTab::Control | BuilderTab::Project | BuilderTab::Routes
            ) {
                window.texts(unfolded);
            }
        }
    }
}

#[test]
fn a_long_cast_is_drawn_only_near_the_view() {
    let mut state = crate::builder::smoke_test::filled(None);
    state.active_tab = BuilderTab::Personae;
    let cast = &mut state.personae_report.as_mut().unwrap().personae;
    let one = cast[0].clone();
    *cast = (0..5_000)
        .map(|n| {
            let (id, name) = (format!("persona-{n}").into(), format!("Name {n}"));
            sectorforge::personae::Persona {
                id,
                name,
                ..one.clone()
            }
        })
        .collect();
    let window = Window::new(WIDTHS[0]);
    assert!(seen(&window.show(&mut state, vec![]), "Name 3"));
    let drawn = window.ctx.fonts(|f| f.num_galleys_in_cache());
    assert!(drawn < 1_000, "{drawn} texts");
}

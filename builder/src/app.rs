use crate::builder::panels::{
    self, conflict_resolver, generate_random, generation, iterative_gen, nav, new_project,
    open_project, search, shortcuts, status,
};
use crate::builder::state::ConfirmAction;
use crate::builder::{project_io, BuilderState, BuilderWorkspace, ModalKind};

use sectorforge_gui_core::dialogs;
use sectorforge_gui_core::modal::Keys;
use sectorforge_gui_core::palette;
use sectorforge_gui_core::theme::{self, Theme};
use sectorforge_gui_core::ui_kit;
use sectorforge_gui_core::widgets;

pub struct BuilderApp {
    pub workspace: BuilderWorkspace,
    /// Asks the user a question. Tests answer it themselves, because a window would wait for ever.
    pub confirm: fn(&str) -> bool,
    theme: Theme,
    applied_theme: Option<Theme>,
    /// What a key asked for, such as a save, and was not done yet.
    later: Option<shortcuts::Later>,
    /// Input for the next picture.
    waiting: Vec<egui::Event>,
    /// Whether a field holds a text that the project does not have yet.
    typing: bool,
}

impl BuilderApp {
    pub fn new() -> Self {
        // Sectors must be square (CLAUDE.md): blank scratch state is 8×8, the
        // "Small" preset, so a fresh workspace never starts non-square.
        Self::with_initial_state(BuilderState::new_blank(
            "new-sector",
            "New Sector",
            "seed-1",
            8,
            8,
        ))
    }

    pub fn with_initial_state(state: BuilderState) -> Self {
        Self {
            workspace: BuilderWorkspace::new(state),
            confirm: if cfg!(test) {
                |_| true
            } else {
                dialogs::confirm
            },
            theme: Theme::default(),
            applied_theme: None,
            later: None,
            waiting: Vec::new(),
            typing: false,
        }
    }

    /// Override the active chrome theme before the first frame — equivalent to
    /// picking it from the in-app `Theme:` menu. Used by the builder's
    /// `--theme` capture flag to verify a component across presets.
    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }
}

impl Default for BuilderApp {
    fn default() -> Self {
        Self::new()
    }
}

impl eframe::App for BuilderApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.draw(ctx);
    }

    /// A tap on a touchpad can press and release in one picture. A field stores its text
    /// after the press, and the release may lead to another tab, so it waits for the next one.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        self.waiting.append(&mut input.events);
        let mut down = false;
        let release = self.waiting.iter().position(|event| {
            let egui::Event::PointerButton { pressed, .. } = event else {
                return false;
            };
            down |= pressed;
            down && !pressed
        });
        let rest = release.map(|at| self.waiting.split_off(at));
        input.events = std::mem::replace(&mut self.waiting, rest.unwrap_or_default());
    }

    /// Audit finding #30: guaranteed close-flush. eframe calls `on_exit` once
    /// when the window is closing; flush every open session's pending auto-save
    /// synchronously so the trailing edit of a debounced burst is never lost on
    /// shutdown. Unconditional (ignores the debounce interval) and a no-op for
    /// sessions with no `auto_save_path` or nothing pending.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        for state in self.workspace.iter_mut() {
            state.flush_auto_save();
        }
    }
}

impl BuilderApp {
    fn draw(&mut self, ctx: &egui::Context) {
        if self.applied_theme != Some(self.theme) {
            self.theme.apply(ctx);
            self.applied_theme = Some(self.theme);
        }
        self.pump_active_state(ctx);

        // A field stores its text when it loses the cursor: that comes before a save or another
        // tab, before a window takes the keyboard, and before the program closes. Text that came
        // together with Ctrl+S goes into its field first, so the save waits for a picture without
        // keys.
        let ready = !ctx.input(|i| i.events.iter().any(is_typing));
        let now = self.later.filter(|_| ready);
        let window = self.workspace.active().feedback.modal.is_some();
        let closing = ctx.input(|i| i.viewport().close_requested());
        let field = ctx
            .memory(egui::Memory::focused)
            .filter(|&id| now.is_some() || closing || (window && is_behind_windows(ctx, id)));
        if let Some(field) = field {
            ctx.memory_mut(|m| m.surrender_focus(field));
        }

        // §UO6 P2: tier-1 app chrome. The tab strip and status bar sit on the
        // themed panel fill with explicit padding; the central workspace gets
        // the darker window fill so tier-2 `ui_kit::section` boxes (faint_bg)
        // float against a contrasting backdrop.
        egui::TopBottomPanel::top("builder_workspace_tabs")
            .frame(
                egui::Frame::none()
                    .fill(palette::chrome_panel())
                    .inner_margin(egui::Margin::symmetric(8.0, 6.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    theme::menu(ui, &mut self.theme);
                    ui.separator();
                    self.show_workspace_tabs(ui);
                });
                ui.separator();
                nav::show_top_bar(ui, self.workspace.active_mut());
            });

        egui::TopBottomPanel::bottom("builder_status")
            .frame(
                egui::Frame::none()
                    .fill(palette::chrome_panel())
                    .inner_margin(egui::Margin::symmetric(10.0, 8.0)),
            )
            .show(ctx, |ui| {
                status::show(ui, self.workspace.active_mut());
            });

        // §COLUMNS §6.1: the left cluster nav rail replaces the wrapping 26-tab
        // top strip. SidePanels must be declared before the CentralPanel so they
        // claim their edge first; this one sits between the top/bottom bars and
        // above the active panel's own roster rail. Hidden when collapsed — the
        // `☰` toggle in `nav::show_top_bar` restores it.
        if !self.workspace.active().nav_rail_collapsed {
            egui::SidePanel::left("builder_nav_rail")
                .resizable(false)
                .exact_width(nav::rail_width(ctx))
                .frame(
                    egui::Frame::none()
                        .fill(palette::chrome_panel())
                        .inner_margin(egui::Margin::same(8.0)),
                )
                .show(ctx, |ui| {
                    nav::show_nav_rail(ui, self.workspace.active_mut());
                });
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(palette::chrome_bg())
                    .inner_margin(egui::Margin::same(10.0)),
            )
            .show(ctx, |ui| {
                nav::show_active_panel(ui, self.workspace.active_mut());
            });

        if let Some(now) = now {
            self.later = None;
            let state = self.workspace.active_mut();
            let place = state.current_focus();
            now(state);
            // At another place the field belongs to another entry.
            if let Some(field) = field.filter(|_| state.current_focus() == place) {
                ctx.memory_mut(|m| m.request_focus(field));
            }
        }
        if self.later.is_some() || !self.waiting.is_empty() {
            ctx.request_repaint();
        }

        self.show_modal(ctx);
        ui_kit::keyboard(ctx);
        self.typing = panels::after_picture(ctx);
        if closing {
            self.ask_before_closing(ctx);
        }
    }

    /// Whether closing the program now loses something in one of the tabs.
    #[must_use]
    pub fn has_unsaved_work(&self) -> bool {
        let mut states = self.workspace.iter().map(|(_, state)| state);
        self.typing || states.any(|s| s.unsaved_work().is_some())
    }

    /// Keeps the window open when the user wants to keep unsaved changes. A web page has no such
    /// window: there the browser asks.
    fn ask_before_closing(&self, ctx: &egui::Context) {
        let question = "Close the Builder? Your unsaved changes will be lost.";
        if self.has_unsaved_work() && !(self.confirm)(question) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
    }

    fn pump_active_state(&mut self, ctx: &egui::Context) {
        let state = self.workspace.active_mut();
        self.later = shortcuts::handle(ctx, state).or(self.later);
        project_io::drain_watcher_events(state);
        // A deleted system is not selected any more.
        let there = &state.index.systems;
        let selection = &mut state.selection;
        selection.systems.retain(|id| there.contains_key(id));
        selection.system_id.take_if(|id| !there.contains_key(id));
        // Audit finding #8: if the user has left every catalog-edit tab while a
        // coalescing session is still open, settle it now so the burst lands as
        // one undo entry rather than waiting for a `begin_catalog_session` frame
        // that will not come (the panel is no longer shown). On-tab settle is
        // handled by `begin_catalog_session` itself.
        if !state.active_tab.is_catalog_editor() {
            let _ = state.flush_catalog_session();
        }
        // §39 LD3/LD4: re-derive the active tab's overlay synchronously if a
        // prior mutation left it stale, so the panel about to paint reads a live
        // result this frame (the fast path).
        state.pump_derivations();
        if state.pump_validation() {
            ctx.request_repaint();
        }
        // Audit finding #30: throttled auto-save flush. Per-command writes are
        // now debounced (`trigger_auto_save` only writes once per interval and
        // otherwise marks a pending flag); this catches the trailing edit of a
        // burst once the user goes idle, bounded to one blocking `fs::write`
        // per `AUTO_SAVE_MIN_INTERVAL`. The unconditional close-flush lives in
        // `eframe::App::on_exit`. When a write is still owed but deferred,
        // schedule a repaint after the remaining interval so the flush fires
        // even if no further user input would otherwise drive a frame.
        if let Some(remaining) = state.tick_auto_save() {
            ctx.request_repaint_after(remaining);
        }
    }

    fn show_workspace_tabs(&mut self, ui: &mut egui::Ui) {
        let mut switch_to = None;
        let mut close_active = false;
        ui.horizontal_wrapped(|ui| {
            for (idx, state) in self.workspace.iter() {
                let title = if state.sector.title.is_empty() {
                    state.sector.id.as_ref()
                } else {
                    state.sector.title.as_ref()
                };
                let dirty = if state.has_unsaved_changes() { "*" } else { "" };
                let label = format!("{dirty}{}", short_title(title));
                if ui
                    .selectable_label(idx == self.workspace.active_index(), label)
                    .on_hover_text(title)
                    .clicked()
                {
                    switch_to = Some(idx);
                }
            }
            ui.separator();
            if ui
                .button("+")
                .on_hover_text("New blank workspace")
                .clicked()
            {
                let n = self.workspace.len() + 1;
                self.workspace.push(BuilderState::new_blank(
                    &format!("new-sector-{n}"),
                    &format!("New Sector {n}"),
                    "seed-1",
                    8,
                    8,
                ));
            }
            if self.workspace.len() > 1
                && ui
                    .button("x")
                    .on_hover_text("Close active workspace")
                    .clicked()
            {
                close_active = true;
            }
        });
        if let Some(idx) = switch_to {
            self.workspace.switch_to(idx);
        }
        if close_active {
            self.close_active();
        }
    }

    fn close_active(&mut self) {
        let state = self.workspace.active_mut();
        if let Some(work) = state.unsaved_work() {
            state.feedback.modal = Some(ModalKind::ConfirmDestructive {
                title: "Close workspace?".into(),
                body: format!("“{}” has {work}.", state.sector.title),
                action: ConfirmAction::CloseWorkspace,
            });
        } else {
            let _ = self.workspace.close_active();
        }
    }

    fn show_modal(&mut self, ctx: &egui::Context) {
        let modal = self.workspace.active().feedback.modal.clone();
        // §BEAUTY §6.7: dim + inert the page behind any open modal. Called every
        // frame (even with no modal) so the scrim fades out on close.
        let _ = sectorforge_gui_core::modal::scrim(ctx, modal.is_some());
        // §41 (N5): the Ctrl-K command palette renders its own centered window
        // over the scrim (it needs the raw `Context` for keyboard handling, not
        // an outer `egui::Window`), so it is dispatched here ahead of the generic
        // window router. No-op unless a `CommandPalette` modal is open.
        crate::builder::panels::command_palette::show(ctx, self.workspace.active_mut());
        let Some(modal) = modal else {
            return;
        };
        let title: String = match &modal {
            ModalKind::NewProject { .. } => "New project".into(),
            ModalKind::OpenProject { .. } => "Open project".into(),
            ModalKind::GenerateRandom { .. } => "Random sector".into(),
            ModalKind::NewFromPreset { .. } => "New sector from a preset".into(),
            ModalKind::Message(_) => "Message".into(),
            ModalKind::ConflictResolver { .. } => "External change".into(),
            ModalKind::ApplySeed { .. } => "Found seed".into(),
            ModalKind::CommitIterative => "Iterative sector".into(),
            ModalKind::ConfirmDeleteFaction { .. } => "Delete faction?".into(),
            // §FRIENDLY_PANEL_PASS transform #7: generic confirm for
            // catalogue/config deletes — the window title is carried on the modal.
            ModalKind::ConfirmDestructive { title, .. } => title.clone(),
            _ => return,
        };
        egui::Window::new(title.as_str())
            // §BEAUTY §6.7: the modal window MUST sit in `Order::Foreground` so it
            // renders above the `Order::Middle` scrim. egui's default Window order
            // is also Middle, and a newly-shown / clicked Area auto-bubbles to the
            // top of its order tier (`Area::begin` → `move_to_top`), so a Middle
            // window loses the z-fight to the scrim and gets buried under an
            // (invisible, during fade-in) full-screen backdrop. See `modal::scrim`.
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| match modal {
                ModalKind::NewProject { .. } => {
                    let state = self.workspace.active_mut();
                    let _ = new_project::show(ui, state);
                }
                ModalKind::OpenProject { .. } => {
                    let state = self.workspace.active_mut();
                    let _ = open_project::show(ui, state);
                }
                ModalKind::GenerateRandom { .. } => {
                    let state = self.workspace.active_mut();
                    let _ = generate_random::show(ui, state);
                }
                ModalKind::NewFromPreset { .. } => {
                    generation::show_preset_launcher(ui, &mut self.workspace);
                }
                ModalKind::ConflictResolver { .. } => {
                    let state = self.workspace.active_mut();
                    let _ = conflict_resolver::show(ui, state);
                }
                ModalKind::ApplySeed { seed, commit } => {
                    search::show_applying(ui, self.workspace.active_mut(), &seed, commit);
                }
                ModalKind::CommitIterative => {
                    iterative_gen::show_committing(ui, self.workspace.active_mut());
                }
                ModalKind::Message(message) => {
                    let keys = Keys::new(ui);
                    ui.label(message);
                    let ok = ui.button("OK");
                    if keys.ok(&ok) || keys.cancel(&ok) {
                        self.workspace.active_mut().feedback.modal = None;
                    }
                }
                ModalKind::ConfirmDeleteFaction { id, name } => {
                    let keys = Keys::new(ui);
                    ui.label(format!("Delete “{name}”  ({id}) ?"));
                    // §SPRUCE D3/D7: the irreversibility warning + the Delete button
                    // read in the theme-aware danger colour; Cancel recedes as a ghost.
                    ui.colored_label(
                        palette::danger(),
                        "Removes it from the roster. You can undo this (Ctrl+Z).",
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if keys.cancel(&widgets::ghost_button(ui, "Cancel")) {
                            self.workspace.active_mut().feedback.modal = None;
                        }
                        if widgets::danger_button(ui, "🗑  Delete").clicked() {
                            let state = self.workspace.active_mut();
                            crate::builder::panels::factions::delete_row(state, &id);
                            state.feedback.modal = None;
                        }
                    });
                }
                // §FRIENDLY_PANEL_PASS transform #7: generic confirm window for
                // destructive catalogue/config edits. The panel only
                // *opens* this modal; the mutation runs once, on Yes,
                // via `apply_confirm_action`.
                ModalKind::ConfirmDestructive { body, action, .. } => {
                    let keys = Keys::new(ui);
                    ui.label(body);
                    if action.is_undoable() {
                        ui.label("You can undo this (Ctrl+Z).");
                    } else {
                        ui.colored_label(palette::danger(), "This can't be undone.");
                    }
                    ui.add_space(6.0);
                    // §U4: the confirm button verb adapts to the action — a snapshot
                    // revert reads "Revert", everything else reads "Delete" — so the
                    // shared confirm window never mislabels a rollback.
                    let confirm_label = action.confirm_label();
                    ui.horizontal(|ui| {
                        if keys.cancel(&widgets::ghost_button(ui, "Cancel")) {
                            self.workspace.active_mut().feedback.modal = None;
                        }
                        if widgets::danger_button(ui, confirm_label).clicked() {
                            self.workspace.active_mut().feedback.modal = None;
                            apply_confirm_action(&mut self.workspace, action);
                        }
                    });
                }
                _ => {}
            });
    }
}

fn is_typing(event: &egui::Event) -> bool {
    use egui::Event as E;
    matches!(
        event,
        E::Key { .. } | E::Text(_) | E::Paste(_) | E::Cut | E::Ime(_)
    )
}

/// Whether this widget belongs to the page and not to a window over it.
fn is_behind_windows(ctx: &egui::Context, id: egui::Id) -> bool {
    ctx.read_response(id)
        .is_some_and(|widget| widget.layer_id.order == egui::Order::Background)
}

/// A title for a tab: the other projects and the `+` have to stay in reach.
fn short_title(title: &str) -> String {
    const MAX: usize = 32;
    if title.chars().count() <= MAX {
        return title.into();
    }
    let start: String = title.chars().take(MAX - 1).collect();
    format!("{}…", start.trim_end())
}

/// Dispatch a confirmed [`ModalKind::ConfirmDestructive`] (§FRIENDLY_PANEL_PASS
/// transform #7) to the owning panel's `pub(crate)` delete/clear fn. Centralising
/// dispatch here keeps the mutation off the panels' hot render path:
/// a panel only *opens* the confirm modal, and the edit runs once, on Yes.
fn apply_confirm_action(workspace: &mut BuilderWorkspace, action: ConfirmAction) {
    use crate::builder::panels;
    use ConfirmAction as A;
    let state = workspace.active_mut();
    match action {
        A::DeleteSnapshot(name) => panels::project::delete_snapshot(state, &name),
        A::RevertToSnapshot(name) => panels::project::revert_snapshot(state, &name),
        A::ApplyPreview => panels::generation::apply_preview(state),
        A::ClearSubsectorOverrides => panels::subsectors::clear_all_overrides(state),
        A::DeleteSegmentumChild(i) => panels::segmentum::delete_child(state, i),
        A::DeleteSegmentumLink(i) => panels::segmentum::delete_link(state, i),
        A::CloseSegmentum => state.segmentum = Default::default(),
        A::DeleteWorldGenRow(i) => panels::worlds_editor::delete_gen_row(state, i),
        A::DeleteManualHook(i) => panels::hooks::delete_manual(state, i),
        A::DeleteManualMission(i) => panels::missions::delete_manual(state, i),
        A::DeleteManualPersona(i) => panels::personae::delete_manual(state, i),
        A::DeleteManualSite(i) => panels::sites::delete_manual(state, i),
        A::DeleteRelationPair(i) => panels::relations::delete_pair_override(state, i),
        A::DeleteRelationKindRule(i) => panels::relations::delete_kind_rule(state, i),
        A::DeleteRelationDispositionRule(i) => panels::relations::delete_disposition_rule(state, i),
        A::CloseWorkspace => {
            let _ = workspace.close_active();
        }
        A::OpenProject(path) => panels::open_project::open(state, &path),
        A::DiscardIterative => iterative_gen::cancel(state),
        A::UseMapTheme(name) => panels::map::theme::use_theme(state, &name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::state::{
        BuilderTab, EntityRef, GenStep, IterativeGenSession, PendingPlace, PendingRename,
    };
    use crate::builder::BuilderCommand;
    use camino::{Utf8Path, Utf8PathBuf};
    use eframe::App as _;
    use egui::{pos2, Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2};
    use sectorforge::analytics::FactionShare;
    use sectorforge::random_sector::SectorSize;
    use sectorforge::sector_model::{GeneratedSector, HexCoord};
    use sectorforge::validation::{Severity, ValidationIssue};

    mod fields;

    /// The whole program on a screen that nobody sees.
    struct Screen {
        ctx: egui::Context,
        app: BuilderApp,
        size: Vec2,
        texts: Vec<Text>,
    }

    /// A text in the last picture. Only what is inside `clip` can be seen.
    #[derive(Debug)]
    struct Text {
        text: String,
        rect: Rect,
        clip: Rect,
        /// A text that goes on in the next line begins there further left.
        rows: Vec<Rect>,
    }

    impl Text {
        fn visible(&self) -> Rect {
            self.rect.intersect(self.clip)
        }

        fn covers(&self, other: &Text) -> bool {
            let seen = |t: &Text| -> Vec<Rect> {
                let rows = t.rows.iter().map(|r| r.intersect(t.clip).shrink(1.0));
                rows.filter(|r| r.is_positive()).collect()
            };
            let others = seen(other);
            (seen(self).iter()).any(|a| others.iter().any(|b| a.intersects(*b)))
        }
    }

    impl Screen {
        fn new(state: BuilderState, tab: BuilderTab, size: [f32; 2]) -> Self {
            let ctx = egui::Context::default();
            sectorforge_gui_core::fonts::install(&ctx);
            let mut screen = Self {
                ctx,
                app: BuilderApp::with_initial_state(state),
                size: size.into(),
                texts: Vec::new(),
            };
            screen.state().set_active_tab(tab);
            screen.settle();
            screen
        }

        fn state(&mut self) -> &mut BuilderState {
            self.app.workspace.active_mut()
        }

        fn frame(&mut self, events: Vec<Event>) {
            let mut input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
                events,
                ..Default::default()
            };
            self.app.raw_input_hook(&self.ctx, &mut input);
            let picture = self.ctx.clone().run(input, |ctx| self.app.draw(ctx));
            self.texts.clear();
            let drawn = picture.shapes.into_iter();
            let mut shapes: Vec<_> = drawn.map(|s| (s.clip_rect, s.shape)).collect();
            while let Some((clip, shape)) = shapes.pop() {
                match shape {
                    egui::Shape::Vec(more) => shapes.extend(more.into_iter().map(|s| (clip, s))),
                    egui::Shape::Text(t) => self.texts.push(Text {
                        text: t.galley.text().into(),
                        rect: t.visual_bounding_rect(),
                        clip,
                        rows: t
                            .galley
                            .rows
                            .iter()
                            .map(|r| r.visuals.mesh_bounds.translate(t.pos.to_vec2()))
                            .collect(),
                    }),
                    _ => {}
                }
            }
            self.texts.reverse();
        }

        /// Windows, tables and side panels need some pictures to find their size.
        fn settle(&mut self) {
            for _ in 0..20 {
                self.frame(Vec::new());
            }
        }

        fn press(&mut self, modifiers: Modifiers, key: Key) {
            self.frame(vec![key_event(modifiers, key)]);
            self.settle();
        }

        fn write(&mut self, text: &str) {
            self.frame(vec![Event::Text(text.into())]);
        }

        fn click(&mut self, pos: Pos2) {
            for event in tap(pos) {
                self.frame(vec![event]);
            }
            self.settle();
        }

        #[track_caller]
        fn click_on(&mut self, start: &str) {
            self.click(self.find(start).center());
        }

        /// What a click on the × of the window does: whether the program goes on.
        fn stays_open(&mut self) -> bool {
            let mut input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
                ..Default::default()
            };
            let window = input.viewports.entry(egui::ViewportId::ROOT).or_default();
            window.events.push(egui::ViewportEvent::Close);
            let picture = self.ctx.clone().run(input, |ctx| self.app.draw(ctx));
            let commands = &picture.viewport_output[&egui::ViewportId::ROOT].commands;
            commands.contains(&egui::ViewportCommand::CancelClose)
        }

        /// The place of a text that starts like this.
        #[track_caller]
        fn find(&self, start: &str) -> Rect {
            let found = self.texts.iter().find(|t| t.text.starts_with(start));
            let Some(found) = found else {
                let all: Vec<_> = self.texts.iter().map(|t| &t.text).collect();
                panic!("no {start:?} in {all:#?}");
            };
            found.visible()
        }

        fn says(&self, part: &str) -> bool {
            self.texts
                .iter()
                .any(|t| t.text.contains(part) && t.visible().is_positive())
        }

        /// Two texts of which one covers the other.
        fn overlap(&self) -> Option<(&Text, &Text)> {
            let seen: Vec<&Text> = (self.texts.iter())
                .filter(|t| !t.text.trim().is_empty() && t.visible().is_positive())
                .collect();
            seen.iter().enumerate().find_map(|(i, a)| {
                let b = seen[i + 1..].iter().find(|b| a.covers(b))?;
                Some((*a, *b))
            })
        }
    }

    fn tap(pos: Pos2) -> Vec<Event> {
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        vec![Event::PointerMoved(pos), button(true), button(false)]
    }

    fn key_event(modifiers: Modifiers, key: Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    const LAPTOP: [f32; 2] = [1366.0, 650.0];

    /// A project in the folder `root` with the system "Alpha", which is open in SYSTEM.
    fn saved_project(root: &Utf8Path) -> Screen {
        let mut state = BuilderState::new_blank("s", "S", "seed", 8, 8);
        let id = (state.sector)
            .add_system(HexCoord { q: 0, r: 0 }, "Alpha")
            .unwrap();
        state.index = crate::builder::index::BuilderIndex::rebuild(&state.sector);
        project_io::save_project_as(&mut state, root).unwrap();
        state.focus_entity(EntityRef::System(id));
        Screen::new(state, BuilderTab::System, [1366.0, 2000.0])
    }

    /// A new project in the folder `name` of `root`, with every catalog and no systems.
    fn new_project_in(root: &Utf8Path, name: &str) -> BuilderState {
        let options = project_io::NewProjectOptions {
            dest: root.join(name),
            id: name.into(),
            title: name.into(),
            seed: "seed".into(),
            width: 8,
            height: 8,
            preset: None,
        };
        project_io::new_project(options).unwrap()
    }

    fn name_in(state: &BuilderState) -> &str {
        &state.sector.systems[0].name
    }

    /// Puts the cursor behind the name of the system.
    fn click_into_the_name(screen: &mut Screen) {
        let label = screen.find("Name");
        let field = (screen.texts.iter())
            .filter(|t| t.text == "Alpha" && (t.rect.center().y - label.center().y).abs() < 8.0)
            .map(|t| t.rect)
            .find(|r| r.left() > label.right())
            .expect("no field");
        screen.click(pos2(field.right() + 20.0, field.center().y));
        assert!(screen.ctx.memory(|m| m.focused().is_some()));
    }

    #[test]
    fn ctrl_s_saves_also_the_text_that_is_just_being_typed() {
        let dir = tempfile::tempdir().unwrap();
        let root = Utf8PathBuf::from_path_buf(dir.path().to_path_buf()).unwrap();
        let mut screen = saved_project(&root);
        let on_disk = |name: &str| {
            let sector = sectorforge::fs::read_to_string(root.join("out/sector.json")).unwrap();
            sector.contains(&format!("\"{name}\""))
        };

        click_into_the_name(&mut screen);
        // A fast hand: the last letter and the key come in one picture.
        screen.frame(vec![
            Event::Text(" Prime".into()),
            key_event(Modifiers::COMMAND, Key::S),
        ]);
        screen.settle();
        assert!(on_disk("Alpha Prime"));
        assert!(!screen.app.has_unsaved_work());

        // The cursor is still there, to go on.
        screen.write("!");
        assert_eq!(name_in(screen.state()), "Alpha Prime");
        screen.press(Modifiers::COMMAND, Key::S);
        assert!(on_disk("Alpha Prime!"));

        // A window that asks something has the keyboard.
        screen.write("?");
        screen.state().feedback.modal = Some(ModalKind::Message("Sure?".into()));
        screen.settle();
        screen.press(Modifiers::COMMAND, Key::S);
        assert_eq!(name_in(screen.state()), "Alpha Prime!?");
        assert!(on_disk("Alpha Prime!"));
    }

    #[test]
    fn leaving_a_tab_stores_the_text_first() {
        let dir = tempfile::tempdir().unwrap();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        for by_key in [true, false] {
            let mut screen = saved_project(root);
            click_into_the_name(&mut screen);
            screen.write(" Prime");
            let leave = if by_key {
                vec![key_event(Modifiers::ALT, Key::ArrowLeft)]
            } else {
                tap(screen.find("MAP").center())
            };
            screen.frame(leave);
            screen.settle();
            assert_ne!(screen.state().active_tab, BuilderTab::System);
            assert_eq!(name_in(screen.state()), "Alpha Prime");
        }
    }

    #[test]
    fn a_window_takes_the_keyboard_from_the_field_behind_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = Utf8PathBuf::from_path_buf(dir.path().to_path_buf()).unwrap();
        let mut screen = saved_project(&root);
        click_into_the_name(&mut screen);
        screen.write("bet");
        screen.state().feedback.modal = Some(ModalKind::Message("Look".into()));
        screen.settle();
        screen.write("x");
        screen.press(Modifiers::NONE, Key::Enter);
        assert!(screen.state().feedback.modal.is_none());
        assert_eq!(name_in(screen.state()), "Alphabet");
    }

    #[test]
    fn a_message_closes_with_both_keys_and_a_delete_waits_for_its_button() {
        let blank = || BuilderState::new_blank("s", "S", "seed", 8, 8);
        let mut screen = Screen::new(blank(), BuilderTab::Project, LAPTOP);
        for key in [Key::Enter, Key::Escape] {
            screen.state().feedback.modal = Some(ModalKind::Message("Done".into()));
            screen.settle();
            screen.press(Modifiers::NONE, key);
            assert!(screen.state().feedback.modal.is_none(), "{key:?}");
        }

        screen.app.workspace.push(blank());
        let asked = [
            ModalKind::ConfirmDestructive {
                title: "Close?".into(),
                body: "Not saved.".into(),
                action: ConfirmAction::CloseWorkspace,
            },
            ModalKind::ConfirmDeleteFaction {
                id: "f".into(),
                name: "F".into(),
            },
        ];
        for question in asked {
            screen.state().feedback.modal = Some(question);
            screen.settle();
            screen.press(Modifiers::NONE, Key::Enter);
            assert!(screen.state().feedback.modal.is_some());
            screen.press(Modifiers::NONE, Key::Escape);
            assert!(screen.state().feedback.modal.is_none());
            assert_eq!(screen.app.workspace.len(), 2);
        }
    }

    #[test]
    fn place_and_rename_take_the_name_and_enter() {
        let state = BuilderState::new_blank("s", "S", "seed", 8, 8);
        let mut screen = Screen::new(state, BuilderTab::Map, LAPTOP);
        screen.state().drag.pending_place = Some(PendingPlace {
            coord: HexCoord { q: 1, r: 1 },
            name: "New".into(),
        });
        screen.settle();
        screen.write(" Hope");
        screen.press(Modifiers::NONE, Key::Enter);
        assert_eq!(name_in(screen.state()), "New Hope");

        let id = screen.state().sector.systems[0].id.clone();
        for (key, name) in [(Key::Escape, "New Hope"), (Key::Enter, "New Hopes")] {
            screen.state().drag.pending_rename = Some(PendingRename {
                id: id.clone(),
                text: "New Hope".into(),
            });
            screen.settle();
            screen.write("s");
            screen.press(Modifiers::NONE, key);
            assert!(screen.state().drag.pending_rename.is_none());
            assert_eq!(name_in(screen.state()), name);
        }
    }

    #[test]
    fn the_command_palette_shows_why_an_action_failed() {
        let dir = tempfile::tempdir().unwrap();
        let root = Utf8PathBuf::from_path_buf(dir.path().to_path_buf()).unwrap();
        sectorforge::fs::write(root.join("file"), "").unwrap();
        let mut state = BuilderState::new_blank("s", "S", "seed", 8, 8);
        state.project_path = Some(root.join("file/project"));
        let mut screen = Screen::new(state, BuilderTab::Project, LAPTOP);

        screen.press(Modifiers::COMMAND, Key::K);
        screen.write("save project");
        screen.press(Modifiers::NONE, Key::Enter);
        assert!(screen.says("Save failed"), "{:?}", screen.texts);
    }

    #[test]
    fn long_texts_of_a_project_stay_in_their_place() {
        let mut state = BuilderState::new_blank("s", "S", "seed", 8, 8);
        let long = "The Most Holy and Undivided Sector of Saint Aurelia ".repeat(4);
        state.sector.title = long.as_str().into();
        state.config.project.title = long.clone();
        state.project_path = Some(format!("/Projects/{long}").into());
        state.config.project.description = Some(long);
        let mut screen = Screen::new(state, BuilderTab::Project, LAPTOP);
        for width in [1366.0, 1920.0] {
            screen.size.x = width;
            screen.settle();
            // In the first row, beside the tab.
            let more = screen.find("+");
            assert!(more.right() < 600.0 && more.bottom() < 50.0, "{more:?}");
            let next_column = screen.find("Project tree").left();
            let details: Vec<_> = (screen.texts.iter())
                .filter(|t| t.text.starts_with("The Most") && t.rect.top() > 50.0)
                .collect();
            assert_eq!(details.len(), 2);
            assert!(
                details.iter().all(|t| t.rect.right() < next_column),
                "{details:?}"
            );
            // The path is the last thing in the status bar and leaves the others their place.
            assert!(screen.says("not checked yet") && screen.says("deriv "));
            let path = screen
                .texts
                .iter()
                .find(|t| t.text.starts_with("project: "));
            assert!(path.unwrap().rect.right() < width, "{path:?}");
        }
    }

    #[test]
    fn each_tab_keeps_its_own_place_when_it_is_scrolled() {
        let screen = || {
            let mut state = crate::builder::smoke_test::filled(None);
            // Else the status bar can say "not checked yet" in one of the two pictures only.
            state.feedback.validation_debounce = std::time::Duration::ZERO;
            Screen::new(state, BuilderTab::Project, LAPTOP)
        };
        let open = |screen: &mut Screen, tab| -> Vec<Rect> {
            screen.state().set_active_tab(tab);
            screen.settle();
            let texts = screen.texts.iter().filter(|t| !t.text.is_empty());
            texts.map(|t| t.rect).collect()
        };
        let (mut still, mut scrolled) = (screen(), screen());
        let first = open(&mut still, BuilderTab::System);
        for tab in [BuilderTab::System, BuilderTab::World, BuilderTab::Control] {
            assert_eq!(open(&mut still, tab), open(&mut scrolled, tab), "{tab:?}");
            for x in [400.0, 900.0] {
                let wheel = Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -300.0),
                    modifiers: Modifiers::NONE,
                };
                scrolled.frame(vec![Event::PointerMoved(pos2(x, 500.0)), wheel]);
                scrolled.frame(vec![Event::PointerGone]);
            }
        }
        assert_ne!(open(&mut scrolled, BuilderTab::System), first);
    }

    /// The lists draw only what is near the view, and the Tab key finds only what is drawn.
    #[test]
    fn the_tab_key_goes_through_a_long_list_to_its_end() {
        let mut state = crate::builder::smoke_test::filled(None);
        state.nav_rail_collapsed = true;
        state.sector.systems.truncate(8);
        let world = state.sector.systems[7].worlds.last_mut().unwrap();
        world.name = "The last one".into();
        let cast = &mut state.personae_report.as_mut().unwrap().personae;
        cast.truncate(30);
        cast[29].name = "The last one".into();
        let mut screen = Screen::new(state, BuilderTab::World, LAPTOP);
        for tab in [BuilderTab::World, BuilderTab::Personae] {
            screen.state().set_active_tab(tab);
            let reached = (0..60).any(|_| {
                screen.frame(vec![key_event(Modifiers::NONE, Key::Tab)]);
                (0..8).for_each(|_| screen.frame(vec![]));
                let focused = screen.ctx.memory(|m| m.focused());
                let row = focused.and_then(|id| screen.ctx.read_response(id));
                let seen = row.map_or(Rect::NOTHING, |row| row.interact_rect);
                let mut names = screen.texts.iter().filter(|t| t.text == "The last one");
                names.any(|name| seen.contains_rect(name.rect))
            });
            assert!(reached, "{tab:?}");
        }
    }

    #[test]
    fn a_number_arrives_as_it_is_typed() {
        let state = BuilderState::new_blank("s", "S", "seed", 8, 8);
        let mut screen = Screen::new(state, BuilderTab::Analytics, LAPTOP);
        screen.click(screen.find("0.50").center());
        for letter in [".", "2", "5"] {
            screen.write(letter);
        }
        screen.press(Modifiers::NONE, Key::Tab);
        assert_eq!(screen.state().analytics.config.warn_faction_share, 0.25);
    }

    #[test]
    fn the_table_of_all_systems_in_economy_covers_nothing() {
        let mut state = crate::builder::smoke_test::filled(None);
        state.selection.world_id = None; // its fields would push the table far down
        let screen = Screen::new(state, BuilderTab::Economy, [1366.0, 4000.0]);
        assert!(screen.says("Supply"));
        assert!(screen.overlap().is_none(), "{:?}", screen.overlap());
    }

    #[test]
    fn the_faction_table_keeps_its_place_at_every_width() {
        let mut state = BuilderState::new_blank("s", "S", "seed", 8, 8);
        let mut report = sectorforge::analyze_sector_with(&state.sector, &state.analytics.config);
        report.faction_balance.top_factions = ["Adeptus Administratum", "Cult of the Rotten Saint"]
            .map(|name| FactionShare {
                faction_id: "a_faction_with_a_long_identifier".into(),
                name: name.into(),
                kind: "imperial administration".into(),
                total_projection: 12345.6,
                share: 0.5,
                world_presence_count: 123,
                system_presence_count: 123,
            })
            .into();
        state.analytics.report = Some(report);
        let mut screen = Screen::new(state, BuilderTab::Analytics, [1100.0, 2000.0]);
        for width in (1100..=1920).step_by(20) {
            screen.size.x = width as f32;
            screen.settle();
            assert!(screen.says("Cult of the"), "{width}");
            assert!(
                screen.overlap().is_none(),
                "{width}: {:?}",
                screen.overlap()
            );
        }
    }

    #[test]
    fn validation_runs_shows_the_whole_message_and_opens_the_file() {
        let dir = Utf8Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/m42_project");
        let state = project_io::open_project(&dir).unwrap();
        let mut screen = Screen::new(state, BuilderTab::Validation, LAPTOP);
        screen.click(screen.find("🔄  Re-validate").center());
        let report = screen.state().validation_report.as_mut().expect("no check");

        report.errors = vec![ValidationIssue {
            code: "LONG".into(),
            message: "unknown faction ".repeat(20),
            path: Some("relations.pair_overrides[0]".into()),
            severity: Severity::Error,
        }];
        screen.settle();
        screen.click(screen.find("relations (1)").center());
        let message = (screen.texts.iter())
            .find(|t| t.text.starts_with("unknown faction"))
            .unwrap();
        assert_eq!(message.visible().width(), message.rect.width());
        screen.click(message.visible().center());
        let open = screen.find("▸  Open data/factions/relations.toml");
        assert!(open.right() < LAPTOP[0]);
        screen.click(open.center());
        assert!(
            screen.says("[[relations.pair_overrides]]"),
            "{:?}",
            screen.texts
        );
    }

    #[test]
    fn a_changed_text_closes_only_after_a_save_or_a_revert() {
        let dir = tempfile::tempdir().unwrap();
        let mut screen = saved_project(Utf8Path::from_path(dir.path()).unwrap());
        let file = "sectorforge.toml";
        screen.state().selected_file = Some(file.into());
        screen.state().set_active_tab(BuilderTab::Project);
        ui_kit::open_section(&screen.ctx, &["proj_files"]);
        screen.settle();
        let open = screen.state().toml_editor.open.get_mut(file).unwrap();
        open.buffer.push_str("# mine");
        screen.state().config.project.title = "Another title".into();
        project_io::save_project(screen.state()).unwrap();
        screen.settle();

        screen.click(screen.find("×").center());
        assert!(screen.state().toml_editor.open.contains_key(file));
        screen.click(screen.find("↩  Revert").center());
        let text = &screen.state().toml_editor.open[file].buffer;
        assert!(text.contains("Another title"), "{text}");
        screen.click(screen.find("×").center());
        assert!(screen.state().toml_editor.open.is_empty());
    }

    #[test]
    fn an_empty_map_leads_to_the_next_step() {
        let blank = BuilderState::new_blank("s", "S", "seed", 8, 8);
        let dir = Utf8Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/m42_project");
        let mut with_data = project_io::open_project(&dir).unwrap();
        with_data.sector_mut().systems.clear(); // generated on some computers
        for (state, next) in [
            (blank, "➕  New project…"),
            (with_data, "🔄  Regenerate preview"),
        ] {
            let mut screen = Screen::new(state, BuilderTab::Map, LAPTOP);
            screen.click(screen.find("Go to PROJECT").center());
            screen.settle();
            assert!(screen.says(next), "{:?}", screen.texts);
        }
    }

    #[test]
    fn a_changed_workspace_closes_only_after_a_question() {
        let mut app = BuilderApp::new();
        app.workspace
            .push(BuilderState::new_blank("b", "B", "seed", 8, 8));
        app.workspace.active_mut().dirty = true;

        app.close_active();

        assert_eq!(app.workspace.len(), 2);
        let asked = app.workspace.active_mut().feedback.modal.take();
        let Some(ModalKind::ConfirmDestructive { action, .. }) = asked else {
            panic!("no question: {asked:?}");
        };
        apply_confirm_action(&mut app.workspace, action);
        assert_eq!(app.workspace.len(), 1);
    }

    /// Goes through every way in which something else takes the place of the open sector.
    #[test]
    fn nothing_replaces_unsaved_work_without_a_question() {
        let dir = tempfile::tempdir().unwrap();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        new_project_in(root, "mine");
        new_project_in(root, "other");
        let preview = |s: &mut Screen| {
            let sector = GeneratedSector::empty("found", "Found", "found", 8, 8);
            s.state().generation.preview.sector = Some(sector);
            ui_kit::open_section(&s.ctx, &["proj_generation", "gen_live_preview"]);
            s.settle();
            s.click_on("✅  Apply preview");
        };

        // How it starts, and the button that says yes in a window that only asks.
        type Way<'a> = (&'a str, &'a dyn Fn(&mut Screen), Option<&'a str>);
        let ways: [Way; 8] = [
            ("new", &|s| s.click_on("➕  New project…"), None),
            ("open", &|s| s.click_on("📂  Open project…"), None),
            ("random", &|s| s.click_on("🎲  Random sector…"), None),
            (
                "recent",
                &|s| {
                    let path = root.join("other");
                    crate::builder::panels::open_project::ask_to_open(s.state(), path);
                },
                Some("📂  Open"),
            ),
            (
                "wizard",
                &|s| {
                    let config = s.state().config.clone();
                    let mut session =
                        IterativeGenSession::new(config, "seed".into(), SectorSize::Small);
                    session.dest = Some(root.join("wizard"));
                    s.state().iterative_gen = Some(session);
                    s.state().set_active_tab(BuilderTab::IterativeGen);
                    s.settle();
                    s.click_on("✔  Commit…");
                },
                None,
            ),
            (
                "found seed",
                &|s| {
                    let ctx = s.ctx.clone();
                    s.state().start_search_seed(&ctx, "found", true).unwrap();
                },
                None,
            ),
            ("preview", &preview, Some("Replace my sector")),
            (
                "tab",
                &|s| {
                    let blank = BuilderState::new_blank("b", "B", "seed", 8, 8);
                    s.app.workspace.push(blank);
                    s.app.workspace.switch_to(0);
                    s.settle();
                    s.click_on("x");
                },
                Some("✖  Close"),
            ),
        ];
        for (name, start, yes) in ways {
            for unsaved in [false, true] {
                let mut state = project_io::open_project(&root.join("mine")).unwrap();
                let add = BuilderCommand::AddSystem {
                    coord: HexCoord { q: 1, r: 1 },
                    name: "Alpha".into(),
                    result_id: None,
                };
                state.run(add).unwrap();
                state.dirty = unsaved;
                let mut screen = Screen::new(state, BuilderTab::Project, [1366.0, 2000.0]);

                let begin = |screen: &mut Screen| {
                    start(screen);
                    screen.settle();
                    // A saved project can still lose its undo history.
                    let lost = screen.says("unsaved changes will be lost")
                        || screen.says("has unsaved changes");
                    assert_eq!(lost, unsaved, "{name}: {:#?}", screen.texts);
                };
                begin(&mut screen);
                if !unsaved {
                    continue;
                }
                screen.press(Modifiers::NONE, Key::Escape);
                assert!(screen.state().feedback.modal.is_none(), "{name}");
                assert_eq!(name_in(screen.state()), "Alpha", "{name}");
                let Some(yes) = yes else { continue };
                begin(&mut screen);
                let button = screen.texts.iter().find(|t| t.text == yes).unwrap();
                screen.click(button.rect.center());
                assert!(screen.state().sector.systems.is_empty(), "{name}");
            }
        }

        // A preview leaves the settings alone, so changed settings are no reason to ask.
        let mut state = project_io::open_project(&root.join("mine")).unwrap();
        state.mark_file_dirty("sectorforge.toml");
        let mut screen = Screen::new(state, BuilderTab::Project, [1366.0, 2000.0]);
        preview(&mut screen);
        assert!(screen.says("The preview is your sector now."));
    }

    #[test]
    fn the_window_stays_open_when_the_user_keeps_unsaved_changes() {
        let dir = tempfile::tempdir().unwrap();
        let mut screen = saved_project(Utf8Path::from_path(dir.path()).unwrap());
        screen.app.confirm = |_| panic!("nothing is unsaved");
        assert!(!screen.stays_open());

        // Also text that has not left its field. A web page has to know it before it is asked.
        click_into_the_name(&mut screen);
        assert!(!screen.app.has_unsaved_work());
        screen.write(" Prime");
        assert!(screen.app.has_unsaved_work());
        screen.app.confirm = |_| false;
        assert!(screen.stays_open());
        assert_eq!(name_in(screen.state()), "Alpha Prime");

        // Also in a tab that is not in front.
        let blank = BuilderState::new_blank("b", "B", "seed", 8, 8);
        screen.app.workspace.push(blank);
        assert!(screen.stays_open());
        screen.app.confirm = |_| true;
        assert!(!screen.stays_open());
    }

    #[test]
    fn the_wizard_keeps_its_sector_until_the_user_discards_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        let mut screen = Screen::new(new_project_in(root, "p"), BuilderTab::Project, LAPTOP);
        let wizard = |s: &mut Screen| {
            let session = s.state().iterative_gen.as_ref();
            session.map(|w| (w.root_seed.clone(), w.current_step))
        };
        let open_wizard = |s: &mut Screen| {
            s.click_on("PROJECT");
            s.click_on("🗺  Iterative sector…");
        };

        // Nothing is done yet, so there is nothing to ask.
        open_wizard(&mut screen);
        assert!(wizard(&mut screen).is_some());
        screen.click_on("✖  Cancel");
        assert!(wizard(&mut screen).is_none());

        open_wizard(&mut screen);
        screen.click_on("▶  Next");
        let under_way = wizard(&mut screen);
        assert_eq!(under_way.as_ref().unwrap().1, GenStep::Placement);
        let work = Some("unsaved changes in ITERATIVE");
        assert_eq!(screen.state().unsaved_work(), work);

        open_wizard(&mut screen);
        assert_eq!(screen.state().active_tab, BuilderTab::IterativeGen);
        assert_eq!(wizard(&mut screen), under_way);

        screen.click_on("✖  Cancel");
        screen.press(Modifiers::NONE, Key::Escape);
        assert_eq!(wizard(&mut screen), under_way);
        screen.click_on("✖  Cancel");
        screen.click_on("✖  Discard");
        assert!(wizard(&mut screen).is_none());
        assert!(screen.state().unsaved_work().is_none());
    }

    #[test]
    fn a_failed_try_leaves_the_form_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        let blank = BuilderState::new_blank("s", "S", "seed", 8, 8);
        let mut screen = Screen::new(blank, BuilderTab::Project, LAPTOP);

        for (folder, why) in [("", "already exists"), ("free", "no-such-preset")] {
            screen.state().feedback.modal = Some(ModalKind::NewFromPreset {
                preset_id: "no-such-preset".into(),
                dest: root.join(folder),
                seed: "my own seed".into(),
                error: None,
            });
            screen.settle();
            screen.click_on("🚀  Create and open");
            assert!(screen.says("Couldn't create the new sector"));
            assert!(screen.says(why), "{:#?}", screen.texts);
            assert!(screen.says("my own seed"));
        }

        screen.state().feedback.modal = Some(ModalKind::GenerateRandom {
            size: "small".into(),
            custom_w: 8,
            custom_h: 8,
            seed: "my own seed".into(),
            baseline: "_full".into(),
            error: None,
        });
        let (size, dest) = (SectorSize::Small, root.join("random"));
        let preset = "no-such-preset".to_string();
        let ctx = screen.ctx.clone();
        let job = &mut screen.state().random_gen;
        job.spawn(&ctx, size, preset, "my own seed".into(), dest);
        while screen.state().random_gen.is_running() {
            std::thread::sleep(std::time::Duration::from_millis(20));
            screen.settle();
        }
        screen.settle();
        assert!(screen.says("no-such-preset"), "{:#?}", screen.texts);
        assert!(screen.says("my own seed"));
    }
}

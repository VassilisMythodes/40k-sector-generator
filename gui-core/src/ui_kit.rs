//! §UO — shared chrome widgets for the builder and viewer.
//!
//! Two tiers the panels were missing (see [docs/UI_OVERHAUL.md] `§UO3.4`):
//!
//! - **Section containers** — [`section`] / [`collapsing_section`]: a titled,
//!   framed, bordered box that groups related controls. Replaces the bare
//!   `CollapsingHeader` + `ui.separator()` pattern that left panels reading as
//!   one flat wall of widgets.
//! - **Field rows** — [`labeled`]: an aligned label-left / control-right row.
//!
//! Plus [`combo`] (a pre-sized dropdown). The mono text helpers for tabular
//! panels ([`crate::info_panel`]'s `title`/`section`/`body`/`dim`) live there
//! directly — they had no other caller.
//!
//! Everything reads the active theme — `Frame::group` paints the themed border
//! for free, and the text helpers pull
//! [`crate::palette::chrome_text`] / [`chrome_text_dim`](crate::palette::chrome_text_dim).
//! **No dependency on `BuilderState`** — same rule as [`crate::nav`]; these
//! take `&mut Ui` and plain data only.
//!
//! [docs/UI_OVERHAUL.md]: the UI overhaul playbook.

use egui::{Color32, Frame, Margin, RichText, Ui, WidgetText};

use crate::{design, palette};

/// Proportional text scale (`§UO3.1`), now sourced from [`crate::design`] (the
/// §DESIGN token module) so there is a single scale across the global chrome and
/// bespoke components. Re-exported here so the existing `ui_kit::TITLE` call
/// sites (e.g. [`crate::info_panel`]) keep working unchanged.
pub use crate::design::{BODY, DIM, SECTION, TITLE};

// ── tier-2: section containers ──────────────────────────────────────────────

/// A titled, framed, bordered section box (always open). Tier-2 container.
///
/// Returns the closure's value.
pub fn section<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    frame(ui, design::SPACE_MD)
        .show(ui, |ui| {
            ui.label(RichText::new(title).strong().color(palette::chrome_text()));
            ui.add_space(design::SPACE_XS);
            gilt_rule(ui);
            ui.add_space(design::SPACE_SM);
            add(ui)
        })
        .inner
}

/// The box of both kinds of section. In a dark theme the shadow shows through and
/// darkens it. On the light one that made the texts in it hard to read, so there it
/// has the fill of a panel.
fn frame(ui: &Ui, margin: f32) -> Frame {
    let v = ui.visuals();
    Frame::group(ui.style())
        .inner_margin(Margin::same(margin))
        .rounding(design::rounding_md())
        .shadow(design::elev_low(v.dark_mode))
        .fill(if v.dark_mode {
            Color32::TRANSPARENT
        } else {
            v.panel_fill
        })
}

/// §BEAUTY — a hairline brass "gilt" rule beneath a section title, in place of the
/// flat themed `separator()`, so a section header reads like a ruled plate. The
/// accent is the active theme's (via [`design::accent`]), so it recolors across
/// all presets. `&mut Ui` + paint only — no `BuilderState`, same kit rule.
fn gilt_rule(ui: &mut Ui) {
    let accent = design::accent(ui);
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 1.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, 0.0, palette::with_alpha(accent, 130));
}

/// Same framed box as [`section`], but the body collapses. Drop-in replacement
/// for the bare `CollapsingHeader` pattern. `id_source` disambiguates headers
/// that share a title within a panel. Returns the body's value when open.
/// [`open_section`] opens it from elsewhere. A title that is too long is cut off.
pub fn collapsing_section<R>(
    ui: &mut Ui,
    id_source: impl std::hash::Hash,
    title: &str,
    default_open: bool,
    add: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let asked = asked_for(&id_source);
    let scroll_here = ui.data_mut(|d| d.remove_temp::<bool>(asked));
    frame(ui, design::SPACE_SM)
        .show(ui, |ui| {
            let room = ui.available_width() - ui.spacing().indent - ui.spacing().button_padding.x;
            let text = WidgetText::from(RichText::new(title).strong()).into_galley(
                ui,
                Some(egui::TextWrapMode::Truncate),
                room,
                egui::TextStyle::Button,
            );
            let cut = text.elided;
            let section = egui::CollapsingHeader::new(text)
                .id_salt(id_source)
                .default_open(default_open)
                .open(scroll_here.map(|_| true))
                .show(ui, add);
            if cut {
                section.header_response.clone().on_hover_text(title);
            }
            if scroll_here == Some(true) {
                section.header_response.scroll_to_me(Some(egui::Align::TOP));
            }
            section.body_returned
        })
        .inner
}

/// Opens the [`collapsing_section`]s with these ids, one inside the other, and
/// scrolls to the last one, as soon as they are drawn. For a button on another tab
/// that leads there.
pub fn open_section(ctx: &egui::Context, path: &[&str]) {
    for (i, id_source) in path.iter().enumerate() {
        let scroll_here = i + 1 == path.len();
        ctx.data_mut(|d| d.insert_temp(asked_for(id_source), scroll_here));
    }
}

fn asked_for(id_source: &impl std::hash::Hash) -> egui::Id {
    egui::Id::new(("open_section", id_source))
}

// ── tier-3: field row ───────────────────────────────────────────────────────

/// An aligned label-left / control-right row: the fixed label column carries a
/// hover tooltip (`help`) and sits at a 140px width, so stacked rows line up.
/// This is the standard builder/viewer panel field row (IMPROVEMENT_REVIEW E3 /
/// E-S1): it was copy-pasted as a private `fn labeled` in 33 panel files before
/// being hoisted here. A long text on the right goes on in the next line.
pub fn labeled(ui: &mut Ui, label: &str, help: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let h = ui.spacing().interact_size.y;
        ui.add_sized(
            [140.0, h],
            egui::Label::new(RichText::new(label).color(palette::chrome_text_dim())),
        )
        .on_hover_text(help);
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
        add(ui);
    });
}

// ── tier-2.5: responsive multi-column + reading-width (§COLUMNS) ─────────────

/// Like [`egui::Ui::columns`] but chooses the column count from the available
/// width: up to `want` columns while each keeps ≥ `min_col_w`, otherwise fewer,
/// down to 1. The closure receives a slice of the chosen length — it MUST
/// handle `cols.len() == 1` (everything stacked on a narrow window).
///
/// This is the core fix for the one-column-stack panels: a panel whose sections
/// are independent framed boxes flows them side-by-side on a wide window and
/// collapses cleanly to a single column on a laptop, instead of painting a tall
/// skinny ribbon down the left edge with a vast empty gutter on the right.
pub fn columns_responsive<R>(
    ui: &mut Ui,
    want: usize,
    min_col_w: f32,
    add: impl FnOnce(&mut [Ui]) -> R,
) -> R {
    let spacing = ui.spacing().item_spacing.x;
    let avail = ui.available_width();
    let fit = ((avail + spacing) / (min_col_w + spacing)).floor() as usize;
    let n = fit.clamp(1, want.max(1));
    ui.columns(n, add)
}

/// Constrain `add` to at most 720px and left-align it, so prose / markdown /
/// help text keep a readable line length on a wide window instead of running
/// edge-to-edge.
pub fn reading_column<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let w = ui.available_width().min(720.0);
    ui.allocate_ui(egui::vec2(w, 0.0), |ui| {
        ui.set_width(w);
        add(ui)
    })
    .inner
}

// ── dropdowns ───────────────────────────────────────────────────────────────

/// A pre-sized [`egui::ComboBox`]. Caller chains `.show_ui(ui, |ui| { … })`.
/// Width and height also come from theme spacing (`§UO3.2`); this pins a floor
/// and a consistent id-salt entry point.
pub fn combo(id_source: impl std::hash::Hash, selected: impl Into<WidgetText>) -> egui::ComboBox {
    egui::ComboBox::from_id_salt(id_source)
        .selected_text(selected)
        .width(190.0)
}

/// One entry of a long list in a scroll area: it is drawn only near the part in view, and its
/// room stays empty elsewhere. Entries of one `kind` are equally high, the first one tells it.
pub fn list_entry(ui: &mut Ui, kind: impl std::hash::Hash, add: impl FnOnce(&mut Ui)) {
    let (id, top, view) = (ui.id().with(kind), ui.cursor().top(), ui.clip_rect());
    // One more view above and below, because the Tab key finds only what is drawn.
    let near = view.expand2(egui::vec2(0.0, view.height())).y_range();
    match ui.data(|d| d.get_temp::<f32>(id)) {
        // Both take one automatic id, so the widgets that follow keep theirs.
        Some(height) if top + height < near.min || top > near.max => {
            ui.allocate_space(egui::vec2(0.0, height));
        }
        _ => {
            let height = ui.scope(add).response.rect.height();
            ui.data_mut(|d| d.insert_temp(id, height));
        }
    }
}

// ── keyboard ────────────────────────────────────────────────────────────────

/// Scrolls to the widget that the keyboard moved to. Goes to the end of each scroll area
/// with something to press, and only there: egui lets the next area that ends scroll.
pub fn follow_focus(ui: &Ui) {
    let focused = ui.memory(|m| m.focused());
    let now = ui.ctx().cumulative_pass_nr();
    let since = ui.data_mut(|d| {
        let (last, since) = d.get_temp_mut_or_default::<(Option<egui::Id>, u64)>(ui.id());
        if *last != focused {
            (*last, *since) = (focused, now);
        }
        *since
    });
    // A scroll area has moved three pictures later, and then the one around it can follow.
    let age = now - since;
    if age < 6 {
        ui.ctx().request_repaint();
    }
    if ![0, 3, 6].contains(&age) {
        return;
    }
    // Only what was added to this `ui`.
    let widget = ui.ctx().viewport(|v| {
        let widgets = &v.this_pass.widgets;
        let order = |id| widgets.order(id).map(|(_, order)| order);
        let inside = focused.filter(|&id| order(id) > order(ui.unique_id()));
        inside.and_then(|id| widgets.get(id).copied())
    });
    let Some(widget) = widget else {
        return;
    };
    let (mut rect, view) = (widget.rect, ui.clip_rect());
    // A scroll area inside this one cuts it off, and has to move first.
    if widget.interact_rect != rect.intersect(view) {
        return;
    }
    // What fills the view stays where it is. That may be the scroll area itself.
    let edge = ui.visuals().clip_rect_margin;
    for d in 0..2 {
        if rect.min[d] <= view.min[d] + edge && rect.max[d] >= view.max[d] - edge {
            (rect.min[d], rect.max[d]) = (view.min[d], view.max[d]);
        }
    }
    ui.scroll_to_rect_animation(rect, None, egui::style::ScrollAnimation::none());
}

/// The keyboard of the whole program: the Tab key passes what takes no keys, a ring shows
/// what it has reached, and a number stays as it is until somebody changes it. Call this at
/// the end of each picture. A text field must not keep its text under its own id.
pub fn keyboard(ctx: &egui::Context) {
    let (tab, click) = ctx.input(|i| {
        let tab = i.events.iter().find_map(|event| match event {
            egui::Event::Key {
                key: egui::Key::Tab,
                pressed: true,
                modifiers,
                ..
            } => Some(modifiers.shift),
            _ => None,
        });
        (tab, i.pointer.any_pressed())
    });
    pass_on(ctx, tab);
    let focused = ctx.memory(|m| m.focused());
    keep_number(ctx, focused);
    let ring = ctx.data_mut(|d| {
        let ring = d.get_temp_mut_or_default(egui::Id::new("focus_ring"));
        *ring = (*ring || tab.is_some()) && !click;
        *ring
    });
    let widget = focused.filter(|_| ring);
    let widget = widget.and_then(|id| ctx.read_response(id));
    if let Some(widget) = widget.filter(|w| w.interact_rect.is_positive()) {
        let stroke = egui::Stroke::new(2.0, ctx.style().visuals.hyperlink_color);
        ctx.layer_painter(widget.layer_id).rect_stroke(
            widget.interact_rect.expand(2.0),
            design::RADIUS_SM,
            stroke,
        );
    }
}

/// When the focus leaves a number field, egui reads the number from the text in it, which is
/// rounded. Without that text, which the field renews while it is shown, the number stays.
fn keep_number(ctx: &egui::Context, focused: Option<egui::Id>) {
    ctx.data_mut(|d| {
        let now = focused.and_then(|id| Some((id, d.get_temp::<String>(id)?)));
        let first: &mut Option<(egui::Id, String)> =
            d.get_temp_mut_or_default(egui::Id::new("number_field"));
        if first.as_ref().map(|(id, _)| id) != now.as_ref().map(|(id, _)| id) {
            first.clone_from(&now);
        }
        let untouched = *first == now;
        if let Some(id) = focused.filter(|_| untouched) {
            d.remove_temp::<String>(id);
        }
    });
}

/// egui leads the focus also to a disabled widget, where it gets lost, and to the page
/// behind a window that waits for an answer. This gives it to the next one that takes keys.
fn pass_on(ctx: &egui::Context, tab: Option<bool>) {
    // Backwards, and behind the last widget, the focus moves one picture after the key.
    let id = egui::Id::new("tab_key");
    let before = ctx.data_mut(|d| std::mem::replace(d.get_temp_mut_or_default(id), tab));
    let Some(back) = tab.or(before) else {
        return;
    };
    let layers: Vec<_> = ctx.memory(|m| m.layer_ids().collect());
    let (mut widgets, asking) = ctx.viewport(|v| {
        let all = &v.this_pass.widgets;
        let widgets = layers.iter().flat_map(|l| all.get_layer(*l));
        let widgets: Vec<_> = widgets.filter(|w| w.sense.focusable).copied().collect();
        let mut scrim = all.get_layer(crate::modal::scrim_layer());
        (widgets, scrim.any(|w| w.sense.click))
    });
    if back {
        widgets.reverse();
    }
    let takes_keys = |w: &egui::WidgetRect| {
        w.enabled && (!asking || w.layer_id.order > crate::modal::scrim_layer().order)
    };
    let at = ctx.memory(|m| match m.focused() {
        Some(id) => widgets.iter().position(|w| w.id == id),
        None => {
            let last = widgets.iter().position(|w| m.had_focus_last_frame(w.id));
            let next = last.map_or(0, |i| i + 1);
            // Forwards egui itself starts again at the first one.
            Some(if back && next == widgets.len() {
                0
            } else {
                next
            })
        }
    });
    let at = at.filter(|&i| widgets.get(i).is_some_and(|w| !takes_keys(w)));
    if let Some(at) = at {
        widgets.rotate_left(at);
        if let Some(next) = widgets.iter().find(|w| takes_keys(w)) {
            ctx.memory_mut(|m| m.request_focus(next.id));
            ctx.request_repaint();
        }
    }
}

// ── text helpers (tabular panels) ─────────────────────────────────
//
// The former `mono_title`/`mono_section`/`mono_body`/`mono_dim` one-liners
// had no callers outside `crate::info_panel`'s own `title`/`section`/`body`/
// `dim` wrappers; their bodies are now inlined there directly.

/// A consistent empty-state line — dimmed + italic, theme-aware (§UO P5). Use
/// in place of a bare `ui.colored_label(Color32::GRAY, …)` so "nothing here yet"
/// messages read uniformly and follow the active preset (notably the `Light`
/// theme, where a hardcoded grey reads wrong).
pub fn placeholder(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .italics()
            .color(palette::chrome_text_dim()),
    );
}

/// A `key   value` row for the info-panel tables (§BEAUTY §6 #4): the key sits in
/// a fixed left column so stacked rows align into a clean ledger, the value reads
/// in the primary color, and a hairline separator rules the row. The separator is
/// very low-alpha so a tall block (stability, control) reads as *ruled*, not
/// boxed — restrained, theme-aware (lighter rule on dark presets, darker on
/// `Light`).
pub fn kv(ui: &mut Ui, k: &str, v: &str) {
    /// Fixed key-column width — fits the longest info-panel key
    /// ("INTERNAL ROUTES") on one line at [`DIM`] without wrapping.
    const KEY_W: f32 = 120.0;
    let resp = ui
        .horizontal(|ui| {
            ui.add_sized(
                [KEY_W, ui.spacing().interact_size.y.min(DIM + 8.0)],
                egui::Label::new(RichText::new(k).color(palette::chrome_text_dim()).size(DIM))
                    .selectable(false),
            );
            let value = RichText::new(v).color(palette::chrome_text()).size(DIM);
            ui.add(egui::Label::new(value).wrap());
        })
        .response;

    let dark = ui.visuals().dark_mode;
    let sep = if dark {
        Color32::from_white_alpha(12)
    } else {
        Color32::from_black_alpha(14)
    };
    let y = resp.rect.bottom() + 1.0;
    ui.painter().line_segment(
        [
            egui::pos2(resp.rect.left(), y),
            egui::pos2(resp.rect.right(), y),
        ],
        egui::Stroke::new(1.0, sep),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Headless smoke test: every widget builds and paints without panicking.
    #[test]
    fn widgets_paint_headless() {
        egui::__run_test_ui(|ui| {
            section(ui, "Identity", |ui| {
                labeled(ui, "Sector", "the sector this world belongs to", |ui| {
                    ui.label("Segmentum Obscurus");
                });
                kv(ui, "id", "cadia-01");
                placeholder(ui, "No systems yet");
            });
            collapsing_section(ui, "sys_star", "Star", true, |ui| {
                combo("star_class", "G").show_ui(ui, |ui| {
                    let _ = ui.selectable_label(false, "O");
                });
            });
            // §COLUMNS helpers — both collapse paths exercised by the headless
            // width; `cols.len()` may be 1, so the closure must not index [1].
            columns_responsive(ui, 3, 200.0, |cols| {
                for c in cols.iter_mut() {
                    c.label("metric");
                }
            });
            reading_column(ui, |ui| {
                ui.label("a width-capped paragraph of readable prose");
            });
        });
    }

    fn tab_event(shift: bool) -> egui::Event {
        egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers {
                shift,
                ..Default::default()
            },
        }
    }

    const ROWS: usize = 30;

    /// Presses Tab in a small program: a disabled button, a low list whose rows have a
    /// button, and perhaps a question window. Gives back what has the focus then, with
    /// "hidden" if it is not in view.
    fn tab(ctx: &egui::Context, back: bool, asking: bool) -> String {
        let mut at = String::new();
        for picture in 0..8 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(300.0, 200.0),
                )),
                events: [tab_event(back)]
                    .into_iter()
                    .take((picture == 0) as usize)
                    .collect(),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                let mut all = vec![];
                egui::CentralPanel::default().show(ctx, |ui| {
                    let button = egui::Button::new("←");
                    all.push(("back".to_string(), ui.add_enabled(false, button)));
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for i in 0..ROWS {
                            list_entry(ui, "row", |ui| {
                                let (row, x) = crate::card::selectable_plate(ui, i, false, |ui| {
                                    ui.button("x")
                                });
                                all.extend([(format!("row {i}"), row), (format!("x {i}"), x)]);
                            });
                        }
                        assert!(all.len() < 2 * ROWS, "the whole list is drawn");
                        follow_focus(ui);
                    });
                });
                crate::modal::scrim(ctx, asking);
                if asking {
                    let window = egui::Window::new("Delete it?").resizable(false);
                    let window = window.order(egui::Order::Foreground);
                    window.show(ctx, |ui| all.push(("yes".into(), ui.button("Yes"))));
                }
                keyboard(ctx);
                let found = all.iter().find(|(_, widget)| widget.has_focus());
                at = found.map_or(String::new(), |(name, widget)| {
                    let hidden = !widget.interact_rect.contains_rect(widget.rect);
                    format!("{name}{}", if hidden { " hidden" } else { "" })
                });
            });
        }
        at
    }

    /// One number has more digits than its field shows, the other lies outside its range.
    #[test]
    fn a_number_stays_as_it_is_until_somebody_types() {
        let ctx = egui::Context::default();
        let (mut exact, mut outside) = (0.123456, 150.0);
        let mut press = |event: egui::Event| {
            for events in [vec![event], vec![]] {
                let input = egui::RawInput {
                    events,
                    ..Default::default()
                };
                let _ = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.add(egui::DragValue::new(&mut exact).speed(0.1));
                        let slider = egui::Slider::new(&mut outside, 0.0..=100.0);
                        ui.add(slider.clamping(egui::SliderClamping::Edits));
                    });
                    keyboard(ctx);
                });
            }
            (exact, outside)
        };
        for _ in 0..7 {
            assert_eq!(press(tab_event(false)), (0.123456, 150.0));
        }
        press(egui::Event::Text("9".into()));
        assert_eq!(press(tab_event(false)), (0.1239, 150.0));
    }

    /// Nameless stops are the list itself and the edges of the window.
    #[test]
    fn the_tab_key_stops_at_all_that_takes_keys_and_keeps_it_in_view() {
        let ctx = egui::Context::default();
        let walk = |back, asking, steps| -> Vec<String> {
            let steps = (0..steps).map(|_| tab(&ctx, back, asking));
            steps.filter(|name| !name.is_empty()).collect()
        };
        let mut rows: Vec<String> = (0..ROWS)
            .flat_map(|i| [format!("row {i}"), format!("x {i}")])
            .collect();
        assert_eq!(walk(false, false, 2 * ROWS + 1), rows);
        rows.reverse();
        assert_eq!(walk(true, false, 2 * ROWS), rows);
        let asked = walk(false, true, 12);
        assert!(
            asked.len() > 1 && asked.iter().all(|name| name == "yes"),
            "{asked:?}"
        );
    }
}

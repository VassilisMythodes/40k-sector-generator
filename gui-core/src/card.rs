//! §BEAUTY — bespoke, hand-painted showcase surfaces (depth + motion).
//!
//! Where [`crate::ui_kit`] gives coherent *containers*, this module gives the
//! showcase **plate**: a custom-painted, hover-/selection-animated row that
//! reads as a physical surface rather than a flat rectangle. It is the recipe
//! the §6 "faction card" hero yields, kept deliberately reusable — `&mut Ui` +
//! plain data, **no `BuilderState`** (same rule as [`crate::ui_kit`] /
//! [`crate::nav`]) — so every roster rail, and the viewer, can adopt it.
//!
//! All depth / motion / accent values come from [`crate::design`] tokens, and
//! the accent is read from the active theme, so the plate recolors correctly
//! across all 8 presets instead of hardcoding amber. egui 0.29 specifics:
//! motion via `Context::animate_bool_with_time` (which auto-requests repaints
//! while animating), color blends via `Color32::lerp_to_gamma` (wrapped in
//! [`crate::design`]).

use egui::{Align, Color32, Layout, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2};

use crate::design;
use crate::palette::{with_alpha, TEXT};

/// A selectable, hover-animated plate row — the showcase faction-card recipe.
///
/// Paints a layered background (hover/selection wash → two-tone hairline depth
/// edge → a growing brass selection bar → a hairline accent border), every layer
/// eased off `animate_bool_with_time`, behind `content`, where the caller adds
/// ordinary widgets (a swatch, labels, a delete button). Rows share a minimum
/// height for a clean list rhythm; taller content makes the row taller.
///
/// Returns the plate's click [`Response`] (use `.clicked()` for selection) and
/// the value `content` returns — e.g. whether an inner delete button was
/// clicked. A button inside the row takes its own click, everything else in the
/// row counts as a click on the row.
pub fn selectable_plate<R>(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    selected: bool,
    content: impl FnOnce(&mut Ui) -> R,
) -> (Response, R) {
    plate_with(ui, id_salt, selected, paint_plate, content)
}

/// As [`selectable_plate`], but selection is painted as a "cold void of space"
/// plate — a deep, near-black indigo fill strewn with a softly twinkling
/// starfield and ringed by a cool starlight hairline — instead of the brass
/// accent bar/border. This is the builder nav rail's active-tab treatment
/// (§BEAUTY); hover still gives the same neutral lift, so unselected tabs respond
/// to the pointer.
pub fn selectable_void_plate<R>(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    selected: bool,
    content: impl FnOnce(&mut Ui) -> R,
) -> (Response, R) {
    plate_with(ui, id_salt, selected, paint_void_plate, |ui| {
        if selected {
            // The plate is dark in the light theme too.
            ui.visuals_mut().override_text_color = Some(TEXT);
        }
        content(ui)
    })
}

/// Row content with `end` (a button, a tag) at the right edge and `text` in the
/// room that is left, cut off where it does not fit. So the row never asks for
/// more width than its list has, which would make the list wider in every frame.
pub fn text_and_end<R>(
    ui: &mut Ui,
    text: impl FnOnce(&mut Ui),
    end: impl FnOnce(&mut Ui) -> R,
) -> R {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let r = end(ui);
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            text(ui);
        });
        r
    })
    .inner
}

/// Shared plate body: a full-width row that is at least one control high, with
/// `paint` for the backdrop and the caller's `content` in front of it. The
/// backdrop `paint` is the only thing that differs between the brass
/// [`selectable_plate`] and the void [`selectable_void_plate`]. A text that is too
/// long is cut off, so that one name does not widen the whole list.
fn plate_with<R>(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash,
    selected: bool,
    paint: impl FnOnce(&Ui, Rect, f32, f32) -> Shape,
    content: impl FnOnce(&mut Ui) -> R,
) -> (Response, R) {
    let id = ui.make_persistent_id(id_salt);
    // egui gives a click to the widget that was added last, so the row comes
    // before its content: a button inside then gets its own clicks. The row may
    // be added only once, or the Tab key never leaves it and its content.
    let row = egui::UiBuilder::new().id_salt(id).sense(Sense::click());
    let row = ui.scope_builder(row, |ui| {
        let row_h = (ui.spacing().interact_size.y + design::SPACE_XS).max(28.0);
        let full_w = ui.available_width();
        let (mut rect, _) = ui.allocate_exact_size(Vec2::new(full_w, row_h), Sense::hover());
        let hovered = ui.response().contains_pointer();

        // Eased motion: hover lift + selection. Both auto-request a repaint while in
        // flight, so the row settles smoothly without us driving an animation loop.
        let ctx = ui.ctx().clone();
        let t_h = design::ease_out_cubic(ctx.animate_bool_with_time(
            id.with("hover"),
            hovered,
            design::MOTION_BASE,
        ));
        let t_s = design::ease_out_cubic(ctx.animate_bool_with_time(
            id.with("sel"),
            selected,
            design::MOTION_BASE,
        ));

        // The content decides how tall the row is, so the backdrop is filled in last.
        let backdrop = ui.painter().add(Shape::Noop);

        // Content sits inside the plate, clear of the selection bar on the left.
        let inner = Rect::from_min_max(
            Pos2::new(rect.left() + design::SPACE_SM, rect.top()),
            Pos2::new(rect.right() - design::SPACE_XS, rect.bottom()),
        );
        let content = ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
            // A label with selectable text would take the click of the row.
            ui.style_mut().interaction.selectable_labels = false;
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            ui.with_layout(Layout::left_to_right(Align::Center), content)
                .inner
        });
        rect.max.y = rect.max.y.max(content.response.rect.max.y);
        ui.painter_at(rect).set(backdrop, paint(ui, rect, t_h, t_s));
        content.inner
    });
    (row.response, row.inner)
}

/// The neutral wash over the row under the pointer, for hover factor `t` in
/// `[0,1]`. `gamma_multiply` because egui's `from_*_alpha` constructors blend in
/// linear light, which makes a faint white several times brighter.
fn hover_lift(ui: &Ui, t: f32) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::WHITE.gamma_multiply(0.1 * t)
    } else {
        Color32::BLACK.gamma_multiply(0.05 * t)
    }
}

/// The layered plate background for hover factor `t_h` and selection factor
/// `t_s`, both in `[0,1]`. Draw order matters — washes first, then the depth
/// edge / bar / border on top.
fn paint_plate(ui: &Ui, rect: Rect, t_h: f32, t_s: f32) -> Shape {
    let mut shapes = Vec::new();
    let accent = design::accent(ui);
    let r = design::RADIUS_SM;

    // 1) Hover lift (neutral) or selection wash (accent). Translucent overlays,
    //    so the plate is invisible at rest and layers over any backdrop; faint
    //    and never both, so the text in front stays readable.
    if t_h > 0.01 {
        let lift = hover_lift(ui, t_h * (1.0 - t_s));
        shapes.push(Shape::rect_filled(rect, r, lift));
    }
    if t_s > 0.01 {
        let wash = accent.gamma_multiply(0.15 * t_s);
        shapes.push(Shape::rect_filled(rect, r, wash));
    }

    // 2) Two-tone hairline edge — top highlight, bottom shadow — the "physical
    //    plate" tell. Strength follows whichever of hover / selection leads.
    let edge = t_h.max(t_s);
    if edge > 0.01 {
        let x0 = rect.left() + design::SPACE_XS;
        let x1 = rect.right() - design::SPACE_XS;
        shapes.push(Shape::line_segment(
            [
                Pos2::new(x0, rect.top() + 0.5),
                Pos2::new(x1, rect.top() + 0.5),
            ],
            Stroke::new(1.0, Color32::from_white_alpha((30.0 * edge) as u8)),
        ));
        shapes.push(Shape::line_segment(
            [
                Pos2::new(x0, rect.bottom() - 0.5),
                Pos2::new(x1, rect.bottom() - 0.5),
            ],
            Stroke::new(1.0, Color32::from_black_alpha((42.0 * edge) as u8)),
        ));
    }

    // 3) Brass selection bar on the left, growing from the centre.
    if t_s > 0.01 {
        let bar_h = (rect.height() * 0.6 * t_s).max(2.0);
        let bar = Rect::from_center_size(
            Pos2::new(rect.left() + 3.0, rect.center().y),
            Vec2::new(3.0, bar_h),
        );
        shapes.push(Shape::rect_filled(bar, 1.5, accent));
    }

    // 4) Hairline accent border when selected.
    if t_s > 0.01 {
        shapes.push(Shape::rect_stroke(
            rect,
            r,
            Stroke::new(1.0, design::accent_glow(ui, (140.0 * t_s) as u8)),
        ));
    }
    Shape::Vec(shapes)
}

/// The nav rail's "cold void of space" selection plate: a deep, near-black
/// indigo fill (lit a little along the top for depth) strewn with a deterministic
/// starfield that softly twinkles, finished with a cool starlight hairline.
/// Replaces the brass [`paint_plate`] accent bar/border for nav tabs. Hover keeps
/// the same neutral lift as [`paint_plate`] so unselected tabs still react to the
/// pointer; the void layers only paint once selection leads.
fn paint_void_plate(ui: &Ui, rect: Rect, t_h: f32, t_s: f32) -> Shape {
    let mut shapes = Vec::new();
    let r = design::RADIUS_SM;

    // Neutral hover lift — identical vocabulary to `paint_plate`, so an
    // unselected tab still responds under the pointer.
    if t_h > 0.01 {
        shapes.push(Shape::rect_filled(rect, r, hover_lift(ui, t_h)));
    }

    if t_s <= 0.01 {
        return Shape::Vec(shapes);
    }

    // 1) Deep-space fill. A rounded near-black base, then a translucent indigo
    //    wash over the top half fakes a faint vertical gradient — egui 0.29 has no
    //    gradient fill, and a square-cornered mesh would fray the rounded corners
    //    at this row height.
    let bot = with_alpha(design::VOID_BOTTOM, (236.0 * t_s) as u8);
    shapes.push(Shape::rect_filled(rect, r, bot));
    let top = with_alpha(design::VOID_TOP, (66.0 * t_s) as u8);
    let top_half = Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.center().y));
    shapes.push(Shape::rect_filled(top_half, r, top));

    // 2) Starfield. Positions are hashed from the row's rect, so each tab keeps a
    //    stable constellation; every star twinkles on its own phase. This is pure
    //    presentation (no model RNG) — it never touches the stage RNG or any
    //    golden output, per the determinism invariants in CLAUDE.md.
    let star = design::STARLIGHT;
    let time = ui.input(|i| i.time) as f32;
    let seed = ((rect.min.x.to_bits() as u64) << 32) ^ (rect.min.y.to_bits() as u64);
    for i in 0..STAR_COUNT {
        let h = star_hash(seed ^ i.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let fx = (h & 0xffff) as f32 / 65_535.0;
        let fy = ((h >> 16) & 0xffff) as f32 / 65_535.0;
        let phase = ((h >> 32) & 0xff) as f32 / 255.0 * std::f32::consts::TAU;
        let bright = ((h >> 40) & 0x3) == 0; // ~1 in 4 reads as a brighter star
        let px = rect.left() + 6.0 + fx * (rect.width() - 12.0);
        let py = rect.top() + 3.0 + fy * (rect.height() - 6.0);
        // Twinkle in [0.35, 1.0] — never fully dark, so the field stays legible.
        let twinkle = 0.35 + 0.65 * (0.5 + 0.5 * (time * 1.7 + phase).sin());
        let peak = if bright { 235.0 } else { 130.0 };
        shapes.push(Shape::circle_filled(
            Pos2::new(px, py),
            if bright { 1.5 } else { 0.9 },
            with_alpha(star, (peak * twinkle * t_s) as u8),
        ));
    }
    // Keep the twinkle alive while a tab is selected, but throttled — a perpetual
    // immediate repaint would spin a core for a purely cosmetic shimmer.
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(64));

    // 3) Cool starlight hairline border (replaces the brass accent border).
    shapes.push(Shape::rect_stroke(
        rect,
        r,
        Stroke::new(1.0, with_alpha(star, (150.0 * t_s) as u8)),
    ));
    Shape::Vec(shapes)
}

/// Number of stars strewn across a selected nav void-plate.
const STAR_COUNT: u64 = 11;

/// SplitMix64 — a tiny, self-contained integer hash used only to place the nav
/// void-plate's starfield deterministically per row. Deliberately *not* a model
/// RNG draw (see the determinism invariants in CLAUDE.md): it is presentation-only
/// and never feeds generation output.
fn star_hash(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Draws one row with two lines of text and a button; gives back the row,
    /// the second line and the button.
    fn frame(ctx: &egui::Context, events: Vec<egui::Event>) -> [Response; 3] {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut out = None;
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let (row, (line, button)) = selectable_plate(ui, "row", false, |ui| {
                    let line = ui.vertical(|ui| {
                        ui.label("first line");
                        ui.label("second line")
                    });
                    (line.inner, ui.button("x"))
                });
                out = Some([row, line, button]);
            });
        });
        out.unwrap()
    }

    #[test]
    fn the_text_on_the_dark_plate_is_light_in_every_theme() {
        let ctx = egui::Context::default();
        ctx.set_visuals(egui::Visuals::light());
        let mut ink = None;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                selectable_void_plate(ui, "row", true, |ui| ink = Some(ui.visuals().text_color()));
            });
        });
        let contrast = crate::palette::contrast(ink.unwrap(), design::VOID_TOP);
        assert!(contrast >= crate::palette::READABLE, "{contrast}");
    }

    #[test]
    fn a_long_name_is_cut_off_in_its_row() {
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let (list, name) = (ui.max_rect(), "name ".repeat(999));
                let (row, text) = selectable_plate(ui, "row", false, |ui| ui.label(name).rect);
                assert!(list.contains_rect(text), "{text}");
                assert!(row.rect.height() < 40.0, "{}", row.rect);
            });
        });
    }

    #[test]
    fn a_button_in_a_row_keeps_its_click_and_the_rest_is_the_row() {
        let ctx = egui::Context::default();
        let [row, line, button] = frame(&ctx, vec![]);
        assert!(row.rect.contains_rect(line.rect), "row covers both lines");

        // On the button, beside it, and on the text of the second line.
        for (pos, on_button) in [
            (button.rect.center(), true),
            (button.rect.right_center() + Vec2::new(20.0, 0.0), false),
            (line.rect.center(), false),
        ] {
            let press = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::default(),
            };
            frame(&ctx, vec![egui::Event::PointerMoved(pos), press(true)]);
            let [row, _, button] = frame(&ctx, vec![press(false)]);
            assert_eq!(
                (button.clicked(), row.clicked()),
                (on_button, !on_button),
                "click at {pos}"
            );
        }
    }
}

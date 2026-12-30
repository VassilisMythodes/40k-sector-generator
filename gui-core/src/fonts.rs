//! §BEAUTY §5.5 — custom font registration for the builder + viewer.
//!
//! Typography is the cheapest 30% of beauty, and the stock apps ship egui's
//! `default_fonts`. This module registers three roles once at startup —
//!
//! - **display** face → titles only (a gothic / blackletter-adjacent face),
//!   exposed as the named family [`crate::design::display_family`];
//! - **body** face → a humanist sans, made the primary `Proportional` font so
//!   every ordinary label picks it up with no call-site change;
//! - **mono** face → the primary `Monospace` font for the tabular panels.
//!
//! egui needs the font *bytes* at compile time
//! (`FontData::from_static(include_bytes!(…))`), so the three OFL faces live
//! in-repo under `gui-core/assets/fonts/` (see `FONTS.md` there) and are always
//! embedded.

use egui::{FontData, FontDefinitions, FontFamily, FontTweak};

/// Register the bundled display / body / mono faces on `ctx`.
///
/// Call **once** at startup, *before* the first [`crate::theme::Theme::apply`],
/// from both apps (`builder` and `viewer`).
pub fn install(ctx: &egui::Context) {
    // Start from egui's built-ins so the bundled faces keep emoji / CJK
    // fallbacks behind them rather than replacing the family wholesale.
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(
        "sf-display".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/display.ttf")),
    );
    // The body face carries a 250/1000 hhea line-gap (row box = 1.25 em; the
    // other two faces are exactly 1.0 em), which egui pads below the baseline —
    // floating every Button/Body label ~3 px above centre at 15 px. Shift the
    // glyphs down to optical centre, split between cap-height and x-height
    // centring (caps end ~0.6 px high, lowercase ~0.8 px low).
    // ponytail: constant derived from the font's metrics; re-eyeball if
    // body.ttf is swapped. display/mono measure dead-centre — no tweak.
    fonts.font_data.insert(
        "sf-body".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/body.ttf")).tweak(FontTweak {
            y_offset_factor: 0.15,
            ..Default::default()
        }),
    );
    fonts.font_data.insert(
        "sf-mono".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/mono.ttf")),
    );

    // Body face = primary proportional (egui defaults remain as fallbacks). egui's monospace
    // face comes last: only it has arrows and some of the other symbols on buttons.
    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    proportional.insert(0, "sf-body".to_owned());
    proportional.push("Hack".to_owned());
    // Mono face = primary monospace.
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "sf-mono".to_owned());
    // Display face = its own named family; titles opt in via
    // `design::display_family()`. Body is listed as its fallback.
    fonts.families.insert(
        FontFamily::Name(crate::design::FONT_DISPLAY.into()),
        vec!["sf-display".to_owned(), "sf-body".to_owned()],
    );

    ctx.set_fonts(fonts);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A symbol that no bundled font has is drawn as an empty box.
    #[test]
    fn every_symbol_in_the_programs_can_be_drawn() {
        let ctx = egui::Context::default();
        install(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let body = egui::FontId::proportional(15.0);
        let mut todo: Vec<_> = ["src", "../builder/src", "../viewer/src"]
            .map(std::path::PathBuf::from)
            .into();
        while let Some(path) = todo.pop() {
            if path.is_dir() {
                todo.extend(path.read_dir().unwrap().map(|entry| entry.unwrap().path()));
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let code = text.lines().filter(|l| !l.trim_start().starts_with("//"));
            for c in code.flat_map(str::chars).filter(|c| *c >= '\u{2190}') {
                let known = ctx.fonts(|fonts| fonts.has_glyph(&body, c));
                assert!(known, "no font has {c} ({})", path.display());
            }
        }
    }
}

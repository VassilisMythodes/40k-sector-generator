use crate::{palette, App};
use egui::{RichText, ScrollArea};
use sectorforge::ids::FactionId;

// VAPP-4: this view is an intentional read-only summary dump of the relation pairs
// (public/secret attitude). No filter/sort/selection is provided by design — it is a
// glanceable diplomacy overview, not an editor. Leave behaviour as-is unless a feature is requested.
pub fn ui(app: &mut App, ctx: &egui::Context) {
    let Some(sector) = super::require_sector(app, ctx) else {
        return;
    };
    super::page(ctx, |ui| {
        ui.label(
            RichText::new("DIPLOMACY MATRIX")
                .color(palette::chrome_text())
                .strong(),
        );
        ui.label(
            RichText::new("public / secret attitude of each pair of factions")
                .color(palette::chrome_text_dim()),
        );
        ui.add_space(8.0);
        if sector.relations.pairs.is_empty() {
            ui.label(RichText::new("no relations defined").color(palette::chrome_text_dim()));
        } else {
            let row_h = ui.text_style_height(&egui::TextStyle::Body) + 4.0;
            let total = sector.relations.pairs.len();
            let page = ScrollArea::vertical().auto_shrink([false; 2]);
            let name = |id: &FactionId| {
                let faction = sector.factions.iter().find(|f| f.id == *id);
                faction.map_or_else(|| id.to_string(), |f| f.name.to_string())
            };
            page.show_rows(ui, row_h, total, |ui, range| {
                for i in range {
                    let p = &sector.relations.pairs[i];
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{} ↔ {}", name(&p.a), name(&p.b))));
                        ui.label(RichText::new(format!(
                            "{} / {}",
                            p.public_attitude.label(),
                            p.secret_attitude.label()
                        )));
                    });
                }
            });
        }
    });
}

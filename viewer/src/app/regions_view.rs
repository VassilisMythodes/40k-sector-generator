use crate::{palette, App};
use egui::{Color32, RichText, ScrollArea};

pub fn ui(app: &mut App, ctx: &egui::Context) {
    let Some(sector) = super::require_sector(app, ctx) else {
        return;
    };
    super::page(ctx, |ui| {
        let page = ScrollArea::vertical().auto_shrink([false; 2]);
        page.show(ui, |ui| {
            ui.label(
                RichText::new("WARP REGIONS")
                    .color(palette::chrome_text())
                    .strong(),
            );
            ui.label(
                RichText::new("warp phenomena that cover parts of the map")
                    .color(palette::chrome_text_dim()),
            );
            ui.add_space(8.0);
            if sector.regions.is_empty() {
                ui.label(
                    RichText::new(
                        "no regions configured — enable in regions.toml or \
                            sectorforge.toml",
                    )
                    .color(palette::chrome_text_dim()),
                );
                return;
            }
            egui::Grid::new("regions_grid")
                .num_columns(6)
                .striped(true)
                .show(ui, |ui| {
                    for h in ["ID", "NAME", "KIND", "HEXES", "CENTRE", "DESCRIPTION"] {
                        ui.label(RichText::new(h).color(palette::chrome_text_dim()).strong());
                    }
                    ui.end_row();
                    for r in sector.regions.iter() {
                        ui.label(RichText::new(&r.id));
                        ui.label(RichText::new(&r.name));
                        ui.label(
                            // Data-viz: region-kind hue, not a UI status color (AREA_F F5).
                            RichText::new(r.kind.label()).color(Color32::from_rgb(220, 160, 60)),
                        );
                        ui.label(RichText::new(r.hexes.len().to_string()));
                        ui.label(RichText::new(format!("({},{})", r.centre.q, r.centre.r)));
                        // The last column gets the rest of the width.
                        ui.add(
                            egui::Label::new(
                                RichText::new(r.kind.description())
                                    .color(palette::chrome_text_dim()),
                            )
                            .wrap(),
                        );
                        ui.end_row();
                    }
                });
        });
    });
}

#[cfg(test)]
mod tests {
    use crate::editor::{draw, find};
    use sectorforge::regions::RegionConditionKind;
    use sectorforge::sector_model::{empty_sector, HexCoord};

    #[test]
    fn a_description_uses_the_width_of_the_page() {
        let mut sector = empty_sector("t", "T", "s", 8, 8);
        let kind = RegionConditionKind::WarpStorm;
        sector.add_region("reg-0001", "Warp Storm 01", kind, HexCoord { q: 0, r: 0 });
        let mut app = super::App::new(sector);
        let (texts, _) = draw([1100.0, 650.0], |ctx| super::ui(&mut app, ctx));
        assert!(find(&texts, kind.description()).galley.rows.len() <= 2);
    }
}

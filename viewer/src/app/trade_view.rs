use super::words;
use crate::{palette, App};
use egui::{RichText, ScrollArea};
use sectorforge::ids::SystemId;

pub fn ui(app: &mut App, ctx: &egui::Context) {
    let Some(sector) = super::require_sector(app, ctx) else {
        return;
    };
    super::page(ctx, |ui| {
        let page = ScrollArea::vertical().auto_shrink([false; 2]);
        page.show(ui, |ui| {
            ui.label(
                RichText::new("TRADE & ECONOMY")
                    .color(palette::chrome_text())
                    .strong(),
            );
            ui.label(
                RichText::new("trade volume and resource balance")
                    .color(palette::chrome_text_dim()),
            );
            ui.add_space(8.0);
            if !sector.economy.enabled {
                ui.label(
                    RichText::new("the economy is switched off in the settings of this sector")
                        .color(palette::chrome_text_dim()),
                );
                return;
            }
            let index = sector.build_system_index();
            let system = |id: &SystemId| index.get(id).map(|&i| &sector.systems[i]);
            let name =
                |id: &SystemId| system(id).map_or_else(|| id.to_string(), |s| s.name.to_string());
            ui.label(
                RichText::new("SECTOR BALANCE")
                    .color(palette::chrome_text())
                    .strong(),
            );
            egui::Grid::new("sector_balance")
                .num_columns(2)
                .show(ui, |ui| {
                    for k in sectorforge::economy::RESOURCE_KEYS {
                        let v = sector.economy.sector_balance.get(k);
                        ui.label(RichText::new(words(k)).color(palette::chrome_text_dim()));
                        ui.label(RichText::new(format!("{:.1}", v)));
                        ui.end_row();
                    }
                });
            ui.add_space(10.0);
            ui.label(
                RichText::new("STRATEGIC OUTPUT")
                    .color(palette::chrome_text())
                    .strong(),
            );
            egui::Grid::new("strategic_output")
                .num_columns(2)
                .show(ui, |ui| {
                    for k in sectorforge::economy::STRATEGIC_RESOURCE_KEYS {
                        let v = sector.economy.strategic_output.get(k);
                        ui.label(RichText::new(words(k)).color(palette::chrome_text_dim()));
                        ui.label(RichText::new(format!("{:.1}", v)));
                        ui.end_row();
                    }
                });
            let stressed: Vec<_> = sector
                .economy
                .systems
                .iter()
                .filter(|s| {
                    s.supply_risk >= sectorforge::economy::SupplyRisk::Disrupted
                        || matches!(
                            s.tithe_status,
                            sectorforge::economy::TitheStatus::Delinquent
                                | sectorforge::economy::TitheStatus::Failed
                                | sectorforge::economy::TitheStatus::Falsified
                        )
                })
                .collect();
            if !stressed.is_empty() {
                ui.add_space(10.0);
                ui.label(
                    RichText::new("TITHE / SUPPLY STRESS")
                        .color(palette::warning())
                        .strong(),
                );
                egui::Grid::new("tithe_supply_stress")
                    .num_columns(4)
                    .striped(true)
                    .show(ui, |ui| {
                        ui.label(RichText::new("SYSTEM").color(palette::chrome_text_dim()));
                        ui.label(RichText::new("TITHE").color(palette::chrome_text_dim()));
                        ui.label(RichText::new("SUPPLY").color(palette::chrome_text_dim()));
                        ui.label(RichText::new("PRIORITY").color(palette::chrome_text_dim()));
                        ui.end_row();
                        for sy in stressed.iter().take(12) {
                            ui.label(RichText::new(name(&sy.system_id)));
                            ui.label(RichText::new(words(sy.tithe_status)));
                            ui.label(RichText::new(words(sy.supply_risk)));
                            ui.label(RichText::new(words(sy.strategic_priority)));
                            ui.end_row();
                        }
                    });
            }
            ui.add_space(10.0);
            ui.label(
                RichText::new("TOP TRADE LANES")
                    .color(palette::chrome_text())
                    .strong(),
            );
            let mut routes: Vec<_> = sector.economy.routes.iter().collect();
            routes.sort_by(|a, b| b.volume.total_cmp(&a.volume));
            egui::Grid::new("trade_routes")
                .num_columns(4)
                .striped(true)
                .show(ui, |ui| {
                    for h in ["FROM", "TO", "VOLUME", "FRICTION"] {
                        ui.label(RichText::new(h).color(palette::chrome_text_dim()).strong());
                    }
                    ui.end_row();
                    for r in routes.iter().take(20) {
                        ui.label(RichText::new(name(&r.from_system_id)));
                        ui.label(RichText::new(name(&r.to_system_id)));
                        ui.label(RichText::new(format!("{:.1}", r.volume)));
                        ui.label(RichText::new(format!("{:.2}", r.friction)));
                        ui.end_row();
                    }
                });
            let stranded: Vec<_> = sector
                .economy
                .worlds
                .iter()
                .filter(|w| w.stranded)
                .collect();
            if !stranded.is_empty() {
                ui.add_space(10.0);
                ui.label(
                    RichText::new("STRANDED WORLDS")
                        .color(palette::danger())
                        .strong(),
                );
                for w in stranded {
                    let worlds = system(&w.system_id).map_or(&[][..], |s| &s.worlds);
                    let world = worlds.iter().find(|x| x.id == w.world_id);
                    ui.label(RichText::new(format!(
                        "{} in {} — {}",
                        world.map_or(&*w.world_id, |x| &*x.name),
                        name(&w.system_id),
                        if w.shortages.is_empty() {
                            "(systemic)".to_string()
                        } else {
                            words(w.shortages.join(", "))
                        }
                    )));
                }
            }
        });
    });
}

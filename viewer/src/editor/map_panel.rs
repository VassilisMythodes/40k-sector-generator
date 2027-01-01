//! Editable hex-grid map. Delegates rendering to
//! [`sectorforge_gui_core::sector_view::SectorView`] so the editor surface
//! stays visually identical to the viewer + builder map. Editor-only
//! interactions (tool dispatch, drag-to-move, route picking, delete) are
//! layered on top via [`SectorGeom`] hit-testing.

use egui::{Pos2, RichText, Sense, Ui};

use sectorforge::ids::SystemId;
use sectorforge::sector_model::HexCoord;
use sectorforge_gui_core::sector_view::{SectorGeom, SectorMapCache, SectorView};

use crate::palette;

use super::state::{Dialog, EditorState, RouteEndpoint, SectorEditTool, Selection};

pub(crate) fn show_map(ui: &mut Ui, state: &mut EditorState) {
    let route_pick = state.route_pick;
    let (sector_w, sector_h) = if let Some(s) = &state.sector {
        (s.width, s.height)
    } else {
        ui.label(
            RichText::new("no sector loaded — use NEW SECTOR or OPEN")
                .color(palette::chrome_text_dim()),
        );
        return;
    };

    let hex_size = state.hex_size;
    let canvas_size = SectorGeom::new(hex_size, Pos2::ZERO).map_size_px(sector_w, sector_h);
    let (rect, response) = ui.allocate_exact_size(canvas_size, Sense::click_and_drag());
    let origin = rect.min;
    let pointer = response.interact_pointer_pos();

    let selected_id: Option<&str> = match &state.selection {
        Selection::System(id) => Some(id.as_str()),
        Selection::World { system_id, .. } => Some(system_id.as_str()),
        Selection::None => None,
    };

    let drag_override = state.drag_id.clone().zip(pointer);

    let pending_route_preview = if state.tool == SectorEditTool::AddRoute {
        state.pending_route_start.clone().zip(pointer)
    } else {
        None
    };

    // F4: build (or reuse) the per-sector render cache so the SectorView render
    // skips the O(regions·hexes) hex→region fallback scan every frame. Invalidated
    // to `None` on any sector change via `EditorState::{set_sector,mark_dirty}`.
    // Editor passes `subsectors: None`, so the cache is built with no subsectors.
    if state.map_cache.is_none() {
        let cache = state.sector.as_ref().map(|s| SectorMapCache::new(s, &[]));
        state.map_cache = cache;
    }

    {
        let sector = state
            .sector
            .as_ref()
            .expect("sector presence checked above");
        let cache = state.map_cache.as_ref();
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect), |ui| {
            SectorView {
                selected_system: selected_id,
                hex_size,
                cache,
                route_view_mode: state.route_view_mode,
                origin,
                drag_override,
                pending_route_preview,
                disable_internal_click_dispatch: true,
                show_hover_coord: true,
                ..SectorView::new(sector)
            }
            .show(ui);
        });
    }

    // ── interaction dispatcher ──────────────────────────────────────────────
    let pick_geom = SectorGeom::new(hex_size, origin);

    let mut drag_drop_finalize: Option<(SystemId, HexCoord)> = None;
    let mut click_action: Option<ClickAction> = None;
    let mut delete_id: Option<SystemId> = None;
    let mut dirty = false;

    {
        let sector = state
            .sector
            .as_ref()
            .expect("sector presence checked above");

        if response.drag_started() && state.tool == SectorEditTool::Select {
            if let Some(pos) = pointer {
                if let Some(id) = pick_geom.hit_system(sector, pos) {
                    state.drag_id = Some(id);
                }
            }
        }

        if response.drag_stopped() {
            if let (Some(drag_id), Some(pos)) = (state.drag_id.clone(), pointer) {
                if let Some(coord) = pick_geom.pick_hex(pos, sector_w, sector_h) {
                    drag_drop_finalize = Some((drag_id, coord));
                }
            }
            state.drag_id = None;
        }

        if response.clicked() {
            if let Some(pos) = pointer {
                if let Some(sys_id) = pick_geom.hit_system(sector, pos) {
                    match state.tool {
                        SectorEditTool::Delete => {
                            delete_id = Some(sys_id);
                        }
                        SectorEditTool::AddRoute => {
                            if let Some(from) = state.pending_route_start.take() {
                                if from != sys_id {
                                    click_action = Some(ClickAction::AddRoute(from, sys_id));
                                }
                            } else {
                                state.pending_route_start = Some(sys_id);
                            }
                        }
                        _ => {
                            if let Some((idx, ep)) = route_pick {
                                click_action = Some(ClickAction::RoutePick(idx, ep, sys_id));
                            } else {
                                click_action = Some(ClickAction::SelectSystem(sys_id));
                            }
                        }
                    }
                } else if route_pick.is_none() {
                    if let Some(coord) = pick_geom.pick_hex(pos, sector_w, sector_h) {
                        let occupied = sector.systems.iter().any(|s| s.coord == coord);
                        if !occupied
                            && (state.tool == SectorEditTool::AddSystem
                                || state.tool == SectorEditTool::Select)
                        {
                            click_action = Some(ClickAction::AddSystem(coord));
                        }
                    }
                }
            }
        }
    }

    // Apply side-effects
    if let Some((drag_id, coord)) = drag_drop_finalize {
        if let Some(sector) = state.sector.as_mut() {
            let occupied = sector
                .systems
                .iter()
                .any(|s| s.coord == coord && s.id != drag_id);
            if !occupied {
                let mut moved = false;
                if let Some(sys) = sector.systems.iter_mut().find(|s| s.id == drag_id) {
                    sys.coord = coord;
                    moved = true;
                }
                if moved {
                    sector.recompute_route_distances();
                    dirty = true;
                }
            }
        }
    }

    if let Some(id) = delete_id {
        state.delete_system(&id);
    }

    if let Some(action) = click_action {
        match action {
            ClickAction::SelectSystem(id) => {
                state.selection = Selection::System(id);
            }
            ClickAction::AddSystem(coord) => {
                state.dialog = Dialog::PlaceSystem {
                    coord,
                    name: String::new(),
                    kind: sectorforge::sector_model::SystemKind::Star,
                    has_star: true,
                };
            }
            ClickAction::AddRoute(from, to) => {
                if let Some(sector) = state.sector.as_mut() {
                    let added = sector.add_route(
                        &from,
                        &to,
                        sectorforge::sector_model::RouteType::StableWarpLane,
                        sectorforge::sector_model::RouteStability::Stable,
                    );
                    state.finish(added);
                }
            }
            ClickAction::RoutePick(idx, ep, sys_id) => {
                state.route_pick = None;
                let moved = state.sector.as_mut().and_then(|sector| {
                    let route = sector.routes.get(idx)?;
                    let (from, to) = (route.from_system_id.clone(), route.to_system_id.clone());
                    let (from, to) = match ep {
                        RouteEndpoint::From => (sys_id, to),
                        RouteEndpoint::To => (from, sys_id),
                    };
                    Some(sector.move_route(idx, &from, &to))
                });
                if let Some(moved) = moved {
                    state.finish(moved);
                }
            }
        }
    }

    if dirty {
        // F7 note: unlike the App-side live-edit path (`mark_live_sector_dirty`,
        // which calls `reindex_ids`), the editor deliberately does NOT reindex
        // system/route IDs after an edit — IDs stay stable under the user during
        // an editing session. The two paths now share route-distance recompute
        // (`recompute_route_distances`); the reindex difference is intentional.
        state.mark_dirty();
    }
}

enum ClickAction {
    SelectSystem(SystemId),
    AddSystem(HexCoord),
    AddRoute(SystemId, SystemId),
    RoutePick(usize, RouteEndpoint, SystemId),
}

/// The tools for the map. They stand below it, where they cover no hexes and stay in view.
pub(crate) fn show_tools(ui: &mut Ui, state: &mut EditorState) {
    for (tool, label) in [
        (SectorEditTool::Select, "SELECT / DRAG"),
        (SectorEditTool::AddSystem, "ADD SYSTEM"),
        (SectorEditTool::AddRoute, "ADD ROUTE"),
        (SectorEditTool::Delete, "DELETE"),
    ] {
        if ui
            .selectable_label(state.tool == tool, RichText::new(label))
            .clicked()
        {
            state.tool = tool;
            state.pending_route_start = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::ui_helpers::feed;
    use sectorforge::sector_model::{empty_sector, RouteStability, RouteType};

    /// Clicks on the systems at `clicks`, one after the other.
    fn click(state: &mut EditorState, clicks: &[HexCoord]) {
        let geom = SectorGeom::new(state.hex_size, Pos2::ZERO);
        let press = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let at = |c: &HexCoord| {
            let pos = geom.hex_center(c.q, c.r);
            [
                egui::Event::PointerMoved(pos),
                press(pos, true),
                press(pos, false),
            ]
        };
        feed(&clicks.iter().flat_map(at).collect::<Vec<_>>(), |ctx| {
            let panel = egui::CentralPanel::default().frame(egui::Frame::none());
            panel.show(ctx, |ui| show_map(ui, state));
        });
    }

    #[test]
    fn delete_asks_and_names_what_goes_with_the_system() {
        let mut sector = empty_sector("t", "T", "s", 8, 8);
        let (here, there) = (HexCoord { q: 0, r: 0 }, HexCoord { q: 2, r: 0 });
        let id = sector.add_system(here, "Solace").unwrap();
        let other = sector.add_system(there, "Other").unwrap();
        sector.add_world_to_system(&id, "World").unwrap();
        let (kind, stability) = (RouteType::StableWarpLane, RouteStability::Stable);
        sector.add_route(&id, &other, kind, stability).unwrap();
        let left = |confirm| {
            let mut state = EditorState::default();
            state.set_sector(sector.clone(), None);
            (state.tool, state.confirm) = (SectorEditTool::Delete, confirm);
            click(&mut state, &[here]);
            state.sector.unwrap().systems.len()
        };
        assert_eq!(left(|_| false), 2);
        assert_eq!(
            left(|q| q.contains("Solace with its worlds (1) and routes (1)")),
            1
        );
    }

    #[test]
    fn a_route_that_the_map_cannot_make_has_a_reason() {
        let mut sector = empty_sector("t", "T", "s", 8, 8);
        let hexes = [0, 2, 4].map(|q| HexCoord { q, r: 0 });
        let ids = hexes.map(|hex| sector.add_system(hex, "S").unwrap());
        let (kind, stability) = (RouteType::StableWarpLane, RouteStability::Stable);
        sector.add_route(&ids[0], &ids[1], kind, stability).unwrap();
        let mut state = EditorState::default();
        state.set_sector(sector, None);
        // Where the only route leads, and whether there is a reason.
        let after = |state: &mut EditorState, clicks: &[HexCoord]| {
            state.dialog = Dialog::None;
            click(state, clicks);
            let [route] = &state.sector.as_ref().unwrap().routes[..] else {
                panic!("there is not one route");
            };
            let reason = matches!(state.dialog, Dialog::Message(_));
            (route.to_system_id.clone(), reason)
        };

        state.tool = SectorEditTool::AddRoute;
        assert_eq!(after(&mut state, &hexes[..2]), (ids[1].clone(), true));
        state.tool = SectorEditTool::Select;
        state.route_pick = Some((0, RouteEndpoint::To));
        assert_eq!(after(&mut state, &hexes[..1]), (ids[1].clone(), true));
        state.route_pick = Some((0, RouteEndpoint::To));
        assert_eq!(after(&mut state, &hexes[2..]), (ids[2].clone(), false));
    }
}

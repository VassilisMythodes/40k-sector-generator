//! Routes list editor. Each row: from, to, type, stability, distance, delete.

use egui::{RichText, Ui};

use sectorforge::ids::{route_id, SystemId};
use sectorforge::random_sector::MAX_CUSTOM_DIM;
use sectorforge::sector_model::{hex_distance, HexCoord, RouteStability, RouteType};

use super::enums::{ROUTE_STABILITIES, ROUTE_TYPES};
use super::state::{EditorState, RouteEndpoint};
use super::ui_helpers::{
    combo_kv, combo_kv_id, dim, field_height, label, number_field, rows_in_view, section,
};

pub(crate) fn show_routes(ui: &mut Ui, state: &mut EditorState) {
    let current_pick = state.route_pick;
    let Some(sector) = state.sector.as_mut() else {
        dim(ui, "no sector loaded");
        state.route_pick = None;
        return;
    };
    section(ui, &format!("ROUTES ({})", sector.routes.len()));
    dim(ui, "tip: click PICK then click a system on the map");

    if sector.systems.len() < 2 {
        dim(ui, "need ≥2 systems to add routes");
    }
    let opt_kv: Vec<(&str, &str)> = sector
        .systems
        .iter()
        .map(|s| (s.id.as_str(), &*s.name))
        .collect();

    let mut dirty = false;
    let mut remove_idx: Option<usize> = None;
    let mut new_pick: Option<Option<(usize, RouteEndpoint)>> = None;

    let far = MAX_CUSTOM_DIM as i32 - 1;
    let longest = hex_distance(HexCoord { q: 0, r: 0 }, HexCoord { q: far, r: far });
    let line = field_height(ui);
    // Two lines of fields and the separator.
    let row = 2.0 * (line + ui.spacing().item_spacing.y) + 6.0;
    let (systems, routes) = (&sector.systems, &mut sector.routes);
    rows_in_view(ui, "routes", row, routes.len(), |ui, i| {
        let route = &mut routes[i];
        let mut moved = false;
        ui.spacing_mut().interact_size.y = line;
        ui.horizontal(|ui| {
            label(ui, "FROM");
            if combo_kv_id(
                ui,
                &format!("r_from_{i}"),
                &mut route.from_system_id,
                &opt_kv,
            ) {
                moved = true;
            }
            let from_active = current_pick == Some((i, RouteEndpoint::From));
            let from_btn = if from_active { "PICKING…" } else { "PICK" };
            if ui.small_button(RichText::new(from_btn)).clicked() {
                new_pick = Some(if from_active {
                    None
                } else {
                    Some((i, RouteEndpoint::From))
                });
            }
            label(ui, "TO");
            if combo_kv_id(ui, &format!("r_to_{i}"), &mut route.to_system_id, &opt_kv) {
                moved = true;
            }
            let to_active = current_pick == Some((i, RouteEndpoint::To));
            let to_btn = if to_active { "PICKING…" } else { "PICK" };
            if ui.small_button(RichText::new(to_btn)).clicked() {
                new_pick = Some(if to_active {
                    None
                } else {
                    Some((i, RouteEndpoint::To))
                });
            }
        });
        if moved {
            route.id = route_id(&route.from_system_id, &route.to_system_id);
            let at = |id: &SystemId| Some(systems.iter().find(|s| s.id == *id)?.coord);
            if let (Some(from), Some(to)) = (at(&route.from_system_id), at(&route.to_system_id)) {
                route.distance = hex_distance(from, to);
            }
            dirty = true;
        }
        ui.horizontal(|ui| {
            let mut rtype = route.route_type.as_slug().to_string();
            label(ui, "TYPE");
            if combo_kv(ui, &format!("r_type_{i}"), &mut rtype, ROUTE_TYPES) {
                if let Some(rt) = RouteType::from_key(&rtype) {
                    route.route_type = rt;
                    dirty = true;
                }
            }
            let mut stab = route.stability.as_slug().to_string();
            label(ui, "STAB");
            if combo_kv(ui, &format!("r_stab_{i}"), &mut stab, ROUTE_STABILITIES) {
                if let Some(rs) = route_stab_from_str(&stab) {
                    route.stability = rs;
                    dirty = true;
                }
            }
            label(ui, "DIST");
            dirty |= number_field(ui, &mut route.distance, 0..=longest);
            if ui.small_button(RichText::new("x")).clicked() {
                remove_idx = Some(i);
            }
        });
        ui.separator();
    });

    if let Some(i) = remove_idx {
        // `i` is a live row index, so the route exists; use the shared
        // `remove_route` mutation helper (keeps `manifest.route_count` in sync)
        // instead of a bare `Vec::remove`.
        let id = sector.routes[i].id.clone();
        let _ = sector.remove_route(&id);
        dirty = true;
        // Clear/reindex pick after deletion.
        new_pick = Some(match current_pick {
            Some((idx, _)) if idx == i => None,
            Some((idx, ep)) if idx > i => Some((idx - 1, ep)),
            other => other,
        });
    }

    if sector.systems.len() >= 2 && ui.button(RichText::new("+ ADD ROUTE")).clicked() {
        let from = sector.systems[0].id.clone();
        let to = sector.systems[1].id.clone();
        // F11: shared route construction (canonical id, dedup, distance from
        // endpoint coords) — a default StableWarpLane/Stable lane.
        if sector
            .add_route(
                &from,
                &to,
                RouteType::StableWarpLane,
                RouteStability::Stable,
            )
            .is_ok()
        {
            dirty = true;
        }
    }

    if dirty {
        state.mark_dirty();
    }
    if let Some(p) = new_pick {
        state.route_pick = p;
    }
}

fn route_stab_from_str(s: &str) -> Option<RouteStability> {
    Some(match s {
        "stable" => RouteStability::Stable,
        "unstable" => RouteStability::Unstable,
        "hazardous" => RouteStability::Hazardous,
        "perilous" => RouteStability::Perilous,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::ui_helpers::{feed, key};
    use egui::{Event, Key};
    use sectorforge::sector_model::empty_sector;

    // Gap 231: route stability key <-> enum round-trips over all four named
    // variants (`#[non_exhaustive]`, so no assertion on a hypothetical 5th).
    #[test]
    fn route_stability_str_round_trips_all_named_variants() {
        for (s, rs) in [
            ("stable", RouteStability::Stable),
            ("unstable", RouteStability::Unstable),
            ("hazardous", RouteStability::Hazardous),
            ("perilous", RouteStability::Perilous),
        ] {
            assert_eq!(route_stab_from_str(s), Some(rs));
            assert_eq!(rs.as_slug(), s);
        }
    }

    #[test]
    fn route_stability_from_str_rejects_unknown() {
        assert_eq!(route_stab_from_str("garbage"), None);
        assert_eq!(route_stab_from_str(""), None);
        assert_eq!(route_stab_from_str("Stable"), None); // case-sensitive
    }

    // Gap 231: `RouteType::as_slug()`/`from_key()` must round-trip over every
    // canonical key; the `dangerous_passage` alias resolves to `ChartedPassage`.
    #[test]
    fn route_type_keys_round_trip_over_all() {
        for rt in RouteType::ALL {
            assert_eq!(RouteType::from_key(rt.as_slug()), Some(rt));
        }
    }

    #[test]
    fn route_type_from_str_known_unknown_and_alias() {
        assert_eq!(RouteType::StableWarpLane.as_slug(), "stable_warp_lane");
        assert_eq!(RouteType::Webway.as_slug(), "webway");
        assert_eq!(RouteType::from_key("not_a_key"), None);
        assert_eq!(
            RouteType::from_key("dangerous_passage"),
            Some(RouteType::ChartedPassage)
        );
    }
    #[test]
    fn the_distance_follows_the_ends_and_reaches_across_the_largest_sector() {
        let far = MAX_CUSTOM_DIM as i32 - 1;
        let mut sector = empty_sector("t", "T", "s", MAX_CUSTOM_DIM, MAX_CUSTOM_DIM);
        let mut add = |q, r| sector.add_system(HexCoord { q, r }, "S").unwrap();
        let (first, a, b) = (add(far, far), add(0, 0), add(1, 0));
        let (kind, stability) = (RouteType::StableWarpLane, RouteStability::Stable);
        sector.add_route(&a, &b, kind, stability).unwrap();
        sector.add_route(&a, &first, kind, stability).unwrap();
        // Trade and history name a hidden lane by an id of its own.
        let other = ("route-smuggling".into(), 7);
        (sector.routes[1].id, sector.routes[1].distance) = other.clone();
        let routes = |keys: &[Event]| -> Vec<_> {
            let mut state = EditorState::default();
            state.set_sector(sector.clone(), None);
            feed(keys, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| show_routes(ui, &mut state));
            });
            let routes = state.sector.unwrap().routes.into_iter();
            routes.map(|r| (r.id, r.distance)).collect()
        };
        let (tab, space) = (key(Key::Tab), key(Key::Space));

        // FROM is the first field. Its first entry is the system in the far corner.
        let choose = [&tab, &space, &tab, &tab, &space].map(Clone::clone);
        let moved = (route_id(&first, &b), 118);
        assert_eq!(routes(&choose), [moved, other.clone()]);

        // DIST is the seventh field.
        let mut write = vec![tab; 7];
        write.push(Event::Text("119".into()));
        assert_eq!(routes(&write), [(route_id(&a, &b), 119), other]);
    }
}

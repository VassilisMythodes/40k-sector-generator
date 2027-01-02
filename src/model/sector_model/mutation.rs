//! Canonical mutation API for `GeneratedSector`.
//!
//! Every mutating operation on a sector goes through one of these methods.
//! Panels and the builder command bus call into here so structural
//! invariants (ID indexing, route bookkeeping, tombstones) stay consistent.
//!
//! See `docs/BUILDER_REQS.txt` §D3 and §49 for the contract.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use thiserror::Error;

use crate::conflict::ConflictState;
use crate::economy::TakenRows;
use crate::history::{HistoryAnchor, HistoryConsequence, HistoryEntityKind, HistoryEvent};
use crate::ids::{route_id, system_id, world_id, FactionId, RouteId, SystemId, WorldId};
use crate::intel::SystemIntel;
use crate::regions::{RegionConditionKind, WarpRegion};
use crate::sector_model::{
    GeneratedFaction, GeneratedRoute, GeneratedStar, GeneratedSystem, GeneratedWorld, HexCoord,
    RouteStability, RouteType, SystemKind,
};
use crate::worlds::StarColour;

use super::GeneratedSector;

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum MutationError {
    #[error("system not found: {0}")]
    SystemNotFound(String),
    #[error("world not found: {0}")]
    WorldNotFound(String),
    #[error("route not found: {0}")]
    RouteNotFound(String),
    #[error("faction not found: {0}")]
    FactionNotFound(String),
    #[error("region not found: {0}")]
    RegionNotFound(String),
    #[error("coord out of bounds: ({q},{r}) for sector {w}x{h}", q = .0.q, r = .0.r, w = .1, h = .2)]
    CoordOutOfBounds(HexCoord, u32, u32),
    #[error("coord occupied: ({q},{r})", q = .0.q, r = .0.r)]
    CoordOccupied(HexCoord),
    #[error("a route between {0} and {1} already exists")]
    DuplicateRoute(String, String),
    #[error("a route needs two different systems")]
    SelfRoute,
    #[error("a faction needs an id that no other faction has")]
    FactionIdTaken,
    #[error("history event index out of range: {0}")]
    EventNotFound(usize),
}

/// What the figures and the chronicle said about a removed system, world, route or region.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Links {
    economy: TakenRows,
    reach: Vec<(FactionId, SystemId, f32)>,
    /// Events as they were.
    events: Vec<HistoryEvent>,
}

/// The lists of systems and worlds of each faction (0), sub-faction (1) and force (2), with its id.
type Homes<'a> = (
    usize,
    &'a FactionId,
    &'a mut Vec<SystemId>,
    &'a mut Vec<WorldId>,
);

fn homes(factions: &mut [GeneratedFaction]) -> Vec<Homes<'_>> {
    let mut homes = Vec::new();
    for f in factions {
        homes.push((0, &f.id, &mut f.system_presence, &mut f.world_presence));
        for s in &mut f.subfactions {
            homes.push((1, &s.id, &mut s.system_presence, &mut s.world_presence));
            for f in &mut s.forces {
                homes.push((2, &f.id, &mut f.system_presence, &mut f.world_presence));
            }
        }
    }
    homes
}

/// Gives `id` its new number.
fn follow<T: AsRef<str> + From<String>>(id: &mut T, new_ids: &BTreeMap<String, String>) {
    if let Some(new) = new_ids.get(id.as_ref()) {
        *id = new.clone().into();
    }
}

impl GeneratedSector {
    /// Takes everything that names one of `gone` out of the rest of the sector. The chronicle
    /// keeps its events, without the link.
    pub fn unlink(&mut self, gone: &BTreeSet<&str>) -> Links {
        // A subsector is named after its capital.
        let is_gone = |id: &str| gone.contains(id.strip_prefix("subsector-").unwrap_or(id));
        for (_, _, systems, worlds) in homes(&mut self.factions) {
            systems.retain(|s| !is_gone(s));
            worlds.retain(|w| !is_gone(w));
        }
        let mut links = Links {
            economy: Arc::make_mut(&mut self.economy).take_out(is_gone),
            ..Links::default()
        };
        for (faction, systems) in &mut Arc::make_mut(&mut self.power_projection).by_faction {
            let taken = gone.iter().filter_map(|id| systems.remove_entry(*id));
            let taken = taken.map(|(system, reach)| (faction.clone(), system, reach));
            links.reach.extend(taken);
        }
        for event in &mut self.chronicle.events {
            use HistoryAnchor as A;
            let anchor = match &event.anchor {
                A::System { system_id } | A::World { system_id, .. } if is_gone(system_id) => {
                    Some(A::Sector)
                }
                A::World {
                    system_id,
                    world_id,
                } if is_gone(world_id) => Some(A::System {
                    system_id: system_id.clone(),
                }),
                A::Route {
                    route_id,
                    from_system_id: from,
                    to_system_id: to,
                } if is_gone(route_id) || is_gone(from) || is_gone(to) => Some(A::Sector),
                A::Subsector { subsector_id: id } | A::Region { region_id: id } if is_gone(id) => {
                    Some(A::Sector)
                }
                _ => None,
            };
            let of = |c: &HistoryConsequence| c.entity_id.as_deref().is_some_and(is_gone);
            let named = event.entities.iter().any(|e| is_gone(&e.id));
            if anchor.is_some() || named || event.consequences.iter().any(of) {
                links.events.push(event.clone());
                event.entities.retain(|e| !is_gone(&e.id));
                for c in event.consequences.iter_mut().filter(|c| of(c)) {
                    c.entity_id = None;
                }
                event.anchor = anchor.unwrap_or_else(|| event.anchor.clone());
            }
        }
        links
    }

    /// Puts back what [`Self::unlink`] has taken out of the figures and the chronicle, for an undo.
    pub fn relink(&mut self, links: &Links) {
        Arc::make_mut(&mut self.economy).put_back(&links.economy);
        let reach = Arc::make_mut(&mut self.power_projection);
        for (faction, system, value) in &links.reach {
            let systems = reach.by_faction.entry(faction.clone()).or_default();
            systems.insert(system.clone(), *value);
        }
        // By id, because a save in between has put the events into another order.
        let was: BTreeMap<_, _> = links.events.iter().map(|e| (&e.id, e)).collect();
        for now in &mut self.chronicle.events {
            if let Some(event) = was.get(&now.id) {
                now.clone_from(event);
            }
        }
    }

    // ── System mutations ────────────────────────────────────────────────────

    /// Insert a new `SystemKind::Star` system (no star body) at `coord` with
    /// `name`. Returns the assigned id. Thin wrapper over [`add_system_full`].
    pub fn add_system(&mut self, coord: HexCoord, name: &str) -> Result<SystemId, MutationError> {
        self.add_system_full(coord, name, SystemKind::Star, None)
    }

    /// Insert a new system at `coord` with the given `name`, `kind`, and
    /// optional `star`. Returns the assigned id.
    ///
    /// This is the single insertion point all viewer/builder add-system paths
    /// route through (F11): it performs the bounds + collision checks, assigns
    /// the next sequential index/id, and refreshes the manifest system count.
    /// `add_system` is the common `Star`/no-star case; the editor's place-system
    /// dialog calls this directly to carry the user-chosen kind + star.
    pub fn add_system_full(
        &mut self,
        coord: HexCoord,
        name: &str,
        kind: SystemKind,
        star: Option<GeneratedStar>,
    ) -> Result<SystemId, MutationError> {
        self.check_in_bounds(coord)?;
        if self.systems.iter().any(|s| s.coord == coord) {
            return Err(MutationError::CoordOccupied(coord));
        }
        let index = self.systems.iter().map(|s| s.index).max().unwrap_or(0) + 1;
        let id = system_id(index);
        self.systems.push(crate::sector_model::empty_system(
            id.clone(),
            index,
            name.to_string(),
            coord,
            kind,
            star,
        ));
        self.manifest.system_count = self.systems.len();
        Ok(id)
    }

    /// Remove a system + all its worlds + all routes touching it + everything that names them.
    pub fn remove_system(&mut self, id: &SystemId) -> Result<Links, MutationError> {
        let pos = self
            .systems
            .iter()
            .position(|s| s.id == *id)
            .ok_or_else(|| MutationError::SystemNotFound(id.to_string()))?;
        let removed = self.systems.remove(pos);
        Ok(self.unlink_systems(&[removed]))
    }

    /// [`Self::remove_system`] for many, which takes hardly longer than for one.
    pub fn remove_systems(&mut self, ids: &BTreeSet<SystemId>) -> Links {
        let removed = self.systems.extract_if(.., |s| ids.contains(&s.id));
        let removed: Vec<_> = removed.collect();
        self.unlink_systems(&removed)
    }

    fn unlink_systems(&mut self, removed: &[GeneratedSystem]) -> Links {
        let ids: BTreeSet<&SystemId> = removed.iter().map(|s| &s.id).collect();
        let touches = |r: &mut GeneratedRoute| {
            ids.contains(&r.from_system_id) || ids.contains(&r.to_system_id)
        };
        let routes: Vec<_> = self.routes.extract_if(.., touches).collect();
        let worlds = removed.iter().flat_map(|s| &s.worlds);
        let gone = worlds.map(|w| w.id.as_str());
        let gone = gone.chain(routes.iter().map(|r| r.id.as_str()));
        let links = self.unlink(&gone.chain(ids.iter().map(|id| id.as_str())).collect());
        self.manifest.system_count = self.systems.len();
        self.manifest.world_count = self.systems.iter().map(|s| s.worlds.len()).sum();
        self.manifest.route_count = self.routes.len();
        links
    }

    /// `CoordOutOfBounds` unless `coord` lies on the sector grid.
    fn check_in_bounds(&self, coord: HexCoord) -> Result<(), MutationError> {
        if coord.q < 0
            || coord.r < 0
            || (coord.q as u32) >= self.width
            || (coord.r as u32) >= self.height
        {
            return Err(MutationError::CoordOutOfBounds(
                coord,
                self.width,
                self.height,
            ));
        }
        Ok(())
    }

    /// Move a system to a new hex coord. Fails on out-of-bounds or collision.
    pub fn move_system(&mut self, id: &SystemId, coord: HexCoord) -> Result<(), MutationError> {
        self.check_in_bounds(coord)?;
        if self.systems.iter().any(|s| s.id != *id && s.coord == coord) {
            return Err(MutationError::CoordOccupied(coord));
        }
        let sys = self
            .systems
            .iter_mut()
            .find(|s| s.id == *id)
            .ok_or_else(|| MutationError::SystemNotFound(id.to_string()))?;
        sys.coord = coord;

        // Refresh route distances anchored on this system.
        self.refresh_route_distances(|r| r.from_system_id == *id || r.to_system_id == *id);
        Ok(())
    }

    /// Recompute every route's `distance` from its endpoints' current coords.
    /// A route whose endpoint system is missing keeps its existing distance.
    /// Idempotent: routes whose endpoints didn't move are rewritten to the same
    /// value. `move_system` / `swap_systems` refresh only the routes
    /// anchored on the moved systems, so a hand-set distance elsewhere survives.
    pub fn recompute_route_distances(&mut self) {
        self.refresh_route_distances(|_| true);
    }

    /// The [`recompute_route_distances`](Self::recompute_route_distances) body,
    /// limited to the routes `touches` selects.
    fn refresh_route_distances(&mut self, touches: impl Fn(&GeneratedRoute) -> bool) {
        let updated: Vec<(RouteId, u32)> = self
            .routes
            .iter()
            .filter(|&r| touches(r))
            .filter_map(|r| {
                let from = self.systems.iter().find(|s| s.id == r.from_system_id)?;
                let to = self.systems.iter().find(|s| s.id == r.to_system_id)?;
                Some((r.id.clone(), super::hex_distance(from.coord, to.coord)))
            })
            .collect();
        for (rid, dist) in updated {
            if let Some(r) = self.routes.iter_mut().find(|r| r.id == rid) {
                r.distance = dist;
            }
        }
    }

    /// Rename a system. ID remains stable.
    pub fn rename_system(&mut self, id: &SystemId, name: &str) -> Result<(), MutationError> {
        let sys = self
            .systems
            .iter_mut()
            .find(|s| s.id == *id)
            .ok_or_else(|| MutationError::SystemNotFound(id.to_string()))?;
        sys.name = name.into();
        Ok(())
    }

    /// Swap the coords of two systems. Used by §S6 collision-swap dialog so a
    /// drag onto an occupied hex can exchange the two without violating the
    /// `CoordOccupied` rule. Both systems must exist; otherwise nothing is
    /// mutated and `SystemNotFound` is returned. Distances of routes anchored
    /// on either endpoint are refreshed.
    pub fn swap_systems(&mut self, a: &SystemId, b: &SystemId) -> Result<(), MutationError> {
        if a == b {
            return Ok(());
        }
        let coord_a = self
            .systems
            .iter()
            .find(|s| s.id == *a)
            .ok_or_else(|| MutationError::SystemNotFound(a.to_string()))?
            .coord;
        let coord_b = self
            .systems
            .iter()
            .find(|s| s.id == *b)
            .ok_or_else(|| MutationError::SystemNotFound(b.to_string()))?
            .coord;
        for sys in &mut self.systems {
            if sys.id == *a {
                sys.coord = coord_b;
            } else if sys.id == *b {
                sys.coord = coord_a;
            }
        }
        self.refresh_route_distances(|r| {
            r.from_system_id == *a
                || r.to_system_id == *a
                || r.from_system_id == *b
                || r.to_system_id == *b
        });
        Ok(())
    }

    // ── World mutations ─────────────────────────────────────────────────────

    pub fn add_world_to_system(
        &mut self,
        system_id_ref: &SystemId,
        name: &str,
    ) -> Result<WorldId, MutationError> {
        let sys = self
            .systems
            .iter_mut()
            .find(|s| s.id == *system_id_ref)
            .ok_or_else(|| MutationError::SystemNotFound(system_id_ref.to_string()))?;
        let next = sys.worlds.iter().map(|w| w.index).max().unwrap_or(0) + 1;
        let wid = world_id(sys.index, next);
        let mut world = GeneratedWorld::new(wid.clone(), next, name);
        // Two worlds on one orbit would cover each other in the picture.
        let outermost = sys.worlds.iter().map(|w| w.orbit).max().unwrap_or(0);
        world.orbit = outermost.saturating_add(1);
        let star = sys.star.as_ref().and_then(|s| s.colour_code.parse().ok());
        world.world.star_colour = star.unwrap_or(StarColour::White);
        world.tags = crate::generation::tags_for_world(&world.world);
        sys.worlds.push(world);
        self.manifest.world_count = self.systems.iter().map(|s| s.worlds.len()).sum();
        Ok(wid)
    }

    /// Remove a world + everything that names it. Whoever was only on this world of the system has
    /// left the system too.
    pub fn remove_world(&mut self, id: &WorldId) -> Result<Links, MutationError> {
        let place = |s: &GeneratedSystem| s.worlds.iter().position(|w| w.id == *id);
        let mut systems = self.systems.iter_mut();
        let (sys, pos) = systems
            .find_map(|s| place(s).map(|pos| (s, pos)))
            .ok_or_else(|| MutationError::WorldNotFound(id.to_string()))?;
        let removed = sys.worlds.remove(pos);
        let owners = |w: &GeneratedWorld| -> BTreeSet<(usize, FactionId)> {
            let ids = w.factions.iter().flat_map(|p| {
                let (sub, force) = (p.subfaction_id.as_ref(), p.force_id.as_ref());
                [Some(&p.faction_id), sub, force].into_iter().enumerate()
            });
            let known = ids.filter_map(|(level, id)| Some((level, id?.clone())));
            known.collect()
        };
        let stay: BTreeSet<_> = sys.worlds.iter().flat_map(owners).collect();
        let (left, system) = (&owners(&removed) - &stay, sys.id.clone());
        for (level, owner, systems, _) in homes(&mut self.factions) {
            if left.contains(&(level, owner.clone())) {
                systems.retain(|s| *s != system);
            }
        }
        let links = self.unlink(&BTreeSet::from([id.as_str()]));
        self.manifest.world_count = self.systems.iter().map(|s| s.worlds.len()).sum();
        Ok(links)
    }

    // ── Route mutations ─────────────────────────────────────────────────────

    pub fn add_route(
        &mut self,
        from: &SystemId,
        to: &SystemId,
        route_type: RouteType,
        stability: RouteStability,
    ) -> Result<RouteId, MutationError> {
        let distance = self.check_ends(from, to, None)?;
        let id = route_id(from, to);
        self.routes.push(GeneratedRoute {
            id: id.clone(),
            from_system_id: from.clone(),
            to_system_id: to.clone(),
            distance,
            route_type,
            stability,
            tags: Vec::new(),
            controls: Vec::new(),
        });
        self.manifest.route_count = self.routes.len();
        Ok(id)
    }

    /// Gives the route at `index` other ends. What was said about the old route goes.
    pub fn move_route(
        &mut self,
        index: usize,
        from: &SystemId,
        to: &SystemId,
    ) -> Result<(), MutationError> {
        let distance = self.check_ends(from, to, Some(index))?;
        let Some(route) = self.routes.get_mut(index) else {
            return Err(MutationError::RouteNotFound(index.to_string()));
        };
        if route.from_system_id == *from && route.to_system_id == *to {
            return Ok(());
        }
        let old = std::mem::replace(&mut route.id, route_id(from, to));
        (route.from_system_id, route.to_system_id) = (from.clone(), to.clone());
        route.distance = distance;
        self.unlink(&BTreeSet::from([old.as_str()]));
        Ok(())
    }

    /// The distance of a route from `from` to `to`, if there may be one. `at` is its place when it
    /// exists already.
    fn check_ends(
        &self,
        from: &SystemId,
        to: &SystemId,
        at: Option<usize>,
    ) -> Result<u32, MutationError> {
        if from == to {
            return Err(MutationError::SelfRoute);
        }
        let system = |id: &SystemId| {
            self.get_system(id)
                .ok_or_else(|| MutationError::SystemNotFound(id.to_string()))
        };
        let (from, to) = (system(from)?, system(to)?);
        // Not by the id of the route, because hidden lanes have an ending of their own.
        let same = |r: &GeneratedRoute| {
            let ends = (&r.from_system_id, &r.to_system_id);
            ends == (&from.id, &to.id) || ends == (&to.id, &from.id)
        };
        let mut others = self.routes.iter().enumerate();
        if others.any(|(i, r)| Some(i) != at && same(r)) {
            let (from, to) = (from.name.to_string(), to.name.to_string());
            return Err(MutationError::DuplicateRoute(from, to));
        }
        Ok(super::hex_distance(from.coord, to.coord))
    }

    /// Remove a route + everything that names it.
    pub fn remove_route(&mut self, id: &RouteId) -> Result<Links, MutationError> {
        let pos = self
            .routes
            .iter()
            .position(|r| r.id == *id)
            .ok_or_else(|| MutationError::RouteNotFound(id.to_string()))?;
        self.routes.remove(pos);
        self.manifest.route_count = self.routes.len();
        Ok(self.unlink(&BTreeSet::from([id.as_str()])))
    }

    // ── Faction mutations ───────────────────────────────────────────────────

    /// Remove the faction at `index` and everything that names it. The chronicle keeps its events,
    /// without the link. While another faction has the same id, only the faction itself goes.
    pub fn remove_faction(&mut self, index: usize) -> Result<(), MutationError> {
        if index >= self.factions.len() {
            return Err(MutationError::FactionNotFound(index.to_string()));
        }
        let id = self.factions.remove(index).id;
        if self.factions.iter().all(|f| f.id != id) {
            self.replace_faction(&id, None);
        }
        Ok(())
    }

    /// Give the faction at `index` another id, also in everything that names it. While another
    /// faction has the old id too, only the faction itself changes.
    pub fn set_faction_id(&mut self, index: usize, id: FactionId) -> Result<(), MutationError> {
        if id.is_empty() || self.factions.iter().any(|f| f.id == id) {
            return Err(MutationError::FactionIdTaken);
        }
        let faction = self.factions.get_mut(index);
        let faction = faction.ok_or_else(|| MutationError::FactionNotFound(index.to_string()))?;
        let old = std::mem::replace(&mut faction.id, id.clone());
        if self.factions.iter().all(|f| f.id != old) {
            self.replace_faction(&old, Some(&id));
        }
        Ok(())
    }

    /// Put `new` wherever `id` is named, or take the mention out.
    fn replace_faction(&mut self, id: &FactionId, new: Option<&FactionId>) {
        let put = |role: &mut Option<FactionId>| {
            if role.as_ref() == Some(id) {
                *role = new.cloned();
            }
        };
        let keep = |f: &mut FactionId| {
            let named = *f == *id;
            if let (true, Some(new)) = (named, new) {
                *f = new.clone();
            }
            !named || new.is_some()
        };
        let put_state = |conflict: &mut ConflictState, intel: &mut SystemIntel| {
            put(&mut conflict.attacker);
            put(&mut conflict.defender);
            put(&mut conflict.visible_controller);
            if let (Some(view), Some(new)) = (intel.by_observer.remove(id.as_str()), new) {
                intel.by_observer.insert(new.to_string(), view);
            }
            for view in intel.by_observer.values_mut() {
                let seen = &mut view.suspected_presences;
                seen.retain_mut(|p| keep(&mut p.faction_id));
            }
        };
        for sys in &mut self.systems {
            sys.primary_factions.retain_mut(keep);
            sys.archetype.imperial_co_sovereigns.retain_mut(keep);
            sys.orbital_assets.retain_mut(|a| keep(&mut a.faction_id));
            let is_gone = |side: &Option<FactionId>| new.is_none() && side.as_ref() == Some(id);
            if is_gone(&sys.blockade.blockader) || is_gone(&sys.blockade.besieged) {
                sys.blockade = Default::default();
            }
            put(&mut sys.blockade.blockader);
            put(&mut sys.blockade.besieged);
            let control = &mut sys.control;
            control.top_factions.retain_mut(|f| keep(&mut f.faction_id));
            put(&mut control.dominant);
            put(&mut control.sovereign);
            put(&mut control.orbital_controller);
            put(&mut control.economic_hegemon);
            put(&mut control.hidden_master);
            put_state(&mut sys.conflict, &mut sys.intel);
            for world in &mut sys.worlds {
                world.factions.retain_mut(|f| keep(&mut f.faction_id));
                world.claims.retain_mut(|c| keep(&mut c.faction_id));
                let control = &mut world.control;
                put(&mut control.dominant);
                put(&mut control.sovereign);
                put(&mut control.occupier);
                put(&mut control.economic_hegemon);
                put(&mut control.popular_authority);
                put(&mut control.hidden_master);
                for region in &mut world.regions {
                    put(&mut region.dominant);
                }
                put_state(&mut world.conflict, &mut world.intel);
            }
        }
        for route in &mut self.routes {
            route.controls.retain_mut(|c| keep(&mut c.faction_id));
        }
        for event in &mut self.chronicle.events {
            event.factions.retain_mut(keep);
            event.entities.retain_mut(|e| {
                let named = e.kind == HistoryEntityKind::Faction && *id == e.id;
                if let (true, Some(new)) = (named, new) {
                    e.id = new.to_string();
                }
                !named || new.is_some()
            });
        }
        let pairs = &mut Arc::make_mut(&mut self.relations).pairs;
        pairs.retain_mut(|p| {
            let (to, back) = (&mut p.a_to_b, &mut p.b_to_a);
            let ways = [&mut to.from, &mut to.to, &mut back.from, &mut back.to];
            keep(&mut p.a) && keep(&mut p.b) && ways.into_iter().all(keep)
        });
        // A pair is looked up with the smaller id first.
        for pair in pairs.iter_mut().filter(|p| p.a > p.b) {
            std::mem::swap(&mut pair.a, &mut pair.b);
            std::mem::swap(&mut pair.a_to_b, &mut pair.b_to_a);
        }
        let reach = &mut Arc::make_mut(&mut self.power_projection).by_faction;
        if let (Some(systems), Some(new)) = (reach.remove(id), new) {
            reach.insert(new.clone(), systems);
        }
        if !self.influence_field.cells.is_empty() {
            self.influence_field = crate::influence_field::build(self).into();
        }
    }

    // ── Region mutations ────────────────────────────────────────────────────

    pub fn add_region(
        &mut self,
        id: &str,
        name: &str,
        kind: RegionConditionKind,
        centre: HexCoord,
    ) -> String {
        std::sync::Arc::make_mut(&mut self.regions).push(WarpRegion {
            id: id.to_string(),
            name: name.to_string(),
            kind,
            hexes: vec![centre],
            centre,
        });
        id.to_string()
    }

    /// Remove a region + everything that names it.
    pub fn remove_region(&mut self, id: &str) -> Result<Links, MutationError> {
        let regions = std::sync::Arc::make_mut(&mut self.regions);
        let len_before = regions.len();
        regions.retain(|r| r.id != id);
        if regions.len() == len_before {
            return Err(MutationError::RegionNotFound(id.to_string()));
        }
        Ok(self.unlink(&BTreeSet::from([id])))
    }

    pub fn add_region_hex(&mut self, id: &str, hex: HexCoord) -> Result<(), MutationError> {
        let region = std::sync::Arc::make_mut(&mut self.regions)
            .iter_mut()
            .find(|r| r.id == id)
            .ok_or_else(|| MutationError::RegionNotFound(id.to_string()))?;
        if !region.hexes.contains(&hex) {
            region.hexes.push(hex);
        }
        Ok(())
    }

    pub fn remove_region_hex(&mut self, id: &str, hex: HexCoord) -> Result<(), MutationError> {
        let region = std::sync::Arc::make_mut(&mut self.regions)
            .iter_mut()
            .find(|r| r.id == id)
            .ok_or_else(|| MutationError::RegionNotFound(id.to_string()))?;
        region.hexes.retain(|h| *h != hex);
        Ok(())
    }

    // ── Archetype / intel / history / overrides ─────────────────────────────

    pub fn set_archetype(
        &mut self,
        system: &SystemId,
        state: crate::archetypes::ArchetypeState,
    ) -> Result<(), MutationError> {
        let sys = self
            .systems
            .iter_mut()
            .find(|s| s.id == *system)
            .ok_or_else(|| MutationError::SystemNotFound(system.to_string()))?;
        sys.archetype = state;
        Ok(())
    }

    // ── Re-indexing (kept from §49) ─────────────────────────────────────────

    /// Re-indexes all system and world IDs (§15.2).
    ///
    /// If `stable` is true ("compat" mode), existing valid IDs are preserved.
    /// New IDs are assigned to systems without IDs, and holes are not filled.
    ///
    /// If `stable` is false ("renumber-on-save" mode), all systems are
    /// re-numbered sequentially based on their current order in the
    /// `systems` vec.
    pub fn reindex_ids(
        &mut self,
        stable: bool,
    ) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
        if stable {
            self.reindex_stable()
        } else {
            self.reindex_sequential()
        }
    }

    fn reindex_sequential(&mut self) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
        let mut old_to_new_sys = BTreeMap::new();
        let mut old_to_new_world = BTreeMap::new();

        for (i, sys) in self.systems.iter_mut().enumerate() {
            let new_index = i + 1;
            let new_id = system_id(new_index);
            let old_id = sys.id.clone();

            if old_id != new_id {
                old_to_new_sys.insert(old_id.to_string(), new_id.to_string());
                sys.id = new_id;
            }
            sys.index = new_index;

            for (j, world) in sys.worlds.iter_mut().enumerate() {
                let widx = j + 1;
                let new_w_id = world_id(new_index, widx);
                let old_w_id = world.id.clone();

                if old_w_id != new_w_id {
                    old_to_new_world.insert(old_w_id.to_string(), new_w_id.to_string());
                    world.id = new_w_id;
                }
                world.index = widx;
            }
        }

        self.apply_id_migrations(old_to_new_sys.clone(), old_to_new_world.clone());
        (old_to_new_sys, old_to_new_world)
    }

    fn reindex_stable(&mut self) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
        let mut next_sys_index = self.systems.iter().map(|s| s.index).max().unwrap_or(0) + 1;

        let mut old_to_new_sys = BTreeMap::new();
        let mut old_to_new_world = BTreeMap::new();
        // What keeps its id keeps its references, also when another one had the same id.
        let systems = self.systems.iter().filter(|s| s.index > 0);
        let worlds = self.all_worlds().filter(|w| w.index > 0);
        let kept = systems.map(|s| s.id.to_string());
        let kept: BTreeSet<_> = kept.chain(worlds.map(|w| w.id.to_string())).collect();

        for sys in &mut self.systems {
            if sys.id.is_empty() || sys.index == 0 {
                let old = std::mem::replace(&mut sys.id, system_id(next_sys_index));
                old_to_new_sys.insert(old.to_string(), sys.id.to_string());
                sys.index = next_sys_index;
                next_sys_index += 1;
            }

            let mut next_world_index = sys.worlds.iter().map(|w| w.index).max().unwrap_or(0) + 1;

            for world in &mut sys.worlds {
                if world.id.is_empty() || world.index == 0 {
                    let new_id = world_id(sys.index, next_world_index);
                    let old = std::mem::replace(&mut world.id, new_id);
                    old_to_new_world.insert(old.to_string(), world.id.to_string());
                    world.index = next_world_index;
                    next_world_index += 1;
                }
            }
        }
        old_to_new_sys.retain(|id: &String, _| !id.is_empty() && !kept.contains(id));
        old_to_new_world.retain(|id: &String, _| !id.is_empty() && !kept.contains(id));

        self.apply_id_migrations(old_to_new_sys.clone(), old_to_new_world.clone());
        (old_to_new_sys, old_to_new_world)
    }

    fn apply_id_migrations(
        &mut self,
        sys_map: BTreeMap<String, String>,
        world_map: BTreeMap<String, String>,
    ) {
        if sys_map.is_empty() && world_map.is_empty() {
            return;
        }

        let mut ids = world_map.clone();
        for (old, new) in &sys_map {
            ids.insert(old.clone(), new.clone());
            ids.insert(format!("subsector-{old}"), format!("subsector-{new}"));
        }
        for route in &mut self.routes {
            let old = route_id(&route.from_system_id, &route.to_system_id);
            follow(&mut route.from_system_id, &ids);
            follow(&mut route.to_system_id, &ids);
            // Hidden lanes have an ending of their own.
            let ending = route.id.strip_prefix(old.as_str()).unwrap_or_default();
            let new = route_id(&route.from_system_id, &route.to_system_id);
            let new = format!("{new}{ending}");
            ids.insert(route.id.to_string(), new.clone());
            route.id = new.into();
        }
        for (_, _, systems, worlds) in homes(&mut self.factions) {
            systems.iter_mut().for_each(|id| follow(id, &ids));
            worlds.iter_mut().for_each(|id| follow(id, &ids));
        }
        let economy = Arc::make_mut(&mut self.economy);
        for w in &mut economy.worlds {
            follow(&mut w.system_id, &ids);
            follow(&mut w.world_id, &ids);
        }
        for s in &mut economy.systems {
            follow(&mut s.system_id, &ids);
        }
        for r in &mut economy.routes {
            follow(&mut r.route_id, &ids);
            follow(&mut r.from_system_id, &ids);
            follow(&mut r.to_system_id, &ids);
        }
        for e in &mut economy.dependency_edges {
            e.route_id.iter_mut().for_each(|id| follow(id, &ids));
            follow(&mut e.from_system_id, &ids);
            follow(&mut e.to_system_id, &ids);
        }
        let reach = &mut Arc::make_mut(&mut self.power_projection).by_faction;
        for systems in reach.values_mut() {
            let renumbered = std::mem::take(systems).into_iter().map(|(mut id, value)| {
                follow(&mut id, &ids);
                (id, value)
            });
            *systems = renumbered.collect();
        }
        for event in &mut self.chronicle.events {
            match &mut event.anchor {
                HistoryAnchor::System { system_id } => follow(system_id, &ids),
                HistoryAnchor::World {
                    system_id,
                    world_id,
                } => {
                    follow(system_id, &ids);
                    follow(world_id, &ids);
                }
                HistoryAnchor::Route {
                    route_id,
                    from_system_id,
                    to_system_id,
                } => {
                    follow(route_id, &ids);
                    follow(from_system_id, &ids);
                    follow(to_system_id, &ids);
                }
                HistoryAnchor::Subsector { subsector_id } => follow(subsector_id, &ids),
                _ => {}
            }
            for entity in &mut event.entities {
                follow(&mut entity.id, &ids);
            }
            for c in &mut event.consequences {
                c.entity_id.iter_mut().for_each(|id| follow(id, &ids));
            }
        }

        for (old, new) in sys_map {
            self.id_history.insert(old, new);
        }
        for (old, new) in world_map {
            self.id_history.insert(old, new);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::relations::FactionRelation;
    use crate::sector_model::{GeneratedFaction, HexCoord};

    fn empty() -> GeneratedSector {
        GeneratedSector::empty("t", "Title", "seed", 8, 8)
    }

    #[test]
    fn add_system_assigns_sequential_ids() {
        let mut s = empty();
        let a = s.add_system(HexCoord { q: 0, r: 0 }, "A").unwrap();
        let b = s.add_system(HexCoord { q: 1, r: 0 }, "B").unwrap();
        assert_eq!(a.as_str(), "sys-0001");
        assert_eq!(b.as_str(), "sys-0002");
        assert_eq!(s.manifest.system_count, 2);
    }

    #[test]
    fn add_system_rejects_collision() {
        let mut s = empty();
        s.add_system(HexCoord { q: 1, r: 1 }, "A").unwrap();
        let err = s.add_system(HexCoord { q: 1, r: 1 }, "B");
        assert!(matches!(err, Err(MutationError::CoordOccupied(_))));
    }

    #[test]
    fn the_history_names_no_subsector_without_its_capital() {
        let mut s = empty();
        let capital = s.add_system(HexCoord { q: 0, r: 0 }, "A").unwrap();
        let id = format!("subsector-{capital}");
        let event = serde_json::json!({
            "id": "own", "date": "M41.001", "kind": "founding", "narrative": "", "weight": 1,
            "factions": [], "anchor": { "scope": "subsector", "subsector_id": id },
            "entities": [{ "kind": "subsector", "id": id }],
            "consequences": [
                { "kind": "subsector_capital_named", "description": "", "entity_id": capital },
            ],
        });
        let event: HistoryEvent = serde_json::from_value(event).unwrap();
        s.chronicle.events.push(event);
        let text = |s: &GeneratedSector| serde_json::to_string(&s.chronicle).unwrap();
        let before = text(&s);

        let links = s.remove_system(&capital).unwrap();
        assert!(!text(&s).contains(capital.as_str()), "{}", text(&s));
        s.relink(&links);
        assert_eq!(text(&s), before);
    }

    #[test]
    fn two_systems_have_one_route_at_most() {
        let mut s = empty();
        let mut add = |q, name| s.add_system(HexCoord { q, r: 0 }, name).unwrap();
        let (a, b, c) = (add(0, "A"), add(1, "B"), add(4, "C"));
        let (kind, stability) = (RouteType::SmugglingLane, RouteStability::Stable);
        s.add_route(&a, &b, kind, stability).unwrap();
        s.add_route(&b, &c, kind, stability).unwrap();
        s.routes[0].id = "route-sys-0001-sys-0002-smuggling".into();

        let twice = s.add_route(&b, &a, RouteType::ChartedPassage, stability);
        let text = twice.unwrap_err().to_string();
        assert_eq!(text, "a route between B and A already exists");
        assert!(s.add_route(&a, &a, kind, stability).is_err());
        assert!(s.move_route(0, &c, &b).is_err());
        assert!(s.move_route(0, &b, &b).is_err());
        assert_eq!((&s.routes[0].to_system_id, s.routes.len()), (&b, 2));

        s.move_route(0, &a, &c).unwrap();
        assert_eq!(
            (&s.routes[0].id, s.routes[0].distance),
            (&route_id(&a, &c), 4)
        );
    }

    #[test]
    fn remove_system_cleans_up_routes() {
        let mut s = empty();
        let a = s.add_system(HexCoord { q: 0, r: 0 }, "A").unwrap();
        let b = s.add_system(HexCoord { q: 2, r: 0 }, "B").unwrap();
        s.add_route(&a, &b, RouteType::StableWarpLane, RouteStability::Stable)
            .unwrap();
        assert_eq!(s.routes.len(), 1);
        s.remove_system(&a).unwrap();
        assert!(s.routes.is_empty());
        assert_eq!(s.systems.len(), 1);
    }

    #[test]
    fn add_system_full_carries_kind_and_star() {
        let mut s = empty();
        let star = GeneratedStar {
            colour_code: "W".into(),
            colour_name: "white".into(),
            spectral_type: Some("W".into()),
            source_row_index: None,
        };
        let id = s
            .add_system_full(
                HexCoord { q: 1, r: 1 },
                "Nova",
                SystemKind::BlackHole,
                Some(star.clone()),
            )
            .unwrap();
        let sys = s.systems.iter().find(|x| x.id == id).unwrap();
        assert_eq!(sys.kind, SystemKind::BlackHole);
        assert_eq!(
            sys.star.as_ref().map(|st| st.colour_code.as_ref()),
            Some("W")
        );
        assert_eq!(&*sys.name, "Nova");
    }

    #[test]
    fn a_new_world_has_the_colour_of_its_star_and_an_orbit_of_its_own() {
        let mut s = empty();
        let star = GeneratedStar {
            colour_code: "K".into(),
            colour_name: "orange dwarf".into(),
            spectral_type: None,
            source_row_index: None,
        };
        let coord = HexCoord { q: 1, r: 1 };
        let sys = s.add_system_full(coord, "A", SystemKind::Star, Some(star));
        let sys = sys.unwrap();
        s.add_world_to_system(&sys, "A I").unwrap();
        s.add_world_to_system(&sys, "A II").unwrap();
        let worlds = &s.systems[0].worlds;
        assert_eq!(worlds[0].world.star_colour, StarColour::OrangeDwarf);
        assert!(worlds[0].tags.contains(&"star:orange_dwarf".into()));
        assert_eq!((worlds[0].orbit, worlds[1].orbit), (1, 2));
    }

    /// `remove_system` is the single correct teardown: it drops the system, every
    /// route touching it, AND scrubs the system + its worlds from every faction's
    /// `system_presence` / `world_presence` (the cleanup the viewer map-edit
    /// stacks used to hand-roll divergently — F11).
    #[test]
    fn remove_system_prunes_routes_and_faction_presence() {
        let mut s = empty();
        let a = s.add_system(HexCoord { q: 0, r: 0 }, "A").unwrap();
        let b = s.add_system(HexCoord { q: 2, r: 0 }, "B").unwrap();
        // a world on the system being removed
        let wa = s.add_world_to_system(&a, "A-I").unwrap();
        // a route touching the removed system + an unrelated route that must survive
        let c = s.add_system(HexCoord { q: 4, r: 0 }, "C").unwrap();
        s.add_route(&a, &b, RouteType::StableWarpLane, RouteStability::Stable)
            .unwrap();
        let bc = s
            .add_route(&b, &c, RouteType::StableWarpLane, RouteStability::Stable)
            .unwrap();

        // a faction present on the removed system + its world, plus on a survivor
        let f = FactionId::new("imperium");
        s.factions.push(GeneratedFaction {
            id: f.clone(),
            name: "Imperium".into(),
            kind: "imperial".into(),
            disposition: "neutral".into(),
            subfactions: Vec::new(),
            system_presence: vec![a.clone(), b.clone()],
            world_presence: vec![wa.clone()],
            power: Default::default(),
        });

        s.remove_system(&a).unwrap();

        // system + its routes gone; the unrelated b–c route survives
        assert!(!s.systems.iter().any(|x| x.id == a));
        assert_eq!(s.routes.len(), 1);
        assert_eq!(s.routes[0].id, bc);
        // faction presence scrubbed of the removed system + its world, survivor kept
        let fac = s.factions.iter().find(|x| x.id == f).unwrap();
        assert!(!fac.system_presence.contains(&a));
        assert!(fac.system_presence.contains(&b));
        assert!(!fac.world_presence.contains(&wa));
        // manifest counts refreshed
        assert_eq!(s.manifest.system_count, s.systems.len());
        assert_eq!(s.manifest.route_count, s.routes.len());
    }

    #[test]
    fn move_system_updates_route_distance() {
        let mut s = empty();
        let a = s.add_system(HexCoord { q: 0, r: 0 }, "A").unwrap();
        let b = s.add_system(HexCoord { q: 1, r: 0 }, "B").unwrap();
        s.add_route(&a, &b, RouteType::StableWarpLane, RouteStability::Stable)
            .unwrap();
        assert_eq!(s.routes[0].distance, 1);
        s.move_system(&b, HexCoord { q: 5, r: 0 }).unwrap();
        assert_eq!(s.routes[0].distance, 5);
    }

    #[test]
    fn recompute_route_distances_refreshes_all_from_coords() {
        let mut s = empty();
        let a = s.add_system(HexCoord { q: 0, r: 0 }, "A").unwrap();
        let b = s.add_system(HexCoord { q: 1, r: 0 }, "B").unwrap();
        let c = s.add_system(HexCoord { q: 2, r: 0 }, "C").unwrap();
        s.add_route(&a, &b, RouteType::StableWarpLane, RouteStability::Stable)
            .unwrap();
        s.add_route(&b, &c, RouteType::StableWarpLane, RouteStability::Stable)
            .unwrap();
        // Move a system without going through `move_system` (mirrors the viewer's
        // direct drag edit), so the distances are now stale.
        s.systems.iter_mut().find(|x| x.id == c).unwrap().coord = HexCoord { q: 5, r: 0 };
        assert_eq!(s.routes[1].distance, 1);
        s.recompute_route_distances();
        assert_eq!(s.routes[0].distance, 1); // a–b unchanged
        assert_eq!(s.routes[1].distance, 4); // b–c refreshed (1→4)
    }

    #[test]
    fn swap_systems_exchanges_coords_and_refreshes_distance() {
        let mut s = empty();
        let a = s.add_system(HexCoord { q: 0, r: 0 }, "A").unwrap();
        let b = s.add_system(HexCoord { q: 4, r: 0 }, "B").unwrap();
        s.add_route(&a, &b, RouteType::StableWarpLane, RouteStability::Stable)
            .unwrap();
        s.swap_systems(&a, &b).unwrap();
        let sa = s.systems.iter().find(|x| x.id == a).unwrap();
        let sb = s.systems.iter().find(|x| x.id == b).unwrap();
        assert_eq!(sa.coord, HexCoord { q: 4, r: 0 });
        assert_eq!(sb.coord, HexCoord { q: 0, r: 0 });
        assert_eq!(s.routes[0].distance, 4);
    }

    #[test]
    fn swap_systems_unknown_id_errors() {
        let mut s = empty();
        let a = s.add_system(HexCoord { q: 0, r: 0 }, "A").unwrap();
        let phantom = SystemId::new("sys-9999");
        assert!(matches!(
            s.swap_systems(&a, &phantom),
            Err(MutationError::SystemNotFound(_))
        ));
    }

    #[test]
    fn references_follow_what_had_the_number_zero() {
        let mut s = empty();
        let a = s.add_system(HexCoord { q: 0, r: 0 }, "A").unwrap();
        let b = s.add_system(HexCoord { q: 1, r: 0 }, "B").unwrap();
        let world = s.add_world_to_system(&a, "A I").unwrap();
        s.add_route(&a, &b, RouteType::StableWarpLane, RouteStability::Stable)
            .unwrap();
        s.systems[0].index = 0;
        s.systems[0].worlds[0].index = 0;

        let (systems, worlds) = s.reindex_ids(true);
        let (new, new_world) = (s.systems[0].id.clone(), s.systems[0].worlds[0].id.clone());
        assert!(new != a && new_world != world);
        assert_eq!(systems, [(a.to_string(), new.to_string())].into());
        assert_eq!(worlds, [(world.to_string(), new_world.to_string())].into());
        assert_eq!(s.routes[0].from_system_id, new);

        // No system has a number: A gets the id that B had.
        s.systems.reverse();
        s.systems.iter_mut().for_each(|sys| sys.index = 0);
        s.reindex_ids(true);
        let a = s.systems[1].id.clone();
        assert_eq!(a, b);
        assert_eq!(s.routes[0].from_system_id, a);
        assert_eq!(s.routes[0].to_system_id, s.systems[0].id);

        // B has the id of A, or none: what names A still does.
        for id in [a.as_str(), ""] {
            s.systems[0].id = id.into();
            s.systems[0].index = 0;
            assert_eq!(s.reindex_ids(true).0, [].into());
            assert_eq!(s.routes[0].from_system_id, a);
        }
    }

    #[test]
    fn reindex_stable_preserves_existing() {
        let mut s = empty();
        let a = s.add_system(HexCoord { q: 0, r: 0 }, "A").unwrap();
        s.reindex_ids(true);
        assert!(s.systems.iter().any(|sys| sys.id == a));
    }

    #[test]
    fn reindex_sequential_writes_tombstones() {
        let mut s = empty();
        s.add_system(HexCoord { q: 0, r: 0 }, "A").unwrap();
        s.add_system(HexCoord { q: 1, r: 0 }, "B").unwrap();
        s.systems[0].id = SystemId::new("sys-0099");
        s.reindex_ids(false);
        assert!(s.id_history.contains_key("sys-0099"));
        assert_eq!(
            s.id_history.get("sys-0099").map(String::as_str),
            Some("sys-0001")
        );
    }

    /// Whether the text `id` is anywhere in `value`, also as a key.
    fn names(value: &serde_json::Value, id: &str) -> bool {
        match value {
            serde_json::Value::String(text) => text == id,
            serde_json::Value::Array(all) => all.iter().any(|v| names(v, id)),
            serde_json::Value::Object(all) => all.iter().any(|(key, v)| key == id || names(v, id)),
            _ => false,
        }
    }

    fn generated() -> GeneratedSector {
        let project = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/m42_project");
        crate::generate_sector(crate::load_project(project).unwrap()).unwrap()
    }

    #[test]
    fn what_is_removed_is_named_nowhere_until_its_links_come_back() {
        let figures = |s: &GeneratedSector| {
            serde_json::to_value((&s.economy, &s.power_projection, &s.chronicle)).unwrap()
        };
        let check = |s: &GeneratedSector, before: &GeneratedSector, id: &str, links: &Links| {
            assert!(names(&figures(before), id), "{id}");
            assert!(!names(&serde_json::to_value(s).unwrap(), id), "{id}");
            let report = crate::validate_sector(s);
            assert!(report.ok, "{:?}", report.violations);
            for f in &s.factions {
                let here = |w: &GeneratedWorld| w.factions.iter().any(|p| p.faction_id == f.id);
                let systems = s.systems.iter().filter(|x| x.worlds.iter().any(here));
                assert!(f.system_presence.iter().eq(systems.map(|x| &x.id)), "{id}");
            }
            let ore = s.economy.worlds.iter().map(|w| w.vector.ore);
            assert!((s.economy.sector_balance.ore - ore.sum::<f32>()).abs() < 0.1);
            let mut s = s.clone();
            s.chronicle.events.reverse();
            s.relink(links);
            s.chronicle.events.reverse();
            assert!(figures(&s) == figures(before), "{id}");
        };
        let mut s = generated();
        let system = s.routes[0].from_system_id.clone();
        let route = s.routes[0].id.clone();
        let before = s.clone();
        let links = s.remove_route(&route).unwrap();
        check(&s, &before, &route, &links);

        let worlds = s.get_system(&system).unwrap().worlds.clone();
        for world in &worlds[1..] {
            let before = s.clone();
            let links = s.remove_world(&world.id).unwrap();
            check(&s, &before, &world.id, &links);
        }
        let before = s.clone();
        let links = s.remove_system(&system).unwrap();
        check(&s, &before, &system, &links);
        check(&s, &before, &worlds[0].id, &links);
    }

    #[test]
    fn new_numbers_reach_all_that_names_a_system_or_a_world() {
        // Without what does not follow: no one looks a system up by these ids and texts.
        let text = |s: &GeneratedSector| {
            let mut s = s.clone();
            s.id_history.clear();
            for sys in &mut s.systems {
                sys.index = 0;
                sys.orbital_assets.clear();
            }
            for event in &mut s.chronicle.events {
                (event.id, event.summary, event.narrative) = Default::default();
            }
            serde_json::to_string_pretty(&s).unwrap()
        };
        let mut s = generated();
        let first = s.systems[0].id.clone();
        s.remove_system(&first).unwrap();
        let before = text(&s);
        let (systems, _) = s.reindex_ids(false);

        let mut parts = before.split("sys-");
        let mut want = parts.next().unwrap().to_string();
        for part in parts {
            let (number, rest) = part.split_at(4);
            let id = format!("sys-{number}");
            want += systems.get(&id).unwrap_or(&id);
            want += rest;
        }
        let is = text(&s);
        let wrong = want.lines().zip(is.lines()).find(|(want, is)| want != is);
        assert!(want == is, "{wrong:?}");
    }

    #[test]
    fn a_removed_faction_is_named_nowhere() {
        let mut s = generated();
        let (events, relations) = (s.chronicle.events.len(), s.relations.pairs.len());

        // Two factions with one id: what names it means the other one now.
        s.factions.push(s.factions[0].clone());
        s.remove_faction(0).unwrap();
        assert_eq!(s.relations.pairs.len(), relations);

        while let Some(faction) = s.factions.first().cloned() {
            s.remove_faction(0).unwrap();
            let json = serde_json::to_value(&s).unwrap();
            assert!(!names(&json, faction.id.as_str()), "{}", faction.id);
            let mut blockades = s.systems.iter().map(|sys| &sys.blockade);
            assert!(blockades
                .all(|b| b.is_default() || (b.blockader.is_some() && b.besieged.is_some())));
            let report = crate::validate_sector(&s);
            assert!(report.ok, "{:?}", report.violations);
        }
        assert_eq!(s.chronicle.events.len(), events);
        assert!(s.remove_faction(0).is_err());
    }

    #[test]
    fn a_new_id_of_a_faction_reaches_all_that_names_it() {
        let json = |s: &GeneratedSector| serde_json::to_value(s).unwrap();
        let mut s = generated();
        // The id of a faction is often the name of its kind too.
        s.factions.iter_mut().for_each(|f| f.kind = "k".into());
        let ids = s.factions.iter().map(|f| f.id.clone()).collect();
        s.systems[0].archetype.imperial_co_sovereigns = ids;
        let before = json(&s);
        let other = s.factions[1].id.clone();
        assert!(s.set_faction_id(0, other).is_err());
        assert!(s.set_faction_id(0, "".into()).is_err());

        for i in 0..s.factions.len() {
            let faction = s.factions[i].clone();
            s.set_faction_id(i, "m".into()).unwrap();
            let in_order = |p: &FactionRelation| p.a < p.b && p.a == p.a_to_b.from;
            assert!(s.relations.pairs.iter().all(in_order));
            let report = crate::validate_sector(&s);
            assert!(report.ok, "{:?}", report.violations);
            // A sub-faction can have the id of its faction. That one stays.
            let shared = faction.subfactions.iter().any(|sub| sub.id == faction.id);
            assert!(shared || !names(&json(&s), &faction.id), "{}", faction.id);
            s.set_faction_id(i, faction.id).unwrap();
            assert!(json(&s) == before);
        }

        // Two factions with one id: what names it still means the other one.
        s.factions.push(s.factions[0].clone());
        s.set_faction_id(s.factions.len() - 1, "m".into()).unwrap();
        s.factions.pop();
        assert!(json(&s) == before);
    }
}

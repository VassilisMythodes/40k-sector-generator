//! Per-cluster summary aggregation, faction-control tallies, ownership
//! resolution, and capital selection (spec §10.4 / §10.5).
//!
//! All entry points here are reached from
//! [`super::build_subsectors`]. Internal scoring helpers stay private.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use crate::sector_model::{
    FactionInfluence, GeneratedRoute, GeneratedSector, GeneratedSystem, GeneratedWorld,
    RouteStability,
};
use crate::worlds::{Population, TechLevel};
use crate::FxMap;

use super::{FactionControlSummary, ScoredId, Subsector, SubsectorSummary};

// ── Ownership resolution (spec §10.4.1) ────────────────────────────────────────

#[derive(Debug, Clone)]
struct SystemOwnership {
    /// Some(faction_id) when a faction has a clear lead; None = contested.
    owner: Option<crate::ids::FactionId>,
    /// Per-faction owned-world counts within this system.
    owned_worlds_by_faction: BTreeMap<crate::ids::FactionId, Vec<crate::ids::WorldId>>,
    /// True if the system has at least one inhabited world.
    inhabited: bool,
    /// Other factions that contributed signal but did not win ownership.
    contested_with: BTreeSet<crate::ids::FactionId>,
}

fn resolve_system_owners(
    sector: &GeneratedSector,
    words: &FxMap<&str, u8>,
) -> BTreeMap<crate::ids::SystemId, SystemOwnership> {
    let mut out = BTreeMap::new();
    for sys in &sector.systems {
        let mut scores: BTreeMap<crate::ids::FactionId, i32> = BTreeMap::new();
        let mut owned_worlds_by_faction: BTreeMap<crate::ids::FactionId, Vec<crate::ids::WorldId>> =
            BTreeMap::new();
        let mut inhabited = false;

        // Find capital-like and highest-pop worlds (sec §10.4.1 bonuses).
        let mut max_pop_world: Option<(&GeneratedWorld, i32)> = None;
        for w in sys.worlds.iter() {
            let rank = population_rank(&w.world.population);
            if rank > 0 {
                inhabited = true;
            }
            if max_pop_world.map(|(_, r)| rank > r).unwrap_or(true) {
                max_pop_world = Some((w, rank));
            }
        }

        for f in &sys.primary_factions {
            *scores.entry(f.clone()).or_default() += 3;
        }
        for w in sys.worlds.iter() {
            // Infer per-world owner: faction with strongest influence, tied = no clear owner.
            let inferred_owner = infer_world_owner(w);
            if let Some(ref owner) = inferred_owner {
                *scores.entry(owner.clone()).or_default() += 8;
                owned_worlds_by_faction
                    .entry(owner.clone())
                    .or_default()
                    .push(w.id.clone());
            }
            for p in &w.factions {
                *scores.entry(p.faction_id.clone()).or_default() +=
                    ownership_influence_weight(p.influence);
            }
            // Capital-like world bonus.
            if world_keywords(w, words) & CAPITAL != 0 {
                if let Some(owner) = inferred_owner.as_ref() {
                    *scores.entry(owner.clone()).or_default() += 4;
                }
            }
            if let Some((mpw, _)) = max_pop_world {
                if mpw.id == w.id {
                    if let Some(owner) = inferred_owner.as_ref() {
                        *scores.entry(owner.clone()).or_default() += 3;
                    }
                }
            }
        }

        // Pick top two for clear-lead test.
        let mut ranked: Vec<(crate::ids::FactionId, i32)> = scores.into_iter().collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let (owner, contested_with) = match ranked.as_slice() {
            [] => (None, BTreeSet::new()),
            [(id, s)] if *s >= 6 => (Some(id.clone()), BTreeSet::new()),
            [_] => (None, BTreeSet::new()),
            [(id_a, sa), (id_b, sb), ..] => {
                if *sa >= 6 && *sa >= *sb + 3 {
                    (Some(id_a.clone()), BTreeSet::new())
                } else {
                    let mut others = BTreeSet::new();
                    others.insert(id_a.clone());
                    others.insert(id_b.clone());
                    (None, others)
                }
            }
        };

        out.insert(
            sys.id.clone(),
            SystemOwnership {
                owner,
                owned_worlds_by_faction,
                inhabited,
                contested_with,
            },
        );
    }
    out
}

fn infer_world_owner(world: &GeneratedWorld) -> Option<crate::ids::FactionId> {
    if world.factions.is_empty() {
        return None;
    }
    let mut best: Option<(&str, u8)> = None;
    let mut tied = false;
    for p in &world.factions {
        let rank = influence_rank_inclusive(p.influence);
        match best {
            None => best = Some((p.faction_id.as_str(), rank)),
            Some((_, br)) if rank > br => {
                best = Some((p.faction_id.as_str(), rank));
                tied = false;
            }
            Some((_, br)) if rank == br => tied = true,
            _ => {}
        }
    }
    if tied {
        return None;
    }
    best.map(|(id, _)| crate::ids::FactionId::new(id))
}

fn ownership_influence_weight(i: FactionInfluence) -> i32 {
    match i {
        FactionInfluence::Dominant => 6,
        FactionInfluence::Significant => 3,
        FactionInfluence::Minor => 1,
        FactionInfluence::Hidden => 1,
    }
}

fn influence_rank_inclusive(i: FactionInfluence) -> u8 {
    match i {
        FactionInfluence::Dominant => 4,
        FactionInfluence::Significant => 3,
        FactionInfluence::Minor => 2,
        FactionInfluence::Hidden => 1,
    }
}

// ── Summary aggregation (spec §10) ─────────────────────────────────────────────

/// What the scores of systems and worlds are made from, read once per sector.
pub(super) struct Tables<'a> {
    pub sys_by_id: BTreeMap<&'a str, &'a GeneratedSystem>,
    route_by_id: BTreeMap<&'a str, &'a GeneratedRoute>,
    pub route_degree: BTreeMap<&'a str, u32>,
    stable_route_degree: BTreeMap<&'a str, u32>,
    owners: BTreeMap<crate::ids::SystemId, SystemOwnership>,
    /// The [`keywords`] of each tag and feature of the sector. Searching the same texts anew for
    /// every world took most of the time in a large sector.
    words: FxMap<&'a str, u8>,
}

impl<'a> Tables<'a> {
    pub fn new(sector: &'a GeneratedSector) -> Self {
        let mut route_degree: BTreeMap<&str, u32> = BTreeMap::new();
        let mut stable_route_degree: BTreeMap<&str, u32> = BTreeMap::new();
        for r in &sector.routes {
            for id in [r.from_system_id.as_str(), r.to_system_id.as_str()] {
                *route_degree.entry(id).or_default() += 1;
                if r.stability == RouteStability::Stable {
                    *stable_route_degree.entry(id).or_default() += 1;
                }
            }
        }
        let mut words: FxMap<&str, u8> = FxMap::default();
        for sys in &sector.systems {
            let worlds = sys.worlds.iter();
            let features = worlds.clone().flat_map(|w| &w.world.notable_features);
            let tags = sys.tags.iter().chain(worlds.flat_map(|w| &w.tags));
            for text in tags.map(|t| &**t).chain(features.map(|f| f.as_ref())) {
                words.entry(text).or_insert_with(|| keywords(text));
            }
        }
        Self {
            sys_by_id: sector.systems.iter().map(|s| (s.id.as_str(), s)).collect(),
            route_by_id: sector.routes.iter().map(|r| (r.id.as_str(), r)).collect(),
            route_degree,
            stable_route_degree,
            owners: resolve_system_owners(sector, &words),
            words,
        }
    }
}

pub(super) fn populate_summary(cell: &mut Subsector, tables: &Tables<'_>) {
    let Tables {
        sys_by_id,
        route_by_id,
        route_degree,
        owners,
        ..
    } = tables;
    let mut summary = SubsectorSummary {
        system_count: cell.system_ids.len() as u32,
        internal_route_count: cell.route_ids_internal.len() as u32,
        border_route_count: cell.route_ids_border.len() as u32,
        ..Default::default()
    };

    let mut dominant_scores: BTreeMap<crate::ids::FactionId, i32> = BTreeMap::new();

    let mut total_worlds: u32 = 0;
    for sid in &cell.system_ids {
        let Some(&sys) = sys_by_id.get(sid.as_str()) else {
            continue;
        };
        total_worlds += sys.worlds.len() as u32;
        for pf in &sys.primary_factions {
            *dominant_scores.entry(pf.clone()).or_default() += 2;
        }
        for w in sys.worlds.iter() {
            *summary
                .world_type_counts
                .entry(w.world.world_type.to_string().into())
                .or_default() += 1;
            *summary
                .population_counts
                .entry(w.world.population.to_string().into())
                .or_default() += 1;
            *summary
                .tech_level_counts
                .entry(w.world.tech_level.to_string().into())
                .or_default() += 1;
            *summary
                .government_counts
                .entry(w.world.government.to_string().into())
                .or_default() += 1;
            for feat in &w.world.notable_features {
                *summary
                    .feature_counts
                    .entry(feat.to_string().into())
                    .or_default() += 1;
            }
            for p in &w.factions {
                *dominant_scores.entry(p.faction_id.clone()).or_default() +=
                    dominant_influence_weight(p.influence);
            }
        }
    }
    summary.world_count = total_worlds;

    // Aggregate route counts via internal + border routes touching this cell.
    let mut routes_seen: BTreeSet<&str> = BTreeSet::new();
    for rid in cell
        .route_ids_internal
        .iter()
        .chain(cell.route_ids_border.iter())
    {
        if !routes_seen.insert(rid.as_str()) {
            continue;
        }
        let Some(&r) = route_by_id.get(rid.as_str()) else {
            continue;
        };
        let rs_key = format!("{}", r.stability);
        *summary
            .route_stability_counts
            .entry(rs_key.into())
            .or_default() += 1;
    }

    // Dominant factions (top N, default 3).
    let mut dominant: Vec<ScoredId> = dominant_scores
        .into_iter()
        .map(|(id, score)| ScoredId { id, score })
        .collect();
    dominant.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.id.cmp(&b.id)));
    dominant.truncate(3);
    summary.dominant_factions = dominant;

    // Faction control. Build per-faction ownership tallies from member systems.
    let (faction_control, controlling) = build_faction_control(cell, sys_by_id, owners);
    summary.faction_control = faction_control;
    summary.controlling_faction_id = controlling;

    // Primary and capital systems.
    summary.primary_system_id = pick_primary_system(cell, sys_by_id, route_degree);
    let (cap_sys, cap_world) =
        pick_capital(cell, tables, summary.controlling_faction_id.as_deref());
    summary.subsector_capital_system_id = cap_sys;
    summary.subsector_capital_world_id = cap_world;

    cell.summary = summary;
}

fn dominant_influence_weight(i: FactionInfluence) -> i32 {
    match i {
        FactionInfluence::Dominant => 3,
        FactionInfluence::Significant => 2,
        FactionInfluence::Minor => 1,
        FactionInfluence::Hidden => 1,
    }
}

fn build_faction_control(
    cell: &Subsector,
    sys_by_id: &BTreeMap<&str, &GeneratedSystem>,
    owners: &BTreeMap<crate::ids::SystemId, SystemOwnership>,
) -> (Vec<FactionControlSummary>, Option<crate::ids::FactionId>) {
    // Tallies per faction inside this subsector.
    #[derive(Default)]
    struct Tally {
        owned_systems: u32,
        owned_inhabited_systems: u32,
        owned_worlds: u32,
    }
    let mut tallies: BTreeMap<crate::ids::FactionId, Tally> = BTreeMap::new();

    let mut inhabited_system_count: u32 = 0;

    for sid in &cell.system_ids {
        if !sys_by_id.contains_key(sid.as_str()) {
            continue;
        }
        let Some(o) = owners.get(sid) else { continue };
        if o.inhabited {
            inhabited_system_count += 1;
        }
        if let Some(owner) = &o.owner {
            let t = tallies.entry(owner.clone()).or_default();
            t.owned_systems += 1;
            if o.inhabited {
                t.owned_inhabited_systems += 1;
            }
            let owned = o
                .owned_worlds_by_faction
                .get(owner)
                .map(|v| v.len() as u32)
                .unwrap_or(0);
            t.owned_worlds += owned;
        } else {
            // Contested factions still get a (zero-ownership) row.
            for c in &o.contested_with {
                tallies.entry(c.clone()).or_default();
            }
        }
    }

    let eligible_system_count: u32 = if inhabited_system_count > 0 {
        inhabited_system_count
    } else {
        cell.system_ids.len() as u32
    };

    let mut rows: Vec<FactionControlSummary> = tallies
        .into_iter()
        .map(|(id, t)| {
            let primary_share_num = if inhabited_system_count > 0 {
                t.owned_inhabited_systems
            } else {
                t.owned_systems
            };
            let sys_share = basis_points(t.owned_systems, eligible_system_count);
            let inh_share = basis_points(t.owned_inhabited_systems, inhabited_system_count);
            let primary_share = basis_points(primary_share_num, eligible_system_count);
            let control_score = (t.owned_systems as i32) * 100
                + (t.owned_inhabited_systems as i32) * 50
                + (t.owned_worlds as i32) * 10
                + (primary_share as i32) / 100;
            FactionControlSummary {
                faction_id: id,
                owned_system_count: t.owned_systems,
                owned_inhabited_system_count: t.owned_inhabited_systems,
                owned_world_count: t.owned_worlds,
                system_share_basis_points: sys_share,
                inhabited_system_share_basis_points: inh_share,
                control_score,
                control_tier: String::new().into(),
            }
        })
        .collect();

    rows.sort_by(|a, b| {
        b.control_score
            .cmp(&a.control_score)
            .then_with(|| {
                b.inhabited_system_share_basis_points
                    .cmp(&a.inhabited_system_share_basis_points)
            })
            .then_with(|| b.owned_system_count.cmp(&a.owned_system_count))
            .then_with(|| a.faction_id.cmp(&b.faction_id))
    });

    // Tier assignment using primary denominator.
    let leader_primary = rows
        .first()
        .map(|r| r.inhabited_system_share_basis_points)
        .unwrap_or(0);
    let runner_primary = rows
        .get(1)
        .map(|r| r.inhabited_system_share_basis_points)
        .unwrap_or(0);
    if let Some(first) = rows.first_mut() {
        first.control_tier = control_tier(leader_primary, runner_primary)
            .to_string()
            .into();
    }
    for r in rows.iter_mut().skip(1) {
        r.control_tier = "presence".to_string().into();
        if r.inhabited_system_share_basis_points == 0 {
            r.control_tier = "trace".to_string().into();
        }
    }

    // Truncate to the top 5. `rows` is already fully ordered (sorted above) and
    // `truncate` preserves order, so no re-sort is needed afterward.
    rows.truncate(5);

    let controlling = rows
        .first()
        .filter(|r| matches!(r.control_tier.as_ref(), "absolute" | "clear" | "plurality"))
        .map(|r| r.faction_id.clone());

    (rows, controlling)
}

fn control_tier(leader_bp: u32, runner_bp: u32) -> &'static str {
    let lead = leader_bp.saturating_sub(runner_bp);
    if leader_bp >= 7_500 {
        "absolute"
    } else if leader_bp >= 6_000 {
        "clear"
    } else if leader_bp >= 4_000 && lead >= 1_500 {
        "plurality"
    } else if leader_bp >= 2_500 {
        "contested"
    } else if leader_bp >= 1_000 {
        "presence"
    } else {
        "trace"
    }
}

fn basis_points(numerator: u32, denominator: u32) -> u32 {
    if denominator == 0 {
        0
    } else {
        ((numerator as u64 * 10_000 + denominator as u64 / 2) / denominator as u64) as u32
    }
}

// ── Primary system + capital selection (spec §10.5) ────────────────────────────

fn pick_primary_system(
    cell: &Subsector,
    sys_by_id: &BTreeMap<&str, &GeneratedSystem>,
    route_degree: &BTreeMap<&str, u32>,
) -> Option<crate::ids::SystemId> {
    let mut best: Option<(i32, usize, &str)> = None;
    for sid in &cell.system_ids {
        let Some(&sys) = sys_by_id.get(sid.as_str()) else {
            continue;
        };
        let deg = route_degree.get(sid.as_str()).copied().unwrap_or(0) as i32;
        let worlds = &sys.worlds;
        let max_pop = worlds
            .iter()
            .map(|w| population_rank(&w.world.population))
            .max()
            .unwrap_or(0);
        let max_tech = worlds
            .iter()
            .map(|w| tech_rank(&w.world.tech_level))
            .max()
            .unwrap_or(0);
        // ... (rest of logic)
        let score = deg * 4
            + max_pop * 3
            + max_tech * 2
            + sys.worlds.len() as i32
            + sys.primary_factions.len() as i32;
        let cand = (score, sys.index, sys.id.as_str());
        if best
            .map(|(bs, bi, bid)| {
                score > bs
                    || (score == bs && sys.index < bi)
                    || (score == bs && sys.index == bi && sys.id.as_str() < bid)
            })
            .unwrap_or(true)
        {
            best = Some(cand);
        }
    }
    best.map(|(_, _, id)| crate::ids::SystemId::new(id))
}

pub(super) fn pick_capital(
    cell: &Subsector,
    tables: &Tables<'_>,
    controlling_faction: Option<&str>,
) -> (Option<crate::ids::SystemId>, Option<crate::ids::WorldId>) {
    let Tables {
        sys_by_id,
        route_degree,
        stable_route_degree,
        owners,
        words,
        ..
    } = tables;
    struct Cand {
        sys_score: i32,
        world_score: i32,
        max_pop: i32,
        max_prosperity: i32,
        stable_deg: u32,
        sys_index: usize,
        sys_id: crate::ids::SystemId,
        world_id: Option<crate::ids::WorldId>,
    }
    type CandKey<'a> = (
        Reverse<i32>,
        Reverse<i32>,
        Reverse<i32>,
        Reverse<i32>,
        Reverse<u32>,
        usize,
        &'a str,
    );
    impl Cand {
        fn key(&self) -> CandKey<'_> {
            (
                Reverse(self.sys_score),
                Reverse(self.world_score),
                Reverse(self.max_pop),
                Reverse(self.max_prosperity),
                Reverse(self.stable_deg),
                self.sys_index,
                self.sys_id.as_str(),
            )
        }
    }
    let mut best: Option<Cand> = None;

    for sid in &cell.system_ids {
        let Some(&sys) = sys_by_id.get(sid.as_str()) else {
            continue;
        };
        let deg = route_degree.get(sid.as_str()).copied().unwrap_or(0) as i32;
        let stable_deg = stable_route_degree.get(sid.as_str()).copied().unwrap_or(0) as i32;
        let max_pop = sys
            .worlds
            .iter()
            .map(|w| population_rank(&w.world.population))
            .max()
            .unwrap_or(0);
        let max_tech = sys
            .worlds
            .iter()
            .map(|w| tech_rank(&w.world.tech_level))
            .max()
            .unwrap_or(0);
        let system_tags = all_keywords(&sys.tags, words);
        let said: Vec<u8> = sys
            .worlds
            .iter()
            .map(|w| world_keywords(w, words))
            .collect();
        let max_prosperity = sys
            .worlds
            .iter()
            .zip(&said)
            .map(|(w, said)| inferred_prosperity_rank(w, said | system_tags, deg, stable_deg))
            .max()
            .unwrap_or(0);
        let inhabited_worlds = sys
            .worlds
            .iter()
            .filter(|w| population_rank(&w.world.population) > 0)
            .count();

        // Best world inside this system.
        let mut best_world: Option<(i32, &GeneratedWorld)> = None;
        for (w, said) in sys.worlds.iter().zip(&said) {
            let mut score = score_world_as_capital(w, controlling_faction, stable_deg);
            score += inferred_prosperity_rank(w, said | system_tags, 0, stable_deg) * 7;
            if said & CAPITAL != 0 {
                score += 10;
            }
            if best_world.map(|(s, _)| score > s).unwrap_or(true) {
                best_world = Some((score, w));
            }
        }
        let (world_score, world_id) = match best_world {
            Some((s, w)) if s >= 0 => (s, Some(w.id.clone())),
            Some((s, _)) => (s, None),
            None => (0, None),
        };

        // System-level adjustments.
        let mut sys_score = world_score
            + max_pop * 10
            + max_prosperity * 8
            + deg * 4
            + stable_deg * 3
            + max_tech * 3;
        if let Some(o) = owners.get(sid) {
            if let (Some(cf), Some(owner)) = (controlling_faction, o.owner.as_ref()) {
                if owner == cf {
                    sys_score += 6;
                }
            }
        }
        if inhabited_worlds >= 2 {
            sys_score += 3;
        }
        if sys.worlds.len() >= 4 {
            sys_score += 2;
        }
        let only_unstable = deg > 0 && stable_deg == 0;
        if only_unstable {
            sys_score -= 3;
        }
        let world_tags = sys.worlds.iter().map(|w| all_keywords(&w.tags, words));
        if world_tags.fold(system_tags, |all, k| all | k) & HAZARD != 0 {
            sys_score -= 5;
        }

        // Frontier rule: if no inhabited worlds and sys_score < 0, skip capital selection.
        if inhabited_worlds == 0 && sys_score < 0 {
            continue;
        }

        let cand = Cand {
            sys_score,
            world_score,
            max_pop,
            max_prosperity,
            stable_deg: stable_deg as u32,
            sys_index: sys.index,
            sys_id: sys.id.clone(),
            world_id,
        };
        if best.as_ref().is_none_or(|b| cand.key() < b.key()) {
            best = Some(cand);
        }
    }

    match best {
        Some(c) => (Some(c.sys_id), c.world_id),
        None => (None, None),
    }
}

/// The part that its tags and features do not change.
fn score_world_as_capital(
    w: &GeneratedWorld,
    controlling_faction: Option<&str>,
    stable_deg: i32,
) -> i32 {
    let pop = population_rank(&w.world.population);
    let tech = tech_rank(&w.world.tech_level);
    let mut score = pop * 8 + tech * 4;
    let gov = w.world.government.to_string();
    if matches!(
        gov.as_str(),
        "Republic" | "Corporate" | "Imperial" | "Federation" | "Theocracy"
    ) {
        score += 3;
    }
    if let Some(cf) = controlling_faction {
        let owner = infer_world_owner(w);
        if owner.as_deref() == Some(cf) {
            score += 3;
        }
    }
    if stable_deg > 0 {
        score += 2;
    }
    if pop == 0 {
        score -= 20;
    }
    score
}

/// `said` are the [`keywords`] of the world and of the tags of its system.
fn inferred_prosperity_rank(
    w: &GeneratedWorld,
    said: u8,
    route_degree: i32,
    stable_deg: i32,
) -> i32 {
    let pop = population_rank(&w.world.population);
    let tech = tech_rank(&w.world.tech_level);
    let mut bonus = 0;
    if said & TRADE != 0 {
        bonus += 1;
    }
    if said & INDUSTRY != 0 {
        bonus += 1;
    }
    if route_degree >= 3 {
        bonus += 1;
    }
    if stable_deg >= 1 {
        bonus += 1;
    }
    let penalty = if said & (HAZARD | WARZONE) != 0 { 2 } else { 0 };
    (pop + tech + bonus - penalty).clamp(0, 6)
}

const TRADE: u8 = 1;
const INDUSTRY: u8 = 2;
/// System seat, administration world and the like.
const CAPITAL: u8 = 4;
const HAZARD: u8 = 8;
const WARZONE: u8 = 16;

/// What the text of a tag or a feature says about its place, one bit for each kind of word.
fn keywords(text: &str) -> u8 {
    const WORDS: [(u8, &[&str]); 5] = [
        (TRADE, &["trade", "market", "commerce", "port", "hub"]),
        (
            INDUSTRY,
            &["industrial", "shipyard", "mining", "manufacturing"],
        ),
        (CAPITAL, &["capital", "admin", "bureaucratic", "seat"]),
        (
            HAZARD,
            &["hazard", "ruin", "quarantine", "blockade", "war_zone"],
        ),
        (WARZONE, &["warzone"]),
    ];
    let text = text.to_ascii_lowercase();
    WORDS
        .iter()
        .filter(|(_, words)| words.iter().any(|w| text.contains(w)))
        .fold(0, |all, (bit, _)| all | bit)
}

fn all_keywords<T: AsRef<str>>(texts: &[T], words: &FxMap<&str, u8>) -> u8 {
    texts.iter().fold(0, |all, t| all | words[t.as_ref()])
}

/// Of the tags and the features of a world.
fn world_keywords(w: &GeneratedWorld, words: &FxMap<&str, u8>) -> u8 {
    all_keywords(&w.tags, words) | all_keywords(&w.world.notable_features, words)
}

pub(crate) fn population_rank(value: &Population) -> i32 {
    match value {
        Population::Uninhabited => 0,
        Population::Minimal => 1,
        Population::SoleSettlement => 2,
        Population::LightlyPopulated => 3,
        Population::DenselyPopulated => 4,
        Population::ExtremelyDense => 5,
    }
}

pub(crate) fn tech_rank(value: &TechLevel) -> i32 {
    match value {
        TechLevel::Primitive => 0,
        TechLevel::Low => 1,
        TechLevel::Standard => 2,
        TechLevel::High => 3,
        TechLevel::Archaeotech | TechLevel::XenoHybrid => 4,
    }
}

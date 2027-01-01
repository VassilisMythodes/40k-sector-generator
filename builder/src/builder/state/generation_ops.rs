//! Per-system / per-world / preview / partial-regen helpers on
//! [`super::BuilderState`]. §G2..§G5 + §S5 + §W4 wiring.

use std::collections::BTreeSet;
use std::sync::{mpsc::TryRecvError, Arc};

use sectorforge::conflict::derive_system_conflict;
use sectorforge::control::{derive_system_control, derive_world_control};
use sectorforge::ids::{system_id, FactionId, SystemId, WorldId};
use sectorforge::invariants::check_sector;
use sectorforge::sector_model::{GeneratedSector, GeneratedSystem, GeneratedWorld};
use sectorforge::MutationError;
use sectorforge::ProjectInput;
use sectorforge::SectorError;
use sectorforge_gui_core::jobs::start_job;

use super::super::command::BuilderCommand;
use super::super::errors::BuilderError;
use super::super::index::BuilderIndex;
use super::super::preview::{PreviewJob, PreviewJobResult};
use super::{BuilderState, ModalKind};

fn no_worlds() -> BuilderError {
    BuilderError::Refused(
        "the project has no list of world types, so no world can be generated".into(),
    )
}

/// Routes, pins and overrides name a system by its id.
fn take_number(system: &mut GeneratedSystem, index: usize, id: SystemId) {
    for w in &mut system.worlds {
        w.id = WorldId::from(format!("{id}-w{:02}", w.index));
    }
    (system.index, system.id) = (index, id);
}

/// Without a word list of their own, worlds are named after their system.
fn keep_name(system: &mut GeneratedSystem, name: &Arc<str>, input: &ProjectInput) {
    if input.catalogs.names.world_names.roots.is_empty() {
        for w in &mut system.worlds {
            w.name = w.name.replacen(&*system.name, name, 1).into();
        }
    }
    system.name = name.clone();
}

/// Every system and world with its name.
fn names(sector: &GeneratedSector) -> impl Iterator<Item = (&str, &str)> {
    sector.systems.iter().flat_map(|s| {
        let worlds = s.worlds.iter().map(|w| (w.id.as_str(), &*w.name));
        worlds.chain([(s.id.as_str(), &*s.name)])
    })
}

/// §C5: the three factions that hold most of a system.
pub(crate) fn leading_factions(sys: &GeneratedSystem) -> Vec<FactionId> {
    let ranked = derive_system_control(sys).top_factions;
    ranked.into_iter().take(3).map(|f| f.faction_id).collect()
}

impl BuilderState {
    /// §S5: put a freshly generated system at `coord`, built from the in-memory
    /// catalogs, as one undo step. A pinned system there refuses it. `index`
    /// decides what comes out; the system keeps the number and the name of the
    /// one it replaces, and never takes the number of another.
    pub fn generate_system_here(
        &mut self,
        coord: sectorforge::sector_model::HexCoord,
        index: usize,
        seed_override: Option<&str>,
    ) -> Result<SystemId, BuilderError> {
        if coord.q < 0
            || coord.r < 0
            || (coord.q as u32) >= self.sector.width
            || (coord.r as u32) >= self.sector.height
        {
            return Err(BuilderError::Refused(format!(
                "the cell ({},{}) is outside the {} x {} sector",
                coord.q, coord.r, self.sector.width, self.sector.height
            )));
        }
        let existing = self.sector.systems.iter().find(|s| s.coord == coord);
        if let Some(existing) = existing.filter(|s| self.is_pinned(s)) {
            return Err(BuilderError::Refused(format!(
                "{} or one of its worlds is pinned",
                existing.name
            )));
        }
        let mut input = self.synthesize_project_input().ok_or_else(no_worlds)?;
        if let Some(seed) = seed_override {
            input.config.generation.seed = seed.to_string();
        }
        let systems = self.sector.systems.iter();
        let mut used = systems.map(|s| s.name.to_string()).collect();
        let slot = [(index, coord)];
        let mut new_sys = sectorforge::generate_systems_standalone(&input, &slot, &mut used)
            .map_err(|e| match e {
                SectorError::NoWorldCandidates => BuilderError::ParseFailed {
                    file: "data/worlds/worlds.toml".into(),
                    message: "world workbook has no usable generation rows — add `[[generation]]` \
                         entries with star_colour/world_type/atmosphere/temperature/biosphere/\
                         population/tech/government/weight, or scaffold from a preset that \
                         already includes them"
                        .into(),
                },
                other => BuilderError::Refused(other.to_string()),
            })?
            .remove(0);
        if let Some(existing) = existing {
            keep_name(&mut new_sys, &existing.name, &input);
            take_number(&mut new_sys, existing.index, existing.id.clone());
        } else if self.index.systems.contains_key(&new_sys.id) {
            let free = self.sector.systems.iter().map(|s| s.index).max();
            let free = free.unwrap_or(0) + 1;
            take_number(&mut new_sys, free, system_id(free));
        }
        let id = new_sys.id.clone();
        self.place_systems(vec![new_sys])?;
        Ok(id)
    }

    /// A pinned world keeps its system as well.
    fn is_pinned(&self, system: &GeneratedSystem) -> bool {
        let mut worlds = system.worlds.iter();
        self.pinned_systems.contains(&system.id)
            || worlds.any(|w| self.pinned_worlds.contains(&w.id))
    }

    fn place_systems(&mut self, systems: Vec<GeneratedSystem>) -> Result<(), BuilderError> {
        let catalog = self.data_catalogs.factions.as_ref();
        let catalog = catalog.map_or(&[][..], |f| &f.factions);
        let mut new_factions = sectorforge::generation::aggregate_factions(&[], catalog);
        new_factions.retain(|new| self.sector.factions.iter().all(|f| f.id != new.id));
        // As in a generated sector: assets, conflicts, intel and archetypes.
        let mut part = GeneratedSector::empty("", "", "", 0, 0);
        part.factions.clone_from(&self.sector.factions);
        part.factions.extend(new_factions.iter().cloned());
        part.systems = systems;
        part.systems
            .iter_mut()
            .for_each(sectorforge::generation::derive_system_state);
        sectorforge::archetypes::apply_all(&mut part);
        self.run(BuilderCommand::ReplaceSystems {
            systems: part.systems,
            new_factions,
            before: Vec::new(),
            before_factions: Vec::new(),
            links: None,
        })
    }

    /// §W1 / §W4: locate a world by id, returning `(system_idx, world_idx)`.
    pub fn find_world_indices(&self, id: &WorldId) -> Option<(usize, usize)> {
        self.index.worlds.get(id).copied()
    }

    /// Brings up to date what `system` sums up from its worlds, which were those of `old`.
    /// What the user has set by hand does not follow, nor who won a simulated conflict.
    pub fn follow_worlds(&self, old: &GeneratedSystem, system: &mut GeneratedSystem) {
        let (was, mut control) = (derive_system_control(old), derive_system_control(system));
        if control != was {
            let (state, dominant) = (old.control.state, &old.control.dominant);
            if state.is_some() && state != was.state {
                control.state = state;
            }
            if dominant.is_some() && *dominant != was.dominant {
                control.dominant.clone_from(dominant);
            }
            system.control = control;
        }
        if old.conflict == derive_system_conflict(old)
            && !self.system_conflict_override.contains(&old.id)
        {
            system.conflict = derive_system_conflict(system);
        }
        let leading = leading_factions(system);
        if leading != leading_factions(old) && !self.primary_factions_locked.contains(&old.id) {
            system.primary_factions = leading;
        }
    }

    /// Takes the world `id` out of its system, which follows, as one undo step.
    pub fn remove_world(&mut self, id: &WorldId) -> Result<(), BuilderError> {
        let holds = |s: &&GeneratedSystem| s.worlds.iter().any(|w| w.id == *id);
        let old = self.sector.systems.iter().find(holds);
        let old = old.ok_or_else(|| MutationError::WorldNotFound(id.to_string()))?;
        let mut system = old.clone();
        system.worlds.retain(|w| w.id != *id);
        self.follow_worlds(old, &mut system);
        self.run(BuilderCommand::Several(vec![
            BuilderCommand::RemoveWorld {
                world: id.clone(),
                before: None,
                parent_system: None,
                parent_position: None,
            },
            BuilderCommand::EditSystem {
                system: system.id.clone(),
                before: None,
                after: Box::new(system),
            },
        ]))
    }

    /// §E-S3: clone the world `world`, run `f` on the clone, and commit it via
    /// [`BuilderCommand::EditWorld`], or via [`BuilderCommand::EditSystem`] when
    /// what its system sums up from its worlds follows (`before: None` — the bus
    /// captures the prior payload on apply, so undo/redo are exact). The world's
    /// tags and control follow its profile and its factions. This collapses the
    /// clone-mutate-dispatch idiom the WORLD / CONTROL panels repeat: a caller
    /// writes `state.edit_world(wid, |w| { … })?` instead of cloning by hand,
    /// boxing the draft, and spelling `before: None`.
    ///
    /// The bus error is **returned**, not surfaced — each call site keeps its
    /// own `ModalKind::Message` text (they differ: "Edit failed" vs "World edit
    /// failed" vs …), so this helper never touches `self.feedback.modal`. A stale id maps
    /// to [`MutationError::WorldNotFound`], matching what `run(EditWorld)` would
    /// itself return for a missing world.
    pub fn edit_world(
        &mut self,
        world: WorldId,
        f: impl FnOnce(&mut GeneratedWorld),
    ) -> Result<(), BuilderError> {
        let (si, wi) = self
            .find_world_indices(&world)
            .ok_or_else(|| MutationError::WorldNotFound(world.to_string()))?;
        let old = &self.sector.systems[si];
        let mut draft = old.clone();
        let (was, edited) = (&old.worlds[wi], &mut draft.worlds[wi]);
        f(edited);
        sectorforge::generation::renew_tags(edited, &was.world);
        let control = derive_world_control(edited);
        if control != derive_world_control(was) {
            edited.control = control;
        }
        self.follow_worlds(old, &mut draft);
        // One kind of command for a whole drag, so that it stays one undo step.
        if self.drag_step.is_some()
            || draft.control != old.control
            || draft.conflict != old.conflict
            || draft.primary_factions != old.primary_factions
        {
            return self.run(BuilderCommand::EditSystem {
                system: draft.id.clone(),
                before: None,
                after: Box::new(draft),
            });
        }
        self.run(BuilderCommand::EditWorld {
            world,
            before: None,
            after: Box::new(draft.worlds.swap_remove(wi)),
        })
    }

    /// §E-S3: system counterpart to [`Self::edit_world`]. Clones system
    /// `system`, runs `f` on the clone, and commits via
    /// [`BuilderCommand::EditSystem`] (`before: None`; the `worlds` vector rides
    /// through the clone unchanged — only system-scope fields are meant to be
    /// touched). The bus error is returned so each caller keeps its own modal
    /// text; a stale id maps to [`MutationError::SystemNotFound`].
    pub fn edit_system(
        &mut self,
        system: SystemId,
        f: impl FnOnce(&mut GeneratedSystem),
    ) -> Result<(), BuilderError> {
        let si = self
            .system_index_by_id(&system)
            .ok_or_else(|| MutationError::SystemNotFound(system.to_string()))?;
        let mut draft = self.sector.systems[si].clone();
        f(&mut draft);
        self.run(BuilderCommand::EditSystem {
            system,
            before: None,
            after: Box::new(draft),
        })
    }

    /// §W4: redraw the payload (`WorldDto`, source row, tags) for the given
    /// world against the in-memory pool, preserving id / name / orbit /
    /// factions / claims / control. Pinned worlds refuse the operation.
    pub fn regenerate_world(&mut self, id: &WorldId) -> Result<(), BuilderError> {
        use sectorforge::worlds::StarColour;
        if self.pinned_worlds.contains(id) {
            return Err(BuilderError::Refused(format!("world {id} is pinned")));
        }
        // `w_idx` is intentionally unused: the world index is now resolved
        // again inside `edit_world` (via `find_world_indices`) when the payload
        // is committed through the bus. Only `sys_idx` is needed here, to read
        // the host system's star colour for the reroll pool.
        let (sys_idx, _w_idx) = self
            .find_world_indices(id)
            .ok_or_else(|| MutationError::WorldNotFound(id.to_string()))?;
        let star_code = self.sector.systems[sys_idx]
            .star
            .as_ref()
            .map(|s| s.colour_code.to_string())
            .unwrap_or_else(|| "G".into());
        let star_colour: StarColour = star_code.parse().unwrap_or(StarColour::Yellow);

        let input = self.synthesize_project_input().ok_or_else(no_worlds)?;
        let mut pool = sectorforge::world_pool::build_pool(
            &input.catalogs.world_rows,
            &input.config.generation.world_selection,
        );
        if let Some(features) = &input.catalogs.authored_features {
            sectorforge::world_pool::apply_authored_features(&mut pool, features);
        }
        self.generation.world_reroll_counter = self.generation.world_reroll_counter.wrapping_add(1);
        let (dto, source_row, tags) = sectorforge::generation::regenerate_world_payload(
            &input.config,
            &pool,
            star_colour,
            id.as_str(),
            self.generation.world_reroll_counter,
        )
        .map_err(|e| BuilderError::Refused(e.to_string()))?;
        // §R4: route the redrawn payload through the command bus so the reroll
        // lands on the undo/redo log. `edit_world` clones the live world,
        // applies the mutation, and dispatches `BuilderCommand::EditWorld`
        // (`before: None`, captured on apply); the bus already sets `dirty`,
        // marks validation dirty, and triggers auto-save — so no manual
        // `sector_mut` write / dirty / mark_validation_dirty / trigger_auto_save
        // is needed here.
        self.edit_world(id.clone(), |w| {
            w.world = dto;
            w.source_row_index = source_row;
            w.tags = tags;
        })
    }

    /// §G2: derive the next seed. When `generation.seed_locked` is true, returns
    /// the current seed unchanged. Otherwise increments
    /// `generation.seed_reroll_counter` and returns the
    /// `blake3("sectorforge:{seed}:reroll:{n}")` digest.
    pub fn reroll_seed(&mut self) -> String {
        if self.generation.seed_locked {
            return self.config.generation.seed.clone();
        }
        self.generation.seed_reroll_counter = self.generation.seed_reroll_counter.wrapping_add(1);
        let new_seed = super::super::preview::derive_reroll_seed(
            &self.config.generation.seed,
            self.generation.seed_reroll_counter,
        );
        self.config.generation.seed = new_seed.clone();
        self.mark_file_dirty("sectorforge.toml");
        new_seed
    }

    /// §G4: promote the live preview to the active sector. Manual edits to
    /// pinned systems survive — their
    /// pre-preview snapshot replaces the regenerated entry at the same id, and
    /// whatever the preview has put on their hex. A smaller map without their hex is refused.
    pub fn apply_preview(&mut self) -> Result<(), BuilderError> {
        let preview = self.generation.preview.sector.as_ref();
        let preview = preview.ok_or_else(|| BuilderError::Refused("there is none".into()))?;
        let systems = self.sector.systems.iter();
        let pinned: Vec<_> = systems.filter(|s| self.is_pinned(s)).collect();
        let (w, h) = (preview.width as i32, preview.height as i32);
        if let Some(s) = pinned.iter().find(|s| s.coord.q >= w || s.coord.r >= h) {
            let (q, r) = (s.coord.q, s.coord.r);
            return Err(BuilderError::Refused(format!(
                "{} is pinned on hex ({q},{r}), and the new map has only {w} x {h} hexes. \
                 Move it or take the pin out first",
                s.name
            )));
        }
        let keeps_some = !pinned.is_empty();
        let mut preview_sector = self.generation.preview.sector.take().expect("seen above");
        if keeps_some {
            let mut keep = BuilderCommand::ReplaceSystems {
                systems: pinned.iter().copied().cloned().collect(),
                new_factions: Vec::new(),
                before: Vec::new(),
                before_factions: Vec::new(),
                links: None,
            };
            let in_the_way = |s: &&GeneratedSystem| {
                pinned.iter().any(|p| p.coord == s.coord) && pinned.iter().all(|p| p.id != s.id)
            };
            let others = preview_sector.systems.iter().filter(in_the_way);
            let others = others.map(|s| s.id.clone()).collect();
            preview_sector.remove_systems(&others);
            let _ = keep.apply(&mut preview_sector);
            preview_sector.systems.sort_by(|a, b| a.id.cmp(&b.id));
            preview_sector.recompute_route_distances();
        }
        self.replace_sector(preview_sector);
        // Full sector swap — every previously-derived overlay is now stale.
        self.derivations.invalidate_all();
        self.adopt_stored_derivations();
        if keeps_some {
            self.derivations.invalidate_all();
        }
        self.dirty = true;
        self.invariant_report = Some(check_sector(&self.sector));
        self.mark_validation_dirty();
        // The undo/redo log described the *pre-swap* sector. After
        // a wholesale sector replacement those commands would replay against an
        // unrelated document (phantom no-op reverts), so the history is reset.
        self.truncate_command_log(0);
        self.generation.preview.clear();
        Ok(())
    }

    /// What the user has set by hand stays only with what is in both sectors.
    pub(crate) fn replace_sector(&mut self, sector: GeneratedSector) {
        let old: BTreeSet<_> = names(&self.sector).collect();
        let new = names(&sector).filter(|named| !old.contains(named));
        let new = new.map(|(id, _)| id).collect();
        self.index = BuilderIndex::default(); // every number is free now
        self.forget_own_values(&new);
        self.sector = sector.into();
        self.index = BuilderIndex::rebuild(&self.sector);
    }

    /// §G5: regenerate only the systems whose coord falls inside
    /// the `map_view.partial_regen_rect`, as one undo step. Pinned systems are
    /// skipped. Each regenerated slot is rebuilt via
    /// [`sectorforge::generate_system_standalone`] so the rest of the sector
    /// stays untouched. Returns the number of systems regenerated, or an
    /// error when no rect is selected / no project input can be synthesised.
    pub fn regenerate_partial(&mut self) -> Result<usize, BuilderError> {
        let rect = self.map_view.partial_regen_rect.ok_or_else(|| {
            BuilderError::Refused("type the edges of the box, or set its corners on the map".into())
        })?;
        self.regenerate(|s| rect.contains(s.coord), false)
    }

    /// §S4: the same for the selected systems, which keep their names.
    pub(crate) fn regenerate_selected(&mut self) -> Result<usize, BuilderError> {
        let selected = self.selection.systems.clone();
        self.regenerate(|s| selected.contains(&s.id), true)
    }

    fn regenerate(
        &mut self,
        chosen: impl Fn(&GeneratedSystem) -> bool,
        keep_names: bool,
    ) -> Result<usize, BuilderError> {
        let chosen = |s: &&GeneratedSystem| chosen(s) && !self.is_pinned(s);
        let old: Vec<_> = self.sector.systems.iter().filter(chosen).collect();
        if old.is_empty() {
            return Ok(0);
        }
        let input = self.synthesize_project_input().ok_or_else(no_worlds)?;
        let slots: Vec<_> = old.iter().map(|s| (s.index, s.coord)).collect();
        let others = self.sector.systems.iter().filter(|s| !chosen(s));
        let mut used = others.map(|s| s.name.to_string()).collect();
        let mut rebuilt = sectorforge::generate_systems_standalone(&input, &slots, &mut used)
            .map_err(|e| BuilderError::Refused(e.to_string()))?;
        for (new, old) in rebuilt.iter_mut().zip(old) {
            take_number(new, old.index, old.id.clone());
            if keep_names {
                keep_name(new, &old.name, &input);
            }
        }
        let count = rebuilt.len();
        self.place_systems(rebuilt)?;
        Ok(count)
    }

    /// §SR3: generate the sector of `seed`, which the SEARCH tab found, and show
    /// [`ModalKind::ApplySeed`] until [`Self::pump_search_seed`] has put it in place.
    pub fn start_search_seed(
        &mut self,
        ctx: &egui::Context,
        seed: &str,
        commit: bool,
    ) -> Result<(), BuilderError> {
        let mut input = self.synthesize_project_input().ok_or_else(no_worlds)?;
        input.config.generation.seed = seed.to_string();
        self.search.applying = Some(start_job(
            "apply-search-seed",
            0,
            "Generating the sector…",
            ctx,
            PreviewJob { input },
        ));
        let seed = seed.to_string();
        self.feedback.modal = Some(ModalKind::ApplySeed { seed, commit });
        Ok(())
    }

    /// `None` while the sector of [`Self::start_search_seed`] is being generated. Then pins
    /// `generation.seed` to `seed` and replaces the working sector.
    ///
    /// `commit == true` is the "Apply" action — it triggers auto-save.
    /// `commit == false` is the "View on map" action — the sector is swapped in so
    /// it renders, but no file follows until the user saves. Either way the project
    /// is dirty, and the index, derivation cache, and invariant report
    /// are refreshed. A search-found seed describes a *fresh* sector, so pinned
    /// systems are intentionally not preserved here (unlike §G4 apply-preview).
    pub fn pump_search_seed(&mut self, seed: &str, commit: bool) -> Option<Result<(), String>> {
        let result = match self.search.applying.as_ref()?.receiver.try_recv() {
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => PreviewJobResult::Failed("it was stopped".into()),
            Ok(result) => result,
        };
        self.search.applying = None;
        let sector = match result {
            PreviewJobResult::Ready(sector) => sector,
            PreviewJobResult::Cancelled => return Some(Err("it was stopped".into())),
            PreviewJobResult::Failed(message) => return Some(Err(message)),
        };
        self.config.generation.seed = seed.to_string();
        self.replace_sector(sector);
        self.derivations.invalidate_all();
        self.adopt_stored_derivations();
        self.invariant_report = Some(check_sector(&self.sector));
        self.mark_validation_dirty();
        // The undo/redo log described the sector that was just
        // replaced wholesale. Whether or not this swap is committed, those
        // commands would now replay against an unrelated document, so the
        // history is reset.
        self.truncate_command_log(0);
        self.search.may_replace = true;
        self.dirty = true;
        if commit {
            self.trigger_auto_save();
        }
        Some(Ok(()))
    }
}

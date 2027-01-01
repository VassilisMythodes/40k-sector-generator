//! Project file I/O for the GUI builder (docs/BUILDER_REQS §P1–§P3).
//!
//! Three responsibilities:
//!
//!  * `new_project`   — scaffold a brand-new project directory on disk
//!    (blank or via a preset overlay) and populate a [`BuilderState`] that
//!    points at it.
//!  * `open_project`  — parse an existing project's `sectorforge.toml` and
//!    every referenced config file via [`sectorforge::input::load_project`],
//!    surfacing parse errors with line numbers in [`BuilderError::ParseFailed`].
//!  * `save_project`  — write every catalog the builder owns back to disk
//!    using atomic `tmp + rename` (no new crate; R9), then update the
//!    sector's manifest digests so the manifest mirrors the on-disk files.
//!
//! Atomic write strategy: a sibling temp file is written next to the target
//! path, then [`std::fs::rename`] swaps it in. On crash the worst outcome is
//! a stray `<file>.tmp.<pid>` that the user can delete; the canonical path
//! is never observed mid-write. This matches the `tempfile` strategy named
//! by §P3 without taking on the dependency that R9 forbids.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use camino::{Utf8Path, Utf8PathBuf};

use sectorforge::config::{AppConfig, GenerationConfig, InputConfig};
use sectorforge::economy::EconomyFile;
use sectorforge::factions::{FactionDef, FactionsFile};
use sectorforge::fs;
use sectorforge::history::HistoryFile;
use sectorforge::ids::FactionId;
use sectorforge::input::{check_paths, load_project, ProjectInput};
use sectorforge::names::NameTables;
use sectorforge::regions::RegionsFile;
use sectorforge::relations::RelationsFile;
use sectorforge::routes::RouteRulesFile;
use sectorforge::sector_model::GeneratedSector;
use sectorforge::validation::MAX_SECTOR_DIM;
use sectorforge::worlds_toml::WorldsConfig;

use super::data_catalogs::DataCatalogs;
use super::derivation_cache::{DepClass, DerivationKind};
use super::errors::BuilderError;
use super::index::BuilderIndex;
use super::state::{BuilderState, ModalKind, OpenTomlBuffer};

/// What is wrong with the size in the settings, when no sector can have it.
pub fn size_fault(settings: &GenerationConfig) -> Option<String> {
    let (width, height) = (settings.sector_width, settings.sector_height);
    let possible = width == height && (1..=MAX_SECTOR_DIM).contains(&width);
    (!possible).then(|| {
        format!(
            "The settings ask for a sector of {width} × {height} hexes. Both sides must be the \
             same, from 1 to {MAX_SECTOR_DIM}."
        )
    })
}

/// Default `sectorforge.toml` written next to a brand-new blank project.
///
/// Shares [`super::state::default_config`] (audit finding #7) — identical
/// except the new-project wizard stamps a starting `project.version`, which
/// `BuilderState::new_blank`'s callers leave unset.
fn default_app_config(id: &str, title: &str, seed: &str, width: u32, height: u32) -> AppConfig {
    let mut cfg = super::state::default_config(id, title, seed, width, height);
    cfg.project.version = Some("0.1.0".to_string());
    cfg
}

/// Parameters captured by the §P1 new-project wizard.
#[derive(Debug, Clone)]
pub struct NewProjectOptions {
    pub dest: Utf8PathBuf,
    pub id: String,
    pub title: String,
    pub seed: String,
    pub width: u32,
    pub height: u32,
    /// Optional preset overlay (id under `presets/`). When `None` the wizard
    /// writes a blank project: default `sectorforge.toml` plus
    /// `data/worlds/worlds.toml` seeded from `presets/_base` when reachable
    /// (so the world pool is non-empty), falling back to an empty default if
    /// the `_base` preset is unavailable.
    pub preset: Option<String>,
}

/// `name` in `parent`, or the first of `name-2`, `name-3` … when that exists.
pub fn free_folder(parent: &Utf8Path, name: &str) -> Utf8PathBuf {
    let mut folder = parent.join(name);
    let mut n = 2;
    while fs::exists(&folder) {
        folder = parent.join(format!("{name}-{n}"));
        n += 1;
    }
    folder
}

/// §P1: scaffold a new project on disk, then load it into a [`BuilderState`].
///
/// When `preset` is `Some`, delegates to
/// [`sectorforge::presets::scaffold_to_dir`] and optionally rewrites the
/// generation seed. When `preset` is `None`, writes a fresh project tree
/// (`sectorforge.toml` + every catalog) and seeds `data/worlds/worlds.toml`
/// from `presets/_base` when reachable so "Regenerate this system" finds a
/// non-empty world pool on a brand-new project; then loads it back through
/// the standard `open_project` path so the in-memory state is identical to a
/// fresh open.
pub fn new_project(opts: NewProjectOptions) -> Result<BuilderState, BuilderError> {
    let dest = opts.dest.clone();
    if fs::exists(&dest) {
        return Err(BuilderError::FolderTaken(dest));
    }

    if let Some(preset_id) = opts.preset.as_deref() {
        sectorforge::presets::scaffold_to_dir(preset_id, &dest, Some(&opts.seed))
            .map_err(|e| BuilderError::Refused(e.to_string()))?;
    } else {
        scaffold_blank(&opts)?;
    }

    open_project(&dest)
}

fn scaffold_blank(opts: &NewProjectOptions) -> Result<(), BuilderError> {
    let dest = &opts.dest;
    fs::create_dir_all(Path::new(dest.as_str()))?;

    // Build the config with `[inputs]` already pointing at every catalog the
    // wizard is about to scaffold, so the loader sees a complete project the
    // moment it reopens.
    // Geometry invariant: sectors must be square. Normalize to the larger side
    // so no New-Project entry point (even a stale non-square default) can
    // scaffold a non-square sector — the UI already locks width == height.
    let dim = opts.width.max(opts.height);
    let mut cfg = default_app_config(&opts.id, &opts.title, &opts.seed, dim, dim);
    cfg.inputs.factions = Some("data/factions/factions.toml".to_string());
    cfg.inputs.route_rules = Some("data/routes/route_rules.toml".to_string());
    cfg.inputs.relations = Some("data/factions/relations.toml".to_string());
    cfg.inputs.regions = Some("data/regions/regions.toml".to_string());
    cfg.inputs.economy = Some("data/worlds/economy.toml".to_string());
    cfg.inputs.history = Some("data/history.toml".to_string());

    let toml_text = toml::to_string_pretty(&cfg).map_err(|e| BuilderError::ParseFailed {
        file: "sectorforge.toml".to_string(),
        message: e.to_string(),
    })?;
    atomic_write(&dest.join("sectorforge.toml"), toml_text.as_bytes())?;

    let worlds_dir = dest.join("data/worlds");
    atomic_write(&worlds_dir.join("worlds.toml"), base_worlds()?.as_bytes())?;

    // factions.toml + relations.toml share data/factions/.
    let factions_dir = dest.join("data/factions");
    fs::create_dir_all(Path::new(factions_dir.as_str()))?;
    let factions = FactionsFile {
        factions: default_starter_roster(),
    };
    let text =
        toml::to_string_pretty(&factions).map_err(toml_err("data/factions/factions.toml"))?;
    atomic_write(&factions_dir.join("factions.toml"), text.as_bytes())?;
    let relations = RelationsFile {
        relations: Default::default(),
    };
    let text =
        toml::to_string_pretty(&relations).map_err(toml_err("data/factions/relations.toml"))?;
    atomic_write(&factions_dir.join("relations.toml"), text.as_bytes())?;

    // route_rules.toml under data/routes/.
    let routes_dir = dest.join("data/routes");
    fs::create_dir_all(Path::new(routes_dir.as_str()))?;
    let route_rules_file = RouteRulesFile {
        routes: Default::default(),
    };
    let text = toml::to_string_pretty(&route_rules_file)
        .map_err(toml_err("data/routes/route_rules.toml"))?;
    atomic_write(&routes_dir.join("route_rules.toml"), text.as_bytes())?;

    // regions.toml under data/regions/.
    let regions_dir = dest.join("data/regions");
    fs::create_dir_all(Path::new(regions_dir.as_str()))?;
    let regions_file = RegionsFile {
        regions: Default::default(),
    };
    let text =
        toml::to_string_pretty(&regions_file).map_err(toml_err("data/regions/regions.toml"))?;
    atomic_write(&regions_dir.join("regions.toml"), text.as_bytes())?;

    // economy.toml shares data/worlds/.
    let economy_file = EconomyFile {
        economy: Default::default(),
        resources: sectorforge::economy::ResourceModelConfig::default(),
    };
    let text =
        toml::to_string_pretty(&economy_file).map_err(toml_err("data/worlds/economy.toml"))?;
    atomic_write(&worlds_dir.join("economy.toml"), text.as_bytes())?;

    // history.toml at data/ root.
    fs::create_dir_all(Path::new(dest.join("data").as_str()))?;
    let history_file = HistoryFile {
        history: Default::default(),
    };
    let text = toml::to_string_pretty(&history_file).map_err(toml_err("data/history.toml"))?;
    atomic_write(&dest.join("data/history.toml"), text.as_bytes())?;

    // Empty `out/sector.json` so the project loads with a baseline sector
    // and the EXPORT/TREE views show the canonical output file.
    let out_dir = dest.join("out");
    fs::create_dir_all(Path::new(out_dir.as_str()))?;
    let empty_sector = GeneratedSector::empty(&opts.id, &opts.title, &opts.seed, dim, dim);
    let sector_text = serde_json::to_string_pretty(&empty_sector)?;
    atomic_write(&out_dir.join("sector.json"), sector_text.as_bytes())?;

    Ok(())
}

/// worlds.toml from the `_base` preset workbook. Prefer the on-disk
/// copy under `./presets` or next to the executable so users can edit it,
/// but fall back to the workbook embedded at compile time so the wizard
/// always produces a non-empty world pool regardless of CWD or install
/// layout. A blank `WorldsConfig::default()` would round-trip to empty
/// `[[generation]]`/`[features]` sections — valid for the loader, but the
/// world-pool builder then yields zero candidates, so every "Regenerate
/// this system" call fails with `NoWorldCandidates`.
fn base_worlds() -> std::io::Result<String> {
    let presets_dir = sectorforge::presets::default_presets_dir();
    let base_workbook = presets_dir.join("_base/data/worlds/worlds.toml");
    if fs::is_file(&base_workbook) {
        fs::read_to_string(base_workbook.as_path())
    } else {
        Ok(include_str!("../../../presets/_base/data/worlds/worlds.toml").to_string())
    }
}

/// Small Imperium/Chaos/xenos/cult/trader roster the §P1 wizard drops into a
/// blank project so the FACTIONS tab and downstream derivations have
/// something to bind to. Matches the starter set described in BUILDER.md §5.
fn default_starter_roster() -> Vec<FactionDef> {
    #[allow(clippy::too_many_arguments)]
    fn def(
        id: &str,
        name: &str,
        kind: &str,
        weight: f64,
        disposition: &str,
        world_types: &[&str],
        governments: &[&str],
        features: &[&str],
    ) -> FactionDef {
        FactionDef {
            faction: None,
            faction_name: None,
            subfaction: None,
            subfaction_name: None,
            id: FactionId::new(id),
            name: name.to_string(),
            kind: kind.to_string(),
            weight,
            default_disposition: disposition.to_string(),
            preferred_world_types: world_types.iter().map(|s| (*s).to_string()).collect(),
            preferred_governments: governments.iter().map(|s| (*s).to_string()).collect(),
            preferred_notable_features: features.iter().map(|s| (*s).to_string()).collect(),
            style_fill: None,
            style_accent: None,
            style_glyph: None,
            style_border: None,
            legend_visible: None,
        }
    }

    vec![
        def(
            "imperial_administration",
            "Imperial Administration",
            "imperial",
            10.0,
            "lawful",
            &["HiveWorld", "BastionWorld", "IndustrialWorld"],
            &[
                "MilitaryGovernor",
                "MagistrateCouncil",
                "EcclesiarchicalAppointee",
            ],
            &["AdministrativeHub", "PoliceState", "ImportantShrine"],
        ),
        def(
            "mechanicus",
            "Adeptus Mechanicus",
            "mechanicus",
            6.0,
            "insular",
            &["ForgeWorld", "ResearchStation", "Orbital"],
            &["MechanicusForgeLord", "ExploratorAuthority"],
            &[
                "ArchaeotechRuins",
                "ForbiddenTech",
                "MajorSpaceyard",
                "LocalTech",
            ],
        ),
        def(
            "free_traders",
            "Free Trader Compact",
            "merchant",
            4.0,
            "opportunistic",
            &["FrontierWorld", "AgriWorld"],
            &["RogueTraderDynasty", "Megacorporations", "GuildsCombine"],
            &["Freeport", "TradeHub", "Prosperous"],
        ),
        def(
            "word_bearers",
            "Word Bearers Warband",
            "chaos_space_marine",
            3.0,
            "hostile",
            &["HiveWorld", "ShrineWorld", "DeathWorld"],
            &[],
            &["DaemonicCorruption", "ChaosCultists", "WitchHunt"],
        ),
        def(
            "goff_klanz",
            "Goff Ork Klanz",
            "ork",
            3.0,
            "hostile",
            &["FeralWorld", "DeathWorld", "FrontierWorld"],
            &["Warlords"],
            &["HostileXenos", "WarZone"],
        ),
        def(
            "hive_fleet_hydra",
            "Hive Fleet Hydra Splinter",
            "tyranid",
            2.0,
            "hostile",
            &["DeathWorld", "FeralWorld", "AgriWorld"],
            &[],
            &["HostileXenos", "Quarantined"],
        ),
        def(
            "cult_of_the_four_armed_emperor",
            "Cult of the Four-Armed Emperor",
            "genestealer_cult",
            2.0,
            "secretive",
            &["HiveWorld", "ExtractiveColony", "IndustrialWorld"],
            &[],
            &["ChaosCultists", "PsykerCult", "PopularUprising"],
        ),
    ]
}

/// §P2: load an existing project from disk into a [`BuilderState`].
///
/// Walks the project tree via [`sectorforge::input::load_project`], populates
/// every catalog the builder edits, and surfaces parse errors per file. The
/// `toml` crate's error message already carries `line:col` information so
/// the [`BuilderError::ParseFailed`] payload meets the §P2 requirement.
///
/// If the project has an `out/sector.json` (or `<outputs.directory>/sector.json`)
/// the sector is loaded so the user reopens at the last generated state.
/// Otherwise the sector starts blank but matched to the config's dimensions.
pub fn open_project(project_dir: &Utf8Path) -> Result<BuilderState, BuilderError> {
    let input: ProjectInput = load_project(project_dir).map_err(map_load_err)?;
    let catalogs = catalogs_from_input(&input);
    // §P4 + §P5: snapshot mtimes for every file the loader hashed, and for the
    // sector before it is read.
    let mtimes = watched_mtimes(&input.root_dir, &input.config, input.input_digests.keys());
    let sector = load_or_blank_sector(&input)?;

    let index = BuilderIndex::rebuild(&sector);
    let mut state = BuilderState::new_blank(
        sector.id.as_ref(),
        sector.title.as_ref(),
        sector.seed.as_ref(),
        sector.width,
        sector.height,
    );
    state.sector = sector.into();
    state.index = index;
    state.config = input.config;
    state.data_catalogs = catalogs;
    state.adopt_stored_derivations();
    state.find_own_figures();
    state.find_deleted_events();
    let root = input.root_dir.clone();
    state.project_path = Some(root.clone());
    state.dirty = false;
    state.invariant_report = Some(sectorforge::invariants::check_sector(&state.sector));
    if let Some(fault) = size_fault(&state.config.generation) {
        let fix = "Correct the size in PROJECT, under Generation.";
        let map = if state.sector.systems.is_empty() {
            " The empty map gets the new size when you save the project and open it again."
        } else {
            ""
        };
        state.feedback.modal = Some(ModalKind::Message(format!("{fault}\n\n{fix}{map}")));
    }

    // Start the polling watcher so external edits surface as ConflictResolver or
    // silent reloads.
    state.file_mtimes = mtimes;
    restart_watcher(&mut state);

    // §P6: push the open path onto the MRU.
    push_recent_silent(&root);

    Ok(state)
}

/// §P3: write every catalog and the sector itself back to disk under
/// `project_path`, then update the in-memory manifest digests so they match
/// what is actually on disk. Each file write is atomic (tmp + rename).
pub fn save_project(state: &mut BuilderState) -> Result<(), BuilderError> {
    let root = state.project_path.clone().ok_or_else(|| {
        BuilderError::IoFailed(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "no project_path set; use `save_project_as` first",
        ))
    })?;
    save_project_as(state, &root)
}

/// §P3: write the project to a specific root. Updates `state.project_path` and
/// clears the dirty flag on success.
pub fn save_project_as(state: &mut BuilderState, root: &Utf8Path) -> Result<(), BuilderError> {
    if state.project_path.as_deref() == Some(root) {
        refuse_unseen_changes(state, root)?;
        let sector = sector_file(&state.config);
        // Possible when the settings name another output folder since the project was opened.
        if !state.file_mtimes.contains_key(&sector) && fs::exists(root.join(&sector)) {
            return Err(BuilderError::Refused(format!(
                "{sector} already holds a sector that is not open here. Nothing was overwritten. \
                 Choose another output folder in sectorforge.toml, or move that file away"
            )));
        }
    }
    fs::create_dir_all(Path::new(root.as_str()))?;
    let mut digests: BTreeMap<String, String> = BTreeMap::new();

    let rel_dir = state.config.inputs.world_data_dir.trim_end_matches('/');
    let worlds_rel = format!("{rel_dir}/worlds.toml");
    if state.data_catalogs.worlds.is_none() {
        // A sector that began on the empty map has none, and without it nobody could open the
        // project again.
        let file = root.join(&worlds_rel);
        let text = if fs::exists(&file) {
            fs::read_to_string(&file)?
        } else {
            base_worlds()?
        };
        write_and_digest(
            root,
            Utf8Path::new(&worlds_rel),
            text.as_bytes(),
            &mut digests,
        )?;
        if let Err(e) = reload_catalog(state, &worlds_rel, &text) {
            state.feedback.last_catalog_error = Some(e.to_string());
        }
    }

    // Refresh the in-sector economy / relations / chronicle first so
    // `sector.json` never persists a value an un-viewed edit left stale.
    state.refresh_for_save();

    // An undo can take back a catalog that `[inputs]` already names. Without its
    // file the project would not open again. `state` keeps the path for a redo.
    let mut config = state.config.clone();
    let (inputs, catalogs) = (&mut config.inputs, &state.data_catalogs);
    for (path, missing) in [
        (&mut inputs.factions, catalogs.factions.is_none()),
        (&mut inputs.route_rules, catalogs.route_rules.is_none()),
        (&mut inputs.relations, catalogs.relations.is_none()),
        (&mut inputs.regions, catalogs.regions.is_none()),
        (&mut inputs.economy, catalogs.economy.is_none()),
        (&mut inputs.history, catalogs.history.is_none()),
        (&mut inputs.personae, catalogs.personae.is_none()),
        (&mut inputs.hooks, catalogs.hooks.is_none()),
        (&mut inputs.sites, catalogs.sites.is_none()),
        (&mut inputs.missions, catalogs.missions.is_none()),
        (&mut inputs.prose, catalogs.prose.is_none()),
    ] {
        if missing {
            *path = None;
        }
    }

    let read = |old: &str| read_config(old).ok();
    save_as_read(root, "sectorforge.toml", &config, read, &mut digests)?;

    // Worlds catalog (mandatory).
    if let Some(worlds) = &state.data_catalogs.worlds {
        save_worlds(root, &worlds_rel, worlds, &mut digests)?;
    }

    // Optional referenced catalogs — only written when `[inputs]` actually
    // points at them. This matches the load path in `input::load_project`.
    if let Some(names) = &state.data_catalogs.names {
        let inputs = &state.config.inputs;
        let files: BTreeSet<_> = [&inputs.system_names, &inputs.world_names]
            .into_iter()
            .flatten()
            .collect();
        for rel in files {
            let own = take_names(inputs, rel, NameTables::default(), names.clone());
            save_toml(root, rel, &own, &mut digests)?;
        }
    }
    if let (Some(rel), Some(file)) = (
        state.config.inputs.factions.as_deref(),
        state.data_catalogs.factions.as_ref(),
    ) {
        save_toml(root, rel, file, &mut digests)?;
    }
    if let (Some(rel), Some(rules)) = (
        state.config.inputs.route_rules.as_deref(),
        state.data_catalogs.route_rules.as_ref(),
    ) {
        let wrapper = RouteRulesFile {
            routes: rules.clone(),
        };
        save_toml(root, rel, &wrapper, &mut digests)?;
    }
    if let (Some(rel), Some(cfg)) = (
        state.config.inputs.relations.as_deref(),
        state.data_catalogs.relations.as_ref(),
    ) {
        let wrapper = RelationsFile {
            relations: cfg.clone(),
        };
        save_toml(root, rel, &wrapper, &mut digests)?;
    }
    if let (Some(rel), Some(cfg)) = (
        state.config.inputs.regions.as_deref(),
        state.data_catalogs.regions.as_ref(),
    ) {
        let wrapper = RegionsFile {
            regions: cfg.clone(),
        };
        save_toml(root, rel, &wrapper, &mut digests)?;
    }
    if let (Some(rel), Some(cfg)) = (
        state.config.inputs.economy.as_deref(),
        state.data_catalogs.economy.as_ref(),
    ) {
        // Round-trip via `EconomyFile` to mirror the load path.
        let wrapper = |economy| EconomyFile {
            economy,
            resources: sectorforge::economy::ResourceModelConfig::default(),
        };
        let read = |old: &str| {
            let old: EconomyFile = toml::from_str(old).ok()?;
            Some(wrapper(old.into_config()))
        };
        save_as_read(root, rel, &wrapper(cfg.clone()), read, &mut digests)?;
    }
    if let (Some(rel), Some(cfg)) = (
        state.config.inputs.history.as_deref(),
        state.data_catalogs.history.as_ref(),
    ) {
        let wrapper = HistoryFile {
            history: cfg.clone(),
        };
        save_toml(root, rel, &wrapper, &mut digests)?;
    }
    if let (Some(rel), Some(cfg)) = (
        state.config.inputs.personae.as_deref(),
        state.data_catalogs.personae.as_ref(),
    ) {
        save_toml(root, rel, cfg, &mut digests)?;
    }
    if let (Some(rel), Some(cfg)) = (
        state.config.inputs.hooks.as_deref(),
        state.data_catalogs.hooks.as_ref(),
    ) {
        save_toml(root, rel, cfg, &mut digests)?;
    }
    if let (Some(rel), Some(cfg)) = (
        state.config.inputs.sites.as_deref(),
        state.data_catalogs.sites.as_ref(),
    ) {
        save_toml(root, rel, cfg, &mut digests)?;
    }
    if let (Some(rel), Some(cfg)) = (
        state.config.inputs.missions.as_deref(),
        state.data_catalogs.missions.as_ref(),
    ) {
        save_toml(root, rel, cfg, &mut digests)?;
    }
    if let (Some(rel), Some(cfg)) = (
        state.config.inputs.prose.as_deref(),
        state.data_catalogs.prose.as_ref(),
    ) {
        save_toml(root, rel, cfg, &mut digests)?;
    }

    // Sector JSON — under `outputs.directory` (default `out/`).
    let out_dir_rel = state.config.outputs.directory.trim_end_matches('/');
    let out_dir = root.join(out_dir_rel);
    fs::create_dir_all(Path::new(out_dir.as_str()))?;

    // Update the manifest digests to mirror what we just wrote before
    // serialising the sector. This keeps `sector.manifest.input_digests`
    // honest after a builder save.
    let s = state.sector_mut();
    s.manifest.input_digests = digests
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    s.manifest.system_count = s.systems.len();
    s.manifest.world_count = s.systems.iter().map(|sys| sys.worlds.len()).sum();
    s.manifest.route_count = s.routes.len();

    let sector_text = serde_json::to_string_pretty(&*state.sector)?;
    write_if_changed(&out_dir.join("sector.json"), sector_text.as_bytes())?;

    if state.config.outputs.write_manifest {
        let manifest_text = serde_json::to_string_pretty(&state.sector.manifest)?;
        atomic_write(&out_dir.join("manifest.json"), manifest_text.as_bytes())?;
    }

    state.project_path = Some(root.to_path_buf());
    state.dirty = false;
    state.dirty_files.clear();
    refresh_open_texts(state);

    // Refresh the mtime snapshot + restart the watcher so its baseline does
    // not immediately fire on our own writes.
    state.file_mtimes = watched_mtimes(root, &state.config, digests.keys());
    restart_watcher(state);
    push_recent_silent(root);

    Ok(())
}

/// Brings the files that are open as text up to the disk. One with changes of its own stays
/// as it is, and stays unsaved.
pub(crate) fn refresh_open_texts(state: &mut BuilderState) {
    let Some(root) = &state.project_path else {
        return;
    };
    for (rel, open) in &mut state.toml_editor.open {
        if open.is_dirty() {
            state.dirty_files.insert(rel.clone());
        } else if let Ok(text) = fs::read_to_string(root.join(rel)) {
            *open = OpenTomlBuffer::new(text);
        }
    }
}

/// §PF5: re-snapshot the mtime of the file `rel` and restart the watcher.
///
/// The §PF2 raw editor writes individual config files directly (not through
/// `save_project`), so without this the watcher's stale baseline would fire a
/// spurious [`super::ModalKind::ConflictResolver`] on the builder's own write.
/// The other files keep their time: one may have changed just now.
pub fn refresh_watcher_baseline(state: &mut BuilderState, rel: &str) {
    if let Some(root) = &state.project_path {
        let now = collect_mtimes(root, [&rel.to_string()]);
        state.file_mtimes.extend(now);
        restart_watcher(state);
    }
}

fn restart_watcher(state: &mut BuilderState) {
    if let Some(root) = state.project_path.clone() {
        let known = state.file_mtimes.clone();
        state.file_watcher = Some(super::file_watcher::FileWatcher::new(root, known));
    }
}

/// What another window or program has saved is not overwritten before the user knows about it.
/// The watcher looks only once a second, and its question may still be open. It tells the user
/// after this error.
pub(crate) fn refuse_unseen_changes(
    state: &mut BuilderState,
    root: &Utf8Path,
) -> Result<(), BuilderError> {
    let changed = super::file_watcher::scan_once(root, &mut state.file_mtimes.clone());
    let unseen = changed.into_iter().find(|file| {
        let text = fs::read_to_string(root.join(&file.rel_path));
        !text.is_ok_and(|text| reload_changes(state, &file.rel_path, &text) == Some(false))
    });
    let Some(file) = unseen else {
        return Ok(());
    };
    restart_watcher(state);
    Err(BuilderError::Refused(format!(
        "{} was also changed in another tab or by another program. Nothing was overwritten",
        file.rel_path
    )))
}

// ── Helpers ────────────────────────────────────────────────────────────────

fn catalogs_from_input(input: &ProjectInput) -> DataCatalogs {
    // Re-read the worlds.toml directly so the catalog mirrors the on-disk
    // file (the loader otherwise normalises into rows + a resolved feature pool).
    let worlds_path = input
        .root_dir
        .join(&input.config.inputs.world_data_dir)
        .join(sectorforge::worlds_toml::DEFAULT_FILENAME);
    let worlds = match fs::read_to_string(Path::new(worlds_path.as_str())) {
        Ok(text) => WorldsConfig::from_str(&text).ok(),
        Err(_) => None,
    };

    DataCatalogs {
        worlds,
        names: Some(input.catalogs.names.clone()),
        factions: Some(FactionsFile {
            factions: input.catalogs.factions.clone(),
        }),
        relations: Some(input.catalogs.relations.clone()),
        route_rules: Some(input.catalogs.route_rules.clone()),
        regions: Some(input.catalogs.regions.clone()),
        economy: Some(input.catalogs.economy.clone()),
        history: Some(input.catalogs.history.clone()),
        personae: Some(input.catalogs.personae.clone()),
        hooks: Some(input.catalogs.hooks.clone()),
        sites: Some(input.catalogs.sites.clone()),
        missions: Some(input.catalogs.missions.clone()),
        prose: Some(input.catalogs.prose.clone()),
    }
}

/// Load the bundled `_base` preset's full data-catalog set (worlds, factions,
/// names, regions, route rules, …) together with its `[inputs]` path block, for
/// seeding a generator launched with **no project open** (so the live
/// `data_catalogs` has no world pool and a prefix/commit run would dead-end on
/// the missing worlds catalog). Returns `None` when `_base` can't be located /
/// parsed (e.g. an install with no `presets/` dir) — the caller then leaves the
/// session uninitialised and the panel surfaces the missing-catalog message.
///
/// This is the in-memory analogue of what the one-shot random generator gets by
/// scaffolding `_base` to disk and `load_project`-ing it, so the wizard preview
/// / commit run on exactly the same world pool as a one-shot roll.
#[must_use]
pub fn load_base_catalogs() -> Option<(DataCatalogs, sectorforge::config::InputConfig)> {
    load_base_catalogs_from(&sectorforge::presets::default_presets_dir().join("_base"))
}

/// Inner form of [`load_base_catalogs`] taking an explicit `_base` directory, so
/// tests can point at the workspace preset regardless of the process CWD (the
/// public form resolves it CWD-relative via [`sectorforge::presets::default_presets_dir`]).
#[must_use]
pub(crate) fn load_base_catalogs_from(
    base: &Utf8Path,
) -> Option<(DataCatalogs, sectorforge::config::InputConfig)> {
    let input = sectorforge::load_project(base).ok()?;
    let catalogs = catalogs_from_input(&input);
    Some((catalogs, input.config.inputs))
}

/// The file of the sector, from the folder of the project.
fn sector_file(config: &AppConfig) -> String {
    match config.outputs.directory.trim_end_matches('/') {
        "" => "sector.json".into(),
        folder => format!("{folder}/sector.json"),
    }
}

fn load_or_blank_sector(input: &ProjectInput) -> Result<GeneratedSector, BuilderError> {
    let candidate = input.root_dir.join(sector_file(&input.config));
    let text = if fs::is_file(&candidate) {
        Some(fs::read_to_string(&candidate)?)
    } else {
        None
    };
    read_sector(&input.config, text.as_deref()).map_err(|e| BuilderError::ParseFailed {
        file: candidate.to_string(),
        message: e.to_string(),
    })
}

/// The sector in `text`, or an empty one.
fn read_sector(config: &AppConfig, text: Option<&str>) -> serde_json::Result<GeneratedSector> {
    let (project, settings) = (&config.project, &config.generation);
    let mut sector = match text {
        Some(text) => serde_json::from_str(text)?,
        None => GeneratedSector::empty(&project.id, &project.title, &settings.seed, 0, 0),
    };
    if sector.systems.is_empty() && sector.regions.is_empty() {
        let side = settings.sector_width.max(settings.sector_height);
        // The tabs go through every hex, so a size that no sector can have would stop them.
        let side = if (1..=MAX_SECTOR_DIM).contains(&side) {
            side
        } else {
            8
        };
        (sector.width, sector.height) = (side, side);
    }
    Ok(sector)
}

fn map_load_err(err: sectorforge::errors::SectorError) -> BuilderError {
    use sectorforge::errors::SectorError;
    match err {
        SectorError::ConfigParse { path, message } => BuilderError::ParseFailed {
            file: path,
            message,
        },
        SectorError::Io { path, source } => BuilderError::ParseFailed {
            file: path,
            message: source.to_string(),
        },
        other => BuilderError::ParseFailed {
            file: "(project)".to_string(),
            message: other.to_string(),
        },
    }
}

fn toml_err(rel: &str) -> impl Fn(toml::ser::Error) -> BuilderError + '_ {
    move |e| BuilderError::ParseFailed {
        file: rel.to_string(),
        message: e.to_string(),
    }
}

/// Audit finding #17: shared body of the ~13 near-identical "serialize to
/// TOML, then write + digest" blocks in [`save_project_as`].
fn save_toml<T: serde::Serialize + serde::de::DeserializeOwned>(
    root: &Utf8Path,
    rel: &str,
    value: &T,
    digests: &mut BTreeMap<String, String>,
) -> Result<(), BuilderError> {
    save_as_read(root, rel, value, |old| toml::from_str(old).ok(), digests)
}

/// [`save_toml`] for a file of which the loader changes something: `read` does the same.
fn save_as_read<T: serde::Serialize>(
    root: &Utf8Path,
    rel: &str,
    value: &T,
    read: impl Fn(&str) -> Option<T>,
    digests: &mut BTreeMap<String, String>,
) -> Result<(), BuilderError> {
    let text = toml::to_string_pretty(value).map_err(toml_err(rel))?;
    let again = |old: &str| toml::to_string_pretty(&read(old)?).ok();
    write_unless_same(root, rel, text, again, digests)
}

/// Writes the list of world types to the file `rel`.
pub(crate) fn save_worlds(
    root: &Utf8Path,
    rel: &str,
    worlds: &WorldsConfig,
    digests: &mut BTreeMap<String, String>,
) -> Result<(), BuilderError> {
    let text = worlds
        .to_toml_string()
        .map_err(|e| BuilderError::ParseFailed {
            file: "worlds.toml".to_string(),
            message: e.to_string(),
        })?;
    let again = |old: &str| WorldsConfig::from_str(old).ok()?.to_toml_string().ok();
    write_unless_same(root, rel, text, again, digests)
}

/// Leaves a file as it is when it already says the same as `text`: it may have
/// comments. `again` reads a file and writes it in the form of `text`.
fn write_unless_same(
    root: &Utf8Path,
    rel: &str,
    text: String,
    again: impl Fn(&str) -> Option<String>,
    digests: &mut BTreeMap<String, String>,
) -> Result<(), BuilderError> {
    let old = fs::read_to_string(root.join(rel)).ok();
    let same = old.filter(|old| again(old).as_ref() == Some(&text));
    let text = same.unwrap_or(text);
    write_and_digest(root, Utf8Path::new(rel), text.as_bytes(), digests)
}

fn write_and_digest(
    root: &Utf8Path,
    rel: &Utf8Path,
    bytes: &[u8],
    digests: &mut BTreeMap<String, String>,
) -> Result<(), BuilderError> {
    let target = root.join(rel);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(Path::new(parent.as_str()))?;
    }
    write_if_changed(&target, bytes)?;
    digests.insert(
        rel.to_string(),
        format!("blake3:{}", sectorforge::rng::digest_bytes(bytes)),
    );
    Ok(())
}

/// A new file time would make other windows look at the file.
fn write_if_changed(target: &Utf8Path, bytes: &[u8]) -> std::io::Result<()> {
    if fs::read(target).ok().as_deref() == Some(bytes) {
        return Ok(());
    }
    atomic_write(target, bytes)
}

/// Write `bytes` to `target` atomically (write to a sibling temp file, then
/// rename). Shared with the §PF6 / §SG1 `segmentum.toml` writer.
pub(crate) fn atomic_write(target: &Utf8Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = target.parent().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "target has no parent directory",
        )
    })?;
    fs::create_dir_all(Path::new(parent.as_str()))?;
    let file_name = target.file_name().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "target has no file name")
    })?;
    // A web page has no process id to ask for, and asking stops the program.
    #[cfg(target_arch = "wasm32")]
    let pid = 0;
    #[cfg(not(target_arch = "wasm32"))]
    let pid = std::process::id();
    let tmp = parent.join(format!(".{file_name}.tmp.{pid}"));
    {
        fs::write(Path::new(tmp.as_str()), bytes)?;
    }
    fs::rename(Path::new(tmp.as_str()), Path::new(target.as_str()))
}

fn collect_mtimes<'a, I>(root: &Utf8Path, rels: I) -> BTreeMap<String, std::time::SystemTime>
where
    I: IntoIterator<Item = &'a String>,
{
    let mut out = BTreeMap::new();
    for rel in rels {
        let abs = root.join(rel);
        if let Ok(meta) = fs::metadata(Path::new(abs.as_str())) {
            if let Ok(t) = meta.modified() {
                out.insert(rel.clone(), t);
            }
        }
    }
    out
}

/// The times of the files `rels` and of the sector, which may not be there yet.
fn watched_mtimes<'a>(
    root: &Utf8Path,
    config: &AppConfig,
    rels: impl IntoIterator<Item = &'a String>,
) -> BTreeMap<String, std::time::SystemTime> {
    let sector = sector_file(config);
    let mut times = collect_mtimes(root, [&sector]);
    times.entry(sector).or_insert(std::time::UNIX_EPOCH);
    times.extend(collect_mtimes(root, rels));
    times
}

/// §P6: best-effort MRU push. Failures are swallowed because preferences are
/// non-critical — a missing home folder or unreadable file must not block a
/// successful open/save.
fn push_recent_silent(root: &Utf8Path) {
    let mut prefs = super::preferences::Preferences::load();
    prefs.push_recent(root.to_path_buf());
    let _ = prefs.save();
}

/// §P5: drain pending file changes from the active watcher and merge them
/// into `state`. A file that says what `state` already holds is skipped.
/// When the in-memory buffer is clean (`!state.dirty`) the
/// affected catalog is silently reloaded, and the sector with a message;
/// otherwise the first dirty collision raises [`ModalKind::ConflictResolver`]
/// and remaining events stay queued until the user has answered it.
///
/// The caller wires this into the GUI's per-frame update.
pub fn drain_watcher_events(state: &mut BuilderState) {
    // An export may be in the middle of writing the sector into the folder of the project.
    state.export.pump();
    if state.export.is_running() {
        return;
    }
    while state.feedback.modal.is_none() {
        let watcher = state.file_watcher.as_mut();
        let Some(ev) = watcher.and_then(super::file_watcher::FileWatcher::next_change) else {
            return;
        };
        let rel = ev.rel_path;
        refresh_open_texts(state);
        let root = state.project_path.as_ref();
        let text = root.and_then(|root| fs::read_to_string(root.join(&rel)).ok());
        let changes = text
            .as_ref()
            .and_then(|text| reload_changes(state, &rel, text));
        if changes != Some(false) && (state.dirty || state.dirty_files.contains(&rel)) {
            // User has unsaved changes — defer to the resolver dialog.
            state.feedback.modal = Some(super::ModalKind::ConflictResolver { rel_path: rel });
            return;
        }
        // Not before the question is answered: until then no save may write this file.
        state.file_mtimes.insert(rel.clone(), ev.mtime);
        let is_sector = rel == sector_file(&state.config);
        if changes == Some(false) {
            if is_sector && state.export.exported.take().is_some() {
                // That export lacks later edits, even if they were saved before it was written.
                let text = text.as_deref().unwrap_or_default();
                state.dirty |= reload_changes(state, &rel, text) == Some(true);
            }
            // An error about a file that was only half written.
            let error = &mut state.feedback.last_catalog_error;
            error.take_if(|error| error.contains(&rel));
            continue;
        }
        // Clean buffer: silently re-read the catalog from disk.
        if let Some(text) = text {
            match reload_catalog(state, &rel, &text) {
                Ok(()) => {
                    state.feedback.last_catalog_error = None;
                    if is_sector {
                        state.feedback.modal = Some(ModalKind::Message(
                            "The sector was changed in another tab or by another program. \
                             The new version is open now, and undo starts again from here."
                                .into(),
                        ));
                    }
                }
                Err(e) => {
                    state.feedback.last_catalog_error = Some(e.to_string());
                }
            }
        }
    }
}

/// Whether this text of a file says something else than the panels do. `None` if it
/// cannot be read.
pub(crate) fn reload_changes(state: &BuilderState, rel: &str, text: &str) -> Option<bool> {
    if rel == sector_file(&state.config) {
        let mut theirs = read_sector(&state.config, Some(text)).ok()?;
        let mut same = |ours: &GeneratedSector| {
            // Another window that saves only a list writes a new manifest.
            theirs.manifest.clone_from(&ours.manifest);
            serde_json::to_vec(&theirs).ok() == serde_json::to_vec(ours).ok()
        };
        let exported = state.export.exported.as_deref();
        return Some(!same(&state.sector) && !exported.is_some_and(same));
    }
    let mut after = BuilderState::new_blank("", "", "", 1, 1);
    after.project_path = state.project_path.clone();
    after.config = state.config.clone();
    after.data_catalogs = state.data_catalogs.clone();
    let json = |s: &BuilderState| serde_json::to_vec(&(&s.config, &s.data_catalogs)).ok();
    reload_catalog(&mut after, rel, text).ok()?;
    Some(json(&after) != json(state))
}

/// Error returned by [`reload_catalog`] when an on-disk catalog edit
/// triggered by the file watcher can no longer be parsed. Stored in
/// `BuilderState::feedback.last_catalog_error` so the status bar surfaces it.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum CatalogReloadError {
    #[error("parse {kind} from {rel}: {message}")]
    Parse {
        kind: &'static str,
        rel: String,
        message: String,
    },
}

fn reload_err(kind: &'static str, rel: &str, e: impl std::fmt::Display) -> CatalogReloadError {
    CatalogReloadError::Parse {
        kind,
        rel: rel.to_string(),
        message: e.to_string(),
    }
}

/// Reload a single catalog from `text`. Each branch matches the file path
/// against `state.config.inputs.<key>` so renames in `sectorforge.toml`
/// are honoured. Public so the conflict-resolver panel can call it after
/// the user picks "Reload from disk".
///
/// Returns `Ok(())` on success or when `rel` does not match any known
/// catalog (the caller usually doesn't care). Returns `Err` with the
/// underlying TOML parse message when the file *did* match a catalog but
/// failed to parse — previously these errors were silently swallowed.
pub fn reload_catalog(
    state: &mut BuilderState,
    rel: &str,
    text: &str,
) -> Result<(), CatalogReloadError> {
    // Or the next undo would take the reload back too.
    let _ = state.flush_catalog_session();
    let old = state.data_catalogs.clone();
    read_catalog(state, rel, text)?;
    state.keep_reload(&old);
    state.mark_validation_dirty();
    Ok(())
}

fn read_catalog(state: &mut BuilderState, rel: &str, text: &str) -> Result<(), CatalogReloadError> {
    if rel == sector_file(&state.config) {
        let sector = read_sector(&state.config, Some(text));
        take_over(state, sector.map_err(|e| reload_err("the sector", rel, e))?);
        return Ok(());
    }
    if rel == "sectorforge.toml" {
        let config = read_config(text).map_err(|e| reload_err("AppConfig", rel, e))?;
        check_paths(&config).map_err(|e| reload_err("AppConfig", rel, e))?;
        let before = (state.config.clone(), state.data_catalogs.clone());
        state.config = config;
        if let Err(e) = read_new_inputs(state, &before.0.inputs) {
            (state.config, state.data_catalogs) = before;
            return Err(reload_err("AppConfig", rel, e));
        }
        // Audit finding #21: a config reload can change any generation knob the
        // derivation fingerprints fold in (e.g. relations `min_world_presence`),
        // so stale every already-derived overlay so it re-derives against the
        // new config.
        state.invalidate_all_derivations();
        return Ok(());
    }
    let worlds_rel = format!(
        "{}/{}",
        state.config.inputs.world_data_dir.trim_end_matches('/'),
        sectorforge::worlds_toml::DEFAULT_FILENAME
    );
    if rel == worlds_rel {
        let cfg = sectorforge::worlds_toml::WorldsConfig::from_str(text)
            .map_err(|e| reload_err("WorldsConfig", rel, e))?;
        state.data_catalogs.worlds = Some(cfg);
        // Audit finding #21: the worlds catalog is the §39 `SystemsWorlds`
        // input, which fans out to every overlay — stale them all.
        state.invalidate_all_derivations();
        return Ok(());
    }
    if state.config.inputs.factions.as_deref() == Some(rel) {
        let file =
            toml::from_str::<FactionsFile>(text).map_err(|e| reload_err("FactionsFile", rel, e))?;
        state.data_catalogs.factions = Some(file);
        // Audit finding #21: mirror a `Factions`-class command's invalidation.
        state.invalidate_derivations(&[DepClass::Factions]);
        return Ok(());
    }
    if state.config.inputs.route_rules.as_deref() == Some(rel) {
        let file = toml::from_str::<RouteRulesFile>(text)
            .map_err(|e| reload_err("RouteRulesFile", rel, e))?;
        state.data_catalogs.route_rules = Some(file.routes);
        // Audit finding #21: mirror a `Routes`-class command's invalidation.
        state.invalidate_derivations(&[DepClass::Routes]);
        return Ok(());
    }
    if state.config.inputs.relations.as_deref() == Some(rel) {
        let file = toml::from_str::<RelationsFile>(text)
            .map_err(|e| reload_err("RelationsFile", rel, e))?;
        state.data_catalogs.relations = Some(file.relations);
        // Audit finding #21: mirror a `RelationsCfg`-class catalog edit.
        state.invalidate_derivations(&[DepClass::RelationsCfg]);
        return Ok(());
    }
    if state.config.inputs.regions.as_deref() == Some(rel) {
        let file =
            toml::from_str::<RegionsFile>(text).map_err(|e| reload_err("RegionsFile", rel, e))?;
        state.data_catalogs.regions = Some(file.regions);
        // Audit finding #21: mirror a `Regions`-class command's invalidation.
        state.invalidate_derivations(&[DepClass::Regions]);
        return Ok(());
    }
    if state.config.inputs.economy.as_deref() == Some(rel) {
        let file =
            toml::from_str::<EconomyFile>(text).map_err(|e| reload_err("EconomyFile", rel, e))?;
        state.data_catalogs.economy = Some(file.into_config());
        // Audit finding #21: mirror an `EconomyCfg`-class catalog edit.
        state.invalidate_derivations(&[DepClass::EconomyCfg]);
        return Ok(());
    }
    if state.config.inputs.history.as_deref() == Some(rel) {
        let file =
            toml::from_str::<HistoryFile>(text).map_err(|e| reload_err("HistoryFile", rel, e))?;
        sectorforge::input::check_events(rel, &file.history, &state.config)
            .map_err(|e| reload_err("HistoryFile", rel, e))?;
        state.data_catalogs.history = Some(file.history);
        // Audit finding #21: history has no DepClass — stale the kind directly.
        state.invalidate_derivation_kinds(&[DerivationKind::History]);
        return Ok(());
    }
    if state.config.inputs.personae.as_deref() == Some(rel) {
        let cfg = toml::from_str::<sectorforge::personae::PersonaeConfig>(text)
            .map_err(|e| reload_err("PersonaeConfig", rel, e))?;
        state.data_catalogs.personae = Some(cfg);
        // Audit finding #21: personae has no DepClass — stale the kind directly.
        state.invalidate_derivation_kinds(&[DerivationKind::Personae]);
        return Ok(());
    }
    if state.config.inputs.hooks.as_deref() == Some(rel) {
        let cfg = toml::from_str::<sectorforge::hooks::HooksConfig>(text)
            .map_err(|e| reload_err("HooksConfig", rel, e))?;
        state.data_catalogs.hooks = Some(cfg);
        // Audit finding #21: hooks has no DepClass — stale the kind directly.
        state.invalidate_derivation_kinds(&[DerivationKind::Hooks]);
        return Ok(());
    }
    if state.config.inputs.sites.as_deref() == Some(rel) {
        let cfg = toml::from_str::<sectorforge::sites::SitesConfig>(text)
            .map_err(|e| reload_err("SitesConfig", rel, e))?;
        state.data_catalogs.sites = Some(cfg);
        // Audit finding #21: sites has no DepClass — stale the kind directly.
        state.invalidate_derivation_kinds(&[DerivationKind::Sites]);
        return Ok(());
    }
    if state.config.inputs.prose.as_deref() == Some(rel) {
        let cfg = toml::from_str::<sectorforge::prose::ProseConfig>(text)
            .map_err(|e| reload_err("ProseConfig", rel, e))?;
        state.data_catalogs.prose = Some(cfg);
        // Audit finding #21: prose has no DepClass — stale the kind directly.
        state.invalidate_derivation_kinds(&[DerivationKind::Prose]);
        return Ok(());
    }
    if state.config.inputs.missions.as_deref() == Some(rel) {
        let cfg = toml::from_str::<sectorforge::missions::MissionsConfig>(text)
            .map_err(|e| reload_err("MissionsConfig", rel, e))?;
        state.data_catalogs.missions = Some(cfg);
        // Audit finding #21: missions has no DepClass — stale the kind directly.
        state.invalidate_derivation_kinds(&[DerivationKind::Missions]);
        return Ok(());
    }
    if state.config.inputs.system_names.as_deref() == Some(rel)
        || state.config.inputs.world_names.as_deref() == Some(rel)
    {
        let file =
            toml::from_str::<NameTables>(text).map_err(|e| reload_err("NameTables", rel, e))?;
        let all = state.data_catalogs.names.take().unwrap_or_default();
        state.data_catalogs.names = Some(take_names(&state.config.inputs, rel, all, file));
        // Audit finding #21: name tables feed generation broadly with no single
        // DepClass/kind — stale every already-derived overlay conservatively.
        state.invalidate_all_derivations();
    }
    Ok(())
}

/// Puts a sector from a file in the place of the one in memory.
fn take_over(state: &mut BuilderState, sector: GeneratedSector) {
    state.replace_sector(sector);
    // The sector brings these along, with what the user has set by hand.
    let ledger = &mut state.derivations;
    for kind in [
        DerivationKind::Economy,
        DerivationKind::Relations,
        DerivationKind::History,
    ] {
        ledger.fingerprints.remove(&kind);
        ledger.stale.remove(&kind);
    }
    ledger.invalidate_all();
    state.adopt_stored_derivations();
    state.find_own_figures();
    state.find_deleted_events();
    // The undo steps belong to the old sector.
    state.truncate_command_log(0);
}

/// The files that `[inputs]` names, by their keys.
fn input_files(inputs: &InputConfig) -> BTreeMap<String, String> {
    let paths = toml::Table::try_from(inputs).unwrap_or_default();
    let file = |(key, path): (String, toml::Value)| {
        let path = path.as_str()?;
        let file = match key.as_str() {
            "world_data_dir" => format!("{}/worlds.toml", path.trim_end_matches('/')),
            _ => path.to_string(),
        };
        Some((key, file))
    };
    paths.into_iter().filter_map(file).collect()
}

/// A file with a list that has unsaved changes, and that the settings in `text` do not name
/// any more.
pub(crate) fn unsaved_list_left_out(state: &BuilderState, text: &str) -> Option<String> {
    let root = state.project_path.as_ref()?;
    let new = input_files(&read_config(text).ok()?.inputs);
    let saved = |file: &String| {
        let text = fs::read_to_string(root.join(file)).ok()?;
        Some(!reload_changes(state, file, &text)?)
    };
    let mut old = input_files(&state.config.inputs).into_values();
    old.find(|file| new.values().all(|n| n != file) && saved(file) != Some(true))
}

/// Reads the files that `[inputs]` names now, but not in `old`. The next save would write the
/// lists of the old files over them.
fn read_new_inputs(state: &mut BuilderState, old: &InputConfig) -> Result<(), String> {
    let Some(root) = state.project_path.clone() else {
        return Ok(());
    };
    let old = input_files(old);
    for (key, rel) in input_files(&state.config.inputs) {
        if old.get(&key) == Some(&rel) {
            continue;
        }
        let file = root.join(&rel);
        if fs::exists(&file) {
            let text = fs::read_to_string(&file).map_err(|e| format!("{rel}: {e}"))?;
            reload_catalog(state, &rel, &text)
                .map_err(|CatalogReloadError::Parse { message, .. }| format!("{rel}: {message}"))?;
        } else {
            state.dirty = true; // without that file the project does not open again
        }
    }
    Ok(())
}

/// Reads `sectorforge.toml` as the loader does, which adds `[map_theme]` to the theme of the map.
fn read_config(text: &str) -> Result<AppConfig, toml::de::Error> {
    let mut config: AppConfig = toml::from_str(text)?;
    if let Some(theme) = config.map_theme.take() {
        config.outputs.bitmap.theme = config.outputs.bitmap.theme.overlay(theme);
    }
    Ok(config)
}

/// `to` with the lists of names that belong into the file `rel`, taken from `from`. Systems and
/// worlds have a file each, or there is one file for both.
fn take_names(inputs: &InputConfig, rel: &str, mut to: NameTables, from: NameTables) -> NameTables {
    let holds = |file: &Option<String>| file.as_deref().is_none_or(|file| file == rel);
    if holds(&inputs.system_names) {
        to.system_names = from.system_names;
    }
    if holds(&inputs.world_names) {
        to.location_names = from.location_names;
        to.world_names = from.world_names;
    }
    to
}

#[cfg(test)]
mod tests {
    use super::*;

    fn td() -> tempfile::TempDir {
        tempfile::TempDir::new().expect("tempdir")
    }

    #[test]
    fn a_taken_folder_gets_a_number() {
        let dir = td();
        let parent = Utf8Path::from_path(dir.path()).unwrap();
        for wanted in ["iterative-x", "iterative-x-2", "iterative-x-3"] {
            let folder = free_folder(parent, "iterative-x");
            assert_eq!(folder, parent.join(wanted));
            fs::create_dir_all(folder).unwrap();
        }
    }

    #[test]
    fn new_project_blank_round_trips() {
        let dir = td();
        let dest = Utf8PathBuf::from_path_buf(dir.path().join("proj")).unwrap();
        let opts = NewProjectOptions {
            dest: dest.clone(),
            id: "test".into(),
            title: "Test".into(),
            seed: "seed-1".into(),
            width: 6,
            height: 6,
            preset: None,
        };
        let state = new_project(opts).expect("scaffold");
        assert_eq!(state.sector.width, 6);
        assert_eq!(state.sector.id.as_ref(), "test");
        assert!(dest.join("sectorforge.toml").exists());
        assert!(dest.join("data/worlds/worlds.toml").exists());
        assert!(dest.join("data/factions/factions.toml").exists());
        assert!(dest.join("data/factions/relations.toml").exists());
        assert!(dest.join("data/routes/route_rules.toml").exists());
        assert!(dest.join("data/regions/regions.toml").exists());
        assert!(dest.join("data/worlds/economy.toml").exists());
        assert!(dest.join("data/history.toml").exists());
        assert!(dest.join("out/sector.json").exists());
        assert!(state.data_catalogs.worlds.is_some());
        assert!(state.data_catalogs.factions.is_some());
        // Wizard ships a 7-faction starter roster so the FACTIONS tab and
        // downstream derivations have something to bind to.
        assert_eq!(
            state
                .data_catalogs
                .factions
                .as_ref()
                .unwrap()
                .factions
                .len(),
            7
        );
        assert!(state.data_catalogs.relations.is_some());
        assert!(state.data_catalogs.route_rules.is_some());
        assert!(state.data_catalogs.regions.is_some());
        assert!(state.data_catalogs.economy.is_some());
        assert!(state.data_catalogs.history.is_some());

        // The scaffold should seed `worlds.toml` from the `_base` preset when
        // it is reachable (it is during `cargo test` from the workspace root)
        // so "Regenerate this system" finds a non-empty world pool. The
        // fallback `WorldsConfig::default()` path leaves zero rows; guard
        // against that regression while still tolerating it on installs that
        // ship without presets.
        if sectorforge::presets::default_presets_dir()
            .join("_base/data/worlds/worlds.toml")
            .is_file()
        {
            assert!(
                !state
                    .data_catalogs
                    .worlds
                    .as_ref()
                    .unwrap()
                    .generation
                    .is_empty(),
                "blank scaffold should copy generation rows from presets/_base"
            );
        }

        // Reopening the project must succeed — confirms every scaffolded
        // catalogue parses cleanly through `load_project`.
        let reopened = open_project(&dest).expect("reopen scaffolded project");
        assert_eq!(reopened.sector.width, 6);
        assert!(reopened.data_catalogs.regions.is_some());
    }

    #[test]
    fn a_project_with_an_impossible_size_opens_and_can_be_corrected() {
        let dir = td();
        let root = Utf8PathBuf::from_path_buf(dir.path().join("proj")).unwrap();
        let mut state = new_project(NewProjectOptions {
            dest: root.clone(),
            id: "s".into(),
            title: "S".into(),
            seed: "seed".into(),
            width: 6,
            height: 6,
            preset: None,
        })
        .unwrap();
        assert!(state.feedback.modal.is_none());
        for (width, height, side) in [
            (u32::MAX, u32::MAX, 8),
            (MAX_SECTOR_DIM + 1, 8, 8),
            (0, 0, 8),
            (8, 20, 20),
        ] {
            let size = &mut state.config.generation;
            (size.sector_width, size.sector_height) = (width, height);
            save_project(&mut state).unwrap();
            state = open_project(&root).unwrap();
            let Some(ModalKind::Message(text)) = &state.feedback.modal else {
                panic!("nothing is said about {width} x {height}");
            };
            assert!(text.contains(&format!("{width} × {height}")), "{text}");
            assert_eq!((state.sector.width, state.sector.height), (side, side));
        }
        let size = &mut state.config.generation;
        (size.sector_width, size.sector_height) = (20, 20);
        save_project(&mut state).unwrap();
        state = open_project(&root).unwrap();
        assert!(state.feedback.modal.is_none());
        assert_eq!((state.sector.width, state.sector.height), (20, 20));
    }

    #[test]
    fn open_then_save_creates_files_and_digests() {
        let dir = td();
        let dest = Utf8PathBuf::from_path_buf(dir.path().join("proj")).unwrap();
        let opts = NewProjectOptions {
            dest: dest.clone(),
            id: "s".into(),
            title: "S".into(),
            seed: "seed".into(),
            width: 4,
            height: 4,
            preset: None,
        };
        let mut state = new_project(opts).unwrap();
        save_project(&mut state).unwrap();
        assert!(dest.join("out/sector.json").exists());
        assert!(dest.join("out/manifest.json").exists());
        // Digests now mirror the on-disk files.
        let m = &state.sector.manifest.input_digests;
        assert!(m.contains_key("sectorforge.toml"));
        assert!(m.values().all(|v| v.starts_with("blake3:")));
    }

    #[test]
    fn open_project_surfaces_toml_parse_errors_with_line() {
        let dir = td();
        let proj = Utf8PathBuf::from_path_buf(dir.path().join("bad")).unwrap();
        fs::create_dir_all(proj.as_std_path()).unwrap();
        fs::write(
            proj.join("sectorforge.toml").as_std_path(),
            "[project]\nid = \nbroken\n",
        )
        .unwrap();
        let result = open_project(&proj);
        match result {
            Err(BuilderError::ParseFailed { message, .. }) => {
                assert!(
                    message.contains("line") || message.contains("expected"),
                    "expected line/col info, got: {message}"
                );
            }
            Err(other) => panic!("expected ParseFailed, got {other:?}"),
            Ok(_) => panic!("expected open_project to fail on bad TOML"),
        }
    }

    #[test]
    fn every_outside_change_gets_its_own_question() {
        let dir = td();
        let dest = Utf8PathBuf::from_path_buf(dir.path().join("proj")).unwrap();
        let mut state = new_project(NewProjectOptions {
            dest: dest.clone(),
            id: "s".into(),
            title: "S".into(),
            seed: "seed".into(),
            width: 4,
            height: 4,
            preset: None,
        })
        .unwrap();
        state.dirty = true;
        let changed = ["data/history.toml", "data/worlds/economy.toml"];
        fs::write(dest.join(changed[0]), "[history]\nepoch_start = 7\n").unwrap();
        fs::write(dest.join(changed[1]), "[economy]\nenabled = true\n").unwrap();
        // Saved in another window: another time, the same content.
        let same = dest.join("sectorforge.toml");
        fs::write(
            &same,
            format!("# x\n{}", fs::read_to_string(&same).unwrap()),
        )
        .unwrap();
        // An old baseline makes all three files look changed.
        let old = |file: &&str| (file.to_string(), std::time::UNIX_EPOCH);
        let baseline = changed.iter().chain(&["sectorforge.toml"]);
        let baseline = baseline.map(old).collect();
        state.file_watcher = Some(super::super::file_watcher::FileWatcher::new(dest, baseline));
        std::thread::sleep(std::time::Duration::from_millis(1100)); // one look a second

        for file in changed {
            drain_watcher_events(&mut state);
            drain_watcher_events(&mut state); // an open question is not replaced
            match state.feedback.modal.take() {
                Some(super::super::ModalKind::ConflictResolver { rel_path }) => {
                    assert_eq!(rel_path, file);
                }
                other => panic!("no question about {file}: {other:?}"),
            }
        }
        drain_watcher_events(&mut state);
        assert!(state.feedback.modal.is_none());
    }

    /// A project with the systems Alpha and Beta, open in two windows.
    fn two_windows(root: &Utf8Path) -> [BuilderState; 2] {
        let mut state = BuilderState::new_blank("s", "S", "seed", 4, 4);
        for (q, name) in [(0, "Alpha"), (2, "Beta")] {
            let hex = sectorforge::sector_model::HexCoord { q, r: 0 };
            state.sector.add_system(hex, name).unwrap();
        }
        save_project_as(&mut state, root).unwrap();
        let windows = [(); 2].map(|()| open_project(root).unwrap());
        std::thread::sleep(std::time::Duration::from_millis(50)); // for another file time
        windows
    }

    fn rename(state: &mut BuilderState, system: usize, name: &str) {
        let id = state.sector.systems[system].id.clone();
        state.edit_system(id, |s| s.name = name.into()).unwrap();
    }

    fn names(state: &BuilderState) -> [&str; 2] {
        [0, 1].map(|n| &*state.sector.systems[n].name)
    }

    fn look_at_the_disk(state: &mut BuilderState) {
        std::thread::sleep(std::time::Duration::from_millis(1100)); // one look a second
        drain_watcher_events(state);
    }

    #[test]
    fn a_sector_that_was_saved_elsewhere_is_taken_over() {
        let dir = td();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        let [mut here, mut there] = two_windows(root);
        rename(&mut there, 0, "Theirs");
        let added = crate::builder::BuilderCommand::AddSystem {
            coord: sectorforge::sector_model::HexCoord { q: 1, r: 2 },
            name: "New".into(),
            result_id: None,
        };
        there.run(added).unwrap();
        save_project(&mut there).unwrap();

        look_at_the_disk(&mut here);
        let said = here.feedback.modal.take();
        assert!(matches!(said, Some(ModalKind::Message(_))), "{said:?}");
        assert_eq!(names(&here), ["Theirs", "Beta"]);
        assert_eq!(here.index.systems[&here.sector.systems[2].id], 2);
        assert!(!here.has_unsaved_changes());

        rename(&mut here, 1, "Mine");
        save_project(&mut here).unwrap();
        assert_eq!(names(&open_project(root).unwrap()), ["Theirs", "Mine"]);
    }

    #[test]
    fn a_sector_that_was_saved_elsewhere_is_overwritten_only_after_an_answer() {
        let dir = td();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        let [mut here, mut there] = two_windows(root);
        rename(&mut there, 0, "Theirs");
        save_project(&mut there).unwrap();
        rename(&mut here, 1, "Mine");

        // Before the next look at the disk, and again while the question is open.
        assert!(save_project(&mut here).is_err());
        look_at_the_disk(&mut here);
        let asked = &here.feedback.modal;
        let Some(ModalKind::ConflictResolver { rel_path }) = asked else {
            panic!("no question: {asked:?}");
        };
        assert_eq!(rel_path, "out/sector.json");
        assert!(save_project(&mut here).is_err());
        assert_eq!(names(&here), ["Alpha", "Mine"]);
        assert_eq!(names(&open_project(root).unwrap()), ["Theirs", "Beta"]);

        // Escape keeps what is here.
        let escape = egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let ctx = egui::Context::default();
        for events in [vec![], vec![escape]] {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::Window::new("").show(ctx, |ui| {
                    crate::builder::panels::conflict_resolver::show(ui, &mut here)
                });
            });
        }
        assert!(here.feedback.modal.is_none());
        save_project(&mut here).unwrap();
        assert_eq!(names(&open_project(root).unwrap()), ["Alpha", "Mine"]);

        // "Reload from disk" in the other window.
        rename(&mut there, 0, "Again");
        let text = fs::read_to_string(root.join("out/sector.json")).unwrap();
        reload_catalog(&mut there, "out/sector.json", &text).unwrap();
        there.undo().unwrap();
        assert_eq!(names(&there), ["Alpha", "Mine"]);
    }

    #[test]
    fn an_own_save_or_export_is_no_change_from_outside() {
        let dir = td();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        let [mut state, _] = two_windows(root);
        let export = |state: &mut BuilderState| {
            let mut config = state.config.clone();
            config.outputs.formats = vec![sectorforge::config::OutputFormat::Json];
            let job = crate::builder::export_run::ExportJob {
                sector: state.sector.share(),
                config,
                reports: None,
                only: None,
                dir: root.join("out"),
            };
            state.export.spawn_bundle(&egui::Context::default(), job);
        };
        let finish = |state: &mut BuilderState| {
            while state.export.is_running() {
                std::thread::sleep(std::time::Duration::from_millis(5));
                state.export.pump();
            }
        };

        rename(&mut state, 0, "One");
        save_project(&mut state).unwrap();
        look_at_the_disk(&mut state);
        assert!(state.feedback.modal.is_none());

        // A save right after an export, and one before its end.
        export(&mut state);
        rename(&mut state, 0, "Two");
        finish(&mut state);
        save_project(&mut state).unwrap();
        export(&mut state);
        finish(&mut state);
        rename(&mut state, 0, "Three");
        state.dirty = false; // as if it had been saved before the export wrote its file
        look_at_the_disk(&mut state);
        assert!(state.feedback.modal.is_none(), "{:?}", state.feedback.modal);
        assert!(state.has_unsaved_changes());
        for name in ["Two", "One", "Alpha"] {
            state.undo().unwrap();
            assert_eq!(names(&state), [name, "Beta"]);
        }
    }

    #[test]
    fn a_sector_from_elsewhere_keeps_what_was_set_by_hand() {
        let dir = td();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        let mut there = crate::builder::smoke_test::generated();
        save_project_as(&mut there, root).unwrap();
        let mut here = open_project(root).unwrap();
        here.recompute_economy();

        let system = there.sector.systems[0].id.clone();
        let falsified = sectorforge::economy::TitheStatus::Falsified;
        (there.system_tithe_overrides).insert(system.clone(), falsified);
        there.recompute_economy();
        let deleted = crate::builder::BuilderCommand::EditEvent {
            index: 0,
            before: there.sector.chronicle.events.first().cloned().map(Box::new),
            after: None,
        };
        there.run(deleted).unwrap();
        save_project(&mut there).unwrap();
        let text = fs::read_to_string(root.join("out/sector.json")).unwrap();
        reload_catalog(&mut here, "out/sector.json", &text).unwrap();
        let mut opened = open_project(root).unwrap();
        let world = here.sector.systems[1].worlds[0].id.clone();
        for state in [&mut here, &mut opened] {
            state.remove_world(&world).unwrap();
            state.refresh_for_save();
        }
        // The edit has reached all that it reaches in a project that was just opened.
        let text = |state: &BuilderState| serde_json::to_string(&*state.sector).unwrap();
        assert!(text(&here) == text(&opened));
        let mut economy = here.sector.economy.systems.iter();
        let status = economy
            .find(|s| s.system_id == system)
            .unwrap()
            .tithe_status;
        assert_eq!(status, falsified);
    }

    #[test]
    fn a_broken_sector_file_leaves_the_map_alone() {
        let dir = td();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        let [mut state, _] = two_windows(root);
        let file = root.join("out/sector.json");
        let text = fs::read_to_string(&file).unwrap();
        fs::write(&file, &text[..text.len() / 2]).unwrap();
        look_at_the_disk(&mut state);
        assert_eq!(names(&state), ["Alpha", "Beta"]);
        assert!(state.feedback.last_catalog_error.is_some());

        // The other program was not done yet.
        fs::write(&file, &text).unwrap();
        look_at_the_disk(&mut state);
        assert_eq!(state.feedback.last_catalog_error, None);
        assert!(state.feedback.modal.is_none());
    }

    #[test]
    fn a_save_leaves_files_alone_that_did_not_change() {
        let dir = td();
        let root = Utf8PathBuf::from_path_buf(dir.path().to_path_buf()).unwrap();
        let mut state = BuilderState::new_blank("s", "S", "seed", 4, 4);
        save_project_as(&mut state, &root).unwrap();
        let before = state.file_mtimes.clone();
        assert!(!before.is_empty());
        save_project_as(&mut state, &root).unwrap();
        assert_eq!(state.file_mtimes, before);
    }

    #[test]
    fn a_list_that_the_project_had_not_is_saved() {
        let dir = td();
        let root = Utf8PathBuf::from_path_buf(dir.path().to_path_buf()).unwrap();
        let mut state = BuilderState::new_blank("s", "S", "seed", 4, 4);
        state.data_catalogs.worlds = Some(Default::default());
        let personae = state.data_catalogs.personae.get_or_insert_default();
        personae.max_per_world = 9;
        state.mark_catalog_dirty(|i| &mut i.personae, "data/personae.toml");
        save_project_as(&mut state, &root).unwrap();
        let personae = open_project(&root).unwrap().data_catalogs.personae;
        assert_eq!(personae.unwrap().max_per_world, 9);
    }

    #[test]
    fn a_list_that_was_undone_does_not_stop_the_project_from_opening() {
        let dir = td();
        let root = Utf8PathBuf::from_path_buf(dir.path().to_path_buf()).unwrap();
        let mut state = BuilderState::new_blank("s", "S", "seed", 4, 4);
        state.data_catalogs.worlds = Some(Default::default());
        state.begin_catalog_session();
        let personae = state.data_catalogs.personae.get_or_insert_default();
        personae.max_per_world = 9;
        state.config.inputs.personae = Some("data/personae.toml".into());
        state.note_catalog_edit();
        state.undo().unwrap();
        save_project_as(&mut state, &root).unwrap();
        open_project(&root).unwrap();

        state.redo().unwrap();
        save_project(&mut state).unwrap();
        let personae = open_project(&root).unwrap().data_catalogs.personae;
        assert_eq!(personae.unwrap().max_per_world, 9);
    }

    #[test]
    fn a_save_keeps_the_comments_of_a_file_that_says_the_same() {
        let dir = td();
        let root = Utf8PathBuf::from_path_buf(dir.path().to_path_buf()).unwrap();
        let mut state = BuilderState::new_blank("s", "S", "seed", 4, 4);
        state.config.inputs.relations = Some("relations.toml".into());
        state.data_catalogs.relations = Some(Default::default());
        save_project_as(&mut state, &root).unwrap();
        let mut state = open_project(&root).unwrap();
        let read = |file: &str| fs::read_to_string(root.join(file)).unwrap();
        let files = [
            "sectorforge.toml",
            "data/worlds/worlds.toml",
            "relations.toml",
        ];
        for file in files {
            fs::write(root.join(file), format!("# by hand\n{}", read(file))).unwrap();
        }

        save_project(&mut state).unwrap();
        for file in files {
            assert!(read(file).starts_with("# by hand"), "{file}");
        }

        // What was changed in a panel is written.
        let relations = state.data_catalogs.relations.as_mut().unwrap();
        relations.feed_conflict = !relations.feed_conflict;
        let wanted = format!("feed_conflict = {}", relations.feed_conflict);
        save_project(&mut state).unwrap();
        assert!(read("relations.toml").contains(&wanted));
    }

    #[test]
    fn a_save_never_replaces_a_sector_that_is_not_open() {
        let dir = td();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        let mut state = BuilderState::new_blank("s", "S", "seed", 4, 4);
        save_project_as(&mut state, root).unwrap();
        let file = root.join("other/sector.json");
        fs::create_dir_all(root.join("other")).unwrap();
        fs::write(&file, "theirs").unwrap();
        state.config.outputs.directory = "other".into();
        let why = save_project(&mut state).unwrap_err().to_string();
        assert!(why.contains("other/sector.json"), "{why}");
        assert_eq!(fs::read_to_string(&file).unwrap(), "theirs");

        fs::remove_file(&file).unwrap();
        for _ in 0..2 {
            save_project(&mut state).unwrap();
        }
    }

    /// Otherwise the first edit after that puts the derived figures in their place.
    #[test]
    fn figures_set_by_hand_come_back_with_the_file() {
        use sectorforge::economy::{ResourceVector, StrategicOutput};
        use sectorforge::economy::{StrategicPriority, SupplyRisk, TitheStatus};
        let dir = td();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        let mut made = crate::builder::smoke_test::generated();
        let (system, other) = (&made.sector.systems[0], &made.sector.systems[1]);
        let (id, world) = (system.id.clone(), system.worlds[0].id.clone());
        let other = other.worlds[0].id.clone();
        let vector = ResourceVector {
            foodstuffs: -90.0,
            ..Default::default()
        };
        let output = StrategicOutput {
            food: 77.0,
            ..Default::default()
        };
        made.world_economy_overrides.insert(world.clone(), vector);
        made.world_strategic_overrides.insert(world, output);
        made.system_tithe_overrides
            .insert(id.clone(), TitheStatus::Falsified);
        made.system_supply_overrides
            .insert(id.clone(), SupplyRisk::Collapsing);
        made.system_priority_overrides
            .insert(id, StrategicPriority::CrusadeLevel);
        made.recompute_economy();
        save_project_as(&mut made, root).unwrap();

        let mut opened = open_project(root).unwrap();
        for state in [&mut made, &mut opened] {
            let own = ResourceVector::default();
            state.world_economy_overrides.insert(other.clone(), own);
            state.recompute_economy();
        }
        let json = |s: &BuilderState| serde_json::to_string(&s.sector.economy).unwrap();
        assert!(json(&made).contains("own_priority"));
        assert!(json(&made) == json(&opened));
    }

    /// A saved project with its personae in `p.toml`, and the text of its settings.
    fn with_personae(root: &Utf8Path) -> (BuilderState, String) {
        let mut state = BuilderState::new_blank("s", "S", "seed", 4, 4);
        state.config.inputs.personae = Some("p.toml".into());
        state.data_catalogs.personae = Some(Default::default());
        save_project_as(&mut state, root).unwrap();
        let settings = fs::read_to_string(root.join("sectorforge.toml")).unwrap();
        (open_project(root).unwrap(), settings)
    }

    #[test]
    fn another_file_in_the_settings_is_read_before_a_save_writes_it() {
        let dir = td();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        let (mut state, settings) = with_personae(root);
        let mine = [
            ("other.toml", "max_per_world = 9\n"),
            ("more/worlds.toml", "[features]\npool = [\"Mine\"]\n"),
        ];
        fs::create_dir_all(root.join("more")).unwrap();
        for (file, text) in mine {
            fs::write(root.join(file), text).unwrap();
        }
        let other = settings
            .replace("\"p.toml\"", "\"other.toml\"")
            .replace("\"data/worlds\"", "\"more\"");
        reload_catalog(&mut state, "sectorforge.toml", &other).unwrap();
        save_project(&mut state).unwrap();
        for (file, text) in mine {
            assert_eq!(fs::read_to_string(root.join(file)).unwrap(), text);
        }

        // One that is not there yet gets the list of the panel.
        let new = other.replace("\"other.toml\"", "\"new.toml\"");
        reload_catalog(&mut state, "sectorforge.toml", &new).unwrap();
        assert!(state.has_unsaved_changes());
        save_project(&mut state).unwrap();
        let personae = open_project(root).unwrap().data_catalogs.personae;
        assert_eq!(personae.unwrap().max_per_world, 9);
    }

    #[test]
    fn settings_that_would_not_open_are_not_taken_over() {
        let dir = td();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        let (mut state, settings) = with_personae(root);
        fs::write(root.join("bad.toml"), "max_per_world = \"many\"\n").unwrap();
        for path in ["../mine/p.toml", "/mine/p.toml", "bad.toml"] {
            let settings = settings.replace("\"p.toml\"", &format!("\"{path}\""));
            let why = reload_catalog(&mut state, "sectorforge.toml", &settings).unwrap_err();
            assert!(why.to_string().contains(path), "{why}");
            assert_eq!(state.config.inputs.personae.as_deref(), Some("p.toml"));
        }
    }

    #[test]
    fn settings_do_not_drop_a_list_with_unsaved_changes() {
        let dir = td();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        let (mut state, settings) = with_personae(root);
        let other = settings.replace("\"p.toml\"", "\"other.toml\"");
        assert_eq!(unsaved_list_left_out(&state, &other), None);
        let personae = state.data_catalogs.personae.as_mut().unwrap();
        personae.max_per_world = 9;
        assert_eq!(unsaved_list_left_out(&state, &settings), None);
        let file = unsaved_list_left_out(&state, &other);
        assert_eq!(file.as_deref(), Some("p.toml"));
    }

    #[test]
    fn each_file_of_names_keeps_its_own_lists() {
        let dir = td();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        let mut state = BuilderState::new_blank("s", "S", "seed", 4, 4);
        state.config.inputs.system_names = Some("systems.toml".into());
        state.config.inputs.world_names = Some("worlds.toml".into());
        let files = [
            (
                "systems.toml",
                "# mine\n[system_names]\nprefixes = [\"Acheron\"]\n",
            ),
            (
                "worlds.toml",
                "# mine\n[world_names]\nroots = [\"Saint\"]\n",
            ),
        ];
        for (rel, text) in files {
            fs::write(root.join(rel), text).unwrap();
            reload_catalog(&mut state, rel, text).unwrap();
        }
        save_project_as(&mut state, root).unwrap();
        for (rel, text) in files {
            assert_eq!(fs::read_to_string(root.join(rel)).unwrap(), text);
        }
    }

    #[test]
    fn a_sector_that_began_on_the_empty_map_opens_again() {
        let dir = td();
        let root = Utf8PathBuf::from_path_buf(dir.path().to_path_buf()).unwrap();
        let mut state = BuilderState::new_blank("s", "S", "seed", 4, 4);
        let hex = sectorforge::sector_model::HexCoord { q: 0, r: 0 };
        state.sector.add_system(hex, "Alpha").unwrap();
        state
            .edit_catalogs(|lists| lists.catalogs.personae = Some(Default::default()))
            .unwrap();
        state.revalidate_now(); // it cannot, without a list
        save_project_as(&mut state, &root).unwrap();
        assert_eq!(open_project(&root).unwrap().sector.systems.len(), 1);

        // It can generate worlds from now on.
        assert!(state.data_catalogs.worlds.is_some() && !state.dirty);
        assert!(state.feedback.validation_dirty_since.is_some());
        state.undo().unwrap();
        assert!(state.data_catalogs.worlds.is_some());
    }

    #[test]
    fn undo_after_a_reload_keeps_what_was_reloaded() {
        let mut state = BuilderState::new_blank("s", "S", "seed", 4, 4);
        state.config.inputs.personae = Some("p.toml".into());
        state.begin_catalog_session();
        reload_catalog(&mut state, "p.toml", "max_per_world = 9\n").unwrap();

        state.begin_catalog_session();
        state.data_catalogs.personae.as_mut().unwrap().max_per_world = 3;
        state.note_catalog_edit();
        state.undo().unwrap();

        assert_eq!(state.data_catalogs.personae.unwrap().max_per_world, 9);
    }
}

//! Named save points (U3/U4). A snapshot freezes the sector, the data lists and the
//! changes of SUBSECTORS + the position in the command log so the user can fall back to it.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use sectorforge::ids::SystemId;
use sectorforge::sector_model::GeneratedSector;

use super::data_catalogs::CatalogSnapshot;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub name: String,
    pub sector: GeneratedSector,
    /// Of the project settings: "View on map" replaces it together with the sector.
    pub seed: String,
    pub catalogs: CatalogSnapshot,
    pub subsector_target_systems: u32,
    pub subsector_system_overrides: BTreeMap<SystemId, String>,
    pub subsector_manual: BTreeSet<String>,
    pub subsector_capital_overrides: BTreeMap<String, SystemId>,
    pub subsector_colour_overrides: BTreeMap<String, [u8; 3]>,
    /// `None` once the log no longer holds the steps that led here.
    pub command_log_position: Option<usize>,
}

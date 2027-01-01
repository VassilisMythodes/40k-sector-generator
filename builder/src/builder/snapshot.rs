//! Named save points (U3/U4). A snapshot freezes the sector and the data lists +
//! the position in the command log so the user can fall back to it.

use serde::{Deserialize, Serialize};

use sectorforge::sector_model::GeneratedSector;

use super::data_catalogs::CatalogSnapshot;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub name: String,
    pub sector: GeneratedSector,
    pub catalogs: CatalogSnapshot,
    /// `None` once the log no longer holds the steps that led here.
    pub command_log_position: Option<usize>,
}

use camino::Utf8PathBuf;
use serde::{Deserialize, Serialize};

use crate::system_view::SystemSelection;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PendingExport {
    SectorPng,
    SectorSvg,
    AllSystemPngs,
    SystemPng(sectorforge::ids::SystemId),
    /// §11 NEW.md: self-contained interactive HTML map.
    SectorHtml,
    /// The sector, its reports and the folder with its world data.
    Bundle {
        data_dir: Option<Utf8PathBuf>,
    },
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ExportJobResult(pub String);

impl ExportJobResult {
    pub fn into_status(self) -> String {
        self.0
    }
}

impl sectorforge_gui_core::jobs::FromJobPanic for ExportJobResult {
    fn from_job_panic(message: String) -> Option<Self> {
        let status = sectorforge_gui_core::jobs::stopped("The export", &message);
        Some(Self(status))
    }
}

#[derive(Debug, Clone)]
pub enum View {
    Sector,
    System {
        system_id: sectorforge::ids::SystemId,
        selection: SystemSelection,
    },
    Edit,
    Data,
    Planner,
    Dashboard,
    Factions,
    Relations,
    Regions,
    Trade,
    History,
    Segmentum,
}

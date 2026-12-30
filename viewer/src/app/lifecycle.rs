use std::sync::Arc;

use camino::{Utf8Path, Utf8PathBuf};

use sectorforge::fs;
use sectorforge::sector_model::GeneratedSector;
use sectorforge::subsectors::{build_subsectors, SubsectorConfig};
use sectorforge_gui_core::dialogs;

use super::App;
use crate::data_editor::DataEditor;

impl App {
    /// TF-E-2: build the display subsectors for a sector, surfacing any
    /// [`SubsectorBuildError`](sectorforge::subsectors::SubsectorBuildError) as a
    /// status string instead of silently collapsing to an empty `Vec` (the old
    /// `.unwrap_or_default()` swallow). Mirrors the builder's `last_subsector_error`
    /// slot; the viewer routes it through the shared sticky `export_status` line.
    ///
    /// Robustness (#25): a structurally-valid-but-inconsistent `sector.json`
    /// (e.g. a seed system id missing from the system index) can trip an engine
    /// `expect` *inside* `build_subsectors` — a panic the `Result` doesn't cover
    /// — which would otherwise abort the whole GUI on ingestion. We wrap the call
    /// in `catch_unwind` and turn a panic into the same `Option<String>` error
    /// channel, so a bad load becomes a surfaced status line. The
    /// `build_subsectors` signature is left untouched to avoid cross-crate ripple
    /// (`src/export`). Under release `panic = "abort"` `catch_unwind` is a no-op;
    /// the `gui-core` panic-hook crash note (#4) is the fallback there.
    pub(super) fn build_display_subsectors(
        sector: &GeneratedSector,
    ) -> (Vec<sectorforge::subsectors::Subsector>, Option<String>) {
        let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            build_subsectors(sector, SubsectorConfig::default())
        }));
        match built {
            Ok(Ok(subs)) => (subs, None),
            Ok(Err(e)) => (Vec::new(), Some(format!("subsectors: {e}"))),
            Err(payload) => (
                Vec::new(),
                Some(format!(
                    "subsectors panicked: {}",
                    panic_msg(payload.as_ref())
                )),
            ),
        }
    }

    /// Opens another sector and drops what belongs to the one before it.
    pub(super) fn set_loaded_sector(
        &mut self,
        sector: GeneratedSector,
        source_path: Option<String>,
    ) {
        self.export_status.clear();
        self.history_snapshots.clear();

        // The project of a sector in an "out/" folder
        let folder = source_path.as_deref().map(Utf8Path::new);
        let out = folder.and_then(Utf8Path::parent);
        let project = out.filter(|dir| dir.file_name() == Some("out"));
        self.project_dir = project.and_then(Utf8Path::parent).map(Into::into);
        self.data_editor = DataEditor::default();
        if let Some(dir) = &self.project_dir {
            if let Err(e) = self.data_editor.load_from_project(dir) {
                self.data_editor.status = format!("data load failed: {e}");
            }
        }

        self.replace_sector(sector, source_path);
    }

    /// Shows `sector` in place of the open one.
    pub(super) fn replace_sector(&mut self, sector: GeneratedSector, source_path: Option<String>) {
        let (subs, sub_err) = Self::build_display_subsectors(&sector);
        self.subsectors = subs;
        if let Some(e) = sub_err {
            self.export_status = e;
        }
        self.sector_map_cache = Some(crate::sector_view::SectorMapCache::new(
            &sector,
            &self.subsectors,
        ));
        self.sector = Some(Arc::new(sector.clone()));
        self.sector_selected = None;
        self.sector_selected_route = None;
        self.sector_selected_subsector = None;
        self.editor.tool = crate::editor::state::SectorEditTool::Select;
        self.pending_route_start = None;
        self.history_selected_event = None;
        self.planner.clear();
        self.dashboard.invalidate();
        self.heatmap_cache.invalidate();
        self.sector_overview_cache.invalidate();

        // Always set the sector in the editor and clear dirty flag when explicitly loading
        self.editor.set_sector(sector, source_path);
        self.editor.dirty = false;
        // `self.sector` was seeded directly above; mark the bridge in sync so it
        // doesn't redundantly re-derive the snapshot we just built.
        self.synced_revision = self.editor.revision;

        self.zoom_to_fit();
    }

    pub(super) fn revert_to_snapshot(&mut self, index: usize) {
        let (_, sector) = self.history_snapshots[index].clone();
        self.replace_sector(sector, self.editor.loaded_from.clone());
        self.editor.mark_dirty();
    }

    /// Shows the whole map as soon as it is drawn, because only then its area is known.
    pub(super) fn zoom_to_fit(&mut self) {
        self.fitted_area = Some(egui::Vec2::ZERO);
    }

    pub(super) fn save_sector_to_source(&mut self) {
        if let Some(path) = self.editor.loaded_from.clone() {
            self.write_sector_to_path(Utf8Path::new(&path));
        } else {
            self.save_sector_as();
        }
    }

    pub(super) fn save_sector_as(&mut self) {
        if self.editor.sector.is_none() {
            self.export_status = "no sector to save".into();
            return;
        }
        let (dir, filter) = (self.sector_dir(), ("Sector JSON", "json"));
        let title = "Save sector.json";
        if let Some(path) = dialogs::save_file(title, filter, "sector.json", dir.as_deref()) {
            self.write_sector_to_path(&path);
        }
    }

    pub(super) fn load_project_path(&mut self, path: Utf8PathBuf) {
        // Try load project input
        match sectorforge::input::load_project(&path) {
            Ok(input) => {
                // Check if sector.json exists
                let sector_path = path.join("out").join("sector.json");
                if fs::exists(&sector_path) {
                    match sectorforge::load_sector_json(&sector_path) {
                        Ok(sector) => {
                            self.set_loaded_sector(sector, Some(sector_path.to_string()));
                        }
                        Err(e) => {
                            self.export_status = format!("project load failed: {e}");
                        }
                    }
                } else {
                    // Try to generate it
                    match sectorforge::generate_sector(input) {
                        Ok(sector) => {
                            self.set_loaded_sector(sector, Some(sector_path.to_string()));
                            self.write_sector_to_path(&sector_path);
                        }
                        Err(e) => {
                            self.export_status = format!("generation failed: {e}");
                        }
                    }
                }
            }
            Err(e) => {
                self.export_status = format!("failed to load project config: {e}");
            }
        }
    }

    /// Testable core of the viewer save path (G6): refresh derived manifest
    /// counts (covers editor-panel edits that mutated the sector without going
    /// through `mark_live_sector_dirty`) then pretty-print. Encode-only — the
    /// caller owns mkdir + `fs::write`.
    pub(super) fn sector_to_json_bytes(
        sector: &mut GeneratedSector,
    ) -> Result<String, serde_json::Error> {
        Self::refresh_live_manifest_counts(sector);
        serde_json::to_string_pretty(sector)
    }

    pub(super) fn write_sector_to_path(&mut self, path: &Utf8Path) {
        // Serialize the single source of truth (F-S1).
        let Some(sector) = self.editor.sector.as_mut() else {
            self.export_status = "save failed: no sector to save".into();
            return;
        };
        let text = match Self::sector_to_json_bytes(sector) {
            Ok(text) => text,
            Err(e) => {
                self.export_status = format!("save failed: encode: {e}");
                return;
            }
        };
        if let Some(parent) = path.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                self.export_status = format!("save failed: mkdir {parent}: {e}");
                return;
            }
        }
        match fs::write(path, text) {
            Ok(()) => {
                self.editor.dirty = false;
                self.editor.loaded_from = Some(path.to_string());
                self.export_status = format!("saved {path}");
                self.update_segmentum_child();
            }
            Err(e) => {
                self.export_status = format!("save failed: write {path}: {e}");
            }
        }
    }
}

/// Best-effort message from a `catch_unwind` payload (#25). Panic payloads are
/// almost always `&str` or `String`; anything else degrades to a placeholder.
fn panic_msg(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "<non-string panic payload>".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::panic_msg;

    // G6: the viewer save path's testable core. Encode refreshes manifest
    // counts then pretty-prints; assert it round-trips through serde and that
    // re-encoding the decoded value is byte-identical.
    #[test]
    fn sector_to_json_bytes_round_trips_through_serde() {
        use sectorforge::ids::system_id;
        use sectorforge::sector_model::{
            empty_sector, empty_system, empty_world, GeneratedSector, HexCoord, SystemKind,
        };

        let mut sector = empty_sector("rt", "RoundTrip", "seed-1", 8, 8);
        let mut sys = empty_system(
            system_id(1),
            1,
            "S1".into(),
            HexCoord { q: 0, r: 0 },
            SystemKind::Star,
            None,
        );
        sys.worlds.push(empty_world(0, 0, "W1".into()));
        sector.systems.push(sys);

        let json = crate::app::App::sector_to_json_bytes(&mut sector).expect("encode");
        // refresh_live_manifest_counts ran: manifest reflects the pushed data.
        assert_eq!(sector.manifest.system_count, 1);
        assert_eq!(sector.manifest.world_count, 1);

        let back: GeneratedSector = serde_json::from_str(&json).expect("decode round-trip");
        assert_eq!(&*back.id, "rt");
        assert_eq!(back.width, 8);
        assert_eq!(back.height, 8);
        assert_eq!(back.systems.len(), 1);
        assert_eq!(back.manifest.system_count, 1);
        assert_eq!(back.manifest.world_count, 1);

        // GeneratedSector has no PartialEq; compare via a byte-identical re-encode.
        let mut back2 = back;
        assert_eq!(
            crate::app::App::sector_to_json_bytes(&mut back2).unwrap(),
            json
        );
    }

    // #25: `build_display_subsectors` wraps the engine call in `catch_unwind`,
    // so an inconsistent loaded sector surfaces as the `Option<String>` error
    // instead of aborting the GUI. A valid sector yields no error (the wrapper
    // is transparent on the happy path).
    #[test]
    fn build_display_subsectors_ok_on_valid_sector() {
        use sectorforge::ids::system_id;
        use sectorforge::sector_model::{empty_sector, empty_system, HexCoord, SystemKind};

        let mut sector = empty_sector("t", "T", "seed-1", 8, 8);
        sector.systems.push(empty_system(
            system_id(1),
            1,
            "S1".into(),
            HexCoord { q: 1, r: 1 },
            SystemKind::Star,
            None,
        ));
        let (_subs, err) = crate::app::App::build_display_subsectors(&sector);
        assert!(err.is_none(), "valid sector should not surface an error");
    }

    // The panic-message extractor used to populate that error string handles the
    // common payload shapes a caught engine `expect` produces.
    #[test]
    fn panic_msg_extracts_str_string_and_falls_back() {
        let s: Box<dyn std::any::Any + Send> = Box::new("missing sys");
        assert_eq!(panic_msg(s.as_ref()), "missing sys");
        let owned: Box<dyn std::any::Any + Send> = Box::new(String::from("boom"));
        assert_eq!(panic_msg(owned.as_ref()), "boom");
        let other: Box<dyn std::any::Any + Send> = Box::new(7u8);
        assert_eq!(panic_msg(other.as_ref()), "<non-string panic payload>");
    }
}

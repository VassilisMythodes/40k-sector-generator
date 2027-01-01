//! Subsector + lookup cache of the MAP and SUBSECTORS tabs (§S2 / §SUB1).
//!
//! Rebuilds the [`MapViewCache`] (subsector clustering + hex → system lookup +
//! region tints) after the sector changed. Pure — no UI side effects.

use std::sync::Arc;

use sectorforge::subsectors::SubsectorConfig;
use sectorforge_gui_core::sector_view::SectorMapCache;

use crate::builder::state::{ControlOverlay, MapViewCache};
use crate::builder::BuilderState;

/// Rebuilds the [`MapViewCache`] if the sector is not the one it was made from.
pub(in crate::builder::panels) fn refresh_map_cache(state: &mut BuilderState) {
    let sector = Arc::downgrade(&state.sector.share());
    if state
        .map_view
        .cache
        .as_ref()
        .is_some_and(|c| c.sector.ptr_eq(&sector))
    {
        return;
    }
    // #25: `catch_build_subsectors` also catches an engine panic from a
    // structurally-valid-but-inconsistent loaded sector (an `expect` inside
    // `build_subsectors` the `Result` doesn't cover), surfacing it as the same
    // `last_subsector_error` string instead of aborting the builder. Under
    // release `panic = "abort"` the catch is a no-op; the gui-core panic-hook
    // crash note (#4) is the fallback there.
    let mut subsectors = match crate::builder::panels::subsectors::catch_build_subsectors(
        &state.sector,
        SubsectorConfig {
            target_systems_per_subsector: state.subsector_target_systems.max(1),
        },
    ) {
        Ok(v) => {
            state.feedback.last_subsector_error = None;
            v
        }
        Err(e) => {
            state.feedback.last_subsector_error = Some(e);
            Vec::new()
        }
    };
    crate::builder::panels::subsectors::apply_subsector_overrides(&mut subsectors, state);
    let lookup = SectorMapCache::new(&state.sector, &subsectors);
    state.map_view.cache = Some(MapViewCache {
        sector,
        subsectors,
        lookup,
        tint: (ControlOverlay::None, None),
    });
}

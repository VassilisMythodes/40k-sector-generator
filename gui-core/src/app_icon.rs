//! Shared application window icon for sectorforge GUI binaries.

use std::sync::Arc;

use egui::IconData;

const ICON_PNG: &[u8] = include_bytes!("../assets/app_icon.png");

/// Decode the bundled app icon into an [`IconData`] suitable for
/// `egui::ViewportBuilder::with_icon`. Returns `None` if decoding fails.
pub fn load_app_icon() -> Option<Arc<IconData>> {
    let img = image::load_from_memory(ICON_PNG).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(Arc::new(IconData {
        rgba: img.into_raw(),
        width,
        height,
    }))
}

use super::*;
use crate::export::render_core::test_fixtures::sample_sector;
use crate::sector_model::*;

#[test]
fn renders_without_panicking() {
    let s = sample_sector();
    let img = render(&s, 1, None, RenderOptions::default());
    assert!(img.width() > 0);
    assert!(img.height() > 0);
}

#[test]
fn scaled_render_is_larger() {
    let s = sample_sector();
    let small = render(&s, 1, None, RenderOptions::default());
    let big = render(&s, 4, None, RenderOptions::default());
    assert!(big.width() >= small.width() * 3);
    assert!(big.height() >= small.height() * 3);
}

#[test]
fn a_png_has_the_same_pixels_and_is_much_smaller() {
    let img = render(&sample_sector(), 2, None, RenderOptions::default());
    let png = encode_png_bytes(&img).unwrap();
    assert!(png.len() * 10 < img.as_raw().len(), "{}", png.len());
    assert_eq!(image::load_from_memory(&png).unwrap().into_rgba8(), img);
}

#[test]
fn a_picture_larger_than_the_memory_is_an_error() {
    let sector = empty_sector("a", "a", "a", 1 << 20, 1 << 20);
    let error = write_sector_png_to_with(&sector, "a.png".into(), 8, None, Default::default());
    assert!(error.unwrap_err().to_string().contains("memory"));
}

#[test]
fn glyph_returns_blank_for_space() {
    assert_eq!(primitives::glyph(' '), [0; 7]);
}

// GAP 143: an EMPTY sector (no systems/routes/factions) must still rasterise to
// a non-degenerate image (the legend + empty hex grid force width/height > 0)
// and encode to non-empty PNG bytes. The SVG twin must likewise produce a
// well-formed document. `render` is private but reachable here via `super::*`.
#[test]
fn empty_sector_renders_bitmap_and_svg() {
    let s = GeneratedSector {
        width: 4,
        height: 4,
        ..Default::default()
    };

    // Bitmap path (private `render`, in scope via `super::*`).
    let img = render(&s, 1, None, RenderOptions::default());
    assert!(img.width() > 0, "empty-sector image width should be > 0");
    assert!(img.height() > 0, "empty-sector image height should be > 0");

    let png = encode_png_bytes(&img).unwrap();
    assert!(!png.is_empty(), "encoded PNG should be non-empty");

    // SVG twin (lives in the sibling `svg_export` module).
    let svg = crate::svg_export::render_sector_svg(&s, None, &RenderOptions::default());
    assert!(svg.starts_with("<?xml"));
    assert!(svg.contains("<svg"));
    assert!(svg.trim_end().ends_with("</svg>"));
}

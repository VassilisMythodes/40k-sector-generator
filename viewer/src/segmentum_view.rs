//! Segmentum overview widgets and on-disk bundle loading.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use camino::{Utf8Path, Utf8PathBuf};
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};

use sectorforge::errors::SectorError;
use sectorforge::sector_model::GeneratedSector;
use sectorforge::segmentum::{BorderOrientation, InterSectorLink, Segmentum, SegmentumChild};

use super::palette::{self, stability_color};

#[derive(Debug, Clone)]
pub struct SegmentumBundle {
    pub source_path: Utf8PathBuf,
    pub root_dir: Utf8PathBuf,
    pub segmentum: Segmentum,
    pub children: Vec<LoadedSegmentumChild>,
    by_id: BTreeMap<String, usize>,
}

#[derive(Debug, Clone)]
pub struct LoadedSegmentumChild {
    pub id: String,
    pub sector_path: Utf8PathBuf,
    pub sector: GeneratedSector,
}

#[derive(Debug, Clone)]
pub(crate) enum SegmentumAction {
    OpenChild(String),
    OpenSystem {
        child_id: String,
        system_id: sectorforge::ids::SystemId,
    },
}

pub fn load_segmentum_bundle(path: &Utf8Path) -> Result<SegmentumBundle, SectorError> {
    let segmentum = sectorforge::load_segmentum_json(path)?;
    let root_dir = path
        .parent()
        .unwrap_or_else(|| Utf8Path::new("."))
        .to_path_buf();
    let mut children = Vec::with_capacity(segmentum.children.len());
    let mut by_id = BTreeMap::new();

    for meta in &segmentum.children {
        let sector_path = root_dir.join("children").join(&meta.id).join("sector.json");
        let sector = sectorforge::load_sector_json(&sector_path)?;

        by_id.insert(meta.id.clone(), children.len());
        children.push(LoadedSegmentumChild {
            id: meta.id.clone(),
            sector_path,
            sector,
        });
    }

    let mut bundle = SegmentumBundle {
        source_path: path.to_path_buf(),
        root_dir,
        segmentum,
        children,
        by_id,
    };
    bundle.count();
    Ok(bundle)
}

impl SegmentumBundle {
    /// Takes over a child that was saved as `path`.
    pub(crate) fn child_saved(&mut self, path: &Utf8Path, sector: &GeneratedSector) {
        if let Some(child) = self.children.iter_mut().find(|c| c.sector_path == path) {
            child.sector = sector.clone();
            self.count();
        }
    }

    /// What the children say about themselves, which can change after the segmentum was composed.
    fn count(&mut self) {
        let total = &mut self.segmentum.manifest;
        (total.system_count, total.world_count, total.route_count) = (0, 0, 0);
        for (child, loaded) in self.segmentum.children.iter_mut().zip(&self.children) {
            child.sector_id = loaded.sector.id.to_string();
            child.seed = loaded.sector.seed.to_string();
            (child.width, child.height) = (loaded.sector.width, loaded.sector.height);
            child.system_count = loaded.sector.systems.len();
            child.world_count = loaded.sector.all_worlds().count();
            child.route_count = loaded.sector.routes.len();
            total.system_count += child.system_count;
            total.world_count += child.world_count;
            total.route_count += child.route_count;
        }
    }

    pub(crate) fn child(&self, id: &str) -> Option<&LoadedSegmentumChild> {
        self.by_id.get(id).and_then(|&idx| self.children.get(idx))
    }

    pub(crate) fn child_meta(&self, id: &str) -> Option<&SegmentumChild> {
        self.segmentum.children.iter().find(|c| c.id == id)
    }

    pub(crate) fn child_at(&self, column: u32, row: u32) -> Option<&SegmentumChild> {
        self.segmentum
            .children
            .iter()
            .find(|c| c.column == column && c.row == row)
    }

    pub(crate) fn system_name(&self, child_id: &str, system_id: &str) -> String {
        self.child(child_id)
            .and_then(|c| {
                c.sector
                    .systems
                    .iter()
                    .find(|s| s.id == system_id)
                    .map(|s| s.name.to_string())
            })
            .unwrap_or_else(|| system_id.to_string())
    }

    pub(crate) fn link(&self, id: &str) -> Option<&InterSectorLink> {
        self.segmentum
            .inter_sector_links
            .iter()
            .find(|l| l.id == id)
    }

    pub(crate) fn link_count_for_child(&self, id: &str) -> usize {
        self.segmentum
            .inter_sector_links
            .iter()
            .filter(|l| l.from_child_id == id || l.to_child_id == id)
            .count()
    }
}

pub(crate) fn show_overview(
    ui: &mut Ui,
    bundle: &SegmentumBundle,
    active_child_id: Option<&str>,
    selected_link: &mut Option<Arc<str>>,
    mode: sectorforge::sector_model::RouteViewMode,
) -> Option<SegmentumAction> {
    let mut action = None;
    header(ui, bundle);
    ui.add_space(10.0);
    action = action.or_else(|| super_map(ui, bundle, active_child_id, selected_link, mode));
    ui.add_space(12.0);
    action = action.or_else(|| super_grid(ui, bundle, active_child_id));
    ui.add_space(12.0);
    action = action.or_else(|| child_table(ui, bundle, active_child_id));
    ui.add_space(12.0);
    action = action.or_else(|| link_table(ui, bundle, selected_link, mode));
    action
}

pub(crate) fn show_side_panel(
    ui: &mut Ui,
    bundle: &SegmentumBundle,
    active_child_id: Option<&str>,
    selected_link: &mut Option<Arc<str>>,
    mode: sectorforge::sector_model::RouteViewMode,
) -> Option<SegmentumAction> {
    let mut action = None;
    ui.label(
        RichText::new("SEGMENTUM")
            .color(palette::chrome_text())
            .strong(),
    );
    ui.label(RichText::new(&bundle.segmentum.title).color(palette::chrome_text_dim()));
    ui.add_space(8.0);

    if let Some(link_id) = selected_link.as_deref() {
        if let Some(link) = bundle.link(link_id) {
            ui.separator();
            action = action.or_else(|| link_detail(ui, bundle, link, mode));
            ui.add_space(8.0);
            if ui.button(RichText::new("CLEAR LINK")).clicked() {
                *selected_link = None;
            }
            return action;
        }
        *selected_link = None;
    }

    if let Some(id) = active_child_id {
        if let Some(meta) = bundle.child_meta(id) {
            ui.separator();
            child_detail(ui, bundle, meta);
            ui.add_space(8.0);
            if ui.button(RichText::new("OPEN ACTIVE MAP")).clicked() {
                action = Some(SegmentumAction::OpenChild(id.to_string()));
            }
        }
    }

    ui.separator();
    ui.label(
        RichText::new("FILES")
            .color(palette::chrome_text())
            .strong(),
    );
    crate::ui_kit::kv(ui, "SEGMENTUM", bundle.source_path.as_str());
    crate::ui_kit::kv(ui, "ROOT", bundle.root_dir.as_str());
    action
}

fn header(ui: &mut Ui, bundle: &SegmentumBundle) {
    let seg = &bundle.segmentum;
    ui.label(
        RichText::new(format!("{} — {}", seg.id, seg.title))
            .color(palette::chrome_text())
            .strong(),
    );
    ui.label(
        RichText::new(format!(
            "{}x{} grid  ·  {} children  ·  {} inter-sector links",
            seg.columns,
            seg.rows,
            seg.children.len(),
            seg.inter_sector_links.len()
        ))
        .color(palette::chrome_text_dim()),
    );
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(18.0, 4.0);
        stat(ui, "systems", bundle.segmentum.manifest.system_count);
        stat(ui, "worlds", bundle.segmentum.manifest.world_count);
        stat(ui, "routes", bundle.segmentum.manifest.route_count);
        stat(
            ui,
            "stitches",
            bundle.segmentum.manifest.inter_sector_link_count,
        );
    });
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        chip(
            ui,
            &format!("seed {}", seg.stitch_seed),
            palette::chrome_panel(),
        );
        chip(
            ui,
            &format!("factions {}", seg.faction_mode),
            palette::chrome_panel(),
        );
        chip(
            ui,
            &format!("{} {}", seg.generator_name, seg.generator_version),
            palette::chrome_panel(),
        );
    });
}

fn super_map(
    ui: &mut Ui,
    bundle: &SegmentumBundle,
    active_child_id: Option<&str>,
    selected_link: &mut Option<Arc<str>>,
    mode: sectorforge::sector_model::RouteViewMode,
) -> Option<SegmentumAction> {
    ui.label(
        RichText::new("SUPER-MAP")
            .color(palette::chrome_text())
            .strong(),
    );
    ui.add_space(4.0);

    let cell_w = 270.0;
    let cell_h = 220.0;
    let gap = 46.0;
    let cols = bundle.segmentum.columns.max(1) as f32;
    let rows = bundle.segmentum.rows.max(1) as f32;
    let total = Vec2::new(
        cols * cell_w + (cols - 1.0) * gap,
        rows * cell_h + (rows - 1.0) * gap,
    );
    let (rect, response) = ui.allocate_exact_size(total, Sense::click());
    palette::paint_rect_filled(ui, rect, rect, 0.0, palette::BG);

    let mut child_rects: BTreeMap<String, Rect> = BTreeMap::new();
    let mut centers: HashMap<(String, sectorforge::ids::SystemId), Pos2> = HashMap::new();

    for meta in &bundle.segmentum.children {
        let min = Pos2::new(
            rect.left() + meta.column as f32 * (cell_w + gap),
            rect.top() + meta.row as f32 * (cell_h + gap),
        );
        let child_rect = Rect::from_min_size(min, Vec2::new(cell_w, cell_h));
        child_rects.insert(meta.id.clone(), child_rect);

        let active = active_child_id == Some(meta.id.as_str());
        palette::paint_rect_filled(
            ui,
            rect,
            child_rect,
            2.0,
            if active {
                // Segmentum browser: active-tile highlight fill, not a status color (AREA_F F5).
                Color32::from_rgb(40, 36, 52)
            } else {
                palette::PANEL_BG
            },
        );
        palette::paint_rect_stroke(
            ui,
            rect,
            child_rect.shrink(0.5), // the line needs room inside the picture
            2.0,
            Stroke::new(
                if active { 2.0 } else { 1.0 },
                if active {
                    palette::SELECTION
                } else {
                    palette::HEX_OUTLINE
                },
            ),
        );
        palette::paint_text(
            ui,
            rect,
            child_rect.left_top() + Vec2::new(10.0, 8.0),
            Align2::LEFT_TOP,
            meta.id.to_uppercase(),
            FontId::monospace(13.0),
            palette::TEXT,
        );
        palette::paint_text(
            ui,
            rect,
            child_rect.left_top() + Vec2::new(10.0, 24.0),
            Align2::LEFT_TOP,
            format!("{} sys / {} routes", meta.system_count, meta.route_count),
            FontId::monospace(10.0),
            palette::TEXT_DIM,
        );

        let plot = child_rect.shrink2(Vec2::new(14.0, 12.0));
        let plot = Rect::from_min_max(plot.min + Vec2::new(0.0, 28.0), plot.max);
        if let Some(loaded) = bundle.child(&meta.id) {
            for sys in &loaded.sector.systems {
                let p = scaled_system_pos(meta, sys.coord.q, sys.coord.r, plot);
                centers.insert((meta.id.clone(), sys.id.clone()), p);
            }
            for route in &loaded.sector.routes {
                let a = centers.get(&(meta.id.clone(), route.from_system_id.clone()));
                let b = centers.get(&(meta.id.clone(), route.to_system_id.clone()));
                if let (Some(&a), Some(&b)) = (a, b) {
                    palette::draw_route_line_clipped(
                        ui,
                        rect,
                        a,
                        b,
                        1.0,
                        stability_color(route.stability).linear_multiply(0.55),
                        route.route_type.pattern(mode),
                    );
                }
            }
            for sys in &loaded.sector.systems {
                if let Some(&p) = centers.get(&(meta.id.clone(), sys.id.clone())) {
                    let fill = if let Some(star) = &sys.star {
                        palette::star_color(&star.colour_code)
                    } else {
                        // Data-viz: starless-system fallback dot, not a status color (AREA_F F5).
                        Color32::from_rgb(140, 140, 150)
                    };
                    palette::paint_circle_filled(ui, rect, p, 3.2, fill);
                    palette::paint_circle_stroke(
                        ui,
                        rect,
                        p,
                        3.2,
                        Stroke::new(0.8, Color32::BLACK),
                    );
                }
            }
        }
    }

    let mut labels: Vec<Rect> = Vec::new();
    for link in &bundle.segmentum.inter_sector_links {
        let a = centers.get(&(link.from_child_id.clone(), link.from_system_id.clone()));
        let b = centers.get(&(link.to_child_id.clone(), link.to_system_id.clone()));
        let (Some(&a), Some(&b)) = (a, b) else {
            continue;
        };
        let selected = selected_link.as_deref() == Some(link.id.as_str());
        let color = if selected {
            palette::PATH_HIGHLIGHT
        } else {
            stability_color(link.stability)
        };
        palette::draw_route_line_clipped(
            ui,
            rect,
            a,
            b,
            if selected { 3.2 } else { 1.8 },
            color,
            link.route_type.pattern_for_key(
                &format!(
                    "{}:{}:{}",
                    bundle.segmentum.stitch_seed, link.id, link.distance_units
                ),
                mode,
            ),
        );
        let font = FontId::monospace(9.5);
        let size = ui.fonts(|f| {
            f.layout_no_wrap(link.id.clone(), font.clone(), color)
                .size()
        });
        let place = label_place(a, b, size, &labels);
        labels.push(place);
        palette::paint_text(
            ui,
            rect,
            place.center(),
            Align2::CENTER_CENTER,
            &link.id,
            font,
            if selected {
                palette::TEXT
            } else {
                palette::TEXT_DIM
            },
        );
    }

    if response.clicked() {
        if let Some(pos) = response.interact_pointer_pos() {
            if let Some((child_id, system_id)) = centers.iter().find_map(|((child, sys), p)| {
                (p.distance(pos) <= 7.0).then(|| (child.clone(), sys.clone()))
            }) {
                return Some(SegmentumAction::OpenSystem {
                    child_id,
                    system_id,
                });
            }
            for (child_id, child_rect) in child_rects {
                if child_rect.contains(pos) {
                    return Some(SegmentumAction::OpenChild(child_id));
                }
            }
        }
    }

    None
}

/// The place for the label of the line from `a` to `b`: its middle, or where no other label is.
fn label_place(a: Pos2, b: Pos2, size: Vec2, others: &[Rect]) -> Rect {
    let places = [0.5, 0.35, 0.65, 0.2, 0.8].map(|t| Rect::from_center_size(a.lerp(b, t), size));
    let free = |place: &&Rect| !others.iter().any(|other| other.intersects(**place));
    *places.iter().find(free).unwrap_or(&places[0])
}

fn scaled_system_pos(meta: &SegmentumChild, q: i32, r: i32, plot: Rect) -> Pos2 {
    let w = (meta.width.saturating_sub(1)).max(1) as f32;
    let h = (meta.height.saturating_sub(1)).max(1) as f32;
    let x = plot.left() + (q.max(0) as f32 / w).clamp(0.0, 1.0) * plot.width();
    let y = plot.top() + (r.max(0) as f32 / h).clamp(0.0, 1.0) * plot.height();
    Pos2::new(x, y)
}

fn super_grid(
    ui: &mut Ui,
    bundle: &SegmentumBundle,
    active_child_id: Option<&str>,
) -> Option<SegmentumAction> {
    let mut action = None;
    ui.label(
        RichText::new("SUPER-GRID")
            .color(palette::chrome_text())
            .strong(),
    );
    ui.add_space(4.0);
    egui::Grid::new("segmentum_super_grid")
        .spacing([8.0, 8.0])
        .show(ui, |ui| {
            for row in 0..bundle.segmentum.rows {
                for col in 0..bundle.segmentum.columns {
                    if let Some(child) = bundle.child_at(col, row) {
                        let active = active_child_id == Some(child.id.as_str());
                        let frame = egui::Frame::none()
                            .fill(palette::chrome_panel())
                            .stroke(if active {
                                Stroke::new(2.0, on_page(ui, palette::SELECTION))
                            } else {
                                Stroke::new(1.0, palette::HEX_OUTLINE)
                            })
                            .inner_margin(8.0);
                        frame.show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_min_size(egui::vec2(220.0, 128.0));
                                ui.label(
                                    RichText::new(child.id.to_uppercase())
                                        .color(palette::chrome_text())
                                        .strong(),
                                );
                                ui.label(
                                    RichText::new(&child.title).color(palette::chrome_text_dim()),
                                );
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!(
                                        "slot ({}, {})  {}x{}",
                                        child.column, child.row, child.width, child.height
                                    ))
                                    .color(palette::chrome_text_dim()),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{} sys  {} worlds  {} routes",
                                        child.system_count, child.world_count, child.route_count
                                    ))
                                    .color(palette::chrome_text_dim()),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{} stitch links",
                                        bundle.link_count_for_child(&child.id)
                                    ))
                                    .color(palette::chrome_text_dim()),
                                );
                                ui.add_space(4.0);
                                if ui.button(RichText::new("OPEN MAP")).clicked() {
                                    action = Some(SegmentumAction::OpenChild(child.id.clone()));
                                }
                            });
                        });
                    } else {
                        egui::Frame::none()
                            .stroke(Stroke::new(1.0, palette::HEX_OUTLINE))
                            .inner_margin(8.0)
                            .show(ui, |ui| {
                                ui.set_min_size(egui::vec2(220.0, 128.0));
                                ui.label(
                                    RichText::new(format!("EMPTY ({}, {})", col, row))
                                        .color(palette::chrome_text_dim()),
                                );
                            });
                    }
                }
                ui.end_row();
            }
        });
    action
}

/// `color` of the map as it can be read here, also in a striped table.
fn on_page(ui: &Ui, color: Color32) -> Color32 {
    let stripe = ui.visuals().faint_bg_color;
    palette::readable_on(
        color,
        &[palette::chrome_bg(), palette::chrome_panel(), stripe],
    )
}

fn child_table(
    ui: &mut Ui,
    bundle: &SegmentumBundle,
    active_child_id: Option<&str>,
) -> Option<SegmentumAction> {
    let mut action = None;
    ui.label(
        RichText::new("CHILD SECTORS")
            .color(palette::chrome_text())
            .strong(),
    );
    ui.add_space(4.0);
    egui::Grid::new("segmentum_children")
        .num_columns(9)
        .striped(true)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            for h in [
                "ID", "SLOT", "TITLE", "SEED", "SYS", "WORLDS", "ROUTES", "LINKS", "",
            ] {
                ui.label(RichText::new(h).color(palette::chrome_text_dim()).strong());
            }
            ui.end_row();
            for c in &bundle.segmentum.children {
                let active = active_child_id == Some(c.id.as_str());
                let color = if active {
                    on_page(ui, palette::SELECTION)
                } else {
                    palette::chrome_text()
                };
                ui.label(RichText::new(&c.id).color(color));
                ui.label(RichText::new(format!("({}, {})", c.column, c.row)));
                ui.label(RichText::new(&c.title));
                ui.label(RichText::new(&c.seed).color(palette::chrome_text_dim()));
                ui.label(RichText::new(c.system_count.to_string()));
                ui.label(RichText::new(c.world_count.to_string()));
                ui.label(RichText::new(c.route_count.to_string()));
                ui.label(RichText::new(
                    bundle.link_count_for_child(&c.id).to_string(),
                ));
                if ui.button(RichText::new("OPEN")).clicked() {
                    action = Some(SegmentumAction::OpenChild(c.id.clone()));
                }
                ui.end_row();
            }
        });
    action
}

fn link_table(
    ui: &mut Ui,
    bundle: &SegmentumBundle,
    selected_link: &mut Option<Arc<str>>,
    mode: sectorforge::sector_model::RouteViewMode,
) -> Option<SegmentumAction> {
    let mut action = None;
    ui.label(
        RichText::new("INTER-SECTOR LINKS")
            .color(palette::chrome_text())
            .strong(),
    );
    ui.add_space(4.0);
    if bundle.segmentum.inter_sector_links.is_empty() {
        ui.label(RichText::new("none").color(palette::chrome_text_dim()));
        return None;
    }
    egui::Grid::new("segmentum_links")
        .num_columns(8)
        .striped(true)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            for h in ["ID", "FROM", "TO", "EDGE", "UNITS", "TYPE", "STABILITY", ""] {
                ui.label(RichText::new(h).color(palette::chrome_text_dim()).strong());
            }
            ui.end_row();
            for l in &bundle.segmentum.inter_sector_links {
                let selected = selected_link.as_deref() == Some(l.id.as_str());
                let color = if selected {
                    on_page(ui, palette::SELECTION)
                } else {
                    palette::chrome_text()
                };
                ui.label(RichText::new(&l.id).color(color));
                endpoint_label(ui, bundle, &l.from_child_id, &l.from_system_id);
                endpoint_label(ui, bundle, &l.to_child_id, &l.to_system_id);
                ui.label(RichText::new(orientation_label(l.orientation)));
                ui.label(RichText::new(l.distance_units.to_string()));
                let type_label = match mode {
                    sectorforge::sector_model::RouteViewMode::TopLevel => {
                        l.route_type.kind().label()
                    }
                    _ => l.route_type.label(),
                };
                ui.label(RichText::new(type_label));
                let color = on_page(ui, stability_color(l.stability));
                ui.label(RichText::new(l.stability.to_string()).color(color));
                ui.horizontal(|ui| {
                    if ui.button(RichText::new("INFO")).clicked() {
                        *selected_link = Some(Arc::from(l.id.as_str()));
                    }
                    if ui.button(RichText::new("FROM")).clicked() {
                        action = Some(SegmentumAction::OpenSystem {
                            child_id: l.from_child_id.clone(),
                            system_id: l.from_system_id.clone(),
                        });
                    }
                    if ui.button(RichText::new("TO")).clicked() {
                        action = Some(SegmentumAction::OpenSystem {
                            child_id: l.to_child_id.clone(),
                            system_id: l.to_system_id.clone(),
                        });
                    }
                });
                ui.end_row();
            }
        });
    action
}

fn link_detail(
    ui: &mut Ui,
    bundle: &SegmentumBundle,
    link: &InterSectorLink,
    mode: sectorforge::sector_model::RouteViewMode,
) -> Option<SegmentumAction> {
    let mut action = None;
    ui.label(
        RichText::new(format!("LINK {}", link.id.to_uppercase()))
            .color(palette::chrome_text())
            .strong(),
    );
    crate::ui_kit::kv(ui, "EDGE", orientation_label(link.orientation));
    crate::ui_kit::kv(ui, "UNITS", &link.distance_units.to_string());
    let type_label = match mode {
        sectorforge::sector_model::RouteViewMode::TopLevel => link.route_type.kind().label(),
        _ => link.route_type.label(),
    };
    crate::ui_kit::kv(ui, "TYPE", type_label);
    crate::ui_kit::kv(
        ui,
        "STABILITY",
        &format!("{}", link.stability).to_uppercase(),
    );
    ui.add_space(6.0);

    let from_name = bundle.system_name(&link.from_child_id, &link.from_system_id);
    let to_name = bundle.system_name(&link.to_child_id, &link.to_system_id);
    endpoint_detail(
        ui,
        "FROM",
        &link.from_child_id,
        &link.from_system_id,
        &from_name,
    );
    if ui.button(RichText::new("OPEN FROM SYSTEM")).clicked() {
        action = Some(SegmentumAction::OpenSystem {
            child_id: link.from_child_id.clone(),
            system_id: link.from_system_id.clone(),
        });
    }
    ui.add_space(8.0);
    endpoint_detail(ui, "TO", &link.to_child_id, &link.to_system_id, &to_name);
    if ui.button(RichText::new("OPEN TO SYSTEM")).clicked() {
        action = Some(SegmentumAction::OpenSystem {
            child_id: link.to_child_id.clone(),
            system_id: link.to_system_id.clone(),
        });
    }
    action
}

fn child_detail(ui: &mut Ui, bundle: &SegmentumBundle, child: &SegmentumChild) {
    ui.label(
        RichText::new(format!("ACTIVE CHILD {}", child.id.to_uppercase()))
            .color(palette::chrome_text())
            .strong(),
    );
    crate::ui_kit::kv(ui, "TITLE", &child.title);
    crate::ui_kit::kv(ui, "SLOT", &format!("({}, {})", child.column, child.row));
    crate::ui_kit::kv(ui, "SECTOR", &child.sector_id);
    crate::ui_kit::kv(ui, "SEED", &child.seed);
    crate::ui_kit::kv(ui, "SYSTEMS", &child.system_count.to_string());
    crate::ui_kit::kv(ui, "WORLDS", &child.world_count.to_string());
    crate::ui_kit::kv(ui, "ROUTES", &child.route_count.to_string());
    crate::ui_kit::kv(
        ui,
        "STITCHES",
        &bundle.link_count_for_child(&child.id).to_string(),
    );
    if let Some(loaded) = bundle.child(&child.id) {
        crate::ui_kit::kv(ui, "FILE", loaded.sector_path.as_str());
        ui.add_space(6.0);
        ui.label(
            RichText::new("LOCAL BORDER LINKS")
                .color(palette::chrome_text())
                .strong(),
        );
        for l in bundle
            .segmentum
            .inter_sector_links
            .iter()
            .filter(|l| l.from_child_id == child.id || l.to_child_id == child.id)
        {
            ui.label(
                RichText::new(format!(
                    "{}  {}: {} ↔ {}: {}",
                    l.id,
                    l.from_child_id,
                    bundle.system_name(&l.from_child_id, &l.from_system_id),
                    l.to_child_id,
                    bundle.system_name(&l.to_child_id, &l.to_system_id)
                ))
                .color(palette::chrome_text_dim()),
            );
        }
    }
}

fn endpoint_detail(ui: &mut Ui, label: &str, child_id: &str, system_id: &str, name: &str) {
    ui.label(
        RichText::new(label)
            .color(palette::chrome_text_dim())
            .strong(),
    );
    crate::ui_kit::kv(ui, "CHILD", child_id);
    crate::ui_kit::kv(ui, "SYSTEM", system_id);
    crate::ui_kit::kv(ui, "NAME", name);
}

fn endpoint_label(ui: &mut Ui, bundle: &SegmentumBundle, child_id: &str, system_id: &str) {
    ui.label(RichText::new(format!(
        "{}/{} ({})",
        child_id,
        system_id,
        bundle.system_name(child_id, system_id)
    )));
}

fn orientation_label(o: BorderOrientation) -> &'static str {
    match o {
        BorderOrientation::EastWest => "E-W",
        BorderOrientation::NorthSouth => "N-S",
        _ => "UNKNOWN",
    }
}

fn stat(ui: &mut Ui, label: &str, value: usize) {
    ui.vertical(|ui| {
        ui.label(
            RichText::new(value.to_string())
                .color(palette::chrome_text())
                .strong(),
        );
        ui.label(RichText::new(label.to_ascii_uppercase()).color(palette::chrome_text_dim()));
    });
}

fn chip(ui: &mut Ui, text: &str, fill: Color32) {
    egui::Frame::none()
        .fill(fill)
        .stroke(Stroke::new(1.0, palette::HEX_OUTLINE))
        .inner_margin(egui::Margin::symmetric(8.0, 3.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(palette::chrome_text_dim()));
        });
}

/// The children `child` and `other`, the links `l1` and `l2`, and a slot without a child.
#[cfg(test)]
pub(crate) fn small_bundle() -> SegmentumBundle {
    use serde_json::json;
    let child = |id: &str, column: u32| {
        json!({
            "id": id, "project": id, "column": column, "row": 0, "title": id, "sector_id": id,
            "seed": "s", "sector_digest": "", "width": 8, "height": 8,
            "system_count": 0, "world_count": 0, "route_count": 0,
        })
    };
    let link = |id: &str, stability: &str| {
        json!({
            "id": id, "from_child_id": "child", "to_child_id": "other",
            "from_system_id": "sys-0001", "to_system_id": "sys-0002",
            "orientation": "east_west", "distance_units": 1,
            "route_type": "stable_warp_lane", "stability": stability,
        })
    };
    let segmentum = json!({
        "id": "seg", "title": "Seg", "stitch_seed": "s", "columns": 3, "rows": 1,
        "faction_mode": "shared", "generator_name": "", "generator_version": "",
        "children": [child("child", 0), child("other", 1)],
        "inter_sector_links": [link("l1", "stable"), link("l2", "unstable")],
        "manifest": {
            "segmentum_id": "seg", "generator_name": "", "generator_version": "",
            "stitch_seed": "s", "stitch_seed_hash": "", "settings_digest": "",
            "faction_mode": "shared", "child_digests": {}, "system_count": 1,
            "world_count": 1, "route_count": 1, "inter_sector_link_count": 2,
        },
    });
    SegmentumBundle {
        source_path: "".into(),
        root_dir: "".into(),
        segmentum: serde_json::from_value(segmentum).unwrap(),
        children: Vec::new(),
        by_id: BTreeMap::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{draw, find};

    #[test]
    fn labels_are_whole_and_cards_are_narrow() {
        let bundle = small_bundle();
        let (texts, _) = draw([1100.0, 650.0], |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                show_overview(ui, &bundle, None, &mut None, Default::default());
            });
        });
        for label in ["SYSTEMS", "WORLDS", "ROUTES", "STITCHES"] {
            assert_eq!(find(&texts, label).galley.rows.len(), 1, "{label}");
        }
        // The lines of a card stand below each other.
        let x = |label| find(&texts, label).pos.x;
        assert!(x("OPEN MAP") - x("0 sys  0 worlds  0 routes") < 20.0);
    }

    #[test]
    fn labels_of_crossing_links_stand_apart() {
        let mut taken = Vec::new();
        for (from, to) in [(0.0, 200.0), (200.0, 0.0), (20.0, 180.0)] {
            let (a, b) = (Pos2::new(from, 0.0), Pos2::new(to, 100.0));
            let place = label_place(a, b, Vec2::new(40.0, 11.0), &taken);
            assert!(!taken.iter().any(|other| place.intersects(*other)));
            taken.push(place);
        }
    }
}

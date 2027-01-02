//! EXPORT tab (§N1 / §N2). Phase E §EX1..§EX8 — the export bundle editor, the
//! in-app face of `sectorforge generate --formats …` plus every per-overlay
//! writer the CLI exposes (`history`, `personae`, … `analyze`).
//!
//! §EX1  Per-format toggles (json / markdown / bitmap / svg / html) that edit
//!       the project's own `config.outputs.formats`, plus a single "Export
//!       bundle" that runs [`sectorforge::export_sector`] over the live sector.
//! §EX2  Manifest writer — `config.outputs.write_manifest` drives the
//!       `manifest.json` write inside `export_sector`; the toggle lives next to
//!       the format toggles.
//! §EX3  Bitmap settings — `sector_scale` / `system_scale` (1..=8),
//!       `render_systems`, `faction_fill`, `heatmap` mode picker, all editing
//!       `config.outputs.bitmap`.
//! §EX4  HTML settings — theme picker (dark | parchment | hololithic),
//!       `player_observer`, `player_min_confidence`, `size_warn_bytes`,
//!       `compact_json`, editing `config.outputs.html`.
//! §EX5  Standalone-system export (mirrors `generate-system`): coord + seed +
//!       index → write `<sys-id>.json` (+ optional `.md`) via
//!       [`sectorforge::generate_system_standalone`].
//! §EX6  "Render markdown" preview — live [`sectorforge::render_sector_markdown`]
//!       of the in-memory sector, mirroring `render-markdown`.
//! §EX7  Per-overlay export buttons — history, personae, hooks, prose,
//!       relations, regions, economy, interestingness, briefing, missions,
//!       sites, analyze. Each derives over the live sector (using the loaded
//!       catalog config, or its default) and writes `<name>.md` + `<name>.json`.
//! §EX8  "Export everything" runs the §EX1 bundle and every §EX7 overlay into
//!       the chosen folder in one click.
//!
//! Every knob in §EX1..§EX4 edits `config.outputs` directly so it round-trips
//! to `sectorforge.toml` on save and feeds `export_sector` unchanged; the
//! transient bits (output folder, standalone-system form, markdown preview)
//! live on [`crate::builder::export_run::ExportState`].

use camino::Utf8Path;
use egui::{RichText, Ui};

use sectorforge::config::{HtmlTheme, OutputFormat};
use sectorforge::export::sanitize_dir_name;
use sectorforge::heatmap::HeatmapMode;
use sectorforge::sector_model::HexCoord;
use sectorforge::SectorError;
use sectorforge_gui_core::dialogs;
use sectorforge_gui_core::palette;
use sectorforge_gui_core::ui_kit::{self, labeled};
use sectorforge_gui_core::widgets;

use crate::builder::export_run::{ExportJob, Overlay, OVERLAYS};
use crate::builder::BuilderState;

const HTML_THEMES: &[HtmlTheme] = &[HtmlTheme::Dark, HtmlTheme::Parchment, HtmlTheme::Hololithic];

/// §EX1 toggleable bundle formats, in canonical emission order.
const FORMATS: &[(OutputFormat, &str)] = &[
    (OutputFormat::Json, "json"),
    (OutputFormat::Markdown, "markdown"),
    (OutputFormat::Bitmap, "bitmap (png)"),
    (OutputFormat::Svg, "svg"),
    (OutputFormat::Html, "html"),
];

pub fn show(ui: &mut Ui, state: &mut BuilderState) {
    state.export.pump();

    ui.heading("Export");
    ui.label(
        RichText::new(
            "Save your sector to files — choose which formats and reports to write, then export.",
        )
        .small()
        .color(palette::chrome_text_dim()),
    );
    ui.separator();

    // The §EX1/§EX8 bundle buttons, the progress and the result do not scroll away:
    // they also answer the buttons further down.
    show_folder_row(ui, state);
    ui.separator();

    egui::ScrollArea::vertical()
        .id_salt("export_root_scroll")
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            // §COLUMNS — RC-2 hand-assigned: bundle/format settings on the left
            // (§EX1/§EX2 formats, §EX3 bitmap, §EX4 HTML, §EX7 overlays, §EX5
            // standalone), the manifest-driven §EX6 render-markdown preview on
            // the right (it wants width, but capped to a readable line length).
            // Hand-assigned (not round-robin) so the settings/preview grouping
            // survives; collapse-safe via the `if n > 1` guard.
            ui_kit::columns_responsive(ui, 2, 420.0, |cols| {
                let n = cols.len();
                {
                    let left = &mut cols[0];
                    show_formats(left, state);
                    left.add_space(4.0);
                    show_bitmap_settings(left, state);
                    left.add_space(4.0);
                    show_html_settings(left, state);
                    left.add_space(4.0);
                    show_overlays(left, state);
                    left.add_space(4.0);
                    show_standalone_system(left, state);
                }
                {
                    let right = &mut cols[if n > 1 { 1 } else { 0 }];
                    if n == 1 {
                        right.separator();
                    }
                    show_markdown_preview(right, state);
                }
            });
            ui_kit::follow_focus(ui);
        });
}

/// How the last export went, or whatever else a panel has to say once it is done.
pub(super) fn show_result(ui: &mut Ui, result: Option<&Result<String, String>>) {
    match result {
        Some(Ok(done)) => ui.colored_label(palette::success(), done),
        Some(Err(why)) => ui.colored_label(palette::danger(), why),
        None => return,
    };
}

// ── output folder + §EX1 bundle / §EX8 everything ──────────────────────────

fn show_folder_row(ui: &mut Ui, state: &mut BuilderState) {
    ui.horizontal_wrapped(|ui| {
        let web_dir = format!("/Downloads/{}", sanitize_dir_name(&state.sector.id));
        dialogs::export_folder_button(
            ui,
            &mut state.export.output_dir,
            &web_dir,
            "📂  Choose folder",
            "Pick the folder all exports are written into",
            "Choose export output folder",
        );
        let has_dir = state.export.output_dir.is_some();
        let busy = state.export.is_running();
        if ui
            .add_enabled(has_dir && !busy, egui::Button::new("⬇  Export bundle"))
            .on_hover_text("Write every ticked format (plus the manifest) for the current sector")
            .clicked()
        {
            run_bundle(state, ui.ctx(), false);
        }
        // §BEAUTY §6.6: the marquee action gets the bespoke brass primary button.
        // `add_enabled_ui` fades the custom painter when disabled.
        if ui
            .add_enabled_ui(has_dir && !busy, |ui| {
                widgets::primary_button(ui, "⬇  Export everything")
            })
            .inner
            .on_hover_text("Write the format bundle and every lore & report file in one pass")
            .clicked()
        {
            run_bundle(state, ui.ctx(), true);
        }
        if let Some(dir) = state.export.output_dir.as_ref() {
            ui.colored_label(palette::chrome_text_dim(), dir.to_string());
        }
    });
    if state.export.output_dir.is_none() {
        ui_kit::placeholder(
            ui,
            "No folder chosen yet — pick one above to enable exports.",
        );
    }

    if state.export.is_running() {
        let frac = state.export.fraction();
        let status = state.export.status_text();
        ui.horizontal(|ui| {
            if ui.button("■ Cancel").clicked() {
                state.export.cancel();
            }
            ui.add(egui::ProgressBar::new(frac).show_percentage());
        });
        ui.label(status.unwrap_or_else(|| "Starting…".to_string()));
    }
    show_result(ui, state.export.result.as_ref());
}

// ── friendly-label helpers ──────────────────────────────────────────────────

/// Presentational Title-Case of a lowercase enum slug for friendly dropdown
/// display. The raw slug stays reachable in a hover so the schema mapping is
/// never lost. Purely cosmetic — the stored value is unchanged.
pub(super) fn title_case_slug(slug: &str) -> String {
    let mut out = String::with_capacity(slug.len());
    for (i, word) in slug.split(['_', '-']).enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.push_str(chars.as_str());
        }
    }
    out
}

// ── §EX1 formats + §EX2 manifest ────────────────────────────────────────────

fn show_formats(ui: &mut Ui, state: &mut BuilderState) {
    ui_kit::collapsing_section(ui, "ex_formats", "Output formats + manifest", true, |ui| {
        let mut changed = false;
        labeled(
            ui,
            "Formats",
            "Which files the bundle writes (schema: formats). Tick any combination of data and map formats.",
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    let formats = &mut state.config.outputs.formats;
                    for (fmt, label) in FORMATS {
                        let mut on = formats.contains(fmt);
                        if ui.checkbox(&mut on, *label).changed() {
                            if on {
                                if !formats.contains(fmt) {
                                    formats.push(*fmt);
                                }
                            } else {
                                formats.retain(|f| f != fmt);
                            }
                            changed = true;
                        }
                    }
                });
            },
        );
        changed |= ui
            .checkbox(
                &mut state.config.outputs.write_manifest,
                "Write a manifest file",
            )
            .on_hover_text(
                "Records the generator version and input-catalog digests next to the sector (schema: write_manifest).",
            )
            .changed();
        changed |= ui
            .checkbox(&mut state.config.outputs.pretty_json, "Pretty-print JSON")
            .on_hover_text(
                "Indent JSON for human reading instead of one dense line (schema: pretty_json).",
            )
            .changed();
        changed |= ui
            .checkbox(
                &mut state.config.outputs.write_per_system_files,
                "One JSON file per system",
            )
            .on_hover_text(
                "Also write a separate JSON file for each system (schema: write_per_system_files).",
            )
            .changed();
        if changed {
            state.dirty = true;
        }
    });
}

// ── §EX3 bitmap settings ────────────────────────────────────────────────────

fn show_bitmap_settings(ui: &mut Ui, state: &mut BuilderState) {
    ui_kit::collapsing_section(ui, "ex_bitmap", "Image (PNG) settings", false, |ui| {
        let mut changed = false;
        let bm = &mut state.config.outputs.bitmap;
        labeled(
            ui,
            "Sector map zoom",
            "Whole-number zoom over the base sector map size, 1 to 8 (schema: sector_scale). Higher = larger, sharper image.",
            |ui| {
                changed |= ui
                    .add(egui::DragValue::new(&mut bm.sector_scale).range(1..=8).clamp_existing_to_range(false))
                    .changed();
            },
        );
        labeled(
            ui,
            "System map zoom",
            "Whole-number zoom for the per-system maps, 1 to 5 (schema: system_scale). A larger number in the file is drawn as 5.",
            |ui| {
                let zoom = egui::DragValue::new(&mut bm.system_scale)
                    .range(1..=sectorforge::system_map::MAX_SCALE)
                    .clamp_existing_to_range(false);
                changed |= ui.add(zoom).changed();
            },
        );
        labeled(
            ui,
            "Draw systems",
            "Also write one PNG for each system, in the folder “systems” (schema: render_systems).",
            |ui| {
                changed |= widgets::toggle(ui, &mut bm.render_systems).changed();
            },
        );
        labeled(
            ui,
            "Faction colours",
            "On the system maps, put a halo in the colour of the leading faction around each world (schema: faction_fill). The sector map stays as it is.",
            |ui| {
                changed |= widgets::toggle(ui, &mut bm.faction_fill).changed();
            },
        );
        labeled(
            ui,
            "Heatmap overlay",
            "Colour systems by a chosen metric instead of faction, in the PNG and in the SVG; Off for a plain map (schema: heatmap).",
            |ui| {
                let prev = bm.heatmap;
                ui_kit::combo("export_bitmap_heatmap", bm.heatmap.label()).show_ui(ui, |ui| {
                    for mode in HeatmapMode::ALL {
                        ui.selectable_value(&mut bm.heatmap, *mode, mode.label());
                    }
                });
                changed |= bm.heatmap != prev;
            },
        );
        if changed {
            state.dirty = true;
        }
    });
}

// ── §EX4 HTML settings ──────────────────────────────────────────────────────

fn show_html_settings(ui: &mut Ui, state: &mut BuilderState) {
    ui_kit::collapsing_section(ui, "ex_html", "HTML page settings", false, |ui| {
        let mut changed = false;
        // Observer combo reads the faction roster, so collect ids first to
        // avoid borrowing `state.sector` while `state.config.html` is &mut.
        let factions: Vec<(String, String)> = state
            .sector
            .factions
            .iter()
            .map(|f| (f.id.to_string(), format!("{} ({})", f.name, f.id)))
            .collect();
        let html = &mut state.config.outputs.html;
        labeled(
            ui,
            "Colour theme",
            "Look of the generated web page (schema: theme).",
            |ui| {
                let prev = html.theme;
                ui_kit::combo("export_html_theme", title_case_slug(html.theme.as_slug())).show_ui(
                    ui,
                    |ui| {
                        for t in HTML_THEMES {
                            ui.selectable_value(&mut html.theme, *t, title_case_slug(t.as_slug()))
                                .on_hover_text(t.as_slug());
                        }
                    },
                );
                changed |= html.theme != prev;
            },
        );
        labeled(
            ui,
            "Player viewpoint",
            "Limit the page to what one faction can see; leave as None for the full game-master edition (schema: player_observer).",
            |ui| {
                let prev = html.player_observer.clone();
                let selected = html
                    .player_observer
                    .clone()
                    .map(|id| {
                        factions
                            .iter()
                            .find(|(fid, _)| *fid == id)
                            .map(|(_, label)| label.clone())
                            .unwrap_or(id)
                    })
                    .unwrap_or_else(|| "None (full edition)".to_string());
                ui_kit::combo("export_html_observer", selected).show_ui(ui, |ui| {
                    ui.selectable_value(&mut html.player_observer, None, "None (full edition)");
                    for (id, label) in &factions {
                        ui.selectable_value(&mut html.player_observer, Some(id.clone()), label);
                    }
                });
                changed |= html.player_observer != prev;
            },
        );
        labeled(
            ui,
            "Min. knowledge level",
            "Hide anything the chosen player faction knows below this confidence, 0 to 100 (schema: player_min_confidence).",
            |ui| {
                changed |= ui
                    .add(egui::Slider::new(&mut html.player_min_confidence, 0..=100).clamping(egui::SliderClamping::Edits))
                    .changed();
            },
        );
        labeled(
            ui,
            "Large-page warning",
            "Warn when the generated page grows past this size in bytes (schema: size_warn_bytes).",
            |ui| {
                changed |= ui
                    .add(egui::DragValue::new(&mut html.size_warn_bytes).speed(1024.0))
                    .changed();
            },
        );
        labeled(
            ui,
            "Compact embedded data",
            "Embed the sector data as one dense line instead of indented (schema: compact_json).",
            |ui| {
                changed |= ui.checkbox(&mut html.compact_json, "").changed();
            },
        );
        if changed {
            state.dirty = true;
        }
    });
}

// ── §EX7 per-overlay export ─────────────────────────────────────────────────

fn show_overlays(ui: &mut Ui, state: &mut BuilderState) {
    ui_kit::collapsing_section(ui, "ex_overlays", "Lore & report exports", true, |ui| {
        let has_dir = state.export.output_dir.is_some();
        if !has_dir {
            ui_kit::placeholder(ui, "Pick an output folder above to enable these exports.");
        }
        let ready = has_dir && !state.export.is_running();
        let mut clicked: Option<Overlay> = None;
        ui.horizontal_wrapped(|ui| {
            for overlay in OVERLAYS {
                if ui
                    .add_enabled(ready, egui::Button::new(overlay.label()))
                    .on_hover_text("Write this report as a Markdown and a JSON file")
                    .clicked()
                {
                    clicked = Some(*overlay);
                }
            }
        });
        if let Some(overlay) = clicked {
            run_overlay(state, ui.ctx(), overlay);
        }
    });
}

// ── §EX5 standalone-system export ───────────────────────────────────────────

fn show_standalone_system(ui: &mut Ui, state: &mut BuilderState) {
    ui_kit::collapsing_section(ui, "ex_standalone", "Single-system export", false, |ui| {
        ui_kit::placeholder(
            ui,
            "Generate one system on its own from the saved project and write it to its own file.",
        );
        ui.add_space(4.0);
        labeled(
            ui,
            "Seed",
            "Random seed for this one system; leave blank to use the project's seed (schema: seed).",
            |ui| {
                ui.text_edit_singleline(&mut state.export.sys_seed);
            },
        );
        labeled(
            ui,
            "Hex column (q)",
            "Column of the hex the system sits in (schema: coord q).",
            |ui| {
                ui.add(egui::DragValue::new(&mut state.export.sys_coord_q));
            },
        );
        labeled(
            ui,
            "Hex row (r)",
            "Row of the hex the system sits in (schema: coord r).",
            |ui| {
                ui.add(egui::DragValue::new(&mut state.export.sys_coord_r));
            },
        );
        labeled(
            ui,
            "System number",
            "Which system within the hex, counting from 1 (schema: index).",
            |ui| {
                ui.add(egui::DragValue::new(&mut state.export.sys_index).range(1..=usize::MAX));
            },
        );
        labeled(
            ui,
            "Also write Markdown",
            "Write a readable Markdown file alongside the JSON.",
            |ui| {
                ui.checkbox(&mut state.export.sys_markdown, "");
            },
        );

        let has_project = state.project_path.is_some();
        let has_dir = state.export.output_dir.is_some();
        if !has_project {
            ui_kit::placeholder(
                ui,
                "Open a saved project first — single-system generation reads its data files.",
            );
        }
        if ui
            .add_enabled(
                has_project && has_dir,
                egui::Button::new("⬇  Generate + write system"),
            )
            .on_hover_text("Generate the system and write it into the chosen folder")
            .clicked()
        {
            run_standalone_system(state);
        }
    });
}

// ── §EX6 markdown preview ───────────────────────────────────────────────────

fn show_markdown_preview(ui: &mut Ui, state: &mut BuilderState) {
    ui_kit::collapsing_section(ui, "ex_md_preview", "Markdown preview", false, |ui| {
        ui.horizontal(|ui| {
            if ui
                .button("🔄  Refresh preview")
                .on_hover_text("Re-render the Markdown from the sector as it is right now")
                .clicked()
            {
                let md = sectorforge::render_sector_markdown(&state.sector);
                state.export.md_preview = Some(md.lines().map(Into::into).collect());
            }
            if state.export.md_preview.is_some() {
                ui.colored_label(
                    palette::chrome_text_dim(),
                    "live preview of the current sector",
                );
            }
        });
        let Some(lines) = state.export.md_preview.as_ref() else {
            ui_kit::placeholder(ui, "No preview yet — click Refresh preview to render one.");
            return;
        };
        // Only the lines in view: a large sector has hundreds of thousands.
        let row_height = ui.text_style_height(&egui::TextStyle::Monospace);
        egui::ScrollArea::both()
            .id_salt("export_md_preview_scroll")
            .max_height(420.0)
            .auto_shrink([false, true])
            .show_rows(ui, row_height, lines.len(), |ui, rows| {
                for line in &lines[rows] {
                    ui.add(egui::Label::new(RichText::new(line).monospace()).extend());
                }
            });
    });
}

// ── actions ─────────────────────────────────────────────────────────────────

/// Writes the bundle, and with `reports` every report too.
fn run_bundle(state: &mut BuilderState, ctx: &egui::Context, reports: bool) {
    let Some(dir) = state.export.output_dir.clone() else {
        return;
    };
    // The bundle writes sector.json too: refresh it like a save, before the gate.
    state.refresh_for_save();
    // §V6 — refuse to export a sector carrying validation errors or invariant
    // violations (parity with the `sectorforge generate` refuse-on-error gate).
    if let Some(reason) = state.export_block_reason() {
        state.export.result = Some(Err(reason));
        return;
    }
    let job = ExportJob {
        sector: state.sector.share(),
        config: state.config.clone(),
        reports: reports.then(|| state.data_catalogs.clone()),
        only: None,
        dir,
    };
    state.export.spawn_bundle(ctx, job);
}

fn run_overlay(state: &mut BuilderState, ctx: &egui::Context, overlay: Overlay) {
    let Some(dir) = state.export.output_dir.clone() else {
        return;
    };
    state.refresh_for_save();
    let job = ExportJob {
        sector: state.sector.share(),
        config: state.config.clone(),
        reports: None,
        only: Some((overlay, state.data_catalogs.clone())),
        dir,
    };
    state.export.spawn_bundle(ctx, job);
}

fn run_standalone_system(state: &mut BuilderState) {
    let (Some(project), Some(dir)) = (&state.project_path, &state.export.output_dir) else {
        return;
    };
    state.export.result = Some(match generate_and_write_system(state, project, dir) {
        Ok(id) if state.export.sys_markdown => Ok(format!("Exported to {dir}: {id}.json, {id}.md")),
        Ok(id) => Ok(format!("Exported to {dir}: {id}.json")),
        Err(e) => Err(format!("The single-system export failed: {e}")),
    });
}

/// Load the project on disk, generate one standalone system (CLI parity with
/// `generate-system`), and write `<id>.json` (+ optional `.md`) into `dir`.
/// Returns the generated system id for the success message.
fn generate_and_write_system(
    state: &BuilderState,
    project: &Utf8Path,
    dir: &Utf8Path,
) -> Result<String, SectorError> {
    let mut input = sectorforge::load_project(project)?;
    let seed = state.export.sys_seed.trim();
    if !seed.is_empty() {
        input.config.generation.seed = seed.to_string();
    }
    let coord = HexCoord {
        q: state.export.sys_coord_q,
        r: state.export.sys_coord_r,
    };
    let system = sectorforge::generate_system_standalone(input, state.export.sys_index, coord)?;
    let id = system.id.to_string();
    let json_path = dir.join(format!("{id}.json"));
    sectorforge::write_system_json(&json_path, &system)?;
    if state.export.sys_markdown {
        let md = sectorforge::render_system_markdown(&system);
        let md_path = dir.join(format!("{id}.md"));
        sectorforge::fs::write(&md_path, md).map_err(|e| SectorError::io(md_path.as_str(), e))?;
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::export_run::ExportJobResult;
    use camino::Utf8PathBuf;
    use tempfile::tempdir;

    fn blank_state() -> BuilderState {
        BuilderState::new_blank("ex", "Export Test", "seed-ex", 6, 4)
    }

    #[test]
    fn bundle_writes_enabled_formats() {
        let mut state = blank_state();
        state.config.outputs.formats = vec![OutputFormat::Json, OutputFormat::Markdown];
        state.config.outputs.write_manifest = true;
        let tmp = tempdir().unwrap();
        let dir = Utf8PathBuf::from_path_buf(tmp.path().to_path_buf()).unwrap();
        state.export.output_dir = Some(dir.clone());
        let ctx = egui::Context::default();
        run_bundle(&mut state, &ctx, false);
        // Export now runs off-thread; block on the worker before asserting.
        let result = state
            .export
            .job
            .as_ref()
            .expect("bundle export job should be in flight")
            .receiver
            .recv()
            .expect("export worker should post a result");
        assert!(
            matches!(result, ExportJobResult::Done(_)),
            "expected a successful bundle export"
        );
        assert!(dir.join("sector.json").exists());
        assert!(dir.join("sector.md").exists());
        assert!(dir.join("manifest.json").exists());
    }

    fn write_report(state: &mut BuilderState, overlay: Overlay) {
        run_overlay(state, &egui::Context::default(), overlay);
        assert!(state.export.is_running());
        while state.export.is_running() {
            std::thread::yield_now();
            state.export.pump();
        }
    }

    #[test]
    fn a_single_report_is_of_the_present_sector_and_has_my_events() {
        use crate::builder::command::BuilderCommand;
        let tmp = tempdir().unwrap();
        let dir = Utf8PathBuf::from_path_buf(tmp.path().to_path_buf()).unwrap();
        let mut state = crate::builder::smoke_test::generated();
        state.export.output_dir = Some(dir.clone());
        state.recompute_economy();
        let id = state.sector.systems[0].id.clone();
        let mut mine = Box::new(state.sector.chronicle.events[0].clone());
        (mine.id, mine.manual) = ("told-by-hand".into(), true);
        for command in [
            BuilderCommand::EditEvent {
                index: 0,
                before: None,
                after: Some(mine),
            },
            BuilderCommand::RemoveSystem {
                id: id.clone(),
                before: None,
                removed_routes: Vec::new(),
            },
        ] {
            state.run(command).unwrap();
        }
        let before = serde_json::to_string(&*state.sector.relations).unwrap();
        for overlay in [Overlay::Relations, Overlay::Economy, Overlay::History] {
            write_report(&mut state, overlay);
        }
        let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
        assert!(!read("economy.json").contains(id.as_str()));
        assert!(!read("history.json").contains(id.as_str()));
        assert!(read("history.json").contains("told-by-hand"));
        let now = serde_json::to_string(&*state.sector.relations).unwrap();
        assert_ne!(now, before);
        let written: serde_json::Value = serde_json::from_str(&read("relations.json")).unwrap();
        let now: serde_json::Value = serde_json::from_str(&now).unwrap();
        assert_eq!(written["matrix"]["pairs"], now["pairs"]);
    }

    #[test]
    fn a_single_report_is_written_beside_the_window_and_alone() {
        let mut state = blank_state();
        let tmp = tempdir().unwrap();
        let dir = Utf8PathBuf::from_path_buf(tmp.path().to_path_buf()).unwrap();
        state.export.output_dir = Some(dir.clone());
        write_report(&mut state, Overlay::Hooks);
        let said = state.export.result.unwrap().unwrap();
        assert_eq!(said, format!("Exported to {dir}: hooks.md, hooks.json"));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
    }
}

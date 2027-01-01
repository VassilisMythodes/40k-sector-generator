//! §PF2 / §PF4 / §PF5: raw-TOML editor surface on the PROJECT tab.
//!
//! The §P4 project tree sets [`BuilderState::selected_file`] when the user
//! clicks a file. This panel turns that selection into an editable buffer: any
//! `.toml` file under the project root opens as an "editor tab" (§PF2). Each
//! tab keeps its own live buffer + dirty flag (§PF4) and validates on every
//! keystroke by parsing the text as a TOML document. Per-tab **Save** writes
//! exactly the user's bytes back via the atomic `tmp + rename` writer (§PF6),
//! while **Save all** (driven from the PROJECT button row, see
//! [`crate::builder::panels::project`]) flushes every dirty buffer and then
//! runs the full `save_project` pass (§PF5).
//!
//! Saving a config file also re-parses it into the in-memory catalog via
//! [`crate::builder::project_io::reload_catalog`] so the typed panels (FACTIONS,
//! REGIONS, the §PF3 world-data editor, …) stay in lock-step with hand edits.

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, RichText, TextStyle};

use sectorforge_gui_core::{palette, ui_kit};

use crate::builder::project_io::{self, CatalogReloadError::Parse};
use crate::builder::state::{validate_toml, OpenTomlBuffer};
use crate::builder::{BuilderState, ModalKind};

/// True when `rel` names a TOML file the editor is willing to open.
fn is_toml(rel: &str) -> bool {
    rel.rsplit('.')
        .next()
        .map(str::to_ascii_lowercase)
        .as_deref()
        == Some("toml")
}

/// Leaf file name for a project-relative path (everything after the last `/`).
fn file_name(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

pub fn show(ui: &mut egui::Ui, state: &mut BuilderState) {
    if state.project_path.is_none() {
        ui_kit::placeholder(ui, "Open a project to edit its TOML files.");
        return;
    }

    ui.colored_label(
        palette::chrome_text_dim(),
        "Raw TOML editor. Click any .toml in the Project tree to open it as a tab; \
         edits are checked as you type and Save writes the file safely.",
    );
    ui.add_space(2.0);

    // §PF2: a fresh tree click opens (or re-focuses) the file as an editor tab.
    if let Err(why) = ensure_selected_open(state) {
        ui.colored_label(palette::danger(), why);
    }

    if state.toml_editor.open.is_empty() {
        ui_kit::placeholder(
            ui,
            "No file open — click a .toml in the Project tree to edit it.",
        );
        return;
    }

    tab_strip(ui, state);
    ui.separator();
    editor_body(ui, state);
}

/// §PF2: when [`BuilderState::selected_file`] points at a `.toml` that is not
/// yet open, read it from disk and install it as the active tab.
fn ensure_selected_open(state: &mut BuilderState) -> Result<(), String> {
    let Some(sel) = state.selected_file.clone() else {
        return Ok(());
    };
    let rel = sel.as_str().to_string();
    if !is_toml(&rel) {
        return Ok(());
    }
    if state.toml_editor.open.contains_key(&rel) {
        state.toml_editor.active = Some(rel);
        return Ok(());
    }
    let Some(root) = state.project_path.clone() else {
        return Ok(());
    };
    let text = sectorforge::fs::read_to_string(root.join(&rel))
        .map_err(|e| format!("{rel} cannot be opened: {e}"))?;
    state
        .toml_editor
        .open
        .insert(rel.clone(), OpenTomlBuffer::new(text));
    state.toml_editor.active = Some(rel);
    Ok(())
}

/// §PF2 / §PF4: the strip of open-file tabs, each with a dirty `●` marker, an
/// invalid-TOML tint, and a close button.
fn tab_strip(ui: &mut egui::Ui, state: &mut BuilderState) {
    let active = state.toml_editor.active.clone();
    let rels: Vec<String> = state.toml_editor.open.keys().cloned().collect();
    let mut new_active: Option<String> = None;
    let mut to_close: Option<String> = None;

    ui.horizontal_wrapped(|ui| {
        for rel in &rels {
            let buf = &state.toml_editor.open[rel];
            let dirty = buf.is_dirty();
            let invalid = buf.error.is_some();
            let name = file_name(rel);
            let label = if dirty {
                format!("● {name}")
            } else {
                name.to_string()
            };
            let mut text = RichText::new(label).monospace();
            if invalid {
                text = text.color(palette::danger());
            } else if dirty {
                text = text.color(palette::warning());
            }
            let selected = active.as_deref() == Some(rel.as_str());
            if ui
                .selectable_label(selected, text)
                .on_hover_text(rel.as_str())
                .clicked()
            {
                new_active = Some(rel.clone());
            }
            if ui
                .add_enabled(!dirty, egui::Button::new("×").small())
                .on_hover_text("Close tab")
                .on_disabled_hover_text("Save or revert this file first")
                .clicked()
            {
                to_close = Some(rel.clone());
            }
        }
    });

    if let Some(rel) = new_active {
        state.toml_editor.active = Some(rel.clone());
        state.selected_file = Some(rel.into());
    }
    if let Some(rel) = to_close {
        close_tab(state, &rel);
    }
}

/// Drop a tab. Picks a neighbour as the new active tab and clears the tree
/// selection when it pointed at the closed file (so it does not reopen).
fn close_tab(state: &mut BuilderState, rel: &str) {
    state.toml_editor.open.remove(rel);
    if state.toml_editor.active.as_deref() == Some(rel) {
        state.toml_editor.active = state.toml_editor.open.keys().next().cloned();
    }
    if state.selected_file.as_deref().map(|p| p.as_str()) == Some(rel) {
        state.selected_file = state.toml_editor.active.clone().map(Into::into);
    }
}

/// §PF2 / §PF4 / §PF5: header (path + Save / Revert + validity pip), the
/// validation message, and the syntax-highlighted multiline editor.
fn editor_body(ui: &mut egui::Ui, state: &mut BuilderState) {
    let Some(active) = state.toml_editor.active.clone() else {
        return;
    };
    let (dirty, error_msg) = {
        let b = &state.toml_editor.open[&active];
        (b.is_dirty(), b.error.clone())
    };

    let mut do_save = false;
    let mut do_revert = false;
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(&active)
                .monospace()
                .color(palette::chrome_text_dim()),
        );
        if ui
            .add_enabled(dirty, egui::Button::new("💾  Save"))
            .on_hover_text("Save this file and refresh the editors that read it")
            .clicked()
        {
            do_save = true;
        }
        if ui
            .add_enabled(dirty, egui::Button::new("↩  Revert"))
            .on_hover_text("Discard edits and restore the file as it is on disk")
            .clicked()
        {
            do_revert = true;
        }
        match &error_msg {
            None => ui.colored_label(palette::success(), "✔ valid TOML"),
            Some(_) => ui.colored_label(palette::danger(), "✖ parse error"),
        };
    });
    if let Some(msg) = &error_msg {
        ui.colored_label(palette::danger(), RichText::new(msg).monospace());
    }

    let style = ui.style().clone();
    let mut layouter = move |ui: &egui::Ui, text: &str, wrap_width: f32| {
        let mut job = highlight(text, &style);
        job.wrap.max_width = wrap_width;
        ui.fonts(|f| f.layout_job(job))
    };

    // §COLUMNS: capped height so the editor, when nested inside the PROJECT
    // tab's outer page scroll, is a finite box that scrolls internally rather
    // than expanding to infinite height and overlapping the sections below.
    let resp = egui::ScrollArea::vertical()
        .id_salt(("toml_editor_scroll", active.as_str()))
        .auto_shrink([false, false])
        .max_height(420.0)
        .show(ui, |ui| {
            let b = state
                .toml_editor
                .open
                .get_mut(&active)
                .expect("active tab present");
            ui.add(
                egui::TextEdit::multiline(&mut b.buffer)
                    // An error line that comes or goes above would take the cursor away.
                    .id_salt(active.as_str())
                    .code_editor()
                    .desired_width(f32::INFINITY)
                    .desired_rows(22)
                    .layouter(&mut layouter),
            )
        })
        .inner;

    if resp.changed() {
        if let Some(b) = state.toml_editor.open.get_mut(&active) {
            b.revalidate();
        }
        state.dirty_files.insert(active.clone());
    }
    if do_revert {
        // From the disk, because a save of the project may have changed it.
        let root = state.project_path.as_ref();
        let disk = root.and_then(|r| sectorforge::fs::read_to_string(r.join(&active)).ok());
        if let Some(b) = state.toml_editor.open.get_mut(&active) {
            *b = OpenTomlBuffer::new(disk.unwrap_or_else(|| b.original.clone()));
        }
        state.dirty_files.remove(&active);
    }
    if do_save {
        if let Err(e) = save_one(state, &active) {
            state.feedback.modal = Some(ModalKind::Message(format!("Save failed: {e}")));
        }
    }
}

/// §PF5 / §PF6: reflect one open buffer into the in-memory catalog, then write
/// it back to disk atomically. Refuses a text that does not parse so a broken
/// config never lands on disk.
pub fn save_one(state: &mut BuilderState, rel: &str) -> Result<(), String> {
    let root = state
        .project_path
        .clone()
        .ok_or_else(|| "no project open".to_string())?;
    let (text, before) = state
        .toml_editor
        .open
        .get(rel)
        .map(|b| (b.buffer.clone(), b.original.clone()))
        .ok_or_else(|| format!("{rel} is not open"))?;
    if let Some(msg) = validate_toml(&text) {
        return Err(format!("invalid TOML — fix before saving: {msg}"));
    }
    // The text does not have that change and would take it back. The panels do not show comments,
    // nor files like segmentum.toml.
    let abs = root.join(rel);
    let changed = sectorforge::fs::read_to_string(&abs).is_ok_and(|now| now != before);
    if changed || project_io::reload_changes(state, rel, &before) == Some(true) {
        return Err("this file was also changed in another tab or by another program. Copy your lines, save the project, press Revert, and add them again.".into());
    }

    if rel == "sectorforge.toml" {
        if let Some(file) = project_io::unsaved_list_left_out(state, &text) {
            return Err(format!(
                "{file} has unsaved changes. Save the project first, then this file."
            ));
        }
    }

    // Keep the typed catalogs in sync with the hand edit. First, because a file that
    // they cannot read would keep the project from opening, and the next save of the
    // project would replace it.
    project_io::reload_catalog(state, rel, &text).map_err(|Parse { message, .. }| {
        format!("cannot be read — fix before saving: {message}")
    })?;

    project_io::atomic_write(&abs, text.as_bytes()).map_err(|e| e.to_string())?;
    if let Some(b) = state.toml_editor.open.get_mut(rel) {
        b.mark_saved();
        b.revalidate();
    }
    state.dirty_files.remove(rel);
    project_io::refresh_watcher_baseline(state, rel);
    Ok(())
}

/// §PF5: "Save all". Flushes every dirty editor buffer (validating each), then
/// runs the full `save_project` pass so catalog-derived files and the sector
/// JSON are persisted too. A text that is refused stays open, the rest is saved.
pub fn save_all(state: &mut BuilderState) -> Result<(), String> {
    let dirty: Vec<String> = state
        .toml_editor
        .open
        .iter()
        .filter(|(_, b)| b.is_dirty())
        .map(|(k, _)| k.clone())
        .collect();
    let refused: Vec<String> = dirty
        .iter()
        .filter_map(|rel| Some(format!("{rel}: {}", save_one(state, rel).err()?)))
        .collect();
    project_io::save_project(state).map_err(|e| e.to_string())?;
    if refused.is_empty() {
        Ok(())
    } else {
        Err(refused.join("\n"))
    }
}

// ── Syntax highlighting ──────────────────────────────────────────────────────

/// Build a [`LayoutJob`] that tints a TOML document: comments, `[section]`
/// headers, `key =` names, and quoted strings each get their own colour. The
/// tokenizer is line-based — cheap and good enough for a config editor.
fn highlight(text: &str, style: &egui::Style) -> LayoutJob {
    let font = TextStyle::Monospace.resolve(style);
    let normal = style.visuals.text_color();
    let readable = |r, g, b| {
        palette::readable_on(
            Color32::from_rgb(r, g, b),
            &[style.visuals.extreme_bg_color],
        )
    };
    let palette = Palette {
        comment: readable(106, 153, 85),
        header: readable(86, 156, 214),
        key: readable(156, 220, 254),
        string: readable(206, 145, 120),
        punct: readable(150, 150, 150),
        normal,
    };

    let mut job = LayoutJob::default();
    for line in text.split_inclusive('\n') {
        highlight_line(&mut job, line, &font, &palette);
    }
    job
}

struct Palette {
    comment: Color32,
    header: Color32,
    key: Color32,
    string: Color32,
    punct: Color32,
    normal: Color32,
}

fn highlight_line(job: &mut LayoutJob, raw: &str, font: &FontId, p: &Palette) {
    // Split off a trailing newline so it is always emitted as plain text.
    let (line, newline) = match raw.strip_suffix('\n') {
        Some(body) => (body, "\n"),
        None => (raw, ""),
    };

    let trimmed = line.trim_start();
    let indent = &line[..line.len() - trimmed.len()];
    seg(job, indent, p.normal, font);

    if trimmed.starts_with('#') {
        seg(job, trimmed, p.comment, font);
    } else if trimmed.starts_with('[') {
        // `[section]` or `[[array]]` header. Colour the bracketed span; emit
        // any trailing inline comment in comment colour.
        match trimmed.find('#') {
            Some(h) => {
                seg(job, &trimmed[..h], p.header, font);
                seg(job, &trimmed[h..], p.comment, font);
            }
            None => seg(job, trimmed, p.header, font),
        }
    } else if let Some(eq) = trimmed.find('=') {
        seg(job, &trimmed[..eq], p.key, font);
        seg(job, "=", p.punct, font);
        highlight_value(job, &trimmed[eq + 1..], font, p);
    } else {
        seg(job, trimmed, p.normal, font);
    }

    seg(job, newline, p.normal, font);
}

/// Colour the value half of a `key = value` line. Quoted strings get the string
/// colour; an unquoted trailing `# comment` gets the comment colour.
fn highlight_value(job: &mut LayoutJob, value: &str, font: &FontId, p: &Palette) {
    let has_quote = value.contains('"') || value.contains('\'');
    if !has_quote {
        if let Some(h) = value.find('#') {
            seg(job, &value[..h], p.normal, font);
            seg(job, &value[h..], p.comment, font);
            return;
        }
        seg(job, value, p.normal, font);
        return;
    }
    // String-bearing value: tint the whole thing as a string. Good enough for a
    // line-based highlighter without a full TOML lexer.
    seg(job, value, p.string, font);
}

fn seg(job: &mut LayoutJob, text: &str, color: Color32, font: &FontId) {
    if text.is_empty() {
        return;
    }
    job.append(
        text,
        0.0,
        TextFormat {
            font_id: font.clone(),
            color,
            ..Default::default()
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use camino::Utf8Path;

    #[test]
    fn is_toml_matches_extension_case_insensitively() {
        assert!(is_toml("data/factions/factions.toml"));
        assert!(is_toml("FOO.TOML"));
        assert!(!is_toml("out/sector.json"));
        assert!(!is_toml("README"));
    }

    #[test]
    fn file_name_takes_leaf() {
        assert_eq!(file_name("data/worlds/worlds.toml"), "worlds.toml");
        assert_eq!(file_name("sectorforge.toml"), "sectorforge.toml");
    }

    /// A saved project with `relations.toml` open as text.
    fn open_text(root: &Utf8Path) -> BuilderState {
        let mut state = BuilderState::new_blank("s", "S", "seed", 4, 4);
        state.config.inputs.relations = Some("relations.toml".into());
        state.data_catalogs.relations = Some(Default::default());
        project_io::save_project_as(&mut state, root).unwrap();
        state.selected_file = Some("relations.toml".into());
        ensure_selected_open(&mut state).unwrap();
        state
    }

    #[test]
    fn a_text_does_not_take_back_a_change_from_elsewhere() {
        let dir = tempfile::tempdir().unwrap();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        let mut state = open_text(root);
        let open = state.toml_editor.open.get_mut("relations.toml").unwrap();
        open.buffer.push_str("# mine");
        let relations = state.data_catalogs.relations.as_mut().unwrap();
        relations.feed_conflict = !relations.feed_conflict;
        let changed = format!("feed_conflict = {}", relations.feed_conflict);

        assert!(save_one(&mut state, "relations.toml").is_err());
        assert!(save_all(&mut state).is_err());
        // The change of the panel is saved, and the text is still there to copy.
        let saved = sectorforge::fs::read_to_string(root.join("relations.toml")).unwrap();
        assert!(saved.contains(&changed), "{saved}");
        let open = &state.toml_editor.open["relations.toml"];
        assert!(open.buffer.ends_with("# mine"));
        assert!(state.has_unsaved_changes());
    }

    #[test]
    fn a_text_does_not_overwrite_what_the_panels_do_not_show() {
        let dir = tempfile::tempdir().unwrap();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        let mut state = open_text(root);
        // The settings do not name this one.
        std::fs::write(root.join("segmentum.toml"), "title = \"S\"\n").unwrap();
        state.selected_file = Some("segmentum.toml".into());
        ensure_selected_open(&mut state).unwrap();
        for rel in ["segmentum.toml", "relations.toml"] {
            let file = root.join(rel);
            let theirs = format!("# theirs\n{}", std::fs::read_to_string(&file).unwrap());
            std::fs::write(&file, &theirs).unwrap();
            let open = state.toml_editor.open.get_mut(rel).unwrap();
            open.buffer.push_str("# mine");
            assert!(save_one(&mut state, rel).is_err(), "{rel}");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), theirs);
        }
    }

    #[test]
    fn a_line_typed_into_any_file_of_a_project_is_saved() {
        let example = Utf8Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/m42_project");
        let dir = tempfile::tempdir().unwrap();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        let files = sectorforge::load_project(&example).unwrap().input_digests;
        assert!(files.len() > 9, "{files:?}");
        for rel in files.keys() {
            std::fs::create_dir_all(root.join(rel).parent().unwrap()).unwrap();
            std::fs::copy(example.join(rel), root.join(rel)).unwrap();
        }

        let mut state = project_io::open_project(root).unwrap();
        for rel in files.keys() {
            state.selected_file = Some(rel.into());
            ensure_selected_open(&mut state).unwrap();
            let open = state.toml_editor.open.get_mut(rel).unwrap();
            open.buffer.push_str("\n# mine");
        }
        save_all(&mut state).unwrap();
        for rel in files.keys() {
            let saved = std::fs::read_to_string(root.join(rel)).unwrap();
            assert!(saved.ends_with("# mine"), "{rel}");
        }
    }

    #[test]
    fn no_save_loses_an_open_text() {
        let dir = tempfile::tempdir().unwrap();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        let mut state = open_text(root);

        // TOML, but nothing that the program can read.
        let wrong = "[relations]\nfeed_conflict = \"maybe\"\n";
        let open = state.toml_editor.open.get_mut("relations.toml").unwrap();
        open.buffer = wrong.into();
        assert!(save_all(&mut state).is_err());
        assert!(project_io::open_project(root).is_ok());
        // The Save for the panels does not take the text for saved.
        project_io::save_project(&mut state).unwrap();
        assert_eq!(state.toml_editor.open["relations.toml"].buffer, wrong);
        assert!(state.has_unsaved_changes());

        let right = "# by hand\n[relations]\nfeed_conflict = false\n";
        let open = state.toml_editor.open.get_mut("relations.toml").unwrap();
        open.buffer = right.into();
        save_all(&mut state).unwrap();
        assert_eq!(state.toml_editor.open["relations.toml"].buffer, right);
        assert!(!state.has_unsaved_changes());

        // A later change in a panel is in the open text, too.
        let relations = state.data_catalogs.relations.as_mut().unwrap();
        relations.feed_conflict = true;
        project_io::save_project(&mut state).unwrap();
        let text = &state.toml_editor.open["relations.toml"].buffer;
        assert!(text.contains("feed_conflict = true"), "{text}");
    }

    #[test]
    fn an_open_text_shows_what_another_program_wrote() {
        let dir = tempfile::tempdir().unwrap();
        let root = Utf8Path::from_path(dir.path()).unwrap();
        let mut state = open_text(root);
        let file = root.join("relations.toml");
        // Only a comment is new, so nothing changes in the panels.
        let theirs = format!("# theirs\n{}", std::fs::read_to_string(&file).unwrap());
        std::fs::write(&file, &theirs).unwrap();
        let old = [("relations.toml".into(), std::time::UNIX_EPOCH)].into();
        let watcher = crate::builder::file_watcher::FileWatcher::new(root.into(), old);
        state.file_watcher = Some(watcher);
        std::thread::sleep(std::time::Duration::from_millis(1100)); // one look a second
        project_io::drain_watcher_events(&mut state);
        assert_eq!(state.toml_editor.open["relations.toml"].buffer, theirs);

        // A text with lines of its own stays, and stays unsaved.
        let open = state.toml_editor.open.get_mut("relations.toml").unwrap();
        open.buffer.push_str("# mine");
        std::fs::write(&file, "[relations]\nfeed_conflict = true\n").unwrap();
        super::super::conflict_resolver::reload(&mut state, "relations.toml");
        assert!(
            state
                .data_catalogs
                .relations
                .as_ref()
                .unwrap()
                .feed_conflict
        );
        let open = &state.toml_editor.open["relations.toml"];
        assert!(open.buffer.ends_with("# mine"));
        assert!(state.has_unsaved_changes());
    }

    #[test]
    fn highlight_emits_full_text() {
        let src = "# comment\n[section]\nkey = \"value\"\nn = 3 # trailing\n";
        let job = highlight(src, &egui::Style::default());
        // The concatenated sections must reproduce the input byte-for-byte.
        assert_eq!(job.text, src);
    }
}

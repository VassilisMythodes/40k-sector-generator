# WEBPAGE.md — Put the sector generator on a web page

Everything needed to publish the generator on GitHub Pages, so people can make
sectors in a browser without installing anything. The code is in this file too:
[section 9](#9-the-code) is a set of patches that one command applies. None of it is
applied to the project yet.

Written on 25 December 2026 for commit `9f54516`, and tested on Windows by following
this file in a fresh copy of the project. **Not tested:** the publishing step on
GitHub, Safari, real phones and slow computers.

## 1. What visitors get

A form with a preset, a size and a seed. It shows the sector as an interactive map and
offers it as `sector.html`, `sector.json` and `sector.md`. The page address holds the
three settings, so sending someone the address gives them the same sector.

- Sectors are made on the visitor's own computer. Nothing is uploaded.
- The same preset, size and seed give the same sector as the desktop program.
- The first visit downloads about 1 MB. On a fast PC a 16 x 16 sector takes about half a
  second and a 48 x 48 sector up to 2 seconds.

The page does not edit sectors, open your own project files, search seeds, build a
segmentum, or make PNG and SVG files and the extra reports (people, sites, hooks,
missions, gazetteer). The desktop apps still do. [Section 8](#8-other-options) describes a
simpler option and a bigger one.

## 2. Before you start

- **Rust 1.88 or newer.** `rustc --version` shows yours and `rustup update stable` updates
  it. The locked `image` library no longer builds with 1.87.
- **Node.js 22.7 or newer**, for the check in section 5.
- **Python**, or any other program that can serve a folder over HTTP.
- **No unsaved work in the project:** `git status` says there is nothing to commit.

## 3. Apply the code

Run these in the project folder:

```powershell
git switch -c web-page
git apply --ignore-whitespace --whitespace=nowarn WEBPAGE.md
cargo check -p sectorforge-web
git add -A
git commit -m "Add the web page"
```

- `git apply` skips the text in this file and applies the patches. The two options let it
  work with both Windows and Unix line endings.
- `cargo check` adds the new crate to `Cargo.lock`, so that the commit includes it.
- `git add` may warn that line endings will be replaced. That is harmless.

On Windows, once that commit has worked, rewrite your files with the line endings that the
new `.gitattributes` asks for. `git reset --hard` discards uncommitted work, so do not run
it before the commit.

```powershell
git rm -rq --cached .
git reset --hard
```

If git says that a patch does not apply, it has changed nothing. Either the patches are
already in, or the project has changed since `9f54516`. In the second case run this instead:

```powershell
git apply --reject --ignore-whitespace --whitespace=nowarn WEBPAGE.md
```

It makes every change that still fits and leaves the others in `.rej` files for you to make
by hand; section 9 says what each one is for. A file that you have moved, renamed or deleted
gets no `.rej` file, only a line that starts with `error:`, so read the output too. Delete
the `.rej` files before `git add -A`, or they are committed too.

## 4. Build it and try it

```powershell
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
cargo build --release -p sectorforge-web --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir web/site/dist target/wasm32-unknown-unknown/release/sectorforge_web.wasm
python -m http.server 8000 --bind 127.0.0.1 --directory web/site
```

Open <http://localhost:8000>. A sector appears without pressing anything. The last command
keeps running: leave it open, use a second window for section 5, and press Ctrl+C in the
first one when you have finished.

- The `wasm-bindgen` tool must have the same version as the `wasm-bindgen` library in
  `Cargo.lock`. If it does not, it stops and says which version it needs.
- Its warning about a missing `target_features` section is harmless. So are the warnings of
  `cargo install` about yanked packages and future versions of Rust; keep `--locked`.
- **Do not publish this build.** It contains the folder paths of your PC, including your
  account name. Git already ignores every folder named `dist`, and GitHub makes its own
  build.
- The *Licences* link works only on the published page, because GitHub writes that file.

## 5. Check it

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --no-fail-fast
cargo srun random --baseline m42-classic --width 16 --seed ci --out target/parity --formats json
node web/parity.mjs m42-classic 16 ci target/parity/out/sector.json
```

The last command must print `web and desktop agree`. Delete the folder `target/parity`
before you repeat the last two commands.

- With Rust 1.101 the `clippy` command fails with or without these changes, because newer
  versions of Rust warn about more things. Run it again without `-- -D warnings`, and check
  that no warning is about a file in `web/`.
- On Windows three tests fail with or without these changes, because they expect
  Unix-style paths: `read_relative_rejects_escaping_paths`,
  `save_list_load_round_trip_under_examples` and
  `project_with_no_sector_errors_and_lists_paths`.
- A fresh clone lacks the pictures that git ignores. Without `sectorpic.png` the desktop
  apps do not build, and without the five in `gui-core/tests/goldens/map` the test
  `map_snapshots_match_goldens` fails. Copy them in, or use
  `-p sectorforge -p sectorforge-web` instead of `--workspace`.

Then try the page itself:

1. Generate once with each preset and each size.
2. Click a system. Its worlds and factions appear beside the map.
3. Drag and zoom the map.
4. Download the three files and open `sector.html`.
5. Open the page address in a second tab. It shows the same sector.
6. Make the window as narrow as a phone. The details move below the map.

## 6. Before you publish

- **Rights.** The presets use the Warhammer 40,000 setting. Read the *Intellectual Property
  Guidelines* on Games Workshop's [legal page](https://www.warhammer.com/en-GB/legal) and
  decide whether you are happy to publish. They set separate rules for games and apps, for
  fan sites and for generative AI. Keep the "unofficial" line at the bottom of the page.
- **Licences.** The libraries inside the page ask for their licence texts to be passed on.
  The workflow collects them into `licences.txt`, which the page links to.
- **Project notes.** Add `web/` to the crate lists in `README.md` and `CLAUDE.md`, and the
  `u64` rule from section 7 to the determinism rules in `CLAUDE.md`.

## 7. Publish

1. On GitHub, open **Settings → Pages** and set **Source** to **GitHub Actions**. Do this
   first, or the publishing step fails.
2. Merge the branch and push it:

   ```powershell
   git switch main
   git merge web-page
   git push
   ```

3. Watch the `pages` workflow in the **Actions** tab. It builds the page, checks that it
   makes the same sector as the desktop program, and publishes it. Every later push to
   `main` does the same.
4. Open the address shown in **Settings → Pages**, and repeat the page checks from
   section 5 there and on a phone.

The `pages` workflow does not depend on the other checks in `ci.yml`. When this was written
those already failed on `main`, so a red cross beside your commit does not mean that
publishing failed. Look at the `pages` run.

To take the page down, open **Settings → Pages**, click the three dots beside the site's
address and choose **Unpublish site**. Then open the **Actions** tab, click `pages` on the
left, click the three dots and choose **Disable workflow**. Otherwise the next push publishes
it again.

### Keeping it working

- **Engine changes.** Draw random numbers over `u64`, never `usize`. Keep the disk,
  `std::time`, threads and the process id out of generation. Mistakes still compile and
  fail only in the browser; the workflow's check stops most of them from being published.
- **Presets and sizes.** The page has its own list in `web/site/index.html`. A new preset
  needs a line there. The sizes stop at 48 x 48 because the map file gets heavy: at 80 x 80
  it is about 57 MB.
- **Old links.** A link always uses the current generator. If a later change alters
  generation, old links show a different sector. The downloaded files do not change.
- **After an update,** a visitor can get a mix of old and new files for up to 10 minutes.
  Reloading after that fixes it.
- **Traffic.** GitHub Pages allows about 100 GB a month, or roughly 100,000 first visits.
- **This file.** Once the code is on `main`, delete sections 3 and 9 and the first two
  paragraphs. They are needed only once.

## 8. Other options

### 8.1 Only ready-made maps

This is the simplest option and needs no web build. Visitors look at maps that you made;
they cannot make their own. Read section 6 first here too.

1. Repair the exported map, or it is squeezed into a narrow column. This command applies
   only that patch (9.4). Skip it if you have already applied the whole code.

   ```powershell
   git apply --ignore-whitespace --whitespace=nowarn --include="src/export/html_export*" --include="tests/goldens/html*" WEBPAGE.md
   ```

2. Make the maps, each with its own seed and its own `--out` folder. The map is the file
   `out/sector.html` in that folder. It shows what the GM knows, including hidden factions.

   ```powershell
   cargo srun random --baseline m42-classic --width 16 --seed my-seed --out target/map-one --formats html
   ```

3. On GitHub, create a new public repository. Upload the maps under names of your choice,
   and a file `index.html` that links to them:

   ```html
   <!doctype html>
   <meta charset="utf-8">
   <meta name="viewport" content="width=device-width, initial-scale=1">
   <title>Sector maps</title>
   <a href="map-one.html">First sector</a>
   ```

4. In that repository open **Settings → Pages**. Set **Source** to **Deploy from a branch**,
   choose `main` and `/ (root)`, and click **Save**.

### 8.2 The whole builder in a browser (not ready)

A trial version of the builder ran in Chrome and Firefox, with generating, editing and undo.
It is not ready for the public, and its code is not in this file. This is what it needed:

1. **Start-up.** Use eframe's web runner for `wasm32`, and load the window icon on the
   desktop only.
2. **File dialogs.** The dialog library (`rfd`) has no folder picker in a browser, and the
   blocking calls the builder makes in 15 places do not exist there. Replace them with an
   upload and a download.
3. **Files.** Put an in-memory file system, with the presets built in, behind the
   `std::fs` calls.
4. **Clock, process id and threads.** Use `web_time` for the clock and 0 for the process
   id. Leave out the file watcher, and run the six background jobs without threads.
5. **Saving.** Keep the project in the browser's IndexedDB (`localStorage` is too small),
   warn before the tab closes with unsaved edits, and offer the project as a `.zip`.
6. **Building.** Use `trunk` with `data-wasm-opt="0"`. The release profile strips
   information that `wasm-opt` needs.

Still unsolved:

- Long jobs freeze the tab with no progress bar. On a fast PC, making a sector takes under
  1 second at 32 x 32, 1 to 3 seconds at 48 x 48, and 9 to 24 seconds at 80 x 80. A seed
  search with the default settings takes half a minute or more. Moving these jobs to a worker
  should fix it; that has not been tried.
- The map needs a window about 1280 pixels wide, and a screen reader finds nothing to read.
- The file pickers for comparing sectors and opening a segmentum are not connected.
- Exporting a preset project with the default settings makes 0.2 to 2.4 GB of files,
  depending on the preset.
- A crash leaves a frozen page with no message.
- The licence texts of four built-in fonts are missing.
- The first visit downloads about 4.4 MB.

## 9. The code

Each block below is a normal git patch. The headings say what it is for.

### 9.1 Same line endings everywhere

The exported page and the presets are fingerprinted, and the tests compare stored files byte
for byte, so a Windows copy must not turn their line endings into Windows ones.

```diff
diff --git a/.gitattributes b/.gitattributes
new file mode 100644
index 0000000..bb9f125
--- /dev/null
+++ b/.gitattributes
@@ -0,0 +1,5 @@
+# These files are compiled in or fingerprinted, so they need the same line endings everywhere.
+*.toml text eol=lf
+*.js text eol=lf
+*.css text eol=lf
+tests/goldens/* text=auto eol=lf
```

### 9.2 Let the engine work without a disk or a system clock

A browser has no project folder, so `load_project_with` and `load_random_project` read
their files through a function that the caller supplies. `load_project` works as before.
`web-time` replaces a clock that crashes in a browser and is the ordinary clock on the
desktop. `rand` loses its default features because one of them does not build for the web;
the engine never used it.

```diff
diff --git a/Cargo.toml b/Cargo.toml
index 1f96566..3f5c4df 100644
--- a/Cargo.toml
+++ b/Cargo.toml
@@ -5,7 +5,7 @@ edition.workspace = true
 rust-version.workspace = true
 
 [workspace]
-members = ["viewer", "gui-core", "builder"]
+members = ["viewer", "gui-core", "builder", "web"]
 
 # Shared package metadata for the root crate + every workspace member. These
 # three fields were identical across all four manifests; hoisting them here
@@ -57,8 +57,8 @@ serde.workspace = true
 serde_json.workspace = true
 toml.workspace = true
 thiserror.workspace = true
-rand = "0.8"
-rand_chacha = "0.3"
+rand = { version = "0.8", default-features = false }
+rand_chacha = { version = "0.3", default-features = false }
 blake3.workspace = true
 camino.workspace = true
 image.workspace = true
@@ -71,6 +71,8 @@ env_logger = "0.11"
 # FIX.txt §13: data-parallel candidate enumeration in src/search.rs. Order-
 # preserving collect keeps `SearchOutcome.near_misses` byte-deterministic.
 rayon = "1"
+# std::time::Instant panics on wasm32-unknown-unknown; on native this is a std re-export.
+web-time = "1"
 # docs/OPTIMIZE.txt G4: optional heap profiler. Off by default — zero cost in
 # normal builds. Enable with: `cargo build --features dhat-heap --bin dhat-profile`.
 dhat = { version = "0.3", optional = true }
diff --git a/src/gen/generation/mod.rs b/src/gen/generation/mod.rs
index e02be56..1c31869 100644
--- a/src/gen/generation/mod.rs
+++ b/src/gen/generation/mod.rs
@@ -7,7 +7,7 @@
 //! cancellation, and per-stage timings without touching the internals.
 
 use std::collections::{BTreeMap, BTreeSet};
-use std::time::Instant;
+use web_time::Instant;
 
 use crate::config::AppConfig;
 use crate::errors::SectorError;
diff --git a/src/loading/input.rs b/src/loading/input.rs
index 7b9f020..f76896a 100644
--- a/src/loading/input.rs
+++ b/src/loading/input.rs
@@ -61,11 +61,21 @@ pub struct ProjectInput {
 }
 
 pub fn load_project(project_dir: &Utf8Path) -> Result<ProjectInput, SectorError> {
+    load_project_with(project_dir, &|p| fs::read_to_string(p))
+}
+
+/// [`load_project`] over any file source, e.g. files embedded in the binary.
+pub fn load_project_with(
+    project_dir: &Utf8Path,
+    read: &dyn Fn(&Utf8Path) -> std::io::Result<String>,
+) -> Result<ProjectInput, SectorError> {
+    let read_relative = |root: &Utf8Path, rel: &str, digests: &mut BTreeMap<String, String>| {
+        read_relative(read, root, rel, digests)
+    };
     let root_dir = project_dir.to_path_buf();
     let config_path = root_dir.join("sectorforge.toml");
 
-    let config_text =
-        fs::read_to_string(&config_path).map_err(|e| SectorError::io(config_path.as_str(), e))?;
+    let config_text = read(&config_path).map_err(|e| SectorError::io(config_path.as_str(), e))?;
     let mut config: AppConfig = toml::from_str(&config_text)
         .map_err(|e| SectorError::config_parse(config_path.as_str(), e.to_string()))?;
 
@@ -87,16 +97,15 @@ pub fn load_project(project_dir: &Utf8Path) -> Result<ProjectInput, SectorError>
     let trimmed_rel = data_dir_rel.trim_end_matches('/');
     let toml_rel = format!("{}/{}", trimmed_rel, crate::worlds_toml::DEFAULT_FILENAME);
     let toml_path = data_dir.join(crate::worlds_toml::DEFAULT_FILENAME);
-    let bytes = fs::read(&toml_path).map_err(|e| SectorError::io(toml_path.as_str(), e))?;
-    digests.insert(toml_rel, blake3_of_bytes(&bytes));
+    let worlds_text = read(&toml_path).map_err(|e| SectorError::io(toml_path.as_str(), e))?;
+    digests.insert(toml_rel, blake3_of(&worlds_text));
 
-    let worlds_load =
-        crate::worlds::load_worlds_data(data_dir.as_std_path()).map_err(|source| {
-            SectorError::WorldDataLoad {
-                path: data_dir.to_string(),
-                source,
-            }
-        })?;
+    let worlds_load = crate::worlds_toml::parse_worlds_data(&worlds_text).map_err(|source| {
+        SectorError::WorldDataLoad {
+            path: data_dir.to_string(),
+            source,
+        }
+    })?;
     let crate::worlds::WorldsLoad {
         rows: world_rows,
         authored_features,
@@ -237,6 +246,7 @@ pub fn load_project(project_dir: &Utf8Path) -> Result<ProjectInput, SectorError>
 }
 
 fn read_relative(
+    read: &dyn Fn(&Utf8Path) -> std::io::Result<String>,
     root: &Utf8Path,
     rel: &str,
     digests: &mut BTreeMap<String, String>,
@@ -253,7 +263,7 @@ fn read_relative(
         ));
     }
     let abs = root.join(rel_path);
-    let text = fs::read_to_string(&abs).map_err(|e| SectorError::io(abs.as_str(), e))?;
+    let text = read(&abs).map_err(|e| SectorError::io(abs.as_str(), e))?;
     digests.insert(rel.to_string(), blake3_of(&text));
     Ok(text)
 }
diff --git a/src/worlds_toml.rs b/src/worlds_toml.rs
index 5559771..537997f 100644
--- a/src/worlds_toml.rs
+++ b/src/worlds_toml.rs
@@ -179,11 +179,15 @@ pub struct WorldsLoad {
 /// `authored_features` to `world_pool::apply_authored_features` so the
 /// structured pool overlays the row-derived one.
 pub fn load_worlds_data(data_dir: impl AsRef<Path>) -> Result<WorldsLoad, WorldError> {
-    let dir = data_dir.as_ref();
-    let toml_path = dir.join(crate::worlds_toml::DEFAULT_FILENAME);
-    let cfg = fs::read_to_string(&toml_path)
-        .map_err(WorldsTomlError::Io)
-        .and_then(|text| WorldsConfig::from_str(&text))
+    let toml_path = data_dir.as_ref().join(DEFAULT_FILENAME);
+    let text = fs::read_to_string(&toml_path)
+        .map_err(|e| WorldError::Invalid(format!("worlds.toml: {}", WorldsTomlError::Io(e))))?;
+    parse_worlds_data(&text)
+}
+
+/// [`load_worlds_data`] for text that is already in memory.
+pub fn parse_worlds_data(text: &str) -> Result<WorldsLoad, WorldError> {
+    let cfg = WorldsConfig::from_str(text)
         .map_err(|e| WorldError::Invalid(format!("worlds.toml: {e}")))?;
     let features = cfg
         .resolved_features()
```

### 9.3 Same seed, same sector

`usize` has 64 bits on the desktop and 32 in a browser, and the random library draws
differently for each. Drawing over `u64` gives the desktop result in both places, and
desktop output does not change. `random_sector.rs` also gets `load_random_project` here.
The last patch removes a rounding difference in the relations between factions.

```diff
diff --git a/src/gen/random_sector.rs b/src/gen/random_sector.rs
index 3cf97f3..7fb202c 100644
--- a/src/gen/random_sector.rs
+++ b/src/gen/random_sector.rs
@@ -340,9 +340,9 @@ fn build_random_config_inner(
     let density: f64 = rng.gen_range(0.25..=0.40);
     let system_count = ((density * cells_f).round() as i64).clamp(4, i64::from(cells)) as usize;
 
-    let min_worlds = rng.gen_range(1..=2usize);
-    let max_worlds = rng.gen_range(4..=7usize).max(min_worlds);
-    let world_feature_count = rng.gen_range(3..=5usize);
+    let min_worlds = rng.gen_range(1..=2u64) as usize;
+    let max_worlds = (rng.gen_range(4..=7u64) as usize).max(min_worlds);
+    let world_feature_count = rng.gen_range(3..=5u64) as usize;
 
     // Roll a placement style (0=uniform, 1=weighted, 2=clustered). The style
     // itself is no longer stored on the config; it only gates whether
@@ -382,7 +382,7 @@ fn build_random_config_inner(
     let mean_size = ((coverage_cells / f64::from(region_count)).round() as u32).max(base_size);
 
     let theme = crate::map_theme::BUILTIN_THEME_NAMES
-        [rng.gen_range(0..crate::map_theme::BUILTIN_THEME_NAMES.len())];
+        [rng.gen_range(0..crate::map_theme::BUILTIN_THEME_NAMES.len() as u64) as usize];
 
     // ── Assemble the config ─────────────────────────────────────────────────
     let slug = seed_slug(seed);
@@ -524,6 +524,31 @@ fn patch_regions_toml(text: &str, count: u32, mean_size: u32) -> String {
     out
 }
 
+/// The scaffold + roll + load steps of [`generate_random_sector_from_with_progress`]
+/// without a disk: `read` serves the baseline's data tree.
+pub fn load_random_project(
+    size: SectorSize,
+    seed: &str,
+    read: &dyn Fn(&Utf8Path) -> std::io::Result<String>,
+) -> Result<ProjectInput, SectorError> {
+    let mut rng = crate::rng::stage_rng(seed, "config", "");
+    let (config, count, mean_size) = build_random_config_inner(seed, size, &mut rng);
+    let toml_text = toml::to_string_pretty(&config).map_err(|e| {
+        SectorError::InvalidConfig(format!("serialising random sectorforge.toml: {e}"))
+    })?;
+    crate::input::load_project_with(Utf8Path::new(""), &|p| {
+        if p.ends_with("sectorforge.toml") {
+            return Ok(toml_text.clone());
+        }
+        let text = read(p)?;
+        Ok(if p.ends_with("regions.toml") {
+            patch_regions_toml(&text, count, mean_size)
+        } else {
+            text
+        })
+    })
+}
+
 /// [`generate_random_sector_from_with_progress`] with a no-op progress
 /// callback; see it for the baseline semantics.
 ///
diff --git a/src/gen/generation/placement.rs b/src/gen/generation/placement.rs
index dbae965..f349925 100644
--- a/src/gen/generation/placement.rs
+++ b/src/gen/generation/placement.rs
@@ -40,7 +40,7 @@ pub(super) fn place_systems_reroll(
     let mut rng = rng::stage_rng(&g.seed, "placement", &format!("sector{reroll_suffix}"));
     // Fisher-Yates with rng.gen_range — deterministic given seed.
     for i in (1..all.len()).rev() {
-        let j = rng.gen_range(0..=i);
+        let j = rng.gen_range(0..=i as u64) as usize;
         all.swap(i, j);
     }
 
@@ -61,7 +61,7 @@ pub(super) fn place_systems_reroll(
         let mut pool = all;
         while placed.len() < target && !pool.is_empty() {
             let idx = if !placed.is_empty() && rng.gen_bool(bias) {
-                let anchor = placed[rng.gen_range(0..placed.len())];
+                let anchor = placed[rng.gen_range(0..placed.len() as u64) as usize];
                 (0..pool.len())
                     .min_by_key(|&i| hex_distance(pool[i], anchor))
                     .unwrap()
diff --git a/src/gen/generation/systems.rs b/src/gen/generation/systems.rs
index 8424880..7d9dc5d 100644
--- a/src/gen/generation/systems.rs
+++ b/src/gen/generation/systems.rs
@@ -136,21 +136,21 @@ fn generate_base_name(names: &NameTables, index: usize, rng: &mut ChaCha8Rng) ->
         return format!("System {index}");
     }
     if !have_pairs {
-        let i = rng.gen_range(0..sys.single_names.len());
+        let i = rng.gen_range(0..sys.single_names.len() as u64) as usize;
         return sys.single_names[i].clone();
     }
     if !have_singles {
-        let pi = rng.gen_range(0..sys.prefixes.len());
-        let si = rng.gen_range(0..sys.suffixes.len());
+        let pi = rng.gen_range(0..sys.prefixes.len() as u64) as usize;
+        let si = rng.gen_range(0..sys.suffixes.len() as u64) as usize;
         return format!("{} {}", sys.prefixes[pi], sys.suffixes[si]);
     }
     // Both pools available — flip a coin.
     if rng.gen::<bool>() {
-        let i = rng.gen_range(0..sys.single_names.len());
+        let i = rng.gen_range(0..sys.single_names.len() as u64) as usize;
         sys.single_names[i].clone()
     } else {
-        let pi = rng.gen_range(0..sys.prefixes.len());
-        let si = rng.gen_range(0..sys.suffixes.len());
+        let pi = rng.gen_range(0..sys.prefixes.len() as u64) as usize;
+        let si = rng.gen_range(0..sys.suffixes.len() as u64) as usize;
         format!("{} {}", sys.prefixes[pi], sys.suffixes[si])
     }
 }
diff --git a/src/gen/generation/world_placement.rs b/src/gen/generation/world_placement.rs
index 74eabe2..b34b069 100644
--- a/src/gen/generation/world_placement.rs
+++ b/src/gen/generation/world_placement.rs
@@ -44,7 +44,7 @@ pub(super) fn generate_worlds_for_system(
     let world_count = if min_w == max_w {
         min_w
     } else {
-        sys_rng.gen_range(min_w..=max_w)
+        sys_rng.gen_range(min_w as u64..=max_w as u64) as usize
     };
 
     let mut used_world_types: BTreeSet<crate::worlds::WorldType> = BTreeSet::new();
@@ -252,14 +252,14 @@ fn pick_world_name(
             .replace("{roman}", &roman_numeral(world_index));
     }
 
-    let root = pool.roots[rng.gen_range(0..pool.roots.len())].clone();
+    let root = pool.roots[rng.gen_range(0..pool.roots.len() as u64) as usize].clone();
     let prefix = if !pool.prefixes.is_empty() && rng.gen::<f64>() < 0.4 {
-        Some(pool.prefixes[rng.gen_range(0..pool.prefixes.len())].clone())
+        Some(pool.prefixes[rng.gen_range(0..pool.prefixes.len() as u64) as usize].clone())
     } else {
         None
     };
     let suffix = if !pool.suffixes.is_empty() && rng.gen::<f64>() < 0.35 {
-        Some(pool.suffixes[rng.gen_range(0..pool.suffixes.len())].clone())
+        Some(pool.suffixes[rng.gen_range(0..pool.suffixes.len() as u64) as usize].clone())
     } else {
         None
     };
diff --git a/src/analysis/personae.rs b/src/analysis/personae.rs
index f903963..b9d6b61 100644
--- a/src/analysis/personae.rs
+++ b/src/analysis/personae.rs
@@ -764,7 +764,7 @@ fn pick_traits(
     if pool.is_empty() {
         return Vec::new();
     }
-    let count = rng.gen_range(1..=3.min(pool.len()));
+    let count = rng.gen_range(1..=3.min(pool.len() as u64)) as usize;
     let mut shuffled: Vec<&String> = pool.iter().collect();
     shuffled.shuffle(rng);
     let mut out: Vec<String> = shuffled.iter().take(count).map(|s| (*s).clone()).collect();
diff --git a/src/export/segmentum.rs b/src/export/segmentum.rs
index d56194e..7539848 100644
--- a/src/export/segmentum.rs
+++ b/src/export/segmentum.rs
@@ -748,7 +748,7 @@ fn stitch_pair(
         let mut bucket: Vec<(usize, usize, u32)> = pairs[bucket_start..i].to_vec();
         // Fisher-Yates shuffle on the bucket using the seeded RNG.
         for k in (1..bucket.len()).rev() {
-            let j = rng.gen_range(0..=k);
+            let j = rng.gen_range(0..=k as u64) as usize;
             bucket.swap(k, j);
         }
         for (ia, ib, units) in bucket {
diff --git a/src/analysis/relations/derive.rs b/src/analysis/relations/derive.rs
index d8576d5..35f3a26 100644
--- a/src/analysis/relations/derive.rs
+++ b/src/analysis/relations/derive.rs
@@ -598,7 +598,7 @@ pub(super) fn canonical_pair_idx<T: Ord>(a: T, b: T) -> (T, T) {
 }
 
 fn normalized_power(v: f32) -> f32 {
-    (v.max(0.0).ln_1p() * 12.0).clamp(0.0, 100.0)
+    (f64::from(v.max(0.0)).ln_1p() as f32 * 12.0).clamp(0.0, 100.0)
 }
 
 fn clamp_score(v: f32) -> u8 {
```

### 9.4 Repair the exported map

The page shows the engine's own `sector.html`. Today that file squeezes the map into the
narrow column meant for the details, does not fit a phone, ignores touch, and has a checkbox
that calls a missing function. These changes also improve the file that the desktop apps
export. The stored test fingerprint changes because the exported file does.

```diff
diff --git a/src/export/html_export.rs b/src/export/html_export.rs
index 20a9d12..8cf27cd 100644
--- a/src/export/html_export.rs
+++ b/src/export/html_export.rs
@@ -135,6 +135,7 @@ pub fn render_html(
         out,
         "<!doctype html>\n\
 <html lang=\"en\"><head><meta charset=\"utf-8\">\n\
+<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
 <meta name=\"generator\" content=\"sectorforge\">\n\
 <meta name=\"sector-id\" content=\"{id}\">\n\
 <title>sectorforge: {title}</title>\n\
@@ -142,8 +143,8 @@ pub fn render_html(
 </head><body>\n\
 <div id=\"app\">\n\
   <header id=\"hdr\"><span class=\"title\">{title}</span> <span class=\"edition\">{edition}</span></header>\n\
-  <aside id=\"side\"><div id=\"panel\">Click a system.</div></aside>\n\
   <main><canvas id=\"map\"></canvas></main>\n\
+  <aside id=\"side\"><div id=\"panel\">Click a system.</div></aside>\n\
   <footer id=\"ctl\">\n\
     <label>Heatmap <select id=\"heat\"></select></label>\n\
     <label><input type=\"checkbox\" id=\"factionFill\" checked>Faction fill</label>\n\
diff --git a/src/export/html_export/renderer.js b/src/export/html_export/renderer.js
index b029092..76b7b58 100644
--- a/src/export/html_export/renderer.js
+++ b/src/export/html_export/renderer.js
@@ -740,47 +740,59 @@ function buildFactionFilter(){
 }
 
 // ── Interaction ────────────────────────────────────────────────────────────
-let dragging = false, lastX = 0, lastY = 0, dragMoved = false;
-canvas.addEventListener("mousedown", e => {
-  dragging = true; dragMoved = false; lastX = e.clientX; lastY = e.clientY;
+const fingers = new Map();
+let start = null; // where a press began, until it turns into a drag
+canvas.addEventListener("pointerdown", e => {
+  if (e.button || e.ctrlKey) return; // a right-click (Ctrl+click on a Mac) may never send its pointerup
+  start = fingers.size ? null : [e.clientX, e.clientY];
+  fingers.set(e.pointerId, [e.clientX, e.clientY]);
   canvas.classList.add("dragging");
 });
-window.addEventListener("mouseup", e => {
-  if (!dragging) return;
-  dragging = false;
+for (const type of ["pointerup", "pointercancel"]) window.addEventListener(type, e => {
+  if (!fingers.delete(e.pointerId) || fingers.size) return;
   canvas.classList.remove("dragging");
-  if (!dragMoved){
-    const rect = canvas.getBoundingClientRect();
-    const x = (e.clientX - rect.left - state.tx) / state.scale;
-    const y = (e.clientY - rect.top  - state.ty) / state.scale;
-    const sys = pixelToOddR(x, y);
-    if (sys) selectSystem(sys.id);
-  }
+  if (!start || type === "pointercancel") return;
+  const rect = canvas.getBoundingClientRect();
+  const x = (e.clientX - rect.left - state.tx) / state.scale;
+  const y = (e.clientY - rect.top  - state.ty) / state.scale;
+  const sys = pixelToOddR(x, y);
+  if (sys) selectSystem(sys.id);
 });
-window.addEventListener("mousemove", e => {
-  if (!dragging) return;
-  const dx = e.clientX - lastX, dy = e.clientY - lastY;
-  if (Math.abs(dx) + Math.abs(dy) > 3) dragMoved = true;
-  state.tx += dx; state.ty += dy;
-  lastX = e.clientX; lastY = e.clientY;
-  draw();
+window.addEventListener("pointermove", e => {
+  const from = fingers.get(e.pointerId);
+  if (!from) return;
+  if (start && Math.abs(e.clientX - start[0]) + Math.abs(e.clientY - start[1]) > 6) start = null;
+  const before = span();
+  fingers.set(e.pointerId, [e.clientX, e.clientY]);
+  // Each finger moves the middle of the group by its share of the step.
+  state.tx += (e.clientX - from[0]) / fingers.size;
+  state.ty += (e.clientY - from[1]) / fingers.size;
+  const [a, b] = [...fingers.values()];
+  if (b) zoomAt((a[0] + b[0]) / 2, (a[1] + b[1]) / 2, span() / before);
+  else draw();
 });
 canvas.addEventListener("wheel", e => {
   e.preventDefault();
+  zoomAt(e.clientX, e.clientY, e.deltaY < 0 ? 1.15 : 1/1.15);
+}, {passive: false});
+function span(){
+  const [a, b] = [...fingers.values()];
+  return b && Math.hypot(a[0] - b[0], a[1] - b[1]) || 1;
+}
+function zoomAt(x, y, factor){
   const rect = canvas.getBoundingClientRect();
-  const mx = e.clientX - rect.left, my = e.clientY - rect.top;
-  const factor = e.deltaY < 0 ? 1.15 : 1/1.15;
-  const newScale = Math.max(0.2, Math.min(6, state.scale * factor));
+  const mx = x - rect.left, my = y - rect.top;
+  const newScale = Math.max(0.05, Math.min(6, state.scale * factor));
   state.tx = mx - (mx - state.tx) * (newScale / state.scale);
   state.ty = my - (my - state.ty) * (newScale / state.scale);
   state.scale = newScale;
   draw();
-}, {passive: false});
+}
 
 heatSel.addEventListener("change", () => { state.heat = heatSel.value; draw(); });
 factionFillBox.addEventListener("change", () => { state.factionFill = factionFillBox.checked; draw(); });
 showRoutesBox.addEventListener("change", () => { state.showRoutes = showRoutesBox.checked; draw(); });
-routeTopLevelBox.addEventListener("change", () => { state.routeTopLevel = routeTopLevelBox.checked; updatePanel(); draw(); });
+routeTopLevelBox.addEventListener("change", () => { state.routeTopLevel = routeTopLevelBox.checked; draw(); });
 showLabelsBox.addEventListener("change", () => { state.showLabels = showLabelsBox.checked; draw(); });
 window.addEventListener("resize", resize);
 
@@ -790,6 +802,7 @@ buildFactionFilter();
 // Centre + fit on first render.
 (function fit(){
   const rect = canvas.parentElement.getBoundingClientRect();
+  if (!rect.width || !rect.height) return requestAnimationFrame(fit); // a new frame can get its size later
   const horiz = state.hexSize * Math.sqrt(3);
   const vert = state.hexSize * 1.5;
   const w = 56 + horiz * (SECTOR.width + 0.5);
@@ -798,6 +811,6 @@ buildFactionFilter();
   state.scale = Math.min(sx, sy) * 0.92;
   state.tx = (rect.width  - w*state.scale)/2;
   state.ty = (rect.height - h*state.scale)/2;
+  resize();
 })();
-resize();
 })();
diff --git a/src/export/html_export/style.css b/src/export/html_export/style.css
index 7f6fbd2..0de8aff 100644
--- a/src/export/html_export/style.css
+++ b/src/export/html_export/style.css
@@ -5,7 +5,7 @@ html,body{height:100%;font-family:ui-monospace,monospace;font-size:13px}
 #hdr .title{font-size:16px;letter-spacing:.1em;text-transform:uppercase}
 #hdr .edition{font-size:11px;letter-spacing:.15em;text-transform:uppercase;opacity:.7}
 main{position:relative;overflow:hidden}
-#map{width:100%;height:100%;display:block;cursor:grab}
+#map{width:100%;height:100%;display:block;cursor:grab;touch-action:none}
 #map.dragging{cursor:grabbing}
 #side{overflow-y:auto;padding:10px 12px;border-left:1px solid currentColor}
 #side h2{font-size:13px;text-transform:uppercase;letter-spacing:.1em;margin:6px 0 4px}
@@ -22,3 +22,4 @@ main{position:relative;overflow:hidden}
 #filter .chip{padding:1px 5px;border:1px solid currentColor;border-radius:8px;cursor:pointer;font-size:10px;opacity:.6}
 #filter .chip.on{opacity:1}
 #filter .chip .sw{display:inline-block;width:8px;height:8px;border:1px solid #0008;margin-right:3px;vertical-align:middle}
+@media(max-width:700px){#app{height:auto;grid-template:auto 60vh auto auto/1fr}#hdr,#ctl{grid-column:1}#side{border-left:0;border-top:1px solid currentColor}}
diff --git a/tests/goldens/html_m42_default.blake3 b/tests/goldens/html_m42_default.blake3
index 55adb0b..7092c95 100644
--- a/tests/goldens/html_m42_default.blake3
+++ b/tests/goldens/html_m42_default.blake3
@@ -1 +1 @@
-c5de08b3a144408c3080bf0db006ce3abda127f2f2828716259777bae1cc748f
+90d6dcfeaf1bcb1b64906061d024cd67f5b798884c4f3b24f89405def6fc2ee6
```

### 9.5 The web crate

`build.rs` packs the presets into the program. `lib.rs` is the one function the page calls.
`worker.js` runs it beside the page, so the page stays responsive. `parity.mjs` is the check
from section 5.

```diff
diff --git a/web/Cargo.toml b/web/Cargo.toml
new file mode 100644
index 0000000..7722ca9
--- /dev/null
+++ b/web/Cargo.toml
@@ -0,0 +1,18 @@
+[package]
+name = "sectorforge-web"
+version.workspace = true
+edition.workspace = true
+rust-version.workspace = true
+
+[lib]
+crate-type = ["cdylib"]
+
+[dependencies]
+sectorforge = { path = ".." }
+camino.workspace = true
+serde_json.workspace = true
+toml.workspace = true
+wasm-bindgen = "0.2"
+
+[lints]
+workspace = true
diff --git a/web/build.rs b/web/build.rs
new file mode 100644
index 0000000..d2903de
--- /dev/null
+++ b/web/build.rs
@@ -0,0 +1,23 @@
+//! Embeds every file of `presets/` as `FILES: &[(path, text)]`.
+use std::{env, fs, path::Path};
+
+fn walk(dir: &Path, prefix: &str, out: &mut String) {
+    for entry in fs::read_dir(dir).unwrap() {
+        let path = entry.unwrap().path();
+        let name = format!("{prefix}{}", path.file_name().unwrap().to_str().unwrap());
+        if path.is_dir() {
+            walk(&path, &format!("{name}/"), out);
+        } else {
+            out.push_str(&format!("({name:?}, include_str!({path:?})),\n"));
+        }
+    }
+}
+
+fn main() {
+    println!("cargo:rerun-if-changed=../presets");
+    let presets = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../presets");
+    let mut out = String::from("static FILES: &[(&str, &str)] = &[\n");
+    walk(&presets, "", &mut out);
+    out.push_str("];\n");
+    fs::write(format!("{}/presets.rs", env::var("OUT_DIR").unwrap()), out).unwrap();
+}
diff --git a/web/src/lib.rs b/web/src/lib.rs
new file mode 100644
index 0000000..9607982
--- /dev/null
+++ b/web/src/lib.rs
@@ -0,0 +1,56 @@
+//! The engine behind one browser call. Presets are embedded, nothing touches a disk.
+use std::io;
+
+use camino::Utf8Path;
+use sectorforge::input::load_project_with;
+use sectorforge::random_sector::{load_random_project, SectorSize};
+use wasm_bindgen::prelude::*;
+
+include!(concat!(env!("OUT_DIR"), "/presets.rs"));
+
+#[wasm_bindgen]
+extern "C" {
+    #[wasm_bindgen(js_namespace = console, js_name = error)]
+    fn console_error(s: &str);
+}
+
+fn file(path: &str) -> Option<&'static str> {
+    FILES.iter().find(|(p, _)| *p == path).map(|(_, t)| *t)
+}
+
+/// A preset's own file, else the file of the preset it inherits from.
+fn read(preset: &str, path: &Utf8Path) -> io::Result<String> {
+    let path = path.as_str().replace('\\', "/");
+    let base = file(&format!("{preset}/preset.toml"))
+        .and_then(|t| toml::from_str::<sectorforge::presets::PresetMeta>(t).ok())
+        .and_then(|m| m.inherits);
+    file(&format!("{preset}/{path}"))
+        .or_else(|| file(&format!("{}/{path}", base?)))
+        .map(str::to_string)
+        .ok_or_else(|| io::ErrorKind::NotFound.into())
+}
+
+/// Returns `[html, json, markdown]`. `size` 0 keeps the preset's own layout,
+/// any other value rolls a random sector of that side from the preset's data.
+#[wasm_bindgen]
+pub fn generate(preset: &str, size: u32, seed: &str) -> Result<Vec<String>, String> {
+    std::panic::set_hook(Box::new(|info| console_error(&info.to_string())));
+    let reader = |p: &Utf8Path| read(preset, p);
+    let mut input = match size {
+        0 => load_project_with(Utf8Path::new(""), &reader),
+        dim => load_random_project(SectorSize::Custom { dim }, seed, &reader),
+    }
+    .map_err(|e| e.to_string())?;
+    input.config.generation.seed = seed.to_string();
+    let report = sectorforge::validate_project(&input).map_err(|e| e.to_string())?;
+    if !report.ok {
+        return Err(format!("{:?}", report.errors));
+    }
+    let html = input.config.outputs.html.clone();
+    let sector = sectorforge::generate_sector(input).map_err(|e| e.to_string())?;
+    Ok(vec![
+        sectorforge::html_export::render_html(&sector, &html).map_err(|e| e.to_string())?,
+        serde_json::to_string_pretty(&sector).map_err(|e| e.to_string())?,
+        sectorforge::render_sector_markdown(&sector),
+    ])
+}
diff --git a/web/site/index.html b/web/site/index.html
new file mode 100644
index 0000000..acb9d00
--- /dev/null
+++ b/web/site/index.html
@@ -0,0 +1,67 @@
+<!doctype html>
+<html lang="en">
+<meta charset="utf-8">
+<meta name="viewport" content="width=device-width, initial-scale=1">
+<title>Sectorforge</title>
+<link rel="icon" href="data:,">
+<style>
+  body { margin: 0; height: 100dvh; display: flex; flex-direction: column; font: 16px system-ui; }
+  form { display: flex; flex-wrap: wrap; gap: .5rem 1rem; align-items: center; padding: .5rem 1rem; }
+  iframe { flex: 1; border: 0; }
+  footer { padding: .25rem 1rem; font-size: .8rem; }
+</style>
+<form>
+  <label>Preset <select name="preset">
+    <option value="m42-classic">M42 Classic
+    <option value="dead-sector">Dead Sector
+    <option value="embattled-frontier">Embattled Frontier
+    <option value="mercantile-crossroads">Mercantile Crossroads
+  </select></label>
+  <label>Size <select name="size">
+    <option value="0">Preset layout
+    <option value="8">8 x 8
+    <option value="16">16 x 16
+    <option value="32">32 x 32
+    <option value="48">48 x 48
+  </select></label>
+  <label>Seed <input name="seed" required></label>
+  <button>Generate</button>
+  <button type="button" id="roll">New seed</button>
+  <output id="status"></output>
+  <span id="files"></span>
+</form>
+<iframe title="Sector map" sandbox="allow-scripts"></iframe>
+<footer>Unofficial fan project, not affiliated with or endorsed by Games Workshop. <a href="dist/licences.txt">Licences</a></footer>
+<script type="module">
+  const form = document.forms[0], status = document.getElementById('status'), files = document.getElementById('files');
+  let worker, frame = document.querySelector('iframe');
+  const roll = () => { form.seed.value = Array.from(crypto.getRandomValues(new Uint32Array(2)), n => n.toString(36)).join('-'); };
+  function run() {
+    const job = Object.fromEntries(new FormData(form));
+    history.replaceState(null, '', '#' + new URLSearchParams(job));
+    worker?.terminate(); // cancels a running job; a fresh worker also recovers from a crash
+    worker = new Worker('worker.js', { type: 'module' });
+    for (const link of files.children) URL.revokeObjectURL(link.href);
+    files.replaceChildren();
+    status.textContent = 'Generating...';
+    worker.onerror = e => { status.textContent = 'Failed: ' + (e.message || 'the generator could not be loaded. Reload the page.'); };
+    worker.onmessage = ({ data }) => {
+      if (typeof data === 'string') { status.textContent = 'Failed: ' + data; return; }
+      const [html, json, md] = data;
+      files.replaceChildren(...[['sector.html', html, 'text/html'], ['sector.json', json, 'application/json'], ['sector.md', md, 'text/markdown']].map(([name, text, type]) =>
+        Object.assign(document.createElement('a'), { textContent: name, download: name, href: URL.createObjectURL(new Blob([text], { type })), style: 'margin-right:1rem' })));
+      // a new element each time: no extra Back step, and the browser frees the old map
+      frame.replaceWith(frame = Object.assign(frame.cloneNode(), { srcdoc: html }));
+      status.textContent = 'Done.';
+    };
+    worker.postMessage(job);
+  }
+  form.onsubmit = e => { e.preventDefault(); run(); };
+  document.getElementById('roll').onclick = () => { roll(); run(); };
+  window.onhashchange = () => location.reload(); // a sector link opened while the page is already open
+  const link = new URLSearchParams(location.hash.slice(1));
+  for (const name of ['preset', 'size', 'seed']) if (link.has(name)) form[name].value = link.get(name);
+  if (!form.seed.value) roll();
+  run();
+</script>
+</html>
diff --git a/web/site/worker.js b/web/site/worker.js
new file mode 100644
index 0000000..39962da
--- /dev/null
+++ b/web/site/worker.js
@@ -0,0 +1,7 @@
+import init, { generate } from './dist/sectorforge_web.js';
+onmessage = async ({ data: { preset, size, seed } }) => {
+  try {
+    await init();
+    postMessage(generate(preset, +size, seed));
+  } catch (e) { postMessage(String(e)); }
+};
diff --git a/web/parity.mjs b/web/parity.mjs
new file mode 100644
index 0000000..04de297
--- /dev/null
+++ b/web/parity.mjs
@@ -0,0 +1,9 @@
+// node web/parity.mjs <preset> <size> <seed> <desktop sector.json>
+// Fails unless the page's engine writes the same file as the desktop program.
+import fs from 'node:fs';
+import init, { generate } from './site/dist/sectorforge_web.js';
+const [preset, size, seed, desktop] = process.argv.slice(2);
+await init({ module_or_path: fs.readFileSync(new URL('./site/dist/sectorforge_web_bg.wasm', import.meta.url)) });
+const same = generate(preset, +size, seed)[1] === fs.readFileSync(desktop, 'utf8');
+console.log(same ? 'web and desktop agree' : 'web and desktop DIFFER');
+process.exit(same ? 0 : 1);
```

### 9.6 The publishing workflow

```diff
diff --git a/.github/workflows/pages.yml b/.github/workflows/pages.yml
new file mode 100644
index 0000000..3b61335
--- /dev/null
+++ b/.github/workflows/pages.yml
@@ -0,0 +1,39 @@
+name: pages
+on:
+  push:
+    branches: [main]
+permissions:
+  contents: read
+  pages: write
+  id-token: write
+concurrency: pages
+jobs:
+  deploy:
+    runs-on: ubuntu-latest
+    environment: github-pages
+    steps:
+      - uses: actions/checkout@v4
+      - uses: dtolnay/rust-toolchain@stable
+        with:
+          targets: wasm32-unknown-unknown
+      - uses: Swatinem/rust-cache@v2
+      # The tool must have the same version as the wasm-bindgen library in Cargo.lock.
+      - run: cargo install wasm-bindgen-cli --locked --version "$(cargo pkgid wasm-bindgen | sed 's/.*@//')"
+      - run: cargo build --locked --release -p sectorforge-web --target wasm32-unknown-unknown
+      - run: wasm-bindgen --target web --out-dir web/site/dist target/wasm32-unknown-unknown/release/sectorforge_web.wasm
+      # The same seed must give the same sector on the desktop and on the page.
+      - run: |
+          cargo run --locked --profile quick --bin sectorforge -- random --baseline m42-classic --width 16 --seed ci --out "$RUNNER_TEMP/parity" --formats json
+          node web/parity.mjs m42-classic 16 ci "$RUNNER_TEMP/parity/out/sector.json"
+      # The libraries' licences ask for their text to travel with the program.
+      - run: |
+          cargo tree --locked -p sectorforge-web --target wasm32-unknown-unknown -e normal --prefix none --no-dedupe -f '{p} {l}' | grep -v '^sectorforge' | sort -u |
+          while read -r name version licence; do
+            printf '\n=== %s %s %s\n' "$name" "$version" "$licence"
+            cat ~/.cargo/registry/src/*/"$name-${version#v}"/{LICEN[CS]E,COPYING,NOTICE}* 2>/dev/null || true
+          done > web/site/dist/licences.txt
+          sed 's/<[^>]*>//g' "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" >> web/site/dist/licences.txt
+      - uses: actions/upload-pages-artifact@v3
+        with:
+          path: web/site
+      - uses: actions/deploy-pages@v5
```

### 9.7 The guide

```diff
diff --git a/GUIDE.md b/GUIDE.md
index 44deb3f..0b8bf95 100644
--- a/GUIDE.md
+++ b/GUIDE.md
@@ -4397,6 +4397,21 @@ In addition to the JSON-byte test in
   HashMap iteration-order leak or other nondeterminism reaching the
   rasteriser / PNG encoder.
 
+## 15. The web page (`web/`)
+
+[web/](web/) runs the generator in a browser. The
+[pages workflow](.github/workflows/pages.yml) publishes it on GitHub Pages after
+every push to `main`, once [web/parity.mjs](web/parity.mjs) has confirmed that the
+page and the desktop program make the same sector. [WEBPAGE.md](WEBPAGE.md) has the
+build and publishing steps.
+
+Two rules keep the page working when the engine changes:
+
+- **Draw random numbers over `u64`, never `usize`.** `usize` is 32 bits wide in a
+  browser, so a `usize` draw gives a different sector there.
+- **Generation must not use the disk, `std::time`, threads or the process id.** The
+  code still compiles for the web and fails only when the page runs.
+
 ## Random baselines (themed presets)
 
 `sectorforge random` builds a fully-randomised sector by scaffolding a preset's
```

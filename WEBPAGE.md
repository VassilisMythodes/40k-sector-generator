# WEBPAGE.md — Put the sector generator on a web page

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

## 8. Other options

### 8.1 Only ready-made maps

This is the simplest option and needs no web build. Visitors look at maps that you made;
they cannot make their own. Read section 6 first here too.

1. Make the maps, each with its own seed and its own `--out` folder. The map is the file
   `out/sector.html` in that folder. It shows what the GM knows, including hidden factions.

   ```powershell
   cargo srun random --baseline m42-classic --width 16 --seed my-seed --out target/map-one --formats html
   ```

2. On GitHub, create a new public repository. Upload the maps under names of your choice,
   and a file `index.html` that links to them:

   ```html
   <!doctype html>
   <meta charset="utf-8">
   <meta name="viewport" content="width=device-width, initial-scale=1">
   <title>Sector maps</title>
   <a href="map-one.html">First sector</a>
   ```

3. In that repository open **Settings → Pages**. Set **Source** to **Deploy from a branch**,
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

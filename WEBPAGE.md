# WEBPAGE.md — The programs on a web page

The published page: <https://vassilismythodes.github.io/40k-sector-generator/>

## 1. What visitors get

The three desktop programs, compiled from the same code, on three pages:

| Page | Desktop program | What is there |
|---|---|---|
| **Generator** (`index.html`) | `sectorforge` | A form with a preset, a size and a seed, and the sector as an interactive map. A list of ready reports and commands, and a line for typing any command of the [CLI reference](README.md#cli-reference). In a typed command `$SECTOR` stands for the sector on the page. |
| **Builder** (`builder.html`) | `sectorforge-builder` | The whole builder: all panels, undo, random and iterative sectors, seed search, segmentum, every export. |
| **Viewer** (`viewer.html`) | `sectorforge-viewer` | The whole viewer: all tabs, map and data editing, comparing, segmentum, every export. |

- Everything runs on the visitor's own computer. Nothing is uploaded, and a page that is open works
  on without a connection.
- The same input gives the same files as the desktop programs, byte for byte.
- An address can be shared. `#preset=m42-classic&size=16&seed=my-seed` after the address of the
  Generator makes the same sector for everyone. Links from the first version of the page still
  work.

### Files

A page cannot see the folders of a computer, so each visitor has files of their own inside the
page. They start with the presets and examples of this repository. The button **Files**, on every
page, lists them and can add a folder, single files or a `.zip`, open a project in the Builder or
Viewer, and download or delete it.

- Projects are kept in the visitor's browser, on that device only. Another browser or computer does
  not see them. Clearing the site data of the browser deletes them, a private window forgets them when
  it closes, and Safari deletes them after
  [seven days](https://webkit.org/tracking-prevention/) without a visit. Important work should be
  downloaded.
- Ctrl+S (Cmd+S on a Mac) saves in the Builder and in the Viewer. A project or a sector that was
  never saved asks for a name first.
- An export leaves as a download: one file as it is, a folder as a `.zip`.
- All open pages share the files. If one page changes a project that is open in another, the
  Builder reloads it or asks which version to keep, as it does on the desktop. The Viewer shows a
  note, and asks before a save replaces the version of the other page.

### What is different from the desktop

- **Speed.** A page is slower than the desktop. On one PC with other programs running, a 48 x 48
  sector took 1.6 seconds in place of 1.1, and an 80 x 80 sector 4 seconds in place of 2.8. The seed
  search uses one processor core on a page: 1,000 seeds took 32 to 52 seconds in place of 3.
- **Memory.** A page can use 4 GB at most. A map picture above about 130 megapixels is refused: a
  48 x 48 sector works at scale 5, a 64 x 64 sector at scale 4. SVG has no such limit. Neither a
  `.toml` file above 8 MB nor any file of about 2 GB can be opened. If other work runs out of memory,
  the page says so, and the saved files stay.
- **Folders.** The Builder and the Viewer never ask for a folder. Projects go to `/Projects`, and
  exports leave as a download.
- **Paths.** A project whose `world_data_dir` or output `directory` points outside its own folder
  works fully only on the desktop. On the page the Generator and the Builder refuse it with
  `path escapes project root`, and the Viewer shows its sector but leaves DATA-RAW empty.
- **Window.** The Builder and the Viewer need WebGL and a window about 1100 pixels wide. A phone
  shows them very small. A screen reader can read the Generator page and its reports, but not the
  Builder and the Viewer, which are drawn as a picture.
- **Development options.** `--screenshot` and the profiling tools exist only on the desktop.

The page needs a browser from 2023 or newer. It is tested in Chrome and Firefox, and Edge behaves
like Chrome. Safari has not been tried. The first visit loads about 2.4 MB for the Generator, 3.6 MB
for the Viewer and 5.3 MB for the Builder.

## 2. Before you start

- **Rust 1.94 or newer.** `rustc --version` shows yours and `rustup update stable` updates it.
- **Node.js 22 or newer.** It runs the build and the checks.
- **Python**, or any other program that serves a folder over HTTP and sends `.wasm` files as
  `application/wasm`.

## 3. Build it and try it

Once:

```powershell
rustup target add wasm32-unknown-unknown
```

```powershell
cargo install wasm-bindgen-cli --version 0.2.130 --locked
```

After every change:

```powershell
node web/build.mjs quick
```

```powershell
python -m http.server 8000 --bind 127.0.0.1 --directory web/site
```

Open <http://localhost:8000>. The last command keeps running: leave it open, use a second window for
the rest, and press Ctrl+C in the first one when you have finished. While it runs, a new
`node web/build.mjs quick` and a reload are enough to see a change.

- `quick` compiles in seconds after a small change. Without it the build takes several minutes and
  makes the smaller and faster files that visitors get.
- The `wasm-bindgen` tool must have the same version as the `wasm-bindgen` library in `Cargo.lock`.
  If it does not, it stops and says which version it needs.
- Its warning about a missing `target_features` section is harmless. So are the warnings of
  `cargo install` about yanked packages and future versions of Rust; keep `--locked`.
- Only presets and examples that Git knows get into the page. Run `git add` on a new one first.
- **Do not publish this build.** It contains the folder paths of your PC, including your account
  name. Git already ignores every folder named `dist`, and GitHub makes its own build.

## 4. Check it

The usual checks of the project:

```powershell
cargo fmt --all -- --check
```

```powershell
cargo clippy --workspace --all-targets -- -D warnings
```

```powershell
cargo test --workspace --no-fail-fast
```

Then three for the page, after `node web/build.mjs`:

```powershell
$env:CLIPPY_CONF_DIR='web'; cargo clippy --target wasm32-unknown-unknown -p sectorforge -p sectorforge-builder -p sectorforge-viewer --lib --bins -- -D warnings; $env:CLIPPY_CONF_DIR=$null
```

This finds calls that compile for a browser but fail there, such as `std::fs` or a thread. The list is
in [web/clippy.toml](web/clippy.toml).

```powershell
cargo build --profile quick --bin sectorforge; node web/parity.mjs target/quick/sectorforge.exe
```

This runs some 40 commands in the desktop program and in the page's build of it. It must end with
`Web and desktop agree`.

```powershell
node web/check.mjs "C:/Program Files/Google/Chrome/Application/chrome.exe"
```

This opens the three pages in Chrome without a window. They must start, make a sector, draw it and run
a job.

The `pages` workflow runs the same three on GitHub for every pull request. With a newer Rust than the
one in the workflow, `clippy` can fail because it warns about more things.

If you changed the page itself, also try it by hand, in Firefox too: make an edit in the Builder, save,
reload the page and open the project again; export a `.zip`; and look at the Generator at the width of a
phone.

## 5. Before you publish

- **Rights.** The presets use the Warhammer 40,000 setting. Read the *Intellectual Property
  Guidelines* on Games Workshop's [legal page](https://www.warhammer.com/en-GB/legal) and decide
  whether you are happy to publish. They set separate rules for games and apps, for fan sites and for
  generative AI. Keep the "unofficial" line at the top of the pages.
- **Licences.** The libraries and fonts inside the page ask for their licence texts to be passed on.
  The build collects them into `licences.txt`, which every page links to.

## 6. Publish

1. On GitHub, open **Settings → Pages** and set **Source** to **GitHub Actions**. This is needed only
   once.
2. Merge your branch into `main`. Every push to `main` builds the page, checks it and publishes it.
3. Watch the `pages` workflow in the **Actions** tab.
4. Open the published address and repeat the checks by hand from section 4 there. GitHub can still
   answer with the old files for up to 20 minutes.

The `pages` workflow does not depend on the other checks in `ci.yml`, so a red cross beside your commit
does not always mean that publishing failed. Look at the `pages` run.

To take the page down, open **Settings → Pages**, click the three dots beside the site's address and
choose **Unpublish site**. Then open the **Actions** tab, click `pages` on the left, click the three dots
and choose **Disable workflow**. Otherwise the next push publishes it again.

## 7. Keep it working

- **New features need no extra work** if they follow the rules in
  [GUIDE.md](GUIDE.md#152-rules-that-keep-the-page-working). A new panel, tab, command, preset or
  example appears on the page by itself. Only the form of the Generator has its own list of presets,
  in `web/site/index.html`, and its own list of ready commands, in `web/site/index.js`.
- **Old links.** A link always uses the current generator. If a later change alters generation, old links
  show a different sector. Kept and downloaded projects do not change.
- **Presets and examples.** A visitor who changed an example keeps their version when you publish a new
  one. **Files** can undo their changes.
- **Traffic.** GitHub Pages has a soft limit of 100 GB a month.

## 8. Another option: only ready-made maps

This is the simplest option and needs no web build. Visitors look at maps that you made; they cannot make
their own. Read section 5 first here too.

1. Make the maps, each with its own seed and its own `--out` folder. The map is the file `out/sector.html`
   in that folder. It shows what the GM knows, including hidden factions.

   ```powershell
   cargo srun random --baseline m42-classic --width 16 --seed my-seed --out target/map-one --formats html
   ```

2. On GitHub, create a new public repository. Upload the maps under names of your choice, and a file
   `index.html` that links to them:

   ```html
   <!doctype html>
   <meta charset="utf-8">
   <meta name="viewport" content="width=device-width, initial-scale=1">
   <title>Sector maps</title>
   <a href="map-one.html">First sector</a>
   ```

3. In that repository open **Settings → Pages**. Set **Source** to **Deploy from a branch**, choose `main`
   and `/ (root)`, and click **Save**.

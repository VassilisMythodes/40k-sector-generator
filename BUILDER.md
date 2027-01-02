# BUILDER.md — A new user's walkthrough

This guide takes a brand-new user through `sectorforge-builder` from the very
first launch to a small, complete sector they can re-open and export. It walks
through each capability in the order you would naturally need it, with no
assumptions about which button to click or which tab to look at next.

The target is a **tiny 8 × 8 sector with 5 systems**. (Every sector is square —
width always equals height.) That is small enough that
every step is visible at a glance and every panel is exercised at least once,
but big enough that subsectors, routes, factions, regions and conflict all have
something to act on. Once you have done it the long way, the rest of the
builder will feel familiar even though you have not touched most of its tabs.

Throughout this document:

- A **tab** is one of the buttons in the rail down the left edge of the window
  (PROJECT, MAP, SYSTEM, WORLD, FACTIONS, …).
- A **section** is a titled, framed box inside a tab — most are collapsing
  headers (click the title bar to open or close one), closed by default unless
  noted. Related controls are grouped into these bordered boxes.
- A **roster rail** is the scrollable list pinned to the left edge of the
  list-shaped tabs (World, System, Factions, Sites, Routes, Subsectors,
  Personae, Hooks, Missions, Validation, Invariants). You pick an entry
  in the rail and edit it in the **inspector** that fills the rest of the tab.
  On every one of these rails each entry is a selectable
  *plate*: it lifts subtly as the pointer passes over it and, once picked, carries
  a brass (accent-coloured) selection bar and a soft glow, so the current
  selection reads at a glance. (The colour follows the active theme — amber under
  Grimdark, crimson under Light, blue under Slate.) A name that is too long for the
  rail ends in `…`; hover it to read all of it. In the left nav rail the active tab
  is a dark, starry plate instead.
  Inspector and report tabs arrange their sections across two or three
  **columns** when the window is wide and fold them back into a single column
  when it is narrow, so you rarely scroll past a tall empty margin. A table that
  is too wide then scrolls sideways. Each tab keeps its own scroll position. The
  rail and the panel splitters are drag-resizable; the widths last until you close
  the builder.
- **Bespoke controls.** The single most important action on each panel — the
  *Regenerate* / *Apply preview* / *Export everything* / *Compose* / *Run search*
  kind of button (and **New project…** on PROJECT) — is painted as a **brass
  primary button**: it lifts and glows on hover and sinks when pressed, in the same
  accent colour as the plates (amber / crimson / blue by theme). Ordinary secondary
  actions stay as plain buttons, so the brass one always reads as *the* thing to
  click. Destructive actions go the other way: the **🗑 Delete** in a confirm dialog
  is a red **danger button** (it fills with the danger colour on hover), and its
  **Cancel** is a quiet **ghost button** that recedes until you point at it — so the
  dangerous choice never looks like the safe default. A few prominent on/off settings
  (on EXPORT, *Draw systems* and *Faction colours*) are **sliding toggles**
  rather than checkboxes.
- **The keyboard reaches everything you can press.** `Tab` goes to the next control
  and `Shift+Tab` back; a ring shows where you are, and the list scrolls along.
  Disabled buttons are passed over. While a question is open, `Tab` stays inside its
  window.
- Coordinates are written `(q, r)` — the axial hex grid coordinates used by the
  sector. `(0, 0)` is the top-left hex.
- Every panel speaks **plain language**. Field labels read in human terms
  ("Travel danger", "Spawn weight") — **hover any label** to see the underlying
  data field it maps to plus a one-line explanation, so you never have to guess
  what a control does. Dropdowns show friendly names with the raw key on hover.
  Where a field points at another entity (a faction, a system, a world), you pick
  from a **dropdown of what already exists** rather than retyping an id. Empty
  panels show a short italic note telling you what is missing and what to do next.
  Most edits are undoable with `Cmd+Z` / `Ctrl+Z`. A handful of destructive edits
  pop a small **confirm** dialog first. Some are *not* on the undo stack, and
  their dialog says "This can't be undone." in the danger colour: reverting to or
  deleting a snapshot, **Apply preview**, "Clear all overrides" on Subsectors,
  removing a Segmentum child or warp link, discarding the ITERATIVE wizard, and
  closing or replacing a project that has unsaved changes. The others can be undone:
  deleting a faction, a worlds.toml recipe row, a hand-written hook / mission /
  persona / site or a Relations rule. Each shows what will be lost above a quiet
  ghost **Cancel** and a red danger button: **🗑 Delete**, or a word that says what it
  does (**↩ Revert**, **Replace my sector**, **✖ Close**). In every dialog the cursor
  starts in the first field, **Enter** confirms and **Escape** cancels, but **Enter**
  never deletes anything. Whenever any dialog — a confirm, the New project / Random
  sector wizard, a message — is open, the page behind it **dims** and stops
  responding to clicks, so the dialog is unmistakably the focus; the dim fades in and
  out as the dialog opens and closes. (Only the small windows that a map opens, to ask
  for a name for example, leave the page as it is.)

If you are already comfortable with the broader pipeline, [GUIDE.md](GUIDE.md)
is the canonical engineering reference. This file is the new-user procedural
companion to it.

---

## 0. Before you start

To use the builder in a browser, skip to §0.3. There is nothing to build.

### 0.1 Build the binary

From a terminal in the project root:

```bash
cargo build --release -p sectorforge-builder
```

The first build pulls in `egui` and a number of other crates, so expect it to
take a couple of minutes. Subsequent builds are fast.

### 0.2 Launch the builder

Two equivalent invocations:

```bash
cargo run --release -p sectorforge-builder
cargo run --release -p sectorforge-builder -- --help     # see CLI flags
```

You can pass `--project <path>` to open an existing project directly; for this
walkthrough leave it off so we start from the empty splash.

### 0.3 Or open it in a browser

The same builder runs at
<https://vassilismythodes.github.io/40k-sector-generator/builder.html>. This
walkthrough applies there too, with a few differences
([WEBPAGE.md](WEBPAGE.md) describes the page):

- **Your projects are kept in the browser**, on this device only, under
  `/Projects`. A new project goes there without a question about a folder, and
  **Save** stores it there.
- **Open project…** shows the page's own list of projects, and **Save as…** asks
  for a name.
- **Exports leave as a download**, a `.zip` with the files in it. The buttons
  that choose an export folder are missing, because there is nothing to choose.
- The button **Files** at the top of the page lists what you have. There you add
  a project from your disk (a folder or a `.zip`) and download what you do not
  want to lose.
- **The address does the job of the launch flags.**
  `builder.html#project=/Projects/tutorial-sector` opens that project. The
  address follows the project you have open, so a reload opens it again.

### 0.4 What you should see

The builder's window has four obvious regions:

- A **cluster nav rail** down the left edge listing every tab grouped into
  **labeled clusters**, each a collapsible header: **BUILD** (Project · Map ·
  Subsectors · Regions · Routes), **ENTITIES** (System · World · Factions ·
  Sites), **POWER** (Control · Economy · Relations), **LORE** (History ·
  Personae · Hooks · Missions · Prose · Briefing), **ANALYZE** (Analytics ·
  Interestingness · Search · Diff), **OUTPUT** (Segmentum · Iterative · Export),
  and **CHECK** (Validation · Invariants — the diagnostics surfaces of §12). That
  is 27 tabs in all; don't be alarmed — most are derived views over the same
  sector and you only need a handful for a basic build.
- A **slim top bar** above the workspace with a `☰` button that hides or shows
  the nav rail (hide it to give a tab's own roster the full width), the
  back/forward chevrons (§13.2), and a dim `CLUSTER / Tab` breadcrumb of where
  you are. Above it are the theme menu and one tab for each open project. A tab
  shows at most 32 characters of the title (hover it for the whole title), with a
  `*` in front while the project has unsaved changes.
- The **active tab's panel** fills the area to the right of the nav rail. On a
  fresh launch it shows the PROJECT tab.
- A **status footer** that surfaces validation, invariants, and the health pip
  (a small coloured sign — green = clean, amber = warnings, red = error, a grey ring
  = not checked yet). The whole footer is set in **monospace** so its counters line
  up into a scannable strip, and each segment is coloured by state from the active
  theme. §12.1 explains it piece by piece.

The active tab is highlighted in the rail; click any other tab to switch.

---

## 1. Create the project

A *project* is a directory on disk holding your sector state plus the data
catalogues (worlds, factions, regions, …) it draws from. We start by making
one.

### 1.1 Open the wizard

1. Make sure the **PROJECT** tab is selected.
2. Click **New project…** at the top of the tab — it is the brass **primary
   button** here, the one obvious action while the project is empty.

A small modal dialog appears titled *New project* with five fields. Tick **Start
from the tutorial example** at the top to fill them in, or type:

| Field        | Set it to        | Meaning                                            |
|--------------|------------------|----------------------------------------------------|
| Project id   | `tutorial-sector`| Used as the folder name and as the sector id.      |
| Title        | `Tutorial Sector`| Human-readable title shown in legends and exports. |
| Seed         | `walkthrough-1`  | Deterministic RNG seed. Any string works.          |
| Width        | `8`              | Hexes across.                                      |
| Height       | `8`              | Hexes down. Locked to Width — sectors must be square. |

> **Sectors must be square.** The Width and Height fields are locked equal —
> editing one mirrors the other. The same lock applies to **Sector width** /
> **Sector height** in **PROJECT → Generation** (§G1) and to the Random sector
> wizard. A project whose `sectorforge.toml` asks for an impossible size (zero,
> unequal, or larger than 1024) still opens: a message names the problem, and
> **Generation** shows a red line until you correct the size. Until then an empty
> map has the longer side, or is 8 × 8 if no sector can have that. It takes the
> new size when you save the project and open it again.

### 1.2 Pick a destination on disk

Click **Choose folder & create…**. The OS file picker opens. Navigate to a
folder you want the project to live next to (e.g. your `Documents` folder) and
confirm. The builder will create a subfolder named after the project id
(`tutorial-sector/`) inside that folder. In a browser the button is **Create**,
and the project goes to `/Projects/tutorial-sector`. The id cannot be empty; `/`,
`\` and `:` in it become `_`, and dots at its start are dropped.

If the create succeeds the modal closes, the tab at the very top of the window
takes your project title, and the **Project tree** section in PROJECT lists every
file that was scaffolded:

- `sectorforge.toml` — your project config.
- `data/worlds/worlds.toml` — the world catalogue.
- `data/factions/factions.toml` — the faction roster.
- `data/regions/regions.toml` — warp-region templates.
- a few more catalogue files under `data/`.
- `out/sector.json` — your sector itself; empty at this point.

If you ever want to peek at one, open its folder in the tree and click the file
name — a `.toml` file opens in the **Files** editor (§PF2), the section just below
the tree (see §1.4).

### 1.3 Save now

The PROJECT tab has a **Save** button in its **Actions** box. Click it. This
writes the in-memory state out to the folder you chose. The builder does not save
by itself, so a save after every major step is a habit worth forming.

In the same box is **Save all** — the one-button "flush everything" (§PF5). It
saves every open file editor *and* the whole project (catalogues + sector) in a
single click. **Ctrl+S** (**Cmd+S** on macOS) does the same from every tab, also in
the middle of typing, and asks for a folder if the project has none yet. On the
SEGMENTUM tab it saves that document too, and asks for a name once if it is new. Plain
**Save** leaves the raw files that you are hand-editing (§1.4) open, unsaved and
marked.

A save leaves a file alone that already says the same, so its comments stay. A
list that the project did not have gets its usual file at your first edit (the
hooks go to `data/hooks.toml`) and is saved with the project.

If the sector was saved in another workspace, tab or program, the builder opens the
new version, says so, and undo starts again from there. With unsaved changes of your
own it asks instead: **Reload from disk** or **Keep in-memory edits**. No save
overwrites a change that you have not seen, nor a sector in the output folder that is
not open here; a message names the file.

> **Tip.** The status footer shows a `dirty` indicator whenever the in-memory
> state or an open raw file has changes that have not been written to disk. After
> **Save all** it should clear.

### 1.4 Edit raw config files and world data (PROJECT tab)

The PROJECT tab carries two editors directly under the **Project tree**, for when
you want to touch the underlying config instead of clicking through the
domain-specific tabs:

- **Files** (§PF2) — a raw-TOML editor. Click any `.toml` in the **Project tree**
  and it opens here as a *tab*. You can have several files open at once; each tab
  shows a `●` when it has unsaved edits and a red tint when its text no longer
  parses. The body is a syntax-highlighted editor (comments, `[section]`
  headers, `key =` names and strings are coloured). As you type, the sign beside the
  buttons reads **✔ valid TOML** or **✖ parse error**, with the failing
  `line:column` below it. **Save** writes that one file, and the matching
  tab — FACTIONS, REGIONS, etc. — picks up the change immediately. **Save**
  refuses text that does not parse or that holds a value the builder does not
  know, so you can never save a broken config. It also refuses a file that was
  changed meanwhile in another tab or by another program; the message says what
  to do. **Revert** throws away the edits and reads the text from the disk again.
  Close a tab with its `×`, which works once its edits are saved or reverted.

- **World data** (§PF3) — a typed editor over `worlds.toml`. Instead of raw
  text, each generation row is a set of dropdowns (star colour, world type,
  atmosphere, …) plus a numeric **weight**. Use the per-row **➕** to insert a
  row above, **✖** to delete one (it asks you to confirm), or **➕ Add row** at
  the bottom to append. `Ctrl+Z` takes back every edit here, a deleted row too.
  A **✔ valid world data** / **✖** line validates the whole catalogue, and
  **Save worlds.toml** (enabled only while there are unsaved, valid changes)
  writes just that file. Lines that you have typed for the same file in **Files** and
  not saved yet stay open there.

Both editors write atomically (§PF6) — a half-written file can never be
observed on disk even if the machine dies mid-save.

> **Tip.** Edits made in these two editors and edits made in the
> domain-specific tabs are the same underlying data. Save `factions.toml` in
> **Files** before you edit a faction row in the **FACTIONS** tab, and the other
> way round: a text is not saved once the tab has changed the same data.

### 1.5 Shortcut — generate a complete random sector

The walkthrough above builds a sector by hand so you meet every panel. When you
just want a **finished sector to explore or edit**, the PROJECT tab also has a
**Random sector…** button next to **New project…**.

It opens a small modal:

| Field          | Meaning                                                              |
|----------------|----------------------------------------------------------------------|
| Size           | `Small` (8×8) · `Medium` (16×16) · `Large` (32×32) · `Vast` (48×48) · `Massive` (64×64) · `Huge` (80×80) · `Custom…` |
| Theme          | The flavour: which factions, history and prose seed the content. *Everything — balanced, all features* is the default. |
| Width / Height | Shown only for **Custom…** — the explicit square side length (the two fields are locked equal). |
| Seed           | Leave blank to mint a fresh one; type a value to reproduce a specific sector. |

Click **Choose folder & create…** and pick a parent folder (in a browser the
button is **Create**, and the project goes to `/Projects`). The builder
synthesises a brand-new project inside it, in a folder named `random-` plus the
start of the seed, with **every feature on** — systems, worlds, factions and routes
*plus* the overlays that a hand-built project leaves off by default: warp regions,
an economy layer, and a full chronicle. Meanwhile the window shows the progress and
a **Cancel** button; a cancelled run leaves nothing behind. If the run fails, the
form comes back with what you typed and the reason. The builder then re-opens the
new project on the PROJECT tab, with everything written to disk; click **MAP** to
see it filled in. SITES, PERSONAE, HOOKS, MISSIONS and PROSE fill at one click on
the brass button at the top of each tab (§11.5).

Only the seed is random: the same size + theme + seed always produces the
identical sector. The project title carries the start of the seed, and **Details** on
the PROJECT tab shows all of it, so you can reproduce the sector later (or headless
with `sectorforge random --seed <seed>`; see [GUIDE.md](GUIDE.md)). From there every
tab behaves exactly as in the rest of this guide.

> **Heads-up.** Creating a random sector replaces the active project and clears
> the undo history — like opening a different project it is a session boundary,
> not an undoable edit. If the open project has unsaved changes, the window warns
> you above the button; to keep them, click **Cancel** and save first. With the
> default theme the data is drawn from the hidden `_full` preset, the one bundle
> that wires *and enables* every overlay (including its `hooks.toml` /
> `missions.toml` / `prose.toml` layers), so it is the quickest way to see a
> "kitchen-sink" sector.

### 1.6 Build it step-by-step (ITERATIVE tab)

§1.5 rolls a whole sector in one shot. When you want to **steer the generator
stage by stage** — see each layer before the next is drawn, and re-roll any
stage you don't like — use the **ITERATIVE** tab (in the **OUTPUT** cluster).
Launch it from the PROJECT tab's **🗺 Iterative sector…** button, next to
**Random sector…**. While a wizard is under way, the same button leads back to it.

The tab is a 7-step rail; each step exposes the knobs for one slice of the
pipeline and, beside them, a live preview of everything generated so far. Each
side scrolls by itself, and a click on a step that you have been to takes you there:

| Step | What you set |
|------|--------------|
| **Size & seed** | Grid side length and the root seed (nothing is generated yet). Set the size first and then click **🎲 New seed**: the number of systems fits the size only after that. |
| **System placement** | System count, cluster bias, minimum distance. |
| **Warp regions** | Whether regions are on, how many, mean size, whether they affect routes, and the per-condition phenomenon pool. |
| **System contents** | Min/max worlds per system, features per world, star-colour bias, and whether to avoid duplicate world types. |
| **Factions** | Build the roster one faction at a time — pick from the catalogue (the factions of the open project) or author custom ones, each with a spawn weight. |
| **Routes** | Whether routes are on, density, max jump distance, whether to force a connected graph, and the mix of stabilities. |
| **Finalize & overlays** | Minimum world presence; switches on relations, economy and the chronicle. |

The preview renders **off-thread** behind a progress bar, so the UI stays
responsive while a stage recomputes. The action bar carries **🎲 New seed** (on
the Size step) / **🎲 Re-roll this step** (elsewhere), **◀ Back**, **▶ Next**,
**✔ Commit…**, and **✖ Cancel**. Re-rolling redraws that stage and the ones
after it; earlier stages stay put. **🎲 New seed** also draws new settings for
every step; a seed that you type keeps the settings you have.

**✔ Commit…** first asks if the open project has unsaved changes or the new sector
has no factions: **Replace my sector** or **Cancel**. Then it asks for a parent
folder (in a browser the project goes to `/Projects`) and runs the full pipeline,
while a window shows the progress; its **Cancel** stops the commit and keeps the
wizard. At the end the builder writes the project there, to a folder named
`iterative-` plus the start of the seed, and re-opens it, exactly as §1.5 does. If it
cannot write there, the reason stands above the preview, and the next **✔ Commit…**
asks for another folder. The same seed and settings always give the same sector.

> **Heads-up.** Like **Random sector…**, committing is a **session boundary**: it
> replaces the active project and clears the undo history (it is not an undoable
> edit). **✖ Cancel** discards the wizard without touching your current project. It
> asks first once you have done something there.

---

## 2. Tour the empty sector

Before we put anything on the map, get a feel for the layout.

### 2.1 The MAP tab

Click **MAP**. The panel now shows:

- A **toolbox rail** down the left edge labelled `Tool:` with six selectable
  buttons: `SELECT`, `ADD SYSTEM`, `DELETE SYSTEM`, `MOVE SYSTEM`, `ADD ROUTE`,
  `REGION PAINT`. Exactly one is highlighted at a time. The default is
  `SELECT`. The same rail holds the **zoom slider** (`hex`, 12–64 px) and the
  appearance controls of §2.3, so the map canvas keeps the whole width.
- A grid of **empty hexes** filling the rest of the panel. With width 8 and
  height 8 you get 64 hexes. Coordinates are not labelled, but the top-left hex
  is `(0, 0)`, q increases to the right, r increases downward. As long as the map
  has no systems, a line above it says what to do next, with a button **Go to
  PROJECT**.
- The canvas is framed like a cartographic instrument: a hairline brass border
  with corner brackets, a faint **star field** in the void behind the chart, and a
  soft **vignette** toward the edges. These are purely visual — they follow the
  map theme (dark themes only; `Print (mono)` and other light themes drop them) and
  never change a single pixel of what is exported.
- A **selection inspector** pinned to the right edge. Click a system on the map
  and its summary (coordinates, kind, star, worlds, primary factions, control)
  appears here *in place* — no need to leave the MAP tab. Clicking a world in
  its **Worlds** list shows that world's summary too, and the **Open in SYSTEM
  tab** / **Open in WORLD tab** buttons jump to the full editor only when you
  ask for it.

Drag the slider up to roughly `40` so the hexes are comfortably clickable.

### 2.2 The other tabs (read-only at this point)

Click through **SYSTEM**, **WORLD**, **FACTIONS**, **ROUTES**, **REGIONS**.
Each tab politely tells you there is nothing to inspect yet — e.g. SYSTEM says
*"No systems in this sector — use the MAP tab's ADD SYSTEM tool."* That is the
normal pattern: every tab gracefully empties itself when its data does not
exist.

The **FACTIONS** tab is the exception. It already shows the default roster
that the new-project wizard copied into `factions.toml`. We will edit that
shortly.

Return to **MAP** to continue.

### 2.3 Map theme, heatmaps, and the route legend (§35)

The MAP tab carries two appearance controls in the left toolbox rail (§2.1),
below the tools. They do nothing destructive — they only change how the map is
*drawn* — so it is a good time to learn them before there is anything important
on screen. (`Ctrl+Z` does not take them back: pick the old value again.)

- **`Heatmap:` selector (§T3).** A single dropdown that covers every heatmap
  mode the engine knows: `OFF`, `CONTROL`, `MILITARY`, `TRADE`, `INDUSTRY`,
  `COVERT`, `FAITH`, `THREAT`, `INTEL`, `TENSION`, `TRADE VOL`, `FOOD`,
  `TITHE`, `SUPPLY`, `CONFLICT`, **plus** a `Stability — by dimension:` block
  with one entry per stability axis (public order, corruption, fear, rebellion,
  xenos threat, warp instability, famine / resource). Pick one and the
  hexes retint by that scalar. (A CONTROL-tab power/influence overlay, if you
  turn one on later, always wins over this picker.)

- **`Map theme` collapsing header (§T1/§T2/§T4).** Open it for three things:
  - **Theme picker (§T1).** A `Theme:` dropdown over the six built-ins (hover one
    to see its key) — `GM dark`, `Print (mono)`, `Imperial archive`,
    `Navis tactical`, `Inquisition (redacted)`, `Subsector political`. Pick one
    and the live map *and* the PNG/SVG export retint immediately (both read the
    same `outputs.bitmap.theme`). If you have colours or settings of your own, a
    question comes first, because the new theme replaces them.
  - **Route legend (§T4).** A small Stable / Unstable / Hazardous / Perilous
    swatch strip plus the active line style / legend / symbols. It is painted
    from the current theme's route colours, so it updates the instant you change
    the theme or edit a colour below.
  - **Custom theme editor** (§T2). Expand it to override any element: 18 colour
    swatches, the **Route line style** / **Label density** / **Legend style** /
    **Symbol set** dropdowns, **Show subsector borders**, and five factors for the
    tints and the route thickness. A `↺` beside a changed one goes back to the
    theme's own value. In the row `data/map_themes/` … `.toml`, **Save theme** writes
    your edits to disk (atomically) and **Load** reads them back.
    `[outputs.bitmap].theme_file` in `sectorforge.toml` can name such a file; the
    CLI's `--theme` flag takes only the six built-ins.

---

## 3. Place your first system

### 3.1 Arm the ADD SYSTEM tool

In the MAP toolbox click **ADD SYSTEM**. The button highlights to show it is
armed. The mouse cursor still looks normal, but any click on an empty hex is
now an "add system here" action.

### 3.2 Click an empty hex

Click the hex at approximately `(2, 2)`. A small modal opens titled *Place
system* showing:

- `hex (2, 2)` — confirmation of the chosen cell.
- A text field pre-filled with `Sys-1`.

Type a real name, e.g. `Velikan`, and click **Place**.

The dialog closes. A small diamond appears on the hex with `VELIKAN` below it; it
becomes a coloured star once the system has one (§4.1). The toolbox is still on ADD
SYSTEM so further clicks would add more systems — click **SELECT** in the toolbox to
disarm it before you accidentally place duplicates.

### 3.3 Verify it landed

Click **SYSTEM** in the nav rail, then `Velikan` in the list. The tab now shows:

- A **system roster** in the left rail listing every system, with `Velikan`
  selected. (The inspector to its right holds the sections below, laid out in
  two columns on a wide window.)
- An **Identity** collapsing section with the system id, name, coordinates,
  and a **Type** selector (Star system, Special location, Black hole, Warp
  anomaly, Space station).
- A **Star** section with the tick **Has a central star** and, once it is set, the
  colour class, colour name, and spectral type.
- A handful of further sections, each a collapsing header: `Tags + Notes`,
  `Worlds`, `Routes (view only)`, `Primary factions`, `Control`,
  `Overlays at a glance`, `Archetypes`, `Auto-assign archetypes (sector-wide)`,
  `Which storylines to auto-assign`, `Orbital assets & blockade`, `Conflict`,
  `Intel / fog of war`, `Generate one system here`, and `Bulk operations`. Near the
  top, under the `In-system map`, sits `Image preview` (§T5) — see §4.4.

You have your first system. Two notes:

- The system has no worlds yet — the **Worlds** link section will say
  `0 world(s)`.
- It has no star yet either. §4.1 rolls one together with the worlds; to set one by
  hand, tick **Has a central star** in the **Star** section.

---

## 4. Give the system worlds

There are two ways to add worlds: hand-author each one, or let the generator
populate the system for you. We will do both, so you have seen both flows.

### 4.1 Generate a few worlds first

In the SYSTEM tab scroll down to the **Generate one system here**
collapsing header near the bottom, open it, and click **Regenerate here**.

The builder runs the standalone single-system generator using the project's
seed plus the system's **Sequence number**. After a moment the **Worlds** link
section updates: `Velikan` keeps its name and its hex and now has, typically, 2–4
worlds attached. The worlds are named, classified, and faction-tagged.

### 4.2 Inspect a generated world

Click the **WORLD** tab. The world roster in the left rail now lists every
world grouped by its parent system; click the first world under `Velikan`. Its
sections open in the inspector on the right, flowed across two columns when the
window is wide.

Each world has the following sections, each a collapsing header (Identity,
Classification and Claims are open at first):

- **Identity** — id, name, orbit, and **Pinned** (*keep on re-roll*).
- **Classification** — star colour and world type, e.g. `Hive World`.
- **Environment** — atmosphere, temperature, biosphere (each its own
  dropdown bound to a canonical enum).
- **Society** — population scale, tech level, government.
- **Notable features** — multi-select of `NotableFeature` tags
  (`Trade Hub`, `Administrative Hub`, `Psyker Cult`, etc.).
- **Coupling warnings** — derived sanity checks across the world's
  fields; shown only when there are any.
- **Tags + Notes** — your own tags and a free text. A dim line below the tags names
  those of the fields above: they come by themselves and follow every change.
- **Faction presence** — per-faction influence + dominance rows
  (this is where **➕ Add presence** lives — see §6.2).
- **Claims** — `FactionClaim` rows.
- **Who holds power (read-only)** — derived control roll-up.
- **Map overlays (summary)** — derived overlay summary.
- **Conflict & stability**, **Surface regions**, and **Intel / fog of war** (what
  each faction knows about the world).
- **Chronicle snippets** — history events anchored on this world.
- **Re-roll this world** — one-shot regenerate of just
  this world.

Try this: in **Classification**, change **World type** to `Dead World`. A **Coupling
warnings** section appears further down, because the rest of the world does not fit a
dead one. `Ctrl+Z` takes the change back. The status footer's validation pip may
flicker; the builder is debouncing a re-validation pass.

### 4.3 Hand-author a world

Adding a blank world lives on the **SYSTEM** tab, not WORLD. Switch back to
SYSTEM, make sure `Velikan` is the focused system, and expand the **Worlds**
collapsing header. Click **➕ Add world**.

A new blank world, named after the system and its orbit (e.g. `Velikan V`), is
appended to the system. It has the colour of the star, or white without one. The section shows a `→ <name>` link for it — click that
link to jump straight into the WORLD tab with the new world selected. Rename it
from the **Identity** section, then set its classification, environment and
society fields the same way you edited the generated one.

To take a world away, right-click it on the **In-system map** of the SYSTEM tab and
choose **✖ REMOVE WORLD**. `Ctrl+Z` brings it back.

Save the project (**Ctrl+S**, see §1.3) so you do not lose what you have.

### 4.4 Preview the system as a bitmap (§T5)

Now that `Velikan` has worlds, see what it looks like as an exported image.
On the **SYSTEM** tab, just below the interactive **In-system map**, open the
**Image preview** collapsing header. The builder renders the focused
system through the *same* per-system PNG renderer the exporter uses — star at
the centre, planets on colour-coded orbit rings, a side legend — and shows it
inline.

Two things drive how it looks, and both update the preview:

- The **map theme** you picked in §2.3 (e.g. switch to `Print (mono)` and the
  preview turns into clean black-on-white line art).
- The **Faction colours** toggle (`faction_fill`) on the EXPORT tab, under
  **Image (PNG) settings** (§EX3) (halo each planet with its dominant faction's
  colour).

The image follows every change of the system, its worlds, the theme and that toggle
by itself; **🔄 Refresh** draws it once more. This is exactly the artefact
`render_systems` writes to `systems/<sys-id>.png` at export time, so the preview is a
faithful proof of what the bundle will contain.

---

## 5. Curate the faction roster

The default factions.toml the wizard scaffolded contains a small starter
roster. Make it yours.

### 5.1 Read the existing roster

Click **FACTIONS**. Each roster row shows a colour swatch (its map tint) next
to its name and id. Selecting a row opens an inspector on the right whose fields
use plain labels — **hover any label to see the underlying `factions.toml`
field name and a short explanation**. The fields are:

- **Name** and **ID** (e.g. `mechanicus`, `word_bearers`, …).
- **Type** (a dropdown over the known faction kinds — `imperial`, `mechanicus`,
  `chaos_space_marine`, `cult`, `genestealer_cult`, `tau`, `aeldari`, `ork`,
  `tyranid`, `necron`, etc.). Sets the default colour, glyph and behaviour.
- **Disposition** (lawful, insular, secretive, opportunistic, hostile, zealous).
- **Spawn weight** — drives how aggressively the generator places it.
- preference lists under **Spawn preferences** — preferred world types,
  governments, and notable features.
- **Appearance** overrides — fill, accent, glyph, border.
- **Map legend** — whether the legend of the map names the faction: **Automatic**
  (not when it is very minor), **Always**, or **Never**.

### 5.2 Trim the roster

For a tutorial sector five factions is plenty. Use the per-row **×** (or the
**🗑 Delete** button in the toolbar) on any factions you don't want; each opens
a confirmation prompt before removing the row. Keep at least:

- One Imperial faction.
- One Chaos faction.
- One xenos faction (Ork or Tyranid is the easiest visual).
- One criminal / minor faction.
- The Genestealer cult (`Cult of the Four-Armed Emperor`), if you want to see
  hidden-presence rendering work.

### 5.3 Add a custom faction

The roster is a three-level hierarchy: **top faction → subfaction → row**.
Clicking **➕ Add faction** at the top of the panel appends a new *subfaction
row* — by default it inherits its top faction from its **Type** (a row with
type `imperial` lands underneath the `Imperium` top group, a row with type
`cult` under `Chaos`, and so on). There is no separate "add top-level faction"
button: a brand-new top faction is created by adding a row and then choosing or
typing its own top id in the **Grouping** section below.

Click **➕ Add faction** now. A row called `new_faction_1 / "New faction"` is
appended and auto-selected. In the right-hand inspector fill in:

| Section               | Field (hover shows the schema name) | Value                                              |
|-----------------------|-------------------------------------|----------------------------------------------------|
| Identity              | ID                                  | `house-velikan`                                    |
|                       | Name                                | `House Velikan`                                    |
|                       | Type                                | `imperial` (closest match for a Rogue Trader)      |
|                       | Disposition                         | `opportunistic`                                    |
|                       | Spawn weight                        | `12`                                               |
| Grouping              | Parent faction                      | `house-velikan` — pick from the dropdown of existing groups, or use the *custom…* row to mint a new top group |
|                       | Parent name                         | `House Velikan`                                    |
|                       | Sub-group                           | leave `(none)` (defaults to Type)                  |
| Spawn preferences     | Preferred world types               | `Hive World`, `Agri-World`                         |
|                       | Preferred notable features          | `Trade Hub`, `Administrative Hub`                  |
| Appearance            | Fill / Accent                       | pick a distinctive colour                          |

The **Shows in the roster as:** line at the bottom of Grouping confirms how the
row will be grouped — parent › sub-group › this faction, using display names.
Leave Grouping blank and the row instead nests under whatever top group the
`imperial` type resolves to.

### 5.4 Persist the roster

Click **💾 Save** at the top of the panel. This writes the roster back to
`data/factions/factions.toml` and saves the rest of the project with it, the
sector included, just like PROJECT → **Save**.

---

## 6. Assign factions to the worlds

The roster only describes *who exists*. We still have to tell the sector
*where they are present*.

### 6.1 The two ways

You can either edit the per-world faction list by hand from the WORLD tab's
**Faction presence** section, or let the generator make a first-pass assignment based
on the preferences you authored.

We will do the auto-assign and then tweak by hand.

### 6.2 Seed the sector roster from the catalogue

**Important:** the **FACTIONS** tab edits `data/factions/factions.toml` —
the *catalogue* of factions that *could* exist. The WORLD tab's **➕ Add
presence** dropdown does not read from the catalogue: it reads from the
sector's own roster (`sector.factions`), which is the list of factions
that have actually been instantiated into this sector. In a sector where nothing
was generated yet, that roster is empty, and the WORLD presence editor says *"No
factions in this sector yet. Those of the FACTIONS tab come in when you generate the
sector (PROJECT tab) or a system (SYSTEM tab)."* There is no "+ Add to sector roster"
button: the generator fills the roster. Whenever it makes a system (§4.1), it adds
the factions of the catalogue that the roster lacks. `House Velikan` is newer, so it
is missing.

To add it, go to **SYSTEM**, pick `Velikan`, and click **Regenerate here**
(§4.1) again. Every faction the catalogue defines is now materialised in
`sector.factions`, and `Velikan` has new worlds, with first-pass presence rows
where the `WorldType` / `Government` / `NotableFeature` mix matches a faction's
preferences. Your own changes to its worlds (§4.2, §4.3) went with the old ones;
`Ctrl+Z` takes the whole step back.

Open **WORLD** again, pick the first world under `Velikan`, expand the **Faction
presence** section. You should now see one to three factions listed, each with their
**influence tier** (dominant / significant / minor / hidden), their attitude to the
government, and their **dominance state** (rumored, presence, influence, contested,
controlled, stronghold). The **Add presence** row at the bottom of the Faction
presence section is now populated with every roster faction that does not yet have
a row on this world. The roster holds the top factions of §5.3: the Genestealer cult
is part of `Tyranids`, the Word Bearers are part of `Chaos`.

> **Note.** If you add a new faction to the catalogue later, any **Regenerate
> here** gets it into the roster. A faction you delete from the catalogue stays
> in the roster until you generate the whole sector anew (§7).

### 6.3 Add a hidden cult

In the **Faction presence** section of the same world:

1. In the **Add presence** row, pick `Chaos` from the dropdown (or another faction,
   if this world has Chaos already).
2. Set influence tier to `hidden` and leave the dominance state at `presence`.
3. Click **➕ Add presence**.

You see the cult; your players need not. A **BRIEFING** (§11.5) for them leaves out
what its readers cannot know.

---

## 7. Place a few more systems

We need at least four more systems for routes, subsectors and regions to feel
substantial. Repeat §3 for each:

| Name      | Hex   |
|-----------|-------|
| Cassio    | (5, 1) |
| Drasso    | (6, 4) |
| Mendix    | (3, 5) |
| Outpost-7 | (0, 3) |

For each: arm **ADD SYSTEM** in the MAP toolbox, click the hex, type the
name, hit **Place**, then **SELECT** to disarm.

Once they exist, run **Regenerate here** (in **Generate one
system here**) on each from the SYSTEM tab. They keep their names, and a new system
gets one that no other system has.

For all systems in a box of hexes at once, open **PROJECT → Generation → Rebuild
part of the map** (§G5), enter the edges of the box, and click **Rebuild these
hexes**. Each system there gets a new name too. A message says how many systems were
rebuilt, and one `Ctrl+Z` takes it all back. Pinned systems and systems with a pinned
world stay as they are. (**Pinned** is under **Identity**. A pin lasts until you
close the project.)

The Generation section can also make a whole new sector. Set **Star systems** (a
new project starts with 0) and the other settings (**Min worlds / system** and
**Max worlds / system** follow each other). Each change builds a new preview under
**Live preview** (§G3); **Regenerate preview** builds it once more. When the green
`PREVIEW READY` line appears, click the brass **Apply preview** button (§G4). The
preview takes the place of your sector: only pinned systems stay, and the undo
history is gone, so a window asks first if there is something to lose. If a pinned
system has no hex on a smaller map, the builder names it and changes nothing. Your snapshots
(§12.3) stay; take one before you apply, and you can go back. **Seed control** (§G2)
re-rolls or locks the seed.

### 7.1 Move a system you placed in the wrong spot

If a system landed on the wrong hex:

1. In MAP, click **SELECT** (or **MOVE SYSTEM**).
2. Click and drag the system's star from its current hex to the desired one.
3. If the destination is already occupied by another system, a *Hex occupied*
   dialog appears with **Swap** and **Cancel**. **Swap** exchanges the two
   systems' coordinates as a single undoable command.

If you let go outside the grid, the system stays where it was.

### 7.2 Rename without re-placing

Double-click a system's star on the map. A *Rename system* dialog opens with
the current name. Edit, hit **Rename**. This is also undoable.

---

## 8. Routes

### 8.1 Draw a route by dragging

In the MAP toolbox click **ADD ROUTE**. Click and *hold* on the `Velikan`
star, drag your cursor toward the `Cassio` star, and release on top of it.
A line appears between the two stars. The builder switches you over to the
ROUTES tab automatically, with the new route selected.

If you don't like dragging, click-click also works in ADD ROUTE mode:
single-click the start system, then single-click the end system.

### 8.2 Inspect the route

The ROUTES tab shows:

- A summary line: number of routes and number of connected components.
- A **route list** on the left.
- A per-route inspector with:
  - **Endpoints & type** — id, from/to system (the lists leave out a pair that has a
    route already), lane type (default `charted passage`), travel danger (stable /
    unstable / hazardous / perilous).
  - **Length** — hex distance with a `straight-line:` suggestion and a **Use
    straight-line** button.
  - **Tags** — free-form tag list.
  - **Who controls this lane** — per-faction patrol / toll / blockade / piracy
    / secrecy / confidence grid, with **Add faction row** and **Re-derive
    from systems** buttons.
- An **Edit many routes at once** section that sets the lane type or the travel danger
  of all routes that match a filter.
- A **How routes are generated** section lower in the panel that edits the
  generator's modifiers (by notable feature, world type, government or lane
  type) — these are applied globally rather than per individual route from the
  inspector. `Ctrl+Z` takes these edits back too.
- A **Hidden lanes** section that builds bulk hidden-route topologies
  (webway / black ship / smuggling lane) from selected endpoints — the
  per-route inspector itself does not expose an individual `hidden` flag.

The list names the systems by their id (`sys-0001` is Velikan). Leave the Velikan ↔
Cassio route at `stable`, then go back to MAP and add routes:

- `Velikan` ↔ `Mendix`
- `Cassio` ↔ `Drasso`
- `Drasso` ↔ `Mendix`
- `Outpost-7` ↔ `Velikan` — set this one's travel danger to `hazardous`

### 8.3 Check sector connectivity

The summary line at the top shows **N connected group(s)**. With five systems
and the routes above, it should read `1 connected group(s)`. If a system is
isolated the number will be 2 or higher; expand the **Keep everything reachable**
collapsing header and click **Connect now** to insert union-find
connector routes automatically.

The same section has **Auto-connect after every edit**, which is on in a new project.
With it, a route that you delete gets a bridge route in its place if the systems
would fall apart without it. Both are one step for `Ctrl+Z`.

---

## 9. Subsectors

### 9.1 Open the tab

Click **SUBSECTORS**. The panel shows your existing subsectors (clustered
automatically from the system positions) and the per-cluster inspector for
each.

The default clustering target is 12 systems per group, so our five systems form one
subsector. The controls are:

- **Recluster** (§SUB2) — change *Target systems per group* via the
  DragValue, or click **Recluster**. Both group the systems again at once.
- **Move systems** (§SUB3) — for each system in the picked
  cluster, pick a destination cluster from the *Move to subsector* dropdown.
  This is a dropdown, not a drag-and-drop; the override survives reclustering
  and is flagged `yes` in the *Moved* column.
- **Capital** (§SUB4) — pick a manual capital per subsector
  from the dropdown.
- **Colour** (§SUB5) — open the **Subsector colour** picker to give a
  subsector a colour of its own in this tab; the dot in its row of the list shows
  it. The MAP and the exports do not.

After such a change a **🗑 Clear all overrides** button appears in the recluster
bar. It drops every manual move, capital, and colour override at once, so it asks you
to confirm first.

Try it:

1. Set *Target systems per group* to `3`. The five systems fall into two subsectors.
2. Pick the one that holds `Velikan`, and under **Capital** pick `Mendix`. The
   subsector takes its name.
3. Open the **Subsector colour** picker and pick a noticeable colour.

> **Note.** Moves, capitals and colours last until you close the project. They
> are not saved with it, and Ctrl+Z does not take them back. But
> **Recluster** and **Clear all overrides** first take a snapshot named
> `auto: …`. Go back to it in **PROJECT → Snapshots** (§12.3), and they are there
> again.

> **Note.** Subsector *labels* and *names* are derived from the
> clustering pass — the builder does not expose a per-subsector label
> override field. A subsector is named after its capital: to rename it, pick
> another capital, or rename that system.

---

## 10. Warp regions

Regions overlay broad warp phenomena onto the hex grid — warp storms, turbulence,
calm corridors, blackouts, and more. They affect both visuals and route logic.

### 10.1 Create a region

Click **REGIONS**. The panel has:

- An invariant summary at the top (red lines for overlap or out-of-bounds —
  ignore if green).
- A **region list** with a **➕ New region** button.

Click **➕ New region**. The new region is selected at once. It starts with one hex, the
free one nearest to the middle of the map. Fill in:

| Field        | Value                  |
|--------------|------------------------|
| Display name | `The Eastern Tideline` |
| Phenomenon   | `Warp Storm`           |

### 10.2 Paint the region's hexes

Click **✏ Paint on map →**. It takes you to **MAP** with the tool **REGION PAINT**
picked.

- The brush paints the region currently selected on REGIONS.
- **Left-click** any hex to paint it into the region.
- **Right-click** any hex to erase it from the region.
- Click and hold to brush continuously. One stroke is one step for `Ctrl+Z`.

Erase the hex in the middle, then paint a small irregular blob of 5–8 hexes near the
right edge of the sector. Let it cover `Drasso`.

If you click a hex with no region selected, the builder pops a *"Pick a
region in the REGIONS tab before painting."* dialog — that is the cue to
flip back, select one, and try again.

### 10.3 Optional: grow from a seed

Back on **REGIONS**, in the **Auto-grow a region blob** section you can give a
seed hex and a target size and click **Grow** to have the generator grow the
region for you. It replaces the hexes of the selected region, or makes a new region
if none is selected. Useful when you want something organic and don't want to
hand-paint.

### 10.4 Apply route effects

The **How regions change routes** section counts the routes that start or end in a
region. (A route that only passes through does not count.) If you click **Apply
effects to routes** the builder rewrites their travel danger to reflect the warp
condition and tags them. Of the two routes of `Drasso`, one becomes perilous and the
other hazardous, because a region never blocks the last passable way between two
systems. The map draws them in other colours.

---

## 11. Read the derived layers

You have now placed everything that lives in the model directly. The next
batch of tabs are *derived* — they read the sector and produce content from
it. You don't generally edit them first; you read them and adjust if needed.
In a sector built by hand most of them are empty until you click the button at
their top.

### 11.1 CONTROL

Click **CONTROL**. The panel shows:

- A **Map overlay** section with an overlay picker:
  `OFF`, `POWER PROJECTION`, `INFLUENCE FIELD`, `ADMINISTRATIVE`,
  `MILITARY`, `ORBITAL`, `NAVAL`, `MERCANTILE`, `INDUSTRIAL`,
  `LOGISTICAL`, `INFORMATIONAL`, `RELIGIOUS`, `SYMPATHETIC`. Picking one
  retints the MAP hexes, and **🗺 Show on map** takes you there; picking `OFF`
  clears the overlay.
- **World presence** — presence, influence and dominance of each faction on the
  world that you picked on WORLD — and **System control** for the system that you
  picked on SYSTEM.
- **Power projection preview** (§C6) — the power of each faction.
- **Per-world claims** (one claim per line), **Contested worlds**, and **Bulk
  convert claims**.

> **Tip.** In a sector built by hand, click **↺ Apply to faction totals** in
> **Power projection preview**, and again after larger edits. ANALYTICS (§11.8)
> and INTERESTINGNESS (§11.9) take each faction's share from these totals. Before
> the first click every share is 0 %.

### 11.2 ECONOMY

Click **ECONOMY**, then **↺ Re-derive economy** at the top. The sign beside the
button says how the figures stand: *Not derived yet — click Re-derive*, *Older than
your last changes — click Re-derive*, or *Figures up to date*. Figures that came
with an opened or generated project wait for this button after an edit. Figures that
you set by hand stay, also after you have saved the project and opened it again. (In
a project that was last saved by an older version the button replaces them.) They
belong to their world or system: a later one with the same number does not get them.
The stranded worlds and the supply lines follow your figures too. Below it:

- **Per-world production** — pick a world and edit its raw resources and its
  strategic output.
- **Per-system tithe, supply & priority**, below both columns — override these
  for a system.
- **Stranded worlds** — the worlds that cannot meet their own needs (the MAP
  draws a red ring around the system they live in).
- **Supply lines (lifelines)** — **Show supply lines on the map** paints the top
  supplier→consumer edges onto the route layer.
- **Map heatmap** — shades the MAP by trade volume, food output, tithe stress or
  supply vulnerability. It is the same setting as `Heatmap:` on the MAP tab (§2.3),
  which has more choices.
- **Economy rules** — bonuses by world type, tech level and population. With
  **Economy on**, the generator derives the figures of a new sector itself.

### 11.3 RELATIONS

Click **RELATIONS**. This is the faction-vs-faction stance *editor*, not just a
viewer (§REL1..§REL9). A new project has no pairs yet: click **🔄 Regenerate
matrix** first.

- **Diplomacy matrix** (§REL1) — a table with one row per derived faction pair:
  its public and secret stance (tinted from allied to hostile), treaty, tension,
  trust, fear and rivalry. Click a faction or **✏ Edit** to open the pair in the
  pair editor.
- **Pair editor** (§REL2, §REL6) — edits the selected pair's shared stance and
  treaty, its one-way a→b / b→a stances, and pins for its 0–100 dials. These are
  stored as overrides, not written onto `sector.relations` directly.
- **Rule editors** that drive the matrix: **Stance by faction type** (§REL3),
  **Stance nudge by disposition** (§REL4), and **Pinned pairs** (§REL5).
  Deleting a hand-authored rule asks you to confirm; `Ctrl+Z` brings it back.
- **Stance drives conflict** (§REL7) — toggle whether the conflict tick reads the
  matrix.
- **Matrix scope** (§REL8) — the `[generation.relations].min_world_presence`
  value that sizes which pairs appear.
- **🔄 Regenerate matrix** (§REL9) — rebuilds it, with an **Auto-rebuild on edit**
  toggle.

### 11.4 HISTORY

Click **HISTORY**. The panel is split into:

- **Chronicle settings** — start / end millennium, per-anchor caps.
- **Eras** — labelled time bands.
- **Event rules** — when system state X is active, prefer event kind Y.
- **Chronicle events** and **Timeline** — the actual derived events.

Click **🔄 Regenerate chronicle** (at the top of the panel). The chronicle
list populates with events such as *Foundation*, *Dynastic claim*, *Uprising* or
*Cult exposed*. Events that you add via the **Add an event** section (§H5) →
**➕ New event…**, or that you edit, survive future regenerations. An event that
you delete stays away, also after you save and reopen the project, until
**Regenerate chronicle** brings it back.

### 11.5 PERSONAE, HOOKS, PROSE, BRIEFING, SITES, MISSIONS

These six tabs are **wired**: each derives its content from the live sector and
renders it in-app — the same output the `sectorforge personae` / `hooks` /
`prose` / `briefing` / `sites` / `missions` CLI subcommands produce. Each fills at
a click on the brass button at its top, also in a **Random sector…** project
(§1.5), and any manual entries you add survive regeneration.
[GUIDE.md](GUIDE.md) §8.2 documents their controls in detail (§PER, §HK, §PR,
§BR, §ST, §M).

- **PERSONAE** (§PER1..§PER5) — named NPCs per faction presence. **✏ Copy to
  hand-written persona** makes your own from a generated one. Its **Place** is a system
  or `system/world`, typed or picked from the sector; on a system alone the persona
  counts as its sovereign.
- **HOOKS** (§HK1..§HK6) — plot hook templates that condition on the model state.
- **PROSE** (§PR1..§PR4) — an overview of the sector and a gazetteer text for each
  system. **Open in System tab →** below the list leads to the picked one.
- **BRIEFING** (§BR1..§BR5) — a pack for one **Audience**, from the game master to
  a public atlas. It leaves out what these readers cannot know. **Export .md +
  .json** writes it to files (in a browser `briefing.zip`).
- **SITES** (§ST1..§ST4) — notable sites / encounter locations per world.
- **MISSIONS** (§M1..§M5) — mission seeds anchored on systems / worlds.

### 11.6 SEARCH (live)

The **SEARCH** tab is wired — it is the declarative wish-based seed search,
in-app. *"Find me a seed with at least two hive worlds and five contested
worlds."*

It tries seeds with the settings in **PROJECT → Generation** (§7). **Star
systems** is 0 in a new project: set it first, or every seed gives an empty sector.

1. Click **SEARCH**. If you have not searched before, click **➕ Start a wish
   list** to start an empty one. The list is not saved with the project.
2. **Search settings** (§SR4): set the **Starting seed** (tick *Use project
   seed* to track the project's own seed, or untick to type a fixed base),
   **Seeds to try** (how many candidate seeds to try), and **Near misses to
   keep**.
3. **What to look for** (§SR1): pick a constraint kind from the dropdown and
   click **➕ Add constraint**. Each constraint renders its own form — faction
   pickers, world-type / region-kind / stance / system-state dropdowns,
   share/ratio sliders, count fields, etc. Add as many as you like.
4. The factions are those that a sector can have: the groups of FACTIONS, not its
   single entries. If a constraint names another one, a red **Unknown faction
   id(s)** line appears (§SR5) and **Run search** is disabled until you fix it.
5. Click **▶ Run search**, to the right of your wishes. The search runs
   off-thread; a progress bar shows `tried / budget · passed · best near-miss`.
   **■ Cancel** gives up on a long run.
6. **Results** (§SR3): the winning seed (if any) and the near misses found
   before it are listed below the search. Pick one: below it appear the buttons
   **✅ Apply seed** and **👁 View on map**, and which constraints it meets. Both
   open the window *Found seed*. If unsaved changes or undo steps would be lost,
   it first asks: **Replace my sector** or **Cancel**. It does not ask for another
   seed right after one. Then it shows the progress while the sector of that seed
   is generated. **Cancel** keeps the sector you have.

When the sector is ready, it replaces the one you are editing, pinned systems
too, and MAP opens. The undo history is gone, but the snapshots stay: take one
first (§12.3), and you can come back. Both buttons mark the project as changed.
Its folder keeps the old sector until you save.

### 11.7 DIFF (live)

The **DIFF** tab is wired (§DF1..§DF5). It compares two sectors — or shows
what a stretch of conflict simulation would do — and renders the result as a
click-to-expand tree.

1. Click **DIFF**. Pick what to **Compare** at the top:
   - **Two sectors** (§DF1) — choose a **Before** and an **After**. Each slot
     has a source combo: `Current sector` (the live in-memory sector),
     `Snapshot` (pick one of your named snapshots from §12.3), or `Load file…`
     (then **Choose file…** to browse to any `sector.json` on disk; in a browser
     it lists the `.json` files that the page has). The **Snapshot as 'before'**
     button is a shortcut: it takes a fresh snapshot of the live sector and points
     the before-slot at it, so you can edit, then diff against where you started.
   - **Simulate conflict** (§DF2) — set the number of **Conflict turns**. The
     builder clones the current sector, runs `advance_sector` N times (hysteresis
     preserved), and diffs the result against the un-advanced original. This is
     the "what happens if the sector simmers for N turns" view.
2. **What to include** (§DF4): tick **skip world-level changes** / **skip route
   changes** to collapse those strata, and raise **Smallest faction change** to
   drop projection-power movements below the threshold as noise. **Top faction
   changes** caps the faction list.
3. Click **Compute diff**. The tab scrolls to the result, a tree of strata
   (§DF3) — **Systems**, **Routes**, **Factions**, **Regions**, **Relations**,
   **Economy** — most headers showing `+added −removed ~changed` counts. Expand
   a header to see per-entity rows; expand a changed system to see its control
   deltas, its conflict and its per-world changes.
4. **Export** (§DF5): click **Choose folder…**, then **Export diff**. `diff.md`
   and `diff.json` land in the chosen folder — the same artefacts the
   `sectorforge diff` CLI writes. (In a browser there is no folder to choose;
   they leave as `diff.zip`.)

### 11.8 ANALYTICS (live)

The **ANALYTICS** tab is wired (§A1..§A4). It is the in-app face of
`sectorforge analyze` — a read-only balance dashboard over the live sector.

1. Click **ANALYTICS**, then **Analyze**. The dashboard computes from the
   current in-memory sector and shows:
   - A headline count line (systems / worlds / routes / factions) plus a
     low-confidence warning for tiny sectors.
   - **Faction balance** — the Gini coefficient plus a top-20 table of each
     faction's share of total projection (§11.1), world presence, and system
     presence. Hover a name to see the faction's id.
   - **World & claim stats** — contested-world ratio, average claims per
     world, and claim-kind / dominance / system-state buckets.
   - **Distributions** — world types, star colours, populations, route types,
     route stability (count + percent).
   - **Route-graph connectivity** — component count, largest component,
     diameter, articulation points, isolated systems.
   - **Subsector political variety** and the derived **health flags**.
2. **Warning thresholds** (§A2): edit **Max faction share**, **Max contested
   ratio**, **Tiny-sector size**, **Flag if disconnected**, and **Flag choke
   points**. Editing any field clears the cached report, so re-click **Analyze**
   to refresh. **Load from project** seeds the editor from the open project's
   config; **Reset to defaults** restores the built-ins.
3. **Strict** (§A3): tick this to treat *every* health flag as a CI failure
   (parity with `sectorforge analyze --strict`). A red banner then reports how
   many flags would fail the build.
4. **Export** (§A4): click **Choose folder…**, then **Export report** to write
   `analysis.md` and `analysis.json`, the same artefacts the
   `sectorforge analyze --out <dir>` CLI produces. (In a browser there is no
   folder to choose; they leave as `analysis.zip`.)

### 11.9 INTERESTINGNESS (live)

The **INTERESTINGNESS** tab is wired (§INT1..§INT4) — the in-app face of
`sectorforge interestingness`, scoring how dramatically interesting the sector
is.

1. **Target profile** (§INT1): pick one of *Political sandbox*, *Grim collapse*,
   *Mercantile*, *Villainous*, *Frontier*; switching profiles clears the cached
   scorecard.
2. **▶ Score sector** (§INT2): click to compute the overall 0–100 score plus the
   derived strengths and weaknesses.
3. **Metric bands** (§INT3): one bar per metric, with the target band
   shaded, the observed value ticked, and a fit percentage.
4. **Tune metric targets** (§INT4): add a metric and tune its low / high / floor /
   ceil / weight; each profile keeps its own.

### 11.10 SEGMENTUM (live)

The **SEGMENTUM** tab is wired (§SG1..§SG5). It is the in-app face of the
multi-sector composition that `sectorforge compose` drives: it stitches
several independently-generated child sector projects into one super-grid
joined by inter-sector warp links.

1. Click **SEGMENTUM**, then **New segmentum…** (seeds a blank 2×1 grid named
   after your project), or **Open segmentum.toml…** to open an existing one. If
   the open one has unsaved changes, in the document or in its links, a dialog
   asks first; after **✖ Close**, click the button again.
2. **Segmentum setup** (§SG1): set **Columns** × **Rows**, **Stitch seed**, and
   **Faction handling** (*Shared roster* treats matching faction ids across
   children as the same entity; *Independent rosters* namespaces them).
   **Stitching rules** (§SG1) controls **Max links per pair**, **Border depth**,
   and the **Default route type** / **Default stability** stamped on each link.
   **Child sectors** has one block per child (id, project, column, row, seed
   override, title override). **➕ Add child** appends one with the first free
   name and place; use **Pick…** to choose its project folder (in a browser, from
   the page's list). A child's **🗑 Remove** asks you to confirm. The **Super-grid
   layout** (§SG1) shows slot occupancy and flags duplicate slots in red, up to 64
   columns and rows. **Save segmentum.toml** writes the document back to disk.
3. **Compose** (§SG2), above the setup: click **Choose output folder…**, then
   **▶ Compose**, which needs a project for every child. Composition runs
   off-thread — below a progress bar you read what it does, for example *Sector 1
   of 2, child-1: drawing its system maps… 448 of 2524*. **■ Cancel** stops a long
   run before the next file; what is written already stays, and the message names the
   folder. Until the end, the buttons at the top are locked. In a browser there is no
   folder to choose: the result goes to `/Projects/<segmentum id>`, and a cancelled run
   writes nothing.
   Composing makes the links new, so export first (step 6) to keep your changes
   to them.
4. **Composed summary** (§SG3): once compose finishes (or you **Open composed
   segmentum.json…**), a green line at the top says so (a red one, what went
   wrong), and the tab scrolls to the result — generator version, stitch-seed /
   settings digests, aggregate system / world / route / link counts, and a
   per-child table.
5. **Inter-sector warp links** (§SG4): edit each warp link's endpoints
   (**From system** / **To system** ids), **Distance**, route type and stability,
   with per-row **🗑** (which asks you to confirm); **➕ Add link** appends a manual
   link (pick the two child sectors, type the two system ids), inferring its
   border orientation.
6. **Export segmentum.json + .md** (§SG5), directly below the summary, writes
   the (possibly hand-edited) result — `segmentum.json`, `segmentum.md`, and
   `super_manifest.json`, the same artefacts the `sectorforge compose` CLI emits
   — into the folder of the compose run, or of the `segmentum.json` you opened.
   No `segmentum.toml` has to be open for it. Only after this step can the Viewer
   open the segmentum (in a browser with **Files** → **Open in Viewer**).

> **Note.** Each child `project` must be a real sector project on disk (the
> kind §1 creates). Composition generates every child from scratch using its
> own (or the overridden) seed, so a compose can take a while for large grids.
> It reads the settings and data files of the project, not its sector: what you
> built or changed by hand on the map of a child is not in the segmentum.

### 11.11 EXPORT (live)

The **EXPORT** tab is wired (§EX1..§EX8). It writes the same files as
`sectorforge generate --formats …` and the report commands of the CLI, but from
the **live in-memory sector**, into a folder you choose.

1. Click **EXPORT**, then **Choose folder**. Every export button stays
   disabled until a folder is picked. In a browser there is no folder to pick:
   the buttons work at once, and the files of one export leave together as
   `<sector-id>.zip`.
2. **Output formats + manifest** (§EX1 / §EX2): tick which formats the bundle
   writes (`json`, `markdown`, `bitmap (png)`, `svg`, `html`), plus **Write a
   manifest file**, **Pretty-print JSON**, and **One JSON file per system**.
   These edit the project's own output config, so they round-trip to
   `sectorforge.toml` on the next save. **Export bundle** (§EX1) writes the
   enabled formats (and the manifest) for the live sector. Bundles and reports are
   written in the background, with a progress bar, a line that says what comes at
   the moment, and a **■ Cancel** button, which stops before the next file (what is
   written already stays); the other export buttons wait until the end. Then a green line below the buttons tells the result, or a red one what
   went wrong; it stays until the next export.
3. **Image (PNG) settings** (§EX3): **Sector map zoom** (1–8) and **System map
   zoom** (1–5), **Draw systems** (one PNG per system, see §4.4), **Shade
   faction areas**, and a **Heatmap overlay** picker — applied
   to the PNG / per-system maps the bundle emits. The **map theme** of these PNGs
   is the one you pick on the MAP tab (§2.3), so the live map and the exported
   image always agree.
4. **HTML page settings** (§EX4): **Colour theme** (Dark, Parchment or
   Hololithic), **Player viewpoint** (restrict the inlined sector to one
   faction's view, or *None (full edition)* for the full GM edition), **Min.
   knowledge level**, **Large-page warning**, and **Compact embedded data**.
5. **Lore & report exports** (§EX7): one button each for `history`, `personae`,
   `hooks`, `prose`, `relations`, `regions`, `economy`, `interestingness`,
   `briefing`, `missions`, `sites`, and `analyze`. Each derives over the live
   sector and writes `<name>.md` + `<name>.json` (the same files the matching
   `sectorforge <name>` CLI subcommand writes). Three have a name of their own:
   `gazetteer` (prose), `briefing-gm_full_truth` and `analysis`. `relations`,
   `regions` and `economy` export the sector's own edited data, so painted warp
   regions and edited economy survive. Relations and history are brought up to
   date first, and `history` has your own events too. In a sector built by hand,
   `economy` is empty until you have clicked **↺ Re-derive economy** (§11.2).
6. **Single-system export** (§EX5): mirrors `generate-system`. It makes a **new**
   system; to get your own ones as files, tick **One JSON file per system** above.
   Give an optional **Seed** (blank = project seed), a hex column and row, and a
   **System number**, then **Generate + write system** writes `<sys-id>.json`
   (+ optional `<sys-id>.md`). This reads the **saved** project, so open / save the
   project first.
7. **Markdown preview** (§EX6): **Refresh preview** shows a live
   `render-markdown` of the in-memory sector in a scrollable pane. `Ctrl+A` does
   not select all of it; for the whole text, export `markdown`.
8. **Export everything** (§EX8): runs the §EX1 bundle and every §EX7 overlay
   into the chosen folder in one click. The result line then reads *Exported to
   …: json, …, 12 reports*, or *N of 12 reports failed: …* with the name of each
   failed report and the reason.

> **Note.** Exports use the live, possibly-unsaved in-memory sector — except
> the §EX5 single-system export, which (like the CLI) regenerates one
> system from the project's saved catalogs.

---

## 12. Validation, invariants, undo

These are not tabs — they are always-on systems you should know about.

### 12.1 The footer

Every tab has a footer that surfaces (left to right): a `● dirty` / `clean`
indicator, a one-line **sector entity-count** readout
(`N sys · N wld · N rt · N fac`), a coloured **health pip** followed by an inline
validation + invariant summary (`validation: N err / M warn · invariants: K`), the
command-bus cursor (`cmd P/Q`: of Q steps on the undo list, P are done), a
**live-derivation freshness** readout, and at the end the project path, which is
cut when it is long. Work that runs in the background shows its progress in the
tab or window that started it.

Every segment is rendered in **monospace** so the counts and cursors align into a
tabular strip, and each is coloured by state: `clean` reads green and `● dirty` /
`project: (unsaved)` amber. The **health pip** gives the validation summary its
colour:

- grey `○` before the first check, with the words *not checked yet*;
- green `✔` when there is nothing to report;
- amber `!` when there are only warnings;
- red `✖` when at least one error or invariant violation fires, or any warning
  under strict mode.

What the numbers mean:

- **Live-derivation freshness** (§39). `deriv N` counts the overlays
  (economy, relations, history, personae, hooks, sites, missions, prose,
  analytics, briefing, interestingness) you have generated this session.
  When you edit something on one tab that another overlay depends on — say
  you move a system while the HOOKS tab holds a generated report — a yellow
  `stale M` tag appears (hover it to see which overlays are affected). The
  builder re-derives a stale overlay automatically the moment you open its
  tab, so you always read a live result; the tag just tells you what is
  waiting to refresh. Undo, redo and a revert to a snapshot (§12.3) set the tag
  too. A save or an export first refreshes economy, relations and history, because
  they are part of the files. Only an economy that came with the project waits for
  its button (§11.2).

- **Validation** counts pre-generation rule checks (your config and data
  are coherent). The tutorial sector has one warning, *system name pool is empty*:
  the generator knows no names and writes `System 1`, `System 2`, … You can leave
  it.
- **Invariant violations** counts post-generation integrity failures (no
  orphan worlds, no overlapping region hexes, …).

The footer is read-only, but the **VALIDATION** and **INVARIANTS** tabs are
not — they list the actual issues. VALIDATION groups errors and warnings by
file; open a group to read its messages in full. Click one for its details; the
button **▸ Open …** there leads to the text of the offending `.toml` in **PROJECT →
Files**. The checks run by themselves after a change, and **🔄 Re-validate** at the
top runs them whenever you like. INVARIANTS groups violations by entity stratum
(click one, then **▸ Jump to entity** for the offending system / world / route /
faction / region), and carries a read-only **Invariant catalogue** — the full list
of every code the checker can raise, with a one-line description each, so you can
audit what is enforced even on a clean sector. **🔄 Run checks**, later **🔄 Re-run
checks**, starts these checks by hand. You can also re-run
`cargo run --bin sectorforge -- validate --project <path>` from a terminal.

> **Strict mode.** The VALIDATION tab header has a **Strict** checkbox. Turn it
> on and validation *warnings* are treated as errors: the health pip goes red on
> a warning, and the pre-export gate (§15) refuses to export until they are
> cleared. This mirrors `sectorforge validate --strict` for CI-style discipline.

### 12.2 Undo / Redo

Every structural edit goes through the command bus (R4) and is undoable.

- `Cmd+Z` (macOS) / `Ctrl+Z` (Win/Linux) — undo.
- `Cmd+Shift+Z` / `Ctrl+Shift+Z` (or `Cmd+Y` / `Ctrl+Y`) — redo.
- `Cmd+S` / `Ctrl+S` — save everything (§1.3), on every tab.

One click is one step, also when it changes many things, like an operation on a
selection or the removal of a system with its worlds and routes. One drag of a
slider, or one visit of a field, is one step, too. An edit that changes nothing leaves
none. While you hold a mouse button down, the shortcuts wait.
Undo puts a deleted thing back at its old place in the list.

While the cursor stands in a field, `Ctrl+Z` only takes back what you typed there.
The text is taken over, as one step, when you leave the field with `Enter`, `Tab`
or a click elsewhere. `Tab` may lead into the next field, so press `Enter` if you
want to undo right after it. An ID that is already in use is not taken over; the
reason stands beside the field.

Not on the undo list are the settings in **PROJECT → Generation** and on EXPORT,
the map theme (§2.3), pins (§7), and your changes on SUBSECTORS (§9).

The undo ring holds 200 commands by default. There is no undo limit warning
when commands get evicted off the end, so for big-bang edits use snapshots
(see next).

### 12.3 Snapshots

A snapshot is a named save point — a frozen copy of the sector at a given
command-log position. Useful before doing something risky. It holds the sector,
its seed, the content of the data files and your changes on SUBSECTORS, but no
other settings of the project.

Look for the **Snapshots** section under PROJECT. Type a name (`pre-routes`,
`pre-cult`, etc.) then click **📸 Take snapshot** (or press Enter in the name
field). A name that is taken gets `-2`, `-3` and so on. **↩ revert** beside a
snapshot goes back to it, and **×** deletes it — both ask you to confirm, since
neither can be taken back with undo.

Going back drops everything that you did after the snapshot. The steps before it
can still be undone, unless you had undone some of them in between and gone on
from there. A data file that you saved in **Files** (§1.4), or that another program
changed, keeps its new content.

Snapshots stay when **Apply preview** (§7), **Apply seed** or **View on map**
(§11.6) replaces the sector. They last only while the project is open; they are
not saved with it.

---

## 13. Navigating between tabs

The builder is built around 27 tabs that share state. To move quickly
between them, many names are clickable links that jump you to the tab that
owns that entity, with the entity already selected.

### 13.1 Clicking entity references

A link is a coloured name, usually with a small `→` in front: a faction id
(`→ imperial`), a world, or a route (`→ route-sys-0001-sys-0002`). Clicking
sends you to the FACTIONS, WORLD or ROUTES tab respectively, with the
inspector already focused on that entity.

For example:
- On the **WORLD** tab, the header line shows `in Velikan` next to an
  `→ open system` link; click the link to jump to the SYSTEM tab with
  Velikan selected.
- On the **SYSTEM** tab, the **Worlds** section lists every world as a
  `→ name` link (with the world id shown beside it); click any to drop
  into the WORLD tab with that world focused.
- In the **HISTORY** chronicle, each event has a `◎ Show on map` button
  (a `◎` icon on compact rows) that
  jumps to the tab of whatever the event is anchored on — system, world,
  region, route, subsector, all handled uniformly.

### 13.2 Back / forward

Two chevrons sit in the slim top bar (`‹ ›`). They walk a
per-session navigation history of up to 64 jumps. Only jumps by a link count,
not a click in the navigation rail. The same actions are bound to **Alt+←** and
**Alt+→** (Linux/Win) or **⌥+←** / **⌥+→** (macOS).

The history does **not** persist across sessions — reopening a project
starts the stacks empty. It is also separate from undo (Cmd+Z): going
back through linked entities does not undo your edits.

### 13.3 Tab-only jumps

A handful of buttons name a tab instead of an entity: **Open map →** on
ECONOMY, **Open REGIONS tab →** on SYSTEM, **Edit presence in Control tab →**
on FACTIONS. These jump to the tab without changing what is selected inside it.

### 13.4 Command palette (Ctrl+K / Cmd+K)

Press **Ctrl+K** (Windows/Linux) or **Cmd+K** (macOS) to open the **command
palette** — a centered fuzzy-search box over every tab and action. Type to
filter (names with a word that starts like that come first), **↑ / ↓** to move the
highlight, **Enter** to run the highlighted
entry, **Esc** (or a click on the dimmed page) to close. Selecting a tab jumps
there; **Auto-assign archetypes** (§AR2) and **Derive baseline intel** (§I3) run
at once and can be undone; an entry with `…`, such as **Add system… (go to MAP)**,
only opens the tab where you do it. **Undo / Redo / Save project / Take
snapshot** are in there too. **Save project** does the same as `Ctrl+S` (§1.3). If
an action fails, a message says why.

---

## 14. Save, close, reopen

### 14.1 Save

Press **Ctrl+S** (**Cmd+S** on macOS), or click **Save all** on **PROJECT**
(§1.3). The status footer should clear its `dirty` indicator.

### 14.2 Close the builder

Just close the window. If something is not saved, the desktop builder asks
*Close the Builder? Your unsaved changes will be lost.* **Cancel** keeps it open.
The question covers all open project tabs, SEGMENTUM, a wizard that is under way
(§1.6), and a text that you are still typing. A browser asks in the same cases
before it closes the page.

### 14.3 Reopen

Three paths:

- Relaunch with `cargo run --release -p sectorforge-builder -- --project
  <path-to-tutorial-sector>`. In a browser, open the same address again: it
  names the project you had open.
- Or launch with no args and click the project under **Recent projects** on
  PROJECT.
- Or click **Open project…** there, then **Choose folder…**, and pick the folder
  (in a browser, from the page's list).

The last two warn you when unsaved changes of the open project would be lost.

The sector, factions and regions round-trip through disk, so what you see should
match what you left. Snapshots, the undo history, pins (§7) and your changes on
SUBSECTORS (§9) are not saved.

---

## 15. Export

Click **EXPORT**, **Choose folder** (not needed in a browser), tick the formats
you want, and hit **Export bundle** (or **Export everything** for the bundle
plus every overlay). See §11.11 for the full tour of the tab.

> **Export refuses an invalid sector.** Both buttons run a validation +
> invariant check first (the same gate the `sectorforge generate` CLI uses). If
> the sector has any validation error or invariant violation — or any warning
> while §12.1 **Strict** mode is on — the export is refused and the reason is
> shown in red instead of writing files. Clear the issues in the VALIDATION /
> INVARIANTS tabs (or turn off strict) and export again.

With every format ticked, the folder holds:

- `sector.json` — full machine-readable model.
- `sector.md` — Markdown briefing.
- `sector.png` — bitmap of the hex map with legend; `systems/` has one picture
  per system.
- `sector.svg` — vector version of the same.
- `sector.html` — self-contained interactive HTML viewer (open in a browser).

> **Careful with the CLI.** `sectorforge generate` does not export the sector that
> you built. It makes a **new** one from the settings and data files of the
> project, and without `--out` it writes it over your saved
> `tutorial-sector/out/sector.json`, without a question. Always give it a folder
> outside the project.

Headless, `render-markdown` and the report commands (§11.5) read your saved sector
with `--sector`:

```bash
cargo run --release -p sectorforge -- render-markdown \
    --sector ./tutorial-sector/out/sector.json \
    --out ./tutorial-sector.md
```

---

## 16. Where to go next

Now that you have built a small sector end-to-end:

- Skip the manual build next time: **PROJECT → Random sector…** (§1.5) rolls a
  complete, fully-featured sector — every overlay enabled — from just a size.
- Or steer the generator stage by stage with the **ITERATIVE** tab (§1.6),
  re-rolling any layer before you commit.
- Use the **SEARCH** tab (§11.6) to find a seed with specific properties and
  apply it straight onto the current project, then keep editing from there.
- In **PROJECT → Generation → Start a new sector from a preset**, click **Open
  preset launcher**. Type the name of a curated preset (`m42-classic`,
  `embattled-frontier`, `mercantile-crossroads`, `dead-sector`), a new folder
  (it cannot be left empty; in a browser it is always inside `/Projects`) and a
  seed, then click **Create and open**. If that fails, the window stays open and
  says why. The new project opens in a tab of its own at the top of the window,
  next to the one you have. It has no systems yet; fill it with **Regenerate
  preview** and **Apply preview** (§7).
- Compose multiple sector projects into a super-manifest from the
  **SEGMENTUM** tab (§11.10), or with the `sectorforge compose` CLI.
- Read [GUIDE.md](GUIDE.md) for the engineering-level details on every module the
  builder calls into.

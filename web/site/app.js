// What the three pages share: files, downloads, and jobs beside the page.
//
// The programs run unchanged and expect a disk. Every page has one in memory
// (`src/fs/memory.rs`). It is filled here when the page opens. What a program changes is stored
// in this browser and passed on to the other open pages.

const STORE = '40k-sector-generator';
const TEMPORARY = /^\/(Downloads|tmp)(\/|$)/; // leaves as a download, or was never asked for
const OFFLINE = 'Check your connection, then reload the page.';

let program, engine, glue; // the program, its compiled code, and the address of its JavaScript
let included = {}; // presets and examples: path to text
const kept = new Set(); // paths that this browser stores
const unsent = new Map(); // changes that could not be stored yet
let persistent = false; // whether the browser was asked not to delete the files by itself
let warned = false; // whether the page shows a warning that ends when something is stored

export const make = (tag, props, ...inside) => {
  const element = Object.assign(document.createElement(tag), props);
  element.append(...inside);
  return element;
};
const note = (...inside) => document.getElementById('note').replaceChildren(...inside);
const openButton = document.getElementById('open-files');

// ── Starting ────────────────────────────────────────────────────────────────

/** Loads `dist/<name>.js` with its `.wasm` and fills its disk. */
export async function load(name) {
  const early = [];
  others.onmessage = ({ data }) => early.push(data);
  const get = async (path, options) => {
    // A download that is stuck fails after five minutes, so that a reload can start a new one.
    const answer = await fetch(path, { signal: AbortSignal.timeout?.(300000), ...options });
    if (!answer.ok) throw Error(`${path}: ${answer.status}`);
    return answer;
  };
  const site = await (await get('dist/files.json', { cache: 'no-cache' })).json();
  // The version keeps a new program from running with an old file that the browser still has.
  const address = file => new URL(`dist/${name}${file}?v=${site.version}`, document.baseURI).href;
  glue = address('.js');
  [program, engine] = await Promise.all([import(glue), WebAssembly.compileStreaming(get(address('_bg.wasm')))]);
  await program.default({ module_or_path: engine });
  included = site.files;
  writeOriginals('');
  program.disk_changes(); // what comes with the site needs no storing
  note();
  for (const changes of [await stored(), ...early]) receive(changes);
  others.onmessage = ({ data }) => {
    receive(data);
    // The programs look for changed data files, but not for a changed sector.
    if (!shown || ![...data.keys()].some(path => path.endsWith('.json') && (path === shown || path.startsWith(shown + '/')))) return;
    warned = true;
    note('Another tab changed or deleted the sector that is open here. Reload this page to see that, or save to keep the sector that you see.');
  };
  openButton.disabled = false;
  return program;
}

/** The presets and examples at `path` or inside it. */
const originals = path => Object.keys(included).filter(file => file === path || file.startsWith(path + '/'));

function writeOriginals(path) {
  const encoder = new TextEncoder();
  for (const file of originals(path)) program.disk_write(file, encoder.encode(included[file]));
}

function receive(changes) {
  for (const [path, record] of changes) {
    program.disk_put(path, record, false);
    kept.add(path);
  }
  if (dialog.open) showFiles();
}

/** Shows one of the programs with a window in the page's canvas. */
export async function startApp(name) {
  try {
    await load(`sectorforge-${name}`);
    const args = [...new URLSearchParams(location.hash.slice(1))].map(([flag, value]) => `--${flag}=${value}`);
    document.title = program.start(document.querySelector('canvas'), args);
  } catch (e) { crashed(typeof e === 'string' ? e : `${e}. ${OFFLINE}`, 'The program could not start'); }
}

// ── Storing ─────────────────────────────────────────────────────────────────

const others = new BroadcastChannel(STORE);
let database;

const finished = request => new Promise((done, failed) => {
  request.onsuccess = request.oncomplete = () => done(request.result);
  request.onerror = request.onabort = () => failed(request.error ?? Error('the browser gave no reason'));
});

async function stored() {
  try {
    const open = indexedDB.open(STORE, 1);
    open.onupgradeneeded = () => open.result.createObjectStore('files');
    database = await finished(open);
    const files = database.transaction('files').objectStore('files');
    const [paths, records] = await Promise.all([finished(files.getAllKeys()), finished(files.getAll())]);
    return paths.map((path, i) => [path, records[i]]);
  } catch (e) {
    note(`This browser does not let the page keep files (${e.message}). Download your work before you leave.`);
    return [];
  }
}

/** Stores what the program changed, and hands over what it exported. False if storing failed. */
export function keep() {
  const changes = program.disk_changes();
  let exported = false;
  for (const [path, record] of changes) if (TEMPORARY.test(path)) {
    exported ||= record && path.startsWith('/Downloads/');
    changes.delete(path);
  }
  if (exported) handOver();
  if (!changes.size) return true;
  others.postMessage(changes);
  for (const [path, record] of changes) {
    kept.add(path);
    unsent.set(path, record);
  }
  return store();
}

/** Stores all changes that are not stored yet. False if that failed. */
export async function store() {
  const batch = [...unsent];
  try {
    if (!database) throw Error('storage is switched off');
    if (!persistent && batch.some(([path]) => path.startsWith('/Projects/'))) {
      persistent = true; // only once, because some browsers ask the visitor
      navigator.storage?.persist?.().catch(() => {});
    }
    const change = database.transaction('files', 'readwrite'), files = change.objectStore('files');
    for (const [path, record] of batch) files.put(record, path); // `null` marks a deleted file
    await finished(change);
    for (const [path, record] of batch) if (unsent.get(path) === record) unsent.delete(path);
    if (warned) note();
    warned = false;
    return true;
  } catch (e) {
    warned = true;
    note(`Your last changes are not stored (${e.message}). Download your work with Files before you close this page.`);
    return false;
  }
}

// ── Downloading ─────────────────────────────────────────────────────────────

const list = () => JSON.parse(program.disk_list());

/** Everything in `/Downloads` leaves the page: a file as it is, a folder as a `.zip`. */
function handOver() {
  const found = list().filter(({ path }) => /^\/Downloads\/[^/]+$/.test(path));
  let links;
  try {
    links = found.map(({ path, dir }) => linkToFile(path, dir));
  } catch (e) {
    return note(`The download failed: ${e.message ?? e}.`);
  } finally {
    program.disk_remove('/Downloads');
    program.disk_changes();
  }
  for (const old of document.querySelectorAll('#note a')) URL.revokeObjectURL(old.href);
  // The links stay, because a browser may block a download that starts by itself.
  note('Downloaded: ', ...links.flatMap(link => [link, ' ']));
  for (const link of links) link.click();
}

/** A link that downloads a file as it is and a folder as a `.zip`. */
function linkToFile(path, dir) {
  const name = path.split('/').pop() + (dir ? '.zip' : '');
  const bytes = dir ? program.disk_zip(path) : program.disk_read(path);
  return make('a', { download: name, href: URL.createObjectURL(new Blob([bytes])) }, name);
}

// ── Working beside the page ─────────────────────────────────────────────────

/**
 * Calls the program's export `call` in a worker. `hear` receives `{text}` and `{progress}`, and at
 * the end `{output, changes}` or `{error}`. Returns a function that stops the work.
 */
export function work(call, args, hear) {
  const worker = new Worker('worker.js', { type: 'module' });
  const stop = () => { worker.onmessage = worker.onerror = null; worker.terminate(); };
  worker.onmessage = ({ data }) => {
    if (data.changes || data.error) stop();
    for (const [path, record] of data.changes ?? []) program.disk_put(path, record, true);
    hear(data);
    if (data.changes) keep();
  };
  worker.onerror = e => { stop(); hear({ error: e.message || `A part of the program could not be loaded. ${OFFLINE}` }); };
  // shortcut: every job gets a copy of all files. Send only what it needs when visitors keep
  // hundreds of megabytes.
  const files = program.disk_records();
  worker.postMessage({ glue, engine, files, call, args }, Array.from(files.values(), record => record.buffer));
  return stop;
}

// ── What the programs with a window call (`gui-core/src/web.rs`, `gui-core/src/dialogs.rs`) ──

const jobs = new Map(); // key to a function that stops the job
let unsaved = false;
let leaving = false; // whether the visitor agreed to lose the unsaved changes
let shown; // the project or sector in the window

const page = {
  crashed,
  after_frame(now, project = '') {
    unsaved = now;
    // The address follows, so that a reload opens the same project again.
    if (project && shown !== undefined && shown !== project) history.replaceState(null, '', '#' + new URLSearchParams({ project }));
    shown = project;
    queueMicrotask(keep);
  },
  start_job(key, name, input) {
    jobs.set(key, work('run_job', [name, input], ({ progress, output, error }) => {
      if (progress) return program.job_progress(key, ...progress);
      jobs.delete(key);
      if (error) program.job_failed(key, error);
      else program.job_done(key, output);
    }));
  },
  stop_job(key) {
    jobs.get(key)?.();
    jobs.delete(key);
  },
  ask_path: (question, suggested) => prompt(question, suggested) ?? undefined,
  confirm: question => confirm(question),
  choose: (title, extension) => openFiles({ title, extension }),
};
// An error that passes through a program leaves it frozen without a word.
globalThis.page = Object.fromEntries(Object.entries(page).map(([name, call]) => [name, (...args) => {
  try { return call(...args); } catch (e) { crashed(e); }
}]));

let down = false;
function crashed(why, heading = 'The program stopped') {
  if (down) return;
  down = true;
  unsaved = false;
  const help = /WebGL/.test(why) ? 'Turn on hardware acceleration in the settings of your browser, or use another browser.' : 'Files that you saved are safe.';
  const start = (label, hash) => make('button', { type: 'button', onclick: () => { location.hash = hash; location.reload(); } }, label);
  // Escape cannot be switched off, so the window comes back.
  const box = make('dialog', { onclose: () => box.showModal() }, make('h2', {}, heading), make('p', {}, String(why)), make('p', {}, help),
    start('Start again', location.hash), ' ', ...(location.hash ? [start('Start with nothing open', '')] : []));
  document.body.append(box);
  box.showModal();
}

window.addEventListener('error', e => { if (e.error instanceof WebAssembly.RuntimeError || /\.wasm/.test(e.filename)) crashed(e.error); });
// Also while the browser is still storing: leaving now would lose that.
window.addEventListener('beforeunload', e => {
  if ((unsaved && !leaving) || unsent.size) { e.preventDefault(); e.returnValue = ''; }
  leaving = false;
});
// A link to something else to open. The address must stay right for someone who does not leave.
window.addEventListener('hashchange', ({ oldURL }) => {
  if (down) return;
  if (unsaved && !confirm('Open something else? Your unsaved changes will be lost.')) return history.replaceState(null, '', oldURL);
  leaving = true;
  location.reload();
});
// Keys that the programs use and the browser wants too.
window.addEventListener('keydown', e => {
  if (document.querySelector('canvas') && !document.querySelector('dialog[open]') && (e.ctrlKey || e.metaKey) && /^[aksyz]$/i.test(e.key)) e.preventDefault();
}, true);

// ── The list of files ───────────────────────────────────────────────────────

const KINDS = { 'sectorforge.toml': 'Project', 'segmentum.json': 'Segmentum', 'sector.json': 'Sector' };
const LONGEST = 200;
let asked = {}; // what a program wants to know: `{title, extension}`
const heading = make('h2'), rows = make('ul'), more = make('p');
const filter = make('input', { type: 'search', placeholder: 'Filter', title: 'Filter', oninput: showFiles });
const button = (label, onclick) => make('button', { type: 'button', onclick }, label);
const dialog = make('dialog', { id: 'files' }, heading,
  make('p', {}, 'Your files are kept in this browser on this device, and nowhere else. Download what you do not want to lose.'),
  make('p', {}, button('Add a folder…', () => pick({ webkitdirectory: true })), ' ', button('Add files or a .zip…', () => pick({})), ' ', filter, ' ', button('Close', () => dialog.close())),
  rows, more);
document.body.append(dialog);
// The programs with a window listen on the whole page and would take these from the dialog.
for (const event of ['copy', 'cut', 'paste', 'keydown', 'keyup']) dialog.addEventListener(event, e => e.stopPropagation());
openButton.onclick = () => openFiles({});

function openFiles(question) {
  asked = question;
  filter.value = '';
  showFiles();
  dialog.showModal();
}

/**
 * Folders that a program can open, or the files with one extension, or the visitor's own files.
 * `changed` is when the visitor last changed something there, 0 for what comes with the page.
 */
function choices() {
  const files = list().filter(({ path, dir }) => !dir && !TEMPORARY.test(path) && !path.includes('/.'));
  const has = new Set(files.map(({ path }) => path));
  const original = path => path in included && new TextDecoder().decode(program.disk_read(path)) === included[path];
  const own = files.filter(({ path }) => kept.has(path) && !original(path));
  const changed = place => Math.max(0, ...own.filter(({ path }) => path === place || path.startsWith(place + '/')).map(({ time }) => time));
  const file = ({ path }) => ({ path, changed: changed(path), sector: path.endsWith('.json') });
  if (asked.extension) return files.filter(({ path }) => path.endsWith('.' + asked.extension)).map(file);
  const folders = new Map();
  const inFolder = path => [...folders.keys()].some(folder => path.startsWith(folder + '/'));
  for (const [name, kind] of Object.entries(KINDS)) for (const { path } of files) {
    const folder = path.slice(0, -name.length - 1);
    // The folder of all projects is not one, and neither is a folder with a sector beside projects.
    if (!folder || folder === '/Projects' || (kind === 'Sector' && [...folders.keys()].some(other => other.startsWith(folder + '/')))) continue;
    // A preset has only some of its files. The programs make projects from it.
    if (path.endsWith('/' + name) && !inFolder(path) && !path.startsWith('/presets/')) folders.set(folder, { path: folder, kind, changed: changed(folder), sector: has.has(`${folder}/out/sector.json`) || has.has(`${folder}/sector.json`) });
  }
  if (asked.title) return [...folders.values()].filter(({ kind }) => kind === 'Project');
  return [...folders.values(), ...own.filter(({ path }) => !inFolder(path)).map(file)];
}

function showFiles() {
  const wanted = filter.value.toLowerCase();
  const found = choices().filter(({ path }) => path.toLowerCase().includes(wanted));
  found.sort((a, b) => b.changed - a.changed);
  heading.textContent = asked.title ?? 'Files';
  rows.replaceChildren(...found.slice(0, LONGEST).map(row));
  more.textContent = found.length > LONGEST ? `${found.length - LONGEST} more. Use the filter to find them.` : found.length ? '' : 'Nothing found.';
}

export const exists = path => list().some(entry => entry.path === path);

function row({ path, kind, changed, sector }) {
  const open = (name, flag, target) => make('a', { onclick: () => dialog.close(), href: `${name.toLowerCase()}.html#${new URLSearchParams({ [flag]: target })}` }, `Open in ${name}`);
  const actions = [];
  if (asked.title) actions.push(button('Choose', () => { dialog.close(); program.chosen(asked.title, path); }));
  else {
    if (kind === 'Project') actions.push(open('Builder', 'project', path));
    if (kind === 'Segmentum') actions.push(open('Viewer', 'segmentum', `${path}/segmentum.json`));
    else if (sector) actions.push(open('Viewer', 'project', path));
    actions.push(button('Download', () => download(path, kind)));
    if (changed) actions.push(button(originals(path).length ? 'Undo changes' : 'Delete', () => remove(path)));
  }
  const about = [kind, changed ? new Date(changed).toLocaleString() : 'comes with this page'].filter(Boolean).join(', ');
  return make('li', {}, make('span', {}, make('b', {}, path), ' ', about), make('span', {}, ...actions.flatMap(action => [action, ' '])));
}

export function download(path, dir) {
  const link = linkToFile(path, dir);
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 60000);
}

function remove(path) {
  const inside = list().filter(file => !file.dir && file.path.startsWith(path + '/')).length;
  const question = originals(path).length ? `Undo all your changes in ${path}?` : `Delete ${path}${inside ? ` with ${inside} files` : ''}?`;
  if (!confirm(`${question} This cannot be taken back.`)) return;
  program.disk_remove(path);
  writeOriginals(path);
  keep();
  showFiles();
}

/** `path`, or the first of `path-2`, `path-3`… that is not taken. */
export function free(path) {
  let name = path;
  for (let n = 2; exists(name); n++) name = path.replace(/(\.[^./]*)?$/, `-${n}$1`);
  return name;
}

function pick(props) {
  const input = make('input', { type: 'file', multiple: true, ...props });
  input.onchange = async () => {
    try { await bringIn(input.files); } catch (e) { alert(`Not everything was added: ${e.message ?? e}`); }
    keep();
    showFiles();
  };
  input.click();
}

async function bringIn(files) {
  const places = new Map(); // first part of the name to where it goes
  for (const file of files) {
    const [first, ...rest] = (file.webkitRelativePath || file.name).split('/');
    const bytes = new Uint8Array(await file.arrayBuffer());
    if (!rest.length && /\.zip$/i.test(first)) {
      program.disk_unzip(bytes, free(`/Projects/${first.slice(0, -4)}`));
      continue;
    }
    if (!places.has(first)) places.set(first, free(`/Projects/${first}`));
    program.disk_write([places.get(first), ...rest].join('/'), bytes);
  }
}

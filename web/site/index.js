// The Generator page: the command-line program with a form for what most visitors want.
import { download, exists, free, keep, load, make, store, work } from './app.js';
import { markdown } from './markdown.js';

const $ = id => document.getElementById(id);
const { settings, commands } = document.forms;
const article = document.querySelector('article');
let frame = document.querySelector('iframe');
let program;
let project; // where the sector on the page is, until the visitor keeps it. None while it is made
let copy; // where they keep it

// `$SECTOR` is the sector on the page, also in what a visitor types.
const READY = {
  'About this sector': {
    'Description': 'render-markdown --sector $SECTOR/out/sector.json',
    'Analysis': 'analyze --project $SECTOR',
    'History': 'history --project $SECTOR',
    'People': 'personae --project $SECTOR',
    'Sites': 'sites --project $SECTOR',
    'Story hooks': 'hooks --project $SECTOR',
    'Missions': 'missions --project $SECTOR',
    'Gazetteer': 'prose --project $SECTOR',
    'Relations': 'relations --project $SECTOR',
    'Economy': 'economy --project $SECTOR',
    'Regions': 'regions --project $SECTOR',
    'How interesting it is': 'interestingness --project $SECTOR --profile political_sandbox',
    'Briefing for players': 'briefing --project $SECTOR --preset public_atlas --out /tmp/briefing',
    'What changes in 5 ticks': 'diff --project $SECTOR --ticks 5',
    'One more system': 'generate-system --project $SECTOR --seed one-more --markdown --out /tmp/system.json',
    'World types': 'inspect-worlds --data-dir $SECTOR/data/worlds',
    'Check the project': 'validate --project $SECTOR',
    'Check the sector': 'validate-sector --sector $SECTOR/out/sector.json',
  },
  'Files to download': {
    'Map as PNG': 'generate --project $SECTOR --allow-warnings --formats png --theme imperial_archive --heatmap threat --out /Downloads/png',
    'Map as SVG': 'generate --project $SECTOR --allow-warnings --formats svg --out /Downloads/svg',
  },
  'More of the program': {
    'Search for a seed': 'search --project $SECTOR --wishes examples/wishes_example.toml',
    'New project from a preset': 'new --preset m42-classic --seed my-seed --out /Projects/my-sector',
    'New random project': 'random --size medium --out /Projects/my-random-sector',
    'New segmentum': 'compose --segmentum examples/segmentum_example.toml --out /Projects/my-segmentum',
    'Presets': 'list-presets',
    'Help': '--help',
  },
};

// ── Running commands ────────────────────────────────────────────────────────

let end = () => {};
const status = text => { $('status').textContent = text; };

/** Runs one command. The answer never comes if another command takes its place. */
function run(args) {
  end();
  $('busy').hidden = false;
  const text = { false: '', true: '' };
  return new Promise(done => {
    end = work('run', [args], message => {
      for (const [error, chunk] of message.text ?? []) text[error] += chunk;
      const last = text.true.trimEnd().split('\n').pop();
      if (message.text && last.startsWith('[sectorforge] ')) status(last.slice(14));
      if (!message.error && !message.changes) return;
      $('busy').hidden = true;
      const log = text.true + (message.error ?? '');
      done({ code: message.error ? 1 : message.output, out: text.false, log, changes: message.changes ?? new Map() });
    });
  });
}

/** Splits a line at its spaces. Quotes hold words together, and one without a partner is a letter. */
const words = line => (line.match(/(?:"[^"]*"|'[^']*'|\S)+/g) ?? []).map(word => word.replace(/"([^"]*)"|'([^']*)'/g, '$1$2'));

async function runLine() {
  commands.ready.value = ''; // so that the same report can be chosen again
  if (!project && commands.line.value.includes('$SECTOR')) return status('Generate a sector first.');
  const args = words(commands.line.value.replaceAll('$SECTOR', project));
  if (args[0] === 'sectorforge') args.shift();
  status('Running…');
  const { code, out, log, changes } = await run(args);
  status(code ? `Stopped with exit code ${code}.` : 'Done.');
  const written = JSON.parse(program.disk_list()).filter(({ path, dir }) => !dir && changes.get(path)).map(({ path }) => path);
  const report = out.startsWith('# ') ? markdown(out) : plain(out);
  const shown = make('div', {}, report);
  const list = written.map(path => make('li', {}, `${path} `, make('button', { type: 'button', onclick: () => { shown.replaceChildren(view(path)); show(article); } }, 'Show')));
  article.replaceChildren(shown,
    ...(list.length ? [make('details', { open: list.length < 20 }, make('summary', {}, `Files written: ${list.length}`), make('ul', {}, ...list))] : []),
    ...(log ? [make('details', { open: code !== 0 }, make('summary', {}, 'Log'), make('pre', {}, log))] : []));
  const text = !out.startsWith('# ') && written.find(path => path.startsWith('/tmp/') && path.endsWith('.md'));
  if (text) shown.replaceChildren(view(text));
  show(article);
}

let picture; // its address, which keeps it in memory

// A browser stands still for seconds when it breaks many megabytes into lines.
const plain = text => make('pre', {}, text.length > 1e6 ? `${text.slice(0, 1e6)}\n… and ${(text.length - 1e6).toLocaleString()} more characters` : text);

/** The content of one file, as far as a page can show it. */
function view(path) {
  const bytes = program.disk_read(path), type = path.split('.').pop();
  const image = { png: 'image/png', svg: 'image/svg+xml' }[type];
  if (image) {
    URL.revokeObjectURL(picture);
    picture = URL.createObjectURL(new Blob([bytes], { type: image }));
    return make('img', { alt: path, src: picture });
  }
  const text = new TextDecoder().decode(bytes);
  if (type === 'html') return Object.assign(frame.cloneNode(), { srcdoc: text, hidden: false });
  return type === 'md' ? markdown(text) : plain(text);
}

/** Shows the map or the article, or neither. */
function show(part) {
  frame.hidden = part !== frame;
  article.hidden = part !== article;
  if (part === article) article.scrollIntoView();
}

// ── The sector on the page ──────────────────────────────────────────────────

const roll = () => { settings.seed.value = Array.from(crypto.getRandomValues(new Uint32Array(2)), n => n.toString(36)).join('-'); };

const typing = on => { commands.typing.disabled = !on; };

/** Makes the sector of the form. `kept` is where the visitor kept it before they came back. */
async function generate(kept) {
  if (!program) return; // still loading, and this runs again at the end of that
  const { preset, size, seed } = Object.fromEntries(new FormData(settings));
  history.replaceState(kept, '', '#' + new URLSearchParams({ preset, size, seed }));
  end();
  project = null;
  copy = kept;
  typing(false); // a command would take the place of this work
  $('result').hidden = true;
  status('Generating…');
  if (exists('/tmp')) program.disk_remove('/tmp');
  const place = '/tmp/' + [preset, +size || 'preset', seed].join('-').replace(/[^\w.-]+/g, '-');
  const formats = '--formats=html,json,markdown';
  const steps = +size
    ? [['random', `--baseline=${preset}`, `--width=${size}`, `--seed=${seed}`, `--out=${place}`, formats]]
    : [['new', `--preset=${preset}`, `--seed=${seed}`, `--out=${place}`], ['generate', `--project=${place}`, '--allow-warnings', formats]];
  for (const step of steps) {
    const { code, out, log } = await run(step);
    if (code) {
      typing(true);
      show();
      return status(`Failed: ${log.trim().split('\n').pop() || out}`);
    }
  }
  project = place;
  const html = new TextDecoder().decode(program.disk_read(`${project}/out/sector.html`));
  // a new element each time: no extra Back step, and the browser frees the old map
  frame.replaceWith(frame = Object.assign(frame.cloneNode(), { srcdoc: html }));
  show(frame);
  await new Promise(done => { frame.onload = done; }); // the map of a big sector takes seconds
  if (project !== place) return; // the visitor started the next one
  typing(true);
  $('result').hidden = false;
  status('Done.');
}

/** Copies the sector from `/tmp` to where this browser keeps files. */
async function keepCopy() {
  if (copy && exists(copy)) return store(); // the first try may have failed
  const to = free(project.replace('/tmp/', '/Projects/'));
  for (const [path, record] of program.disk_records()) if (path === project || path.startsWith(project + '/')) program.disk_put(to + path.slice(project.length), record, true);
  copy = to;
  history.replaceState(copy, '');
  return keep();
}

for (const page of ['builder', 'viewer']) $(page).onclick = async () => {
  if (await keepCopy()) location.href = `${page}.html#${new URLSearchParams({ project: copy })}`;
};
$('copy').onclick = async () => { if (await keepCopy()) status(`Kept as ${copy}.`); };
$('all').onclick = async () => {
  status('Drawing the pictures…');
  const { code, log } = await run(['generate', `--project=${project}`, '--allow-warnings', '--formats=json,markdown,png,svg,html']);
  if (code) return status(`Failed: ${log.trim().split('\n').pop()}`);
  download({ path: project, dir: true });
  status('Done.');
};
for (const name of ['sector.html', 'sector.json', 'sector.md']) $('result').append(make('button', { type: 'button', onclick: () => download({ path: `${project}/out/${name}` }) }, name));
$('show-map').onclick = () => show(frame);
$('stop').onclick = () => { if (!program) return; end(); $('busy').hidden = true; typing(true); if (!project) show(); status('Stopped.'); };
$('roll').onclick = () => { roll(); generate(); };
settings.onsubmit = e => { e.preventDefault(); generate(); };
commands.onsubmit = e => { e.preventDefault(); runLine(); };
commands.ready.append(make('option', { value: '' }, 'Choose…'), ...Object.entries(READY).map(([group, lines]) =>
  make('optgroup', { label: group }, ...Object.entries(lines).map(([name, line]) => make('option', { value: line }, name)))));
// The arrow keys choose every entry on their way, so with the keyboard only Run starts it.
let pointer = false;
commands.ready.onpointerdown = () => { pointer = true; };
commands.ready.onkeydown = () => { pointer = false; };
commands.ready.onchange = () => {
  // A second click must not write over what the visitor made of the first.
  commands.line.value = commands.ready.value.replace(/\/Projects\/\S+/, path => free(path));
  if (pointer && commands.line.value) runLine();
};

const link = new URLSearchParams(location.hash.slice(1)), unknown = [];
for (const name of ['preset', 'size', 'seed']) if (link.has(name)) {
  const field = settings[name], usual = field.value;
  field.value = link.get(name);
  if (field.value || !usual) continue;
  field.value = usual;
  unknown.push(name);
}
if (!settings.seed.value) roll();
try {
  program = await load('sectorforge');
} catch (e) {
  $('note').textContent = '';
  status(`The generator could not be loaded: ${e.message ?? e}. Check your connection, then reload the page.`);
}
await generate(history.state);
if (program && unknown.length) status(`Done, but with the usual ${unknown.join(' and ')}, because the link names one that does not exist.`);

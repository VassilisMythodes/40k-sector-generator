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

// `$P` is the sector on the page.
const READY = {
  'About this sector': {
    'Description': 'render-markdown --sector $P/out/sector.json',
    'Analysis': 'analyze --project $P',
    'History': 'history --project $P',
    'People': 'personae --project $P',
    'Sites': 'sites --project $P',
    'Story hooks': 'hooks --project $P',
    'Missions': 'missions --project $P',
    'Gazetteer': 'prose --project $P',
    'Relations': 'relations --project $P',
    'Economy': 'economy --project $P',
    'Regions': 'regions --project $P',
    'How interesting it is': 'interestingness --project $P --profile political_sandbox',
    'Briefing for players': 'briefing --project $P --preset public_atlas --out /tmp/briefing',
    'What changes in 5 ticks': 'diff --project $P --ticks 5',
    'One more system': 'generate-system --project $P --seed one-more --markdown',
    'World types': 'inspect-worlds --data-dir $P/data/worlds',
    'Check the project': 'validate --project $P',
    'Check the sector': 'validate-sector --sector $P/out/sector.json',
  },
  'Files to download': {
    'Map as PNG': 'generate --project $P --allow-warnings --formats png --theme imperial_archive --heatmap threat --out /Downloads/png',
    'Map as SVG': 'generate --project $P --allow-warnings --formats svg --out /Downloads/svg',
  },
  'More of the program': {
    'Search for a seed': 'search --project $P --wishes examples/wishes_example.toml',
    'New project from a preset': 'new --preset m42-classic --seed my-seed --out /Projects/my-sector',
    'New random project': 'random --size medium --out /Projects/my-random-sector',
    'New segmentum': 'compose --segmentum examples/segmentum_example.toml --out /Projects/my-segmentum',
    'All examples': 'generate-all --dir examples',
    'Presets': 'list-presets',
    'Help': '--help',
  },
};

// ── Running commands ────────────────────────────────────────────────────────

let end = () => {};
const status = text => { $('status').textContent = text; };

function stop() {
  end();
  $('stop').disabled = true;
}

/** Runs one command. The answer never comes if another command takes its place. */
function run(args) {
  stop();
  $('stop').disabled = false;
  const text = { false: '', true: '' };
  return new Promise(done => {
    end = work('run', [args], message => {
      for (const [error, chunk] of message.text ?? []) text[error] += chunk;
      const last = text.true.trimEnd().split('\n').pop();
      if (message.text && last) status(last.replace('[sectorforge] ', ''));
      if (!message.error && !message.changes) return;
      $('stop').disabled = true;
      const log = text.true + (message.error ?? '');
      done({ code: message.error ? 1 : message.output, out: text.false, log, changes: message.changes ?? new Map() });
    });
  });
}

const words = line => (line.match(/(?:[^\s"']|"[^"]*"|'[^']*')+/g) ?? []).map(word => word.replace(/["']/g, ''));

async function runLine() {
  if (!program) return; // still loading
  const args = words(commands.line.value);
  if (args[0] === 'sectorforge') args.shift();
  status('Running…');
  const { code, out, log, changes } = await run(args);
  status(code ? `Stopped with exit code ${code}.` : 'Done.');
  const written = JSON.parse(program.disk_list()).filter(({ path, dir }) => !dir && changes.get(path)).map(({ path }) => path);
  const report = out.startsWith('# ') ? markdown(out) : make('pre', {}, out);
  const shown = make('div', {}, report);
  const list = written.map(path => make('li', {}, `${path} `, make('button', { type: 'button', onclick: () => shown.replaceChildren(view(path)) }, 'Show')));
  article.replaceChildren(shown,
    ...(list.length ? [make('details', { open: list.length < 20 }, make('summary', {}, `${list.length} files written`), make('ul', {}, ...list))] : []),
    ...(log ? [make('details', { open: code !== 0 }, make('summary', {}, 'Log'), make('pre', {}, log))] : []));
  const text = !out.startsWith('# ') && written.find(path => path.startsWith('/tmp/') && path.endsWith('.md'));
  if (text) shown.replaceChildren(view(text));
  show(article);
}

/** The content of one file, as far as a page can show it. */
function view(path) {
  const bytes = program.disk_read(path), type = path.split('.').pop();
  const image = { png: 'image/png', svg: 'image/svg+xml' }[type];
  if (image) return make('img', { alt: path, src: URL.createObjectURL(new Blob([bytes], { type: image })) });
  const text = new TextDecoder().decode(bytes);
  if (type === 'html') return Object.assign(frame.cloneNode(), { srcdoc: text, hidden: false });
  return type === 'md' ? markdown(text) : make('pre', {}, text);
}

/** Shows the map or the article, or neither. */
function show(part) {
  frame.hidden = part !== frame;
  article.hidden = part !== article;
}

// ── The sector on the page ──────────────────────────────────────────────────

const roll = () => { settings.seed.value = Array.from(crypto.getRandomValues(new Uint32Array(2)), n => n.toString(36)).join('-'); };

async function generate() {
  if (!program) return; // still loading, and this runs again at the end of that
  const { preset, size = 0, seed } = Object.fromEntries(new FormData(settings));
  history.replaceState(null, '', '#' + new URLSearchParams({ preset, size, seed }));
  stop();
  project = copy = null;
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
      show();
      return status(`Failed: ${log.trim().split('\n').pop() || out}`);
    }
  }
  project = place;
  const html = new TextDecoder().decode(program.disk_read(`${project}/out/sector.html`));
  // a new element each time: no extra Back step, and the browser frees the old map
  frame.replaceWith(frame = Object.assign(frame.cloneNode(), { srcdoc: html }));
  show(frame);
  $('result').hidden = false;
  if (commands.ready.value) commands.line.value = commands.ready.value = ''; // it names the old sector
  status('Done.');
}

/** Copies the sector from `/tmp` to where this browser keeps files. */
async function keepCopy() {
  if (copy) return store(); // the first try may have failed
  const to = free(project.replace('/tmp/', '/Projects/'));
  for (const [path, record] of program.disk_records()) if (path === project || path.startsWith(project + '/')) program.disk_put(to + path.slice(project.length), record, true);
  copy = to;
  return keep();
}

async function openIn(page, flag) {
  if (await keepCopy()) location.href = `${page}.html#${new URLSearchParams({ [flag]: copy })}`;
}

$('builder').onclick = () => openIn('builder', 'project');
$('viewer').onclick = () => openIn('viewer', 'project');
$('copy').onclick = async () => { if (await keepCopy()) status(`Kept as ${copy}.`); };
$('all').onclick = async () => {
  status('Drawing the pictures…');
  const { code, log } = await run(['generate', `--project=${project}`, '--allow-warnings', '--formats=json,markdown,png,svg,html']);
  if (code) return status(`Failed: ${log.trim().split('\n').pop()}`);
  download(project, true);
  status('Done.');
};
for (const name of ['sector.html', 'sector.json', 'sector.md']) $('result').append(make('button', { type: 'button', onclick: () => download(`${project}/out/${name}`) }, name));
$('show-map').onclick = () => show(frame);
$('stop').onclick = () => { stop(); if (!project) show(); status('Stopped.'); };
$('roll').onclick = () => { roll(); generate(); };
settings.onsubmit = e => { e.preventDefault(); generate(); };
commands.onsubmit = e => { e.preventDefault(); runLine(); };
commands.ready.append(make('option', { value: '' }), ...Object.entries(READY).map(([group, lines]) =>
  make('optgroup', { label: group }, ...Object.entries(lines).map(([name, line]) => make('option', { value: line }, name)))));
commands.ready.onchange = () => {
  if (!project && commands.ready.value.includes('$P')) return status('Generate a sector first.');
  commands.line.value = commands.ready.value.replaceAll('$P', project);
  if (commands.ready.value) runLine();
};

const link = new URLSearchParams(location.hash.slice(1));
for (const name of ['preset', 'size', 'seed']) if (link.has(name)) settings[name].value = link.get(name);
if (!settings.seed.value) roll();
try {
  program = await load('sectorforge');
  generate();
} catch (e) { status(`The generator could not be loaded: ${e.message ?? e}. Check your connection, then reload the page.`); }

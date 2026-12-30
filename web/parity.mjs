// node web/parity.mjs <desktop program>
// Runs the same commands in the desktop program and in the page's build of it (web/build.mjs), and
// fails unless both print the same text, end with the same exit code and write the same files.
// A command that has to fail begins with `!`.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const COMMANDS = `
--version
--help
generate --help
list-presets
validate --project examples/m42_project --strict
validate --project examples/m42_project --json
inspect-worlds --data-dir examples/m42_project/data/worlds
new --preset dead-sector --seed parity --out all/dead
generate-all --dir all --allow-warnings
new --preset mercantile-crossroads --seed parity --out trade
generate --project trade --allow-warnings --theme navis_tactical --heatmap trade --formats svg,html,json,markdown
random --baseline m42-classic --width 16 --seed ci --out sixteen --formats json,html,markdown,svg
random --size small --seed parity --out small
random --size large --baseline embattled-frontier --seed parity --out large --light
generate --project small --allow-warnings --formats png --theme print_mono --heatmap threat --out pictures
generate --project small --allow-warnings --no-faction-fill --exclude png --out plain
generate --project examples/big_sparse_test --allow-warnings
generate --project examples/m42_project --constraints examples/wishes_example.toml --allow-warnings --light --out found
generate-system --project small --seed one --index 7 --coord-q=-2 --coord-r=3 --markdown
validate-sector --sector small/out/sector.json
render-markdown --sector small/out/sector.json
render-markdown --sector small/out/sector.json --out small.md
analyze --project small
analyze --sector small/out/sector.json --out reports
search --project small --wishes examples/wishes_example.toml --out reports
search --project small --wishes examples/wishes_example.toml --base-seed 7 --budget 5 --json
history --project small --out reports
personae --project small --out reports
hooks --project small --player --out reports
prose --project small --dispatch --out reports
relations --project small --out reports
regions --project small --out reports
economy --project small --out reports
interestingness --project small --profile grim --out reports
briefing --project small --preset public --out reports
briefing --sector small/out/sector.json --preset public --observer imperial --min-confidence 40 --out seen
missions --project small --out reports
sites --project small --json
diff --project small --ticks 5 --out reports
diff --before small/out/sector.json --after sixteen/out/sector.json
diff --before small/out/sector.json --after sixteen/out/sector.json --json --skip-worlds --skip-routes
compose --segmentum examples/segmentum_example.toml --out segmentum
!random --width 81 --out too-large
!generate --project nowhere
!generate --project small --formats gif
!no-such-command
`;

const program = path.resolve(process.argv[2]);
const dist = new URL('site/dist/', import.meta.url);
const windows = process.platform === 'win32'; // it prints other slashes, and `.exe`
const alike = text => windows ? text.replace(/\\+/g, '/').replaceAll('sectorforge.exe', 'sectorforge') : text;
const withoutTimes = text => alike(text).replace(/ took .*/g, '').replace(/\(os error \d+\)|The system cannot find .*|No such file .*|no such file or folder/g, '');

let text;
globalThis.page = { stdout: chunk => { text.out += chunk; }, stderr: chunk => { text.log += chunk; } };
const web = await import(new URL('sectorforge.js', dist));
await web.default({ module_or_path: fs.readFileSync(new URL('sectorforge_bg.wasm', dist)) });
const disk = fs.mkdtempSync(path.join(os.tmpdir(), 'parity-'));
for (const [file, content] of Object.entries(JSON.parse(fs.readFileSync(new URL('files.json', dist))).files)) {
  web.disk_write(file, new TextEncoder().encode(content));
  fs.mkdirSync(path.dirname(disk + file), { recursive: true });
  fs.writeFileSync(disk + file, content);
}
web.disk_changes();

const onDesktop = args => new Promise(done => {
  const result = { out: '', log: '' }, child = spawn(program, args, { cwd: disk, env: { ...process.env, RUST_LOG: undefined } });
  child.stdout.setEncoding('utf8').on('data', chunk => { result.out += chunk; });
  child.stderr.setEncoding('utf8').on('data', chunk => { result.log += chunk; });
  child.on('close', code => done({ ...result, code }));
});

let differences = 0, files = 0;
for (const line of COMMANDS.trim().split('\n')) {
  const fails = line.startsWith('!'), args = line.slice(+fails).split(' '), waiting = onDesktop(args);
  text = { out: '', log: '' };
  const code = web.run(args), desktop = await waiting, wrong = [];
  if (!!code !== fails) wrong.push(`exit code ${code}`);
  if (code !== desktop.code) wrong.push(`exit code ${code}, on the desktop ${desktop.code}`);
  if (text.out !== alike(desktop.out)) wrong.push('the text is different');
  if (withoutTimes(text.log) !== withoutTimes(desktop.log)) wrong.push(`the log is different:\n${text.log}\n--- desktop\n${desktop.log}`);
  for (const [file, record] of web.disk_changes()) {
    if (record?.length === 8) continue; // a folder
    if (!record) { if (fs.existsSync(disk + file)) wrong.push(`${file} is gone`); continue; }
    files++;
    const ours = Buffer.from(web.disk_read(file)), theirs = fs.existsSync(disk + file) && fs.readFileSync(disk + file);
    const same = theirs && (ours.equals(theirs) || (windows && file.endsWith('segmentum.json') && ours.toString() === alike(theirs.toString())));
    if (!same) wrong.push(`${file} is ${theirs ? 'different' : 'only on the page'}`);
  }
  console.log(wrong.length ? `DIFFERENT  ${line}\n  ${wrong.join('\n  ')}` : `same       ${line}`);
  differences += wrong.length;
}
const paths = new Set(JSON.parse(web.disk_list()).map(entry => entry.path));
for (const file of fs.readdirSync(disk, { recursive: true })) if (!paths.has('/' + file.replaceAll('\\', '/'))) { differences++; console.log(`only on the desktop: ${file}`); }
web.disk_unzip(web.disk_zip('/small'), '/again');
for (const path of paths) if (path.startsWith('/small/') && fs.statSync(disk + path).isFile() && !fs.readFileSync(disk + path).equals(Buffer.from(web.disk_read(path.replace('small', 'again'))))) { differences++; console.log(`changed by the .zip: ${path}`); }
fs.rmSync(disk, { recursive: true });
console.log(differences ? `${differences} differences` : `Web and desktop agree: ${files} files compared.`);
process.exit(differences ? 1 : 0);

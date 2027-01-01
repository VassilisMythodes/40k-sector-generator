// node web/build.mjs [quick]
// Builds everything the page needs into web/site/dist. `quick` compiles faster, for trying changes.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';

process.chdir(path.join(import.meta.dirname, '..'));
const profile = process.argv[2] ?? 'release';
const target = process.env.CARGO_TARGET_DIR ?? 'target';
const dist = 'web/site/dist';
const programs = ['sectorforge', 'sectorforge-builder', 'sectorforge-viewer'];
const forPage = ['--locked', '--target', 'wasm32-unknown-unknown', ...programs.flatMap(name => ['-p', name])];
const run = (command, ...args) => execFileSync(command, args, { encoding: 'utf8', maxBuffer: 1 << 28, stdio: ['ignore', 'pipe', 'inherit'] });

run('cargo', 'build', '--profile', profile, '--bins', ...forPage);
fs.mkdirSync(dist, { recursive: true });
const leb = n => n < 128 ? [n] : [n & 127 | 128, ...leb(n >>> 7)]; // how a .wasm writes a length
for (const name of programs) {
  run('wasm-bindgen', '--target', 'web', '--no-typescript', '--out-dir', dist, `${target}/wasm32-unknown-unknown/${profile}/${name}.wasm`);
  // Each program carries its script, because for some minutes after an update GitHub can answer with
  // files of two versions, and those do not work together.
  const glue = Buffer.concat([Buffer.from('\x04glue'), fs.readFileSync(`${dist}/${name}.js`)]);
  fs.appendFileSync(`${dist}/${name}_bg.wasm`, Buffer.concat([Buffer.from([0, ...leb(glue.length)]), glue]));
}
fs.copyFileSync('gui-core/assets/app_icon.png', `${dist}/icon.png`);

// The presets and examples are the disk that every visitor starts with. Only files that git knows
// are taken, so nothing of your own under `examples/` gets published.
const utf8 = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });
const files = {};
for (const file of run('git', 'ls-files', '-z', 'presets', 'examples').split('\0').filter(Boolean)) files[`/${file}`] = utf8.decode(fs.readFileSync(file));
const hash = createHash('sha256').update(JSON.stringify(files));
for (const name of programs) for (const end of ['.js', '_bg.wasm']) hash.update(fs.readFileSync(`${dist}/${name}${end}`));
fs.writeFileSync(`${dist}/files.json`, JSON.stringify({ version: hash.digest('hex').slice(0, 16), files }));

// The licences of the libraries and fonts ask for their text to travel with the program.
const folders = new Map(JSON.parse(run('cargo', 'metadata', '--locked', '--format-version', '1')).packages.map(p => [`${p.name} v${p.version}`, path.dirname(p.manifest_path)]));
const texts = folder => fs.readdirSync(folder, { withFileTypes: true })
  .filter(entry => entry.isFile() && /^(licen[cs]e|copying|notice|unlicense)|\.txt$/i.test(entry.name))
  .map(entry => `--- ${entry.name}\n${fs.readFileSync(path.join(folder, entry.name), 'utf8')}`);
const licences = [];
const packages = run('cargo', 'tree', ...forPage, '-e', 'normal', '--prefix', 'none', '--no-dedupe', '-f', '{p}\t{l}');
for (const line of [...new Set(packages.split('\n'))].sort()) {
  const name = line.split(/\s/, 2).join(' '), folder = folders.get(name);
  if (!folder || name.startsWith('sectorforge')) continue;
  const fonts = path.join(folder, 'fonts');
  licences.push(`=== ${name}: ${line.split('\t')[1]}`, ...texts(folder), ...(fs.existsSync(fonts) ? texts(fonts) : []));
}
const std = path.join(run('rustc', '--print', 'sysroot').trim(), 'share/doc/rust/COPYRIGHT-library.html');
const plain = { '&lt;': '<', '&gt;': '>', '&quot;': '"', '&#39;': "'", '&amp;': '&' };
licences.push('=== egui, eframe, epaint, ecolor, emath and egui_glow', ...texts('gui-core/assets'),
  '=== Fonts', ...texts('gui-core/assets/fonts'), '=== Rust standard library',
  fs.readFileSync(std, 'utf8').replace(/<[^>]*>/g, '').replace(/&(lt|gt|quot|#39|amp);/g, mark => plain[mark]));
fs.writeFileSync(`${dist}/licences.txt`, licences.join('\n\n'));

// node web/parity.mjs <preset> <size> <seed> <desktop sector.json>
// Fails unless the page's engine writes the same file as the desktop program.
import fs from 'node:fs';
import init, { generate } from './site/dist/sectorforge_web.js';
const [preset, size, seed, desktop] = process.argv.slice(2);
await init({ module_or_path: fs.readFileSync(new URL('./site/dist/sectorforge_web_bg.wasm', import.meta.url)) });
const same = generate(preset, +size, seed)[1] === fs.readFileSync(desktop, 'utf8');
console.log(same ? 'web and desktop agree' : 'web and desktop DIFFER');
process.exit(same ? 0 : 1);

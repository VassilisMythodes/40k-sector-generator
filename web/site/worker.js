import init, { generate } from './dist/sectorforge_web.js';
onmessage = async ({ data: { engine, preset, size, seed } }) => {
  try {
    await init({ module_or_path: engine });
    postMessage(generate(preset, +size, seed));
  } catch (e) { postMessage(String(e)); }
};

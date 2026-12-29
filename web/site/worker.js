import init, { generate } from './dist/sectorforge_web.js';
onmessage = async ({ data: { preset, size, seed } }) => {
  try {
    await init();
    postMessage(generate(preset, +size, seed));
  } catch (e) { postMessage(String(e)); }
};

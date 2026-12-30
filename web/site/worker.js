// Runs one job of one program beside the page, on a copy of the page's files.
// `app.js` starts it, applies the changes it sends back, and ends it.
onmessage = async ({ data: { glue, engine, files, call, args } }) => {
  let crash, started, text = [], sent = -Infinity, shown;
  // Every message costs the page some work, so a fast job sends only 20 a second.
  const due = () => performance.now() - sent > 50 && (sent = performance.now());
  const sendText = () => { if (text.length) postMessage({ text }); text = []; };
  const write = (error, chunk) => { text.push([error, chunk]); if (due()) sendText(); };
  globalThis.page = {
    crashed: message => { crash ??= message; },
    stdout: chunk => write(false, chunk),
    stderr: chunk => write(true, chunk),
    report_progress: (fraction, status) => {
      const step = status?.replace(/\d+/g, ''); // a new step is always shown
      if (due() || step !== shown) postMessage({ progress: [fraction, status] });
      shown = step;
    },
  };
  try {
    const program = await import(glue);
    await program.default({ module_or_path: engine });
    started = true;
    for (const [path, record] of files) program.disk_put(path, record, false);
    const output = program[call](...args);
    sendText();
    postMessage({ output, changes: program.disk_changes() });
  } catch (e) {
    sendText();
    postMessage({ error: crash ?? `${e}. ${started ? 'It may have run out of memory.' : 'Check your connection, then reload the page.'}` });
  }
};

// node web/check.mjs [path of Chrome]
// Opens the three pages (web/build.mjs) in Chrome without a window, and fails unless they start,
// make a sector, hand it from one to the other, run a job, keep its files and draw.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';

const site = path.join(import.meta.dirname, 'site');
const types = { html: 'text/html', js: 'text/javascript', css: 'text/css', json: 'application/json', wasm: 'application/wasm', png: 'image/png' };
const server = http.createServer((request, answer) => {
  const file = path.join(site, new URL(request.url, 'http://page').pathname.replace(/\/$/, '/index.html'));
  answer.writeHead(fs.existsSync(file) ? 200 : 404, { 'content-type': types[file.split('.').pop()] ?? 'text/plain' });
  answer.end(fs.existsSync(file) ? fs.readFileSync(file) : '');
}).listen(0, '127.0.0.1');
await new Promise(done => server.once('listening', done));
const page = `http://127.0.0.1:${server.address().port}/`;

const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'check-'));
const chrome = spawn(process.argv[2] ?? 'google-chrome', ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`, '--window-size=1400,900', '--no-first-run',
  '--enable-unsafe-swiftshader', ...(process.env.CI ? ['--no-sandbox'] : []), 'about:blank'], { stdio: 'ignore' }); // a server has no graphics card, and needs no sandbox for our own page
const sleep = ms => new Promise(done => setTimeout(done, ms));
const within = async (seconds, what, test) => {
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await sleep(200)) { const result = await test(); if (result) return result; }
  throw Error(`${what}: nothing after ${seconds} seconds`);
};

let failed;
try {
  const port = await within(30, 'Chrome', () => fs.existsSync(`${profile}/DevToolsActivePort`) && fs.readFileSync(`${profile}/DevToolsActivePort`, 'utf8').split('\n')[0]);
  const tabs = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
  const socket = new WebSocket(tabs.find(tab => tab.type === 'page').webSocketDebuggerUrl);
  await new Promise(done => { socket.onopen = done; });
  const waiting = new Map(), errors = [];
  socket.onmessage = ({ data }) => {
    const { id, result, error, method, params } = JSON.parse(data);
    waiting.get(id)?.(error ? { failed: error.message } : result);
    if (method === 'Runtime.exceptionThrown') errors.push(params.exceptionDetails.exception?.description ?? params.exceptionDetails.text);
    if (method === 'Runtime.consoleAPICalled' && params.type === 'error') errors.push(params.args.map(arg => arg.value ?? arg.description).join(' '));
  };
  let last = 0;
  const send = (method, params = {}) => new Promise(done => { waiting.set(++last, done); socket.send(JSON.stringify({ id: last, method, params })); });
  const run = async code => {
    const { result, exceptionDetails } = await send('Runtime.evaluate', { expression: code, awaitPromise: true, returnByValue: true, replMode: true });
    if (exceptionDetails) throw Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    return result?.value;
  };
  const program = async (name, title) => {
    await within(60, name, () => run(`document.querySelector('dialog[open]')?.innerText ?? document.title`).then(text => text?.startsWith(title) || (/program (stopped|could)/.test(text) && Promise.reject(Error(text)))));
    // A picture with nothing in it compresses to a few kilobytes.
    await within(30, `the picture of the ${name}`, async () => (await send('Page.captureScreenshot')).data?.length > 60000);
    console.log(`${name}: starts and draws`);
  };
  await send('Runtime.enable');
  await send('Page.enable');

  await send('Page.navigate', { url: `${page}#preset=m42-classic&size=8&seed=check` });
  await within(60, 'Generator', () => run(`document.getElementById('status')?.textContent === 'Done.' && document.querySelector('iframe').srcdoc.length > 100000`));
  console.log('Generator: makes a sector');
  await run(`document.getElementById('viewer').click()`);
  await program('Viewer', 'sectorforge — random-');

  await send('Page.navigate', { url: `${page}builder.html#project=/examples/m42_project` });
  await program('Builder', 'sectorforge - builder');
  const job = { size: { Custom: { dim: 4 } }, baseline: '_full', seed: 'check', dest: '/Projects/check' };
  const answer = await run(`const { work } = await import('./app.js');
    await new Promise(done => work('run_job', ['builder-random', new TextEncoder().encode(${JSON.stringify(JSON.stringify(job))})], ({ output, error }) => { if (output || error) done(error ?? new TextDecoder().decode(output)); }))`);
  if (!answer.includes('"dest":"/Projects/check"')) throw Error(`the job of the builder answered ${answer}`);
  console.log('Builder: runs a job');

  await send('Page.navigate', { url: `${page}viewer.html#project=/Projects/check` });
  await program('Viewer', 'sectorforge — random-check');
  console.log('Viewer: finds the project that the Builder stored');
  if (errors.length) throw Error(`errors in the console:\n${errors.join('\n')}`);
} catch (e) { failed = e; }
chrome.kill();
await new Promise(done => { chrome.exitCode === null ? chrome.once('exit', done) : done(); });
server.close();
await sleep(500);
fs.rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
if (failed) console.error(failed.message);
process.exit(failed ? 1 : 0);

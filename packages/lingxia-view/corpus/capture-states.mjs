// Captures each page's initial Logic `data`, followed keys included, from a built lxapp (`dist/logic.js`) into
// <states dir>/<page>.json, so corpus runs need no Logic. Rerun after changing a page's data.
//   node corpus/capture-states.mjs <lxapp dir> <states dir>
import { readFile, writeFile, mkdir } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import vm from 'node:vm';

const [root, states] = process.argv.slice(2);
if (!root || !states) throw new Error('usage: node corpus/capture-states.mjs <lxapp dir> <states dir>');
const source = await readFile(join(root, 'dist/logic.js'), 'utf8');
const inert = new Proxy(function () {}, { get: () => inert, apply: () => inert, construct: () => inert });
let registered;
const pages = {};
const uncaptured = [];
const register = (path, definition) => {
  pages[path.replace(/\/index\.js$/, '').replace(/^pages\//, '')] = definition;
};
const context = vm.createContext({
  lx: inert, console, setTimeout, clearTimeout, AbortController, URL, TextEncoder, TextDecoder,
  getApp: () => registered,
  __registerApp: definition => { registered = definition; },
  __registerDefinedApp: definition => { registered = definition; },
  __registerPage: register,
  __registerDefinedPage: register,
});
context.globalThis = context;
vm.runInContext(source, context);
const dir = pathToFileURL(join(resolve(states), '/'));
await mkdir(dir, { recursive: true });
// A page's data with its followed keys at their first value. A host `Live` has no value without a
// host: its key keeps the value the state file holds, or is left out and named.
for (const [page, definition] of Object.entries(pages)) {
  // Named as run.mjs looks a page up: by its own directory.
  const file = new URL(`${page.split('/').at(-1)}.json`, dir);
  const held = JSON.parse(await readFile(file, 'utf8').catch(() => '{}'));
  const data = { ...(definition.data ?? {}) };
  for (const [key, live] of Object.entries(definition.follow ?? {})) {
    let value;
    try { value = live.get(); } catch { value = inert; }
    if (value !== inert) data[key] = value;
    else if (key in held) data[key] = held[key];
    else uncaptured.push(`${page}.${key}`);
  }
  await writeFile(file, JSON.stringify(data, null, 2) + '\n');
}
console.log(`captured ${Object.keys(pages).length} page states into ${dir.pathname}`);
if (uncaptured.length) console.log(`left out, followed from the host: ${uncaptured.join(', ')}`);

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

const source = readFileSync(new URL('../../../crates/lingxia-lxapp/src/appservice/scripts/App.js', import.meta.url), 'utf8');

function world() {
  const context = vm.createContext({ console, Promise, JSON });
  vm.runInContext(`
globalThis.went = [];
globalThis.lx = { nav: { go(target) { went.push(target); return Promise.resolve(); } } };
globalThis.LxAppSvc = class { constructor(app) { globalThis.app = app; } };
`, context);
  vm.runInContext(source, context);
  return (script) => vm.runInContext(script, context);
}
const settle = () => new Promise((resolve) => setTimeout(resolve, 0));
const link = `{ request: { link: { url: 'https://x.example/showcase/detail?id=7', path: '', query: { id: '7' } }, page: null, params: { id: '7' } }, asked: null }`;

// A launch asks onLaunch, then onOpen with what was asked; a page of onLaunch's own ends it.
{
  const run = world();
  const json = (script) => JSON.parse(run(`JSON.stringify(${script})`));
  run(`globalThis.order = []; globalThis.first = undefined;
__registerApp({
  async onLaunch({ link }) { order.push('launch'); await Promise.resolve(); order.push('launched'); return first; },
  onOpen({ link }) { order.push('open'); return { page: 'detail', params: { id: link.query.id } }; },
});`);
  const launch = async () => {
    run(`order = []; app.onLaunch(${link}).then((answer) => { globalThis.answer = answer; })`);
    await settle();
  };
  await launch();
  assert.deepEqual(json('order'), ['launch', 'launched', 'open']);
  assert.deepEqual(json('answer'), { page: 'detail', params: { id: '7' } });
  run(`first = { page: 'onboarding' }`);
  await launch();
  assert.deepEqual(json('order'), ['launch', 'launched']);
  assert.deepEqual(json('answer'), { page: 'onboarding' });
  assert.deepEqual(json('went'), [], 'the host opens the first page');
}

// Each hook gets what its type says: onLaunch `{ link }`, onOpen the request, frozen.
{
  const run = world();
  const json = (script) => JSON.parse(run(`JSON.stringify(${script})`));
  run(`globalThis.seen = [];
__registerApp({
  onLaunch(...args) { seen.push(args); },
  onOpen(...args) { seen.push(args, Object.isFrozen(args[0])); },
});`);
  run(`globalThis.wire = ${link}; app.onLaunch(wire)`);
  await settle();
  const { request } = json('wire');
  assert.deepEqual(json('seen'), [[{ link: request.link }], [request], true]);
}

// The host has a target followed that it did not open itself.
{
  const run = world();
  const json = (script) => JSON.parse(run(`JSON.stringify(${script})`));
  run(`lx.nav.go = (...args) => { went.push(args); }; __registerApp({});`);
  run(`__lxFollow({ page: 'cart', reuse: true }, 'onOpen', false); __lxFollow({ tab: 'home' }, 'onLaunch', true)`);
  await settle();
  assert.deepEqual(json('went'), [[{ page: 'cart' }, { reuse: true }]]);
  run(`app.onShow({ reason: 'open' })`);
  await settle();
  assert.deepEqual(json('went[1]'), [{ tab: 'home' }], 'after the first show');
}

// An App takes hooks only, and __registerDefinedApp checks the brand.
assert.throws(() => world()(`__registerApp({ globalData: {} })`), /'globalData' is not an App hook/);
assert.throws(() => world()(`__registerApp({ state: {} })`), /'state' is not an App hook/);
assert.throws(() => world()(`__registerDefinedApp({})`), /must default-export defineApp/);
// Hooks run with no receiver: App state is not on `this`.
{
  const run = world();
  run(`globalThis.receivers = [];
__registerApp({
  onLaunch() { 'use strict'; receivers.push(this === undefined); },
  onShow() { 'use strict'; receivers.push(this === undefined); },
  onHide() { 'use strict'; receivers.push(this === undefined); },
});`);
  run(`app.onLaunch('{}')`);
  await settle();
  run(`app.onShow('{}'); app.onHide('{}')`);
  await settle();
  assert.deepEqual(JSON.parse(run(`JSON.stringify(receivers)`)), [true, true, true]);
}
{
  const run = world();
  run(`const def = { onShow() { globalThis.ran = true; } };
Object.defineProperty(def, Symbol.for('lingxia.app'), { value: true });
__registerDefinedApp(def);
app.onShow({});`);
  assert.equal(run('globalThis.ran'), true);
}

// App.onError: serial calls after the failing stack, merged repeats, a cap, its own throw not re-reported.
{
  const realError = console.error;
  const run = world();
  const json = (script) => JSON.parse(run(`JSON.stringify(${script})`));
  run(`globalThis.now = 0; Date.now = () => now;
globalThis.got = []; globalThis.logged = [];
console.error = (...args) => logged.push(String(args[0]));
let busy = false;
__registerApp({
  async onError(failure) {
    if (busy) got.push('overlap');
    busy = true;
    got.push({ message: failure.error.message, source: failure.source, page: failure.page, repeated: failure.repeated,
      wrapped: failure.error.cause === 'plain' });
    await Promise.resolve();
    busy = false;
    if (failure.error.message === 'boom-in-handler') throw new Error('onError itself');
  },
  async onLaunch() { throw new Error('launch'); },
});`);
  run(`app.onLaunch({ request: null }).then((first) => { globalThis.launchDecided = first; })`);
  run(`const page = { name: 'home', instance: 'p1' };
const hook = (message) => ({ error: new Error(message), source: { kind: 'hook', hook: 'every' } });
__LX_REPORT_FAILURE__(hook('flaky'), page);
__LX_REPORT_FAILURE__(hook('flaky'), page);
__LX_REPORT_FAILURE__(hook('flaky'), page);
__LX_REPORT_FAILURE__({ error: 'plain', source: { kind: 'app', hook: null } }, null);
__LX_REPORT_FAILURE__({ error: new Error('boom-in-handler'), source: { kind: 'app', hook: 'store' } }, null);
globalThis.reportedSync = got.length;`);
  assert.equal(run('reportedSync'), 0, 'never inside the failing stack');
  await settle();
  run(`now = 1500; __LX_REPORT_FAILURE__({ error: new Error('flaky'), source: { kind: 'hook', hook: 'every' } }, { name: 'home', instance: 'p1' });`);
  await settle();
  const got = json('got');
  // A throwing onLaunch is reported, and the host keeps the page it was asked for.
  assert.equal(run('launchDecided'), null);
  // In the order they happened: onLaunch's rejection settles after the reports made in this turn.
  assert.deepEqual(got.map((g) => [g.message, g.repeated]), [
    ['flaky', 0], ['plain', 0], ['boom-in-handler', 0], ['launch', 0], ['flaky', 2],
  ]);
  assert.equal(got.includes('overlap'), false, 'one call at a time');
  assert.deepEqual(got[3].source, { kind: 'app', hook: 'onLaunch' });
  assert.deepEqual(got[0].page, { name: 'home', instance: 'p1' });
  assert.equal(got[1].wrapped, true, 'a thrown non-Error is wrapped, the value in cause');
  assert.deepEqual(json('logged'), ['App.onError threw; its own failure is not reported again:']);

  // The cap: 20 calls per 10 s; the rest ride on the next call's `repeated`.
  run(`got.length = 0; now = 20000;
for (let i = 0; i < 25; i += 1) __LX_REPORT_FAILURE__({ error: new Error('e' + i), source: { kind: 'app', hook: null } }, null);`);
  await settle();
  assert.equal(json('got.length'), 20);
  run(`now = 30000; __LX_REPORT_FAILURE__({ error: new Error('after the window'), source: { kind: 'app', hook: null } }, null);`);
  await settle();
  assert.deepEqual(json('got[20]').repeated, 5);
  console.error = realError;
}

// Without onError a failure is only logged; onOpen's failure is reported as an app hook.
{
  const realError = console.error;
  const run = world();
  run(`globalThis.logged = []; console.error = (...args) => logged.push(args.map(String).join(' '));
__registerApp({ onOpen() { throw new Error('bad link'); } });`);
  run(`app.onOpen(${link}).then((answer) => { globalThis.answer = answer; })`);
  await settle();
  assert.equal(run('answer'), 'handled', 'nothing asked for opens');
  const logged = JSON.parse(run('JSON.stringify(logged)'));
  assert.equal(logged.length, 1);
  console.error = realError;
  assert.match(logged[0], /Unhandled failure: Error: bad link/);
}

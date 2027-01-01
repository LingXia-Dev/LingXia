import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';
import test from 'node:test';

const source = readFileSync(new URL('../../../crates/lingxia-lxapp/src/appservice/scripts/Page.js', import.meta.url), 'utf8');
function mount(supports) {
  const tasks = new Map(), warnings = [];
  let id = 0;
  const context = vm.createContext({
    AbortSignal, AbortController, console: { ...console, warn: line => warnings.push(line) }, lx: { supports },
    setTimeout(fn, ms) { tasks.set(++id, { fn, ms }); return id; },
    clearTimeout(key) { tasks.delete(key); },
  });
  vm.runInContext(source, context);
  vm.runInContext(`
    globalThis[Symbol.for('lingxia.LxError')] = class extends Error {};
    globalThis.calls = [];
    globalThis.samples = [];
    globalThis.PageSvc = class {
      constructor(config) { this.config = config; }
      _sensor(op, key, options) {
        calls.push(op);
        if (op === 'open') return JSON.stringify({ key: calls.length, pending: true });
        const sample = samples.shift();
        return JSON.stringify({ samples: sample ? [sample] : [], pending: false });
      }
    };
    __registerPage('demo', {
      [Symbol.for('lingxia.page')]: true,
      setup(page) { globalThis.stream = page.sensors.open('motion'); globalThis.initial = stream.state.get().status; }
    });
    globalThis.svc = __LX_CREATE_PAGE__('demo', 'demo', 'id', false, '{}');
  `, context);
  return { ...context, warnings, sensors: context.svc.page.sensors, tasks, tick(ms) {
    const [key, task] = [...tasks].find(([, t]) => t.ms === ms);
    tasks.delete(key);
    task.fn();
  } };
}

test('setup, pause, resume, bounded next and teardown', async () => {
  const { stream, svc, tasks, samples, tick } = mount();
  const iterator = stream[Symbol.asyncIterator]();
  assert.throws(() => stream[Symbol.asyncIterator](), { code: 'E_INVALID_STATE' });
  const pending = iterator.next();
  await assert.rejects(iterator.next(), { code: 'E_INVALID_STATE' });
  svc.config.onHide();
  assert.equal(stream.state.get().status, 'paused');
  assert.equal(tasks.size, 0);
  svc.config.onShow({});
  samples.push({ gravity: { x: 1 } });
  tick(0);
  const { value } = await pending;
  assert.ok(Object.isFrozen(value.gravity));
  const last = iterator.next();
  svc._abortLifetime();
  assert.equal((await last).done, true);
  assert.equal(stream.state.get().status, 'closed');
  assert.equal(tasks.size, 0);
});

test('read settles once and releases on timeout, cancellation or delivery', async () => {
  const { stream, sensors, samples, tick, tasks, svc } = mount();
  stream.close();
  const slow = sensors.read('motion');
  tick(5000);
  await assert.rejects(slow, { code: 'E_TIMEOUT' });
  const controller = new AbortController();
  const request = sensors.read('motion', { signal: controller.signal });
  controller.abort();
  await assert.rejects(request, { code: 'E_ABORT' });
  const fresh = sensors.read('compass', { axes: 'device' });
  samples.push({ headingDeg: 40 });
  tick(0);
  assert.equal((await fresh).headingDeg, 40);
  assert.equal(tasks.size, 0);
  svc.config.onHide();
  await assert.rejects(sensors.read('motion'), { code: 'E_INVALID_STATE' });
});

test('a bad option throws a TypeError that names it and touches no hardware', async () => {
  const { sensors, calls, stream } = mount();
  stream.close();
  const before = calls.length;
  for (const [kind, options, named] of [
    ['tilt', {}, /'motion', 'compass'/],
    ['motion', null, /options must be an object/],
    ['motion', { intervalMs: 5 }, /intervalMs must be a whole number from 10 to 1000/],
    ['motion', { frame: 'device' }, /no option 'frame'/],
    ['compass', { axes: 'page' }, /axes must be 'screen' or 'device'/],
    ['accelerometer', { smoothingMs: 20 }, /no option 'smoothingMs'/],
    ['gyroscope', { buffered: 1 }, /buffered must be a boolean/],
    ['shake', { intervalMs: 100 }, /no option 'intervalMs'; it takes signal, cooldownMs/],
    ['shake', { signal: {} }, /signal must be an AbortSignal/],
  ]) assert.throws(() => sensors.open(kind, options), { name: 'TypeError', message: named });
  await assert.rejects(sensors.read('shake'), { name: 'TypeError' });
  await assert.rejects(sensors.read('motion', { intervalMs: 20 }), { name: 'TypeError', message: /no option 'intervalMs'/ });
  assert.throws(() => sensors.open('motion').onError('no'), { name: 'TypeError' });
  assert.equal(calls.filter(op => op === 'open').length, calls.slice(0, before).filter(op => op === 'open').length + 1);
});

test('a refusal ends the stream and rejects its iterator once', async () => {
  const { svc, stream, samples, tick } = mount();
  const it = stream[Symbol.asyncIterator]();
  samples.push({ timeStamp: 1 });
  tick(0);
  assert.equal((await it.next()).value.timeStamp, 1);
  svc._sensor = () => JSON.stringify({ error: 'E_PERMISSION_DENIED' });
  tick(100);
  assert.equal(stream.state.get().error.code, 'E_PERMISSION_DENIED');
  await assert.rejects(it.next(), { code: 'E_PERMISSION_DENIED' });
  assert.equal((await it.next()).done, true);
});

test('onError tells each listener once, also one that comes too late', async () => {
  const { svc, sensors, stream, warnings } = mount();
  stream.close();
  svc._sensor = () => '{"error":"E_IO"}';
  const shake = sensors.open('shake');
  const heard = [];
  const off = shake.onError(failure => { off(); heard.push(failure.code); });
  const silent = shake.onError(() => heard.push('silent'));
  silent();
  await null; await null;
  assert.deepEqual(heard, ['E_IO']);
  shake.onError(failure => heard.push('late ' + failure.code));
  await null; await null;
  assert.deepEqual(heard, ['E_IO', 'late E_IO']);
  assert.deepEqual(warnings, []);
});

test('a failure nobody listens for is logged, and closing is no failure', async () => {
  const { svc, sensors, stream, warnings } = mount();
  let failed = 0;
  stream.onError(() => failed++);
  stream.close();
  const controller = new AbortController();
  const aborted = sensors.open('motion', { signal: controller.signal });
  aborted.onError(() => failed++);
  controller.abort();
  assert.equal(aborted.state.get().status, 'closed');
  svc._sensor = () => '{"error":"E_PERMISSION_DENIED"}';
  sensors.open('shake').onSample(() => {});
  sensors.open('motion').state.watch(() => {});
  await null; await null;
  assert.equal(failed, 0);
  assert.equal(warnings.length, 1);
  assert.match(warnings[0], /open\('shake'\) failed with E_PERMISSION_DENIED/);
});

test('pending lasts until the first value and returns when the source falls silent', async () => {
  const { svc, sensors, stream, tick } = mount();
  stream.close();
  let reply = { samples: [], pending: true };
  svc._sensor = op => JSON.stringify(op === 'open' ? { key: 7, pending: true } : reply);
  const gyro = sensors.open('gyroscope');
  const it = gyro[Symbol.asyncIterator]();
  const seen = [];
  gyro.state.watch(state => { seen.push(state.status); });
  tick(0);
  reply = { samples: [{ x: 1 }], pending: false };
  tick(20);
  reply = { samples: [], pending: true };
  tick(100);
  assert.deepEqual(seen, ['pending', 'active', 'pending']);
  // The value nobody took is as old as the silence.
  const next = it.next();
  reply = { samples: [{ x: 2 }], pending: false };
  tick(20);
  assert.equal((await next).value.x, 2);
  gyro.close();
});

test('a sensor that stays silent is asked ever less often', () => {
  const { svc, sensors, stream, tick, tasks } = mount();
  stream.close();
  svc._sensor = op => JSON.stringify(op === 'open' ? { key: 7, pending: true } : { samples: [], pending: true });
  const slow = sensors.open('motion', { intervalMs: 1000 });
  tick(0);
  for (const delay of [20, 40, 80, 160, 320, 640, 1000, 1000]) tick(delay);
  slow.close();
  assert.equal(tasks.size, 0);
});

test('no hardware fails synchronously even in setup and never schedules work', async () => {
  const { initial, sensors, calls, tasks } = mount(() => false);
  assert.equal(initial, 'failed');
  for (const kind of ['motion', 'accelerometer', 'gyroscope', 'shake', 'compass']) {
    const stream = sensors.open(kind);
    assert.equal(stream.state.get().error.code, 'E_NOT_SUPPORTED');
    const iterator = stream[Symbol.asyncIterator]();
    await assert.rejects(iterator.next(), { code: 'E_NOT_SUPPORTED' });
    assert.equal((await iterator.next()).done, true);
    if (kind !== 'shake') await assert.rejects(sensors.read(kind), { code: 'E_NOT_SUPPORTED' });
  }
  assert.equal(tasks.size, 0);
  assert.equal(calls.length, 0);
});

test('tilt support is independent of shake, permission and device faults', async () => {
  const { sensors, svc, stream } = mount(key => key === 'device.sensors.motion');
  stream.close();
  assert.equal(sensors.open('shake').state.get().error.code, 'E_NOT_SUPPORTED');
  for (const error of ['E_PERMISSION_DENIED', 'E_IO']) {
    svc._sensor = () => JSON.stringify({ error });
    await assert.rejects(sensors.read('motion'), { code: error });
    assert.equal(sensors.open('motion').state.get().error.code, error);
  }
});

test('a native hide before the queued JS hide and show pauses until a fresh lease delivers', async () => {
  const { svc, stream, tick, samples, tasks } = mount();
  const pending = stream[Symbol.asyncIterator]().next();
  const original = svc._sensor;
  svc._sensor = op => op === 'poll' ? '{"error":"E_ABORT"}' : 'null';
  tick(0);
  assert.equal(stream.state.get().status, 'paused');
  svc._sensor = original;
  svc.config.onHide();
  svc.config.onShow({});
  samples.push({ timeStamp: 7 });
  tick(0);
  assert.equal((await pending).value.timeStamp, 7);
  assert.equal(stream.state.get().status, 'active');
  stream.close();
  assert.equal(tasks.size, 0);
});

test('a page still opening retries until native shows it', async () => {
  const { svc, sensors, stream, samples, tick, tasks } = mount();
  stream.close();
  const original = svc._sensor;
  svc._sensor = () => '{"error":"E_ABORT"}';
  const reading = sensors.read('compass');
  const live = sensors.open('motion');
  const seen = [];
  live.state.watch(state => { seen.push(state.status); });
  tick(100);
  tick(100);
  svc._sensor = original;
  // The native show reaches JS while the page already reads as visible.
  svc.config.onShow({});
  samples.push({ headingDeg: 40 });
  tick(0);
  assert.equal((await reading).headingDeg, 40);
  tick(0);
  assert.deepEqual(seen, ['pending', 'active']);
  live.close();
  assert.equal(tasks.size, 0);
});

test('a hide while waiting for native aborts the read', async () => {
  const { svc, sensors, stream, tasks } = mount();
  stream.close();
  svc._sensor = () => '{"error":"E_ABORT"}';
  const reading = sensors.read('motion');
  svc.config.onHide();
  await assert.rejects(reading, { code: 'E_ABORT' });
  assert.equal(tasks.size, 0);
});

test('a backgrounded host backs off without flapping the state', () => {
  const { svc, stream, tick, tasks } = mount();
  const seen = [];
  tick(0);
  stream.state.watch(state => { seen.push(state.status); });
  const original = svc._sensor;
  svc._sensor = () => '{"error":"E_ABORT"}';
  tick(100);
  for (const delay of [100, 200, 400, 800, 1000, 1000]) tick(delay);
  assert.deepEqual(seen, ['active', 'paused']);
  svc._sensor = original;
  svc.config.onShow({});
  tick(0);
  assert.deepEqual(seen, ['active', 'paused', 'pending', 'active']);
  stream.close();
  assert.equal(tasks.size, 0);
});

test('a page native already retired closes its streams instead of failing them', async () => {
  const { svc, stream, tick, tasks } = mount();
  const pending = stream[Symbol.asyncIterator]().next();
  svc._sensor = () => '{"error":"E_INVALID_STATE"}';
  tick(0);
  assert.equal((await pending).done, true);
  assert.equal(stream.state.get().status, 'closed');
  assert.equal(tasks.size, 0);
});

test('a record keeps its order, its gaps to the stall and its samples across a hide', async () => {
  const { svc, sensors, stream, tick } = mount();
  stream.close();
  let at = 0;
  const batch = size => Array.from({ length: size }, () => ({ timeStamp: ++at }));
  let size = 2;
  svc._sensor = (op, key, params) => {
    if (op === 'open') assert.equal(JSON.parse(params).buffered, true);
    return JSON.stringify(op === 'open' ? { key: 42, pending: true } : { samples: batch(size), pending: false });
  };
  const gyro = sensors.open('gyroscope', { buffered: true, intervalMs: 10 });
  const it = gyro[Symbol.asyncIterator]();
  const next = async () => (await it.next()).value.timeStamp;
  tick(0);
  assert.deepEqual([await next(), await next()], [1, 2]);
  size = 200;
  tick(50);
  tick(50);
  svc.config.onHide();
  assert.equal(gyro.state.get().status, 'paused');
  assert.equal(await next(), 2 + 400 - 256 + 1);
  gyro.close();
});

import assert from 'node:assert/strict';
import test from 'node:test';
import { checkStep, checkTarget, memory, processes } from './harmony-renderers.mjs';

test('binds the unique ready session to this checkout and the requested reverse USB route', () => {
  const s = { host_build: 'example', name: 'probe', state: 'ready', target: 'harmony', context_root: '.', ws_url: 'ws://localhost:40123' };
  const rule = 'phone   tcp:39189 tcp:40123    [Reverse]';
  const check = (routes, sessions = [s]) => checkTarget(sessions, 'probe', 'phone', routes, '.');
  assert.equal(check(rule), s.host_build);
  assert.throws(() => check(rule.replace('phone', 'other')));
  assert.throws(() => check(rule.replace('Reverse', 'Forward')));
  assert.throws(() => check(rule.replace('40123', '40124')));
  assert.throws(() => check(rule, [s, s]));
  assert.throws(() => check(rule, [{ ...s, state: 'stale' }]));
  assert.throws(() => check(rule, [{ ...s, context_root: '..' }]));
});

test('only the exact host and its render processes qualify, including isolated UIDs', () => {
  const host = '91 11 10001 app.lingxia.lxapp.example';
  const rows = processes([host, '25 22 10103 app.lingxia.lxapp.example:render',
    host + ':renderer', host + '.other:render', host + ':utility'].join('\n'));
  assert.deepEqual(rows.map(p => p.pid), [91, 25]);
  assert.equal(rows[1].uid, 10103);
  assert.throws(() => processes(host + ':render'));
  assert.throws(() => processes(host + '\n' + host));
  assert.throws(() => processes(host.replace('91', 'invalid')));
});

test('reads KiB and private clean + dirty without counting shared pages or swap twice', () => {
  const dump = `VmRSS: 156600 kB
       Pss Shared Shared Private Private Swap SwapPss Heap Heap Heap
       Total Clean Dirty Clean Dirty Total Total Size Alloc Free
       GL   120
       Graph 14
       native heap 3662
       jsvm heap 879
       Total 38163 115864 1220 15560 1508 256 31 3012 2714 298
       native heap:`;
  assert.deepEqual(memory(dump), { pss: 38163, private: 17068, rss: 156600, gl: 120, graph: 14, native: 3662,
    swapPss: 31, heapAlloc: 2714, jsvm: 879 });
  assert.equal(memory(dump.replace('jsvm heap', 'other heap')).jsvm, undefined);
  assert.throws(() => memory(dump.replace('38163', 'NaN')));
  assert.throws(() => memory(dump.replace('Graph', 'Other')));
  assert.throws(() => memory(dump.replace('Pss', 'Rss')));
});

test('detects page replacement, reloaded documents and retained or replaced renderers independently of host PSS', () => {
  const base = { host: { pid: 5 }, ids: ['home'], epoch: null, renderers: [], hostPss: 100 };
  const one = { ...base, ids: ['home', 'first'], epoch: 'e1', renderers: [{ pid: 9 }] };
  const two = { ...base, ids: [...one.ids, 'second'], epoch: 'e2', renderers: [{ pid: 1 }, ...one.renderers] };
  checkStep(one, base);
  checkStep(two, one);
  checkStep(one, two, one);
  checkStep({ ...base, hostPss: 900 }, one, base);
  assert.throws(() => checkStep({ ...one, renderers: [] }, base), /new renderer/);
  assert.throws(() => checkStep({ ...one, ids: ['home', 'other'] }, two, one), /stack/);
  assert.throws(() => checkStep({ ...one, epoch: 'changed' }, two, one), /reloaded/);
  assert.throws(() => checkStep({ ...one, renderers: [{ pid: 1 }] }, two, one), /retained/);
  assert.throws(() => checkStep({ ...base, renderers: one.renderers }, one, base), /did not exit/);
  assert.throws(() => checkStep({ ...base, host: { pid: 6 } }, one, base), /host changed/);
});

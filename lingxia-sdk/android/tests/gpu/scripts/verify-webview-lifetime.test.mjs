import { test } from 'node:test';
import assert from 'node:assert/strict';
import { retained, snapshot } from './verify-webview-lifetime.mjs';

const memory = '** MEMINFO in pid 42 [host] **\n TOTAL PSS: 50064 TOTAL RSS: 99999\n WebViews: 0';
const threads = ' TID CMD\n 42 app.dev\n 51 CookieMonsterCl\n 52 CookieMonsterBa\n';
const samples = () => Object.fromEntries(['warm', 'baseline', 'web1', 'web2', 'web3', 'control', 'idle']
  .map(name => [name, snapshot('42', memory, threads)]));

test('a different process, missing counters and unsupported thread names cannot pass', () => {
  assert.throws(() => snapshot('43', memory, threads), /memory/);
  assert.throws(() => snapshot('42', memory.split('WebViews')[0], threads), /PSS/);
  assert.throws(() => snapshot('42', memory, ''), /threads/);
  const run = samples();
  run.control.pid = '43';
  assert.throws(() => retained(run), /restarted/);
  const unknown = samples();
  unknown.warm.cookies = [];
  assert.throws(() => retained(unknown), /unavailable/);
  const unstable = samples();
  unstable.baseline.cookies.push('101');
  assert.throws(() => retained(unstable), /Control/);
});

test('count each surviving thread at first appearance and ignore released ones', () => {
  const run = samples();
  assert.deepEqual(retained(run), [[], [], []]);
  for (const key of ['web1', 'web2', 'web3', 'control', 'idle']) run[key].cookies.push('101');
  for (const key of ['web2', 'web3', 'control']) run[key].cookies.push('102');
  for (const key of ['web3', 'control', 'idle']) run[key].cookies.push('103');
  assert.deepEqual(retained(run), [['101'], [], ['103']]);
});

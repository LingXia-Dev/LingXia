import { test } from 'node:test';
import assert from 'node:assert/strict';
import { checkSession, foregroundPackage, phoneModel, retained, snapshot } from './verify-webview-lifetime.mjs';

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

test('the run takes only this checkout’s session, on a real phone that forwards to it', () => {
  const session = { name: 'qa', target: 'android', state: 'ready', context_root: '.', ws_url: 'ws://127.0.0.1:4100/' };
  const forwards = 'usb tcp:4100 tcp:4100\n';
  checkSession([session], 'qa', '.', forwards);
  assert.throws(() => checkSession([session], 'other', '.', forwards), /ready Android session/);
  assert.throws(() => checkSession([{ ...session, state: 'building' }], 'qa', '.', forwards), /ready Android session/);
  assert.throws(() => checkSession([session], 'qa', '..', forwards), /ready Android session/);
  assert.throws(() => checkSession([session], 'qa', '.', 'usb tcp:41000 tcp:41000\n'), /forward/);

  const phone = { 'ro.product.model': 'Phone' };
  assert.equal(phoneModel('A1', key => phone[key] ?? ''), 'Phone');
  assert.throws(() => phoneModel('emulator-5554', key => phone[key] ?? ''), /phone/);
  assert.throws(() => phoneModel('A1', key => ({ ...phone, 'ro.kernel.qemu': '1' })[key] ?? ''), /phone/);
});

test('the package in front has to be one Showcase dev build', () => {
  const front = name => `  mResumedActivity: ActivityRecord{1 u0 ${name}/.Main t1}\n`;
  const dev = 'com.lingxia.example.lxapp.dev';
  assert.equal(foregroundPackage(front(dev) + front(dev)), dev);
  assert.throws(() => foregroundPackage(''), /foreground/);
  assert.throws(() => foregroundPackage(front('com.android.settings')), /foreground/);
  assert.throws(() => foregroundPackage(front(dev) + front('com.lingxia.example.lxapp.quality.dev')), /foreground/);
});

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { androidPlan, checkDevice, checkWifiAccess, foregroundPackage } from './android-local.mjs';
import { assess } from './showcase-gate.mjs';
import { summarize, requiredReads } from './showcase-results.mjs';
import { argumentsById, expectedApp } from '../../examples/lingxia-showcase/conformance/tests/scripts/public-surface.mjs';

test('a named USB phone must belong to this ready session and checkout', () => {
  const session = { name: 'test', target: 'android', state: 'ready', context_root: '.', ws_url: 'ws://localhost:7777' };
  const check = (sessions, ports = 'UsbFfs tcp:39955 tcp:7777\n') => checkDevice(sessions, 'test', '.', ports);
  check([session]);
  assert.throws(() => check([session], 'UsbFfs tcp:7777 tcp:8888'));
  assert.throws(() => check([session, session]));
  for (const other of [{ state: 'starting' }, { target: 'ios' }, { context_root: '..' }, { name: 'other' }]) {
    assert.throws(() => check([{ ...session, ...other }]));
  }
});

test('local native cases require the guest, the observed call and a passing result', () => {
  const plan = androidPlan('head', 'native');
  const cases = plan.ids.map(id => ({ id, assertions: 1, app: expectedApp(id), status: 'passed', reached: requiredReads[id] }));
  const record = { ...plan.targets[0], sha: plan.sha, first: { ids: plan.ids, tags: plan.tags, cases } };
  const gate = () => assess(summarize(plan, [record], { runner: 'success' })).passed;
  assert.ok(gate());
  const action = cases.find(c => c.id === 'ANDROID-MORE-ACTIONS-001');
  action.reached = [];
  assert.ok(!gate());
  action.reached = requiredReads[action.id];
  action.app = 'lingxia-showcase';
  assert.ok(!gate());
  action.app = expectedApp(action.id);
  action.status = 'skipped';
  assert.ok(!gate());
  assert.deepEqual(androidPlan('head', 'arguments').ids.sort(), [...argumentsById.keys()].sort());
  assert.throws(() => androidPlan('head', 'empty'));
});

test('local reports bind the installed APK separately from the checkout', async () => {
  const { markdown } = await import('./showcase-results.mjs');
  const plan = androidPlan('head', 'native');
  plan.installedHost = { apkSha256: 'a'.repeat(64) };
  const cases = plan.ids.map(id => ({ id, assertions: 1, app: expectedApp(id), status: 'passed', reached: requiredReads[id] }));
  const first = { ids: plan.ids, tags: plan.tags, cases, apkSha256: 'b'.repeat(64) };
  const result = summarize(plan, [{ ...plan.targets[0], sha: plan.sha, first }], { runner: 'success' });
  assert.deepEqual(assess(result).problems, ['android installed APK differs']);
  first.apkSha256 = plan.installedHost.apkSha256;
  assert.equal(assess(result).passed, true);
  assert.match(markdown(result), /Local checkout head with installed APK SHA-256 a{64}/);
});

test('a disconnected host leaves a failed summary and releases both forwards', { skip: process.platform === 'win32' }, async t => {
  const { spawnSync } = await import('node:child_process');
  const { mkdtempSync, readFileSync, rmSync, writeFileSync } = await import('node:fs');
  const { join } = await import('node:path');
  const { tmpdir } = await import('node:os');
  const dir = mkdtempSync(join(tmpdir(), 'android-offline-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const stub = (name, body) => writeFileSync(join(dir, name), '#!/bin/bash\nset -eu\n' + body, { mode: 0o755 });
  stub('adb', `
    case "$*" in
      *"reverse --list") echo 'UsbFfs tcp:39955 tcp:8888' ;;
      *"getprop ro.product.model") echo Phone ;;
      *"getprop "*) echo 0 ;;
      *"dumpsys activity activities") echo 'mResumedActivity: ActivityRecord{1 u0 com.lingxia.example.lxapp.quality.dev/.MainActivity t1}' ;;
      *"pm path com.lingxia.example.lxapp.quality.dev") echo 'package:/data/app/example/base.apk' ;;
      *"sha256sum "*) echo '${'a'.repeat(64)}' ;;
      *"reverse --no-rebind "*) echo "+$5" >> "$LOG" ;;
      *"reverse --remove "*) echo "-$5" >> "$LOG" ;;
      *) exit 2 ;;
    esac`);
  stub('lxdev', `
    if [[ $1 == --json ]]; then
      echo '{"sessions":[{"name":"local","target":"android","state":"ready","context_root":"examples/lingxia-showcase","ws_url":"ws://localhost:8888"}]}'
    else
      [[ "$*" == *"--secret-arg androidDevice="* ]] && echo attempted >> "$LOG"
      exit 9
    fi`);
  const log = join(dir, 'events');
  const run = spawnSync('bash', ['scripts/automation/android-local.sh', 'local', 'phone', 'native'], {
    env: { ...process.env, PATH: dir + ':' + process.env.PATH, LOG: log }, encoding: 'utf8', timeout: 30000,
  });
  const output = run.stdout.match(/^Local diagnostic evidence: (.+)$/m)?.[1];
  assert.ok(output?.startsWith(join(process.cwd(), 'examples/lingxia-showcase/conformance/test-results/local.')), run.stderr);
  t.after(() => rmSync(output, { recursive: true, force: true }));
  assert.equal(run.status, 1, run.stderr);
  const summary = JSON.parse(readFileSync(join(output, 'summary.json')));
  assert.equal(summary.gate.passed, false);
  assert.equal(summary.targets[0].first.problem, 'no report');
  const events = readFileSync(log, 'utf8').trim().split('\n');
  assert.equal(events.length, 5);
  assert.equal(events[2], 'attempted');
  assert.deepEqual(events.slice(3), events.slice(0, 2).map(row => row.replace('+', '-')));
});

test('full Android runs keep all obligations without filtering the runner', () => {
  const plan = androidPlan('head', 'full');
  assert.deepEqual(plan.selected, []);
  assert.deepEqual(plan.suites, ['runner', 'featureCoverage', 'logicCoverage']);
  for (const profile of ['logic', 'view', 'arguments', 'native']) {
    for (const id of androidPlan('head', profile).ids) assert.ok(plan.ids.includes(id), id);
  }
});

test('Android rejects emulator serials, QEMU properties and unidentified targets', async () => {
  const { androidTarget } = await import('./android-target.mjs');
  const get = key => key.endsWith('model') ? 'Phone' : '';
  assert.equal(androidTarget('usb', get).model, 'Phone');
  assert.throws(() => androidTarget('emulator-5554', get));
  assert.throws(() => androidTarget('usb', () => ''));
  for (const property of ['ro.kernel.qemu', 'ro.boot.qemu']) {
    assert.throws(() => androidTarget('usb', key => key === property ? '1' : get(key)));
  }
});

test('only fingerprint the foreground Showcase dev variant on the selected phone', () => {
  const base = 'com.lingxia.example.lxapp';
  const active = pkg => '  mResumedActivity: ActivityRecord{abc u0 ' + pkg + '/.MainActivity t1}';
  for (const pkg of [base + '.dev', base + '.quality.dev']) {
    assert.equal(foregroundPackage(active(pkg)), pkg);
    assert.equal(foregroundPackage(active(pkg).replace('mResumedActivity:', 'topResumedActivity=')), pkg);
  }
  for (const dump of ['', active(base), active('other.dev'), active(base + '.dev.other'),
    active(base + '.dev') + '\n' + active('other'), active(base + '.dev').replace('mResumedActivity', 'mLastPausedActivity')]) {
    assert.throws(() => foregroundPackage(dump), /foreground/);
  }
});

test('a missing Android Wi-Fi prerequisite cannot block later input with a permission prompt', () => {
  const coarse = 'android.permission.ACCESS_COARSE_LOCATION: granted=true';
  const fine = 'android.permission.ACCESS_FINE_LOCATION: granted=true';
  const both = [coarse, fine].join('\n');
  checkWifiAccess('true\r\n', both);
  for (const permissions of [coarse, fine, '', both.replaceAll('true', 'false')]) {
    assert.throws(() => checkWifiAccess('true', permissions), /ANDROID-WIFI-001/);
  }
  assert.throws(() => checkWifiAccess('false', both), /ANDROID-WIFI-001/);
  const full = androidPlan('head', 'full');
  for (const id of ['ANDROID-WIFI-001', 'SYSUI-001', 'SYSUI-002', 'ANDROID-PULL-GESTURE-001']) assert.ok(full.ids.includes(id));
});

test('compat checks all non-timing cases and cannot substitute for full or performance', async () => {
  const { readFileSync } = await import('node:fs');
  const compat = androidPlan('head', 'compat');
  assert.deepEqual(compat.selected, []);
  assert.deepEqual(compat.tags, ['!perf']);
  const full = androidPlan('head', 'full');
  assert.deepEqual(compat.suites, ['runner']);
  const timed = androidPlan('head', 'perf');
  const path = new URL('../../examples/lingxia-showcase/conformance/tests/perf-lab.test.ts', import.meta.url);
  const tags = [...readFileSync(path, 'utf8').matchAll(/id: '([^']+)', tags: \['perf'\]/g)].map(m => m[1]);
  assert.deepEqual(timed.selected, tags);
  assert.deepEqual(timed.tags, []);
  assert.deepEqual(full.ids, [...compat.ids, ...timed.ids]);
  assert.ok(!compat.ids.some(id => timed.ids.includes(id)));
  // Isolate frame obligations from unrelated API evidence requirements.
  for (const plan of [compat, full]) plan.ids = plan.ids.filter(id => id.startsWith('PERF-'));
  const cases = full.ids.map(id => ({ id, assertions: 1, app: expectedApp(id), status: 'passed', reached: requiredReads[id] }));
  const record = { ...full.targets[0], sha: full.sha, first: { ids: [], tags: [], cases } };
  const gate = plan => assess(summarize(plan, [record], Object.fromEntries(plan.suites.map(key => [key, 'success']))));
  assert.deepEqual(gate(full).problems, []);
  assert.deepEqual(gate(compat).problems, ['android tag selection differs']);
  record.first.tags = compat.tags;
  record.first.cases = cases.filter(c => !timed.ids.includes(c.id));
  assert.deepEqual(gate(compat).problems, []);
  assert.ok(gate(full).problems.includes('android tag selection differs'));
  record.first.tags = [];
  assert.ok(gate(full).problems.includes('android PERF-DATA-001 missing'));
});

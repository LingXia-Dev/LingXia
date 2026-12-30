import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { verifiedOwner } from '../../examples/lingxia-showcase/conformance/tests/scripts/public-surface.mjs';
import { fullCases, groups, timedCases } from './showcase-plan.mjs';
import { buildMatrix, writeMatrix } from './showcase-matrix.mjs';
import { readAttempt } from './showcase-results.mjs';
import { checkTarget, memory } from './harmony-renderers.mjs';
import { harmonyEvidenceProblems } from './harmony-evidence.mjs';
import { deviceHealth } from './device-health.mjs';
import { devicePerf } from './device-perf.mjs';

const gestures = ['HARMONY-PAGE-ORIENTATION-001', 'HARMONY-PULL-GESTURE-001',
  'HARMONY-TAB-GESTURE-001', 'HARMONY-VIDEO-ROTATION-001', 'PHONE-PAGE-LOCK-001',
  'PAGE-FLOAT-LIFE-001'];
const smoke = [...gestures, 'VIEW-CONTROLS-001', 'VIEW-INPUT-001', 'LOGIC-003', 'LOGIC-007',
  'LOGIC-STORAGE-ATOMIC', 'LOGIC-FS-BINARY', 'LOGIC-LIVE-001', 'TRANSFER-DOWNLOAD-001'];
// Keep the original order around the Nova device loss. The next editor
// exercises the presenter again even if the previous case already failed.
const graphics = ['TODO-RESTART-001', 'TOP-LAYER-BARS-001', 'TOP-LAYER-BACK-001', 'TOP-LAYER-BARS-002',
  'a-field-opens-its-suggestions-against-itself-on-focus-and-takes-a-tapped-one-without-blurring-first', 'VIEW-FOCUS-001'];
const profiles = {
  graphics,
  smoke,
  native: [...gestures, 'IME-HARMONY-001', 'KEY-HARMONY-001', 'KEY-HARMONY-002',
    'FOCUS-HARMONY-001', 'FOCUS-HARMONY-002', 'SELECT-HARMONY-001', 'PRESS-HARMONY-001',
    'A11Y-HARMONY-001', 'SURFACE-FLOAT-HARMONY-001'],
  logic: [...groups.storage.ids, ...groups.runtime.ids, 'LOGIC-GUEST-CONTROL'],
  view: [...groups.input.ids, ...groups.slider.ids, ...groups.todo.ids],
  arguments: fullCases.filter(id => id.startsWith('ARGS-')),
  perf: [...timedCases, 'PERF-TOAST-001', 'PERF-LIST-MAX-001', 'PERF-FAIL-001', 'PERF-BRIDGE-001'],
};
profiles.full = [...new Set(Object.values(profiles).flat())];

export function harmonyPlan(sha, profile) {
  assert(Object.hasOwn(profiles, profile), 'Choose ' + Object.keys(profiles).join('|'));
  const ids = profiles[profile];
  return { sha, profile, ids, selected: profile === 'full' ? [] : ids, readiness: false };
}

export function focusedHost(pid, windows) {
  const focus = /^Focus window:\s*(\d+)\s*$/m.exec(windows)?.[1];
  assert(/^\d+$/.test(pid) && focus && windows.split('\n').some(line => {
    const fields = line.trim().split(/\s+/);
    return fields[2] === pid && fields[3] === focus;
  }), 'Unlock the USB phone and bring Showcase to the foreground');
}

function target(session, serial) {
  const read = (cmd, ...args) => execFileSync(cmd, args, { encoding: 'utf8', timeout: 15000 }).trim();
  const hdc = (...args) => read('hdc', '-t', serial, ...args);
  const project = process.env.LX_HARMONY_HOST_ROOT || 'examples/lingxia-showcase';
  assert(read('hdc', 'list', 'targets', '-v').split('\n').some(line => {
    const [device, type, state] = line.trim().split(/\s+/);
    return device === serial && type === 'USB' && state === 'Connected';
  }), 'Expected a connected USB target');
  const build = checkTarget(JSON.parse(read('lxdev', '--json', 'status')).sessions, session, serial,
    hdc('fport', 'ls'), project);
  assert(build?.version, 'Missing Harmony host build');
  const pid = hdc('shell', 'pidof', 'app.lingxia.lxapp.example');
  focusedHost(pid, hdc('shell', 'hidumper', '-s', 'WindowManagerService', '-a', '-a'));
  return { pid, build, model: hdc('shell', 'param', 'get', 'const.product.model'),
    sessionCheckout: read('git', '-C', project, 'rev-parse', 'HEAD') };
}

function hostMemory(serial, pid) {
  try {
    const dump = execFileSync('hdc', ['-t', serial, 'shell',
      'grep "^VmRSS:" /proc/' + pid + '/status; hidumper --mem ' + pid], { encoding: 'utf8', timeout: 15000 });
    return memory(dump);
  } catch {
    // Memory counters differ between Harmony releases. The dedicated
    // renderer probe requires them, while functional suites can still run.
    return null;
  }
}

export function verify(plan, dir) {
  const run = readAttempt(dir, plan.sha, 'harmony');
  const result = { sha: plan.sha, platform: 'harmony', shard: '', readiness: false, profile: plan.profile,
    machine: plan.host?.model, sessionCheckout: plan.host?.sessionCheckout, first: run };
  if (run.problem && !run.total) return { ...result, problems: [run.problem] };
  const report = JSON.parse(readFileSync(join(dir, 'report.json'), 'utf8'));
  const problems = new Set(harmonyEvidenceProblems(report, dir, plan.ids));
  if (run.problem || run.failures || run.flaky) problems.add(run.problem || 'failed or flaky run');
  if (run.filtered !== !!plan.selected.length || run.tags?.length
      || JSON.stringify([...(run.ids ?? [])].sort()) !== JSON.stringify([...plan.selected].sort())
      || plan.selected.length && report.cases.length !== plan.selected.length) problems.add('wrong selection');
  if (plan.profile === 'graphics' && graphics.some((id, i) => report.cases[i]?.id !== id)) problems.add('wrong selection');
  for (const id of plan.ids) {
    const cases = report.cases.filter(c => c.id === id);
    if (cases.length !== 1 || !verifiedOwner(cases[0])) problems.add(id);
  }
  // Full runs also discover cases outside the mandatory profile lists.
  for (const item of report.cases) {
    if (item.act_dropped || item.flaky || item.attempts?.length > 1
        || !['passed', 'skipped', 'xfail'].includes(item.status)) problems.add(item.id);
  }
  const incidents = deviceHealth(report);
  for (const event of incidents) problems.add(event.id);
  const performance = plan.ids.includes('PERF-DATA-001') ? devicePerf(report, dir) : [];
  for (const row of performance) if (row.problems.length) problems.add(row.id);
  // Keep failed attempts in the same matrix as clean ones, without promoting
  // a passing runner status whose on-device proof failed replay.
  for (const c of run.cases ?? []) if (problems.has(c.id) && c.status === 'passed') c.status = 'invalid';
  if (problems.has('wrong selection')) run.problem = 'wrong selection';
  return { ...result, total: run.total, skipped: run.skipped, incidents, problems: [...problems], performance };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [mode, out, session, serial, value] = process.argv.slice(2);
  const file = join(out, 'plan.json');
  if (mode === 'plan') {
    const plan = harmonyPlan(execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim(), value);
    plan.host = target(session, serial);
    plan.hostKiB = hostMemory(serial, plan.host.pid);
    writeFileSync(file, JSON.stringify(plan, null, 2), { flag: 'wx' });
    for (const id of plan.selected) console.log(id);
  } else {
    assert.equal(mode, 'verify');
    const plan = JSON.parse(readFileSync(file, 'utf8'));
    const result = verify({ ...harmonyPlan(plan.sha, plan.profile), host: plan.host }, join(out, 'harmony'));
    if (value && value !== '0' && !result.problems.length) result.problems.push('runner or coverage failed');
    try {
      const host = target(session, serial);
      assert.deepEqual(host, plan.host);
      result.hostKiB = { before: plan.hostKiB, after: hostMemory(serial, host.pid) };
    } catch {
      result.first.problem = 'host changed or lost focus';
      result.problems.push(result.first.problem);
    }
    writeFileSync(join(out, 'summary.json'), JSON.stringify(result, null, 2), { flag: 'wx' });
    writeMatrix(join(out, 'matrix'), buildMatrix(plan.sha, [result]));
    console.log('Local diagnostics only. Problems:', result.problems);
    if (result.incidents?.length) console.log('Device events', result.incidents);
    if (result.problems.length) process.exitCode = 1;
  }
}

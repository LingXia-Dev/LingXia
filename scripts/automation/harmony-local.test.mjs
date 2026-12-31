import { timedCases } from './showcase-plan.mjs';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import test from 'node:test';
import { coldFeedback, feedbackWindow, focusedHost, harmonyPlan, resumedFeedback, verify } from './harmony-local.mjs';

test('Harmony local selections keep device cases, theme behavior and argument decoding mandatory in full', () => {
  const plan = name => harmonyPlan('rev', name);
  const full = plan('full');
  assert.deepEqual(full.selected, []);
  assert.equal(full.readiness, false);
  for (const profile of ['smoke', 'native', 'graphics', 'resume', 'pressure', 'view', 'logic', 'perf', 'arguments']) {
    const { selected } = plan(profile);
    assert.ok(selected.length && new Set(selected).size === selected.length);
    for (const id of selected) assert.ok(full.ids.includes(id), id);
  }
  for (const id of timedCases) assert.ok(plan('perf').ids.includes(id));
  assert.ok(plan('logic').ids.includes('LOGIC-THEME-PREFERENCE-001'));
  assert.ok(plan('arguments').ids.includes('ARGS-CONTROL-PREFERENCES-THEME-REPAIR'));
  assert.equal(plan('graphics').ids[0], 'CANVAS-MORE-002');
  assert.ok(plan('graphics').ids.includes('TOP-LAYER-BARS-002'));
  assert.ok(plan('native').ids.includes('IME-HARMONY-001'));
  assert.ok(plan('native').ids.includes('HARMONY-GUEST-RESET-001'));
  assert.ok(plan('smoke').ids.includes('HARMONY-VIDEO-ROTATION-001'));
  assert.throws(() => plan('unknown'));
});

test('a hidden app, multiple hosts or a different focused window cannot receive test input', () => {
  const windows = 'example0  0  73  82  1\nSCBScreenLock 0 5 18 1\nFocus window: 82\nAll Focus window:';
  focusedHost('73', windows);
  for (const pid of ['', '5', '73 5']) assert.throws(() => focusedHost(pid, windows));
  assert.throws(() => focusedHost('73', windows.replace('window: 82', 'window: 18')));
});

test('a skipped or missing planned ID cannot pass a focused Harmony run', t => {
  const dir = mkdtempSync(join(tmpdir(), 'harmony-focused-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const id = 'IME-HARMONY-001';
  const plan = { sha: 'rev', ids: [id], selected: [id] };
  const report = { schema_version: 1, partial: false, total: 1, filtered: true,
    meta: { args: { showcaseSha: 'rev' }, platform: 'harmony', run: { profile: 'isolated', ids: [id] } },
    cases: [{ id, status: 'passed', app_id: 'lingxia-showcase' }] };
  const check = () => {
    writeFileSync(join(dir, 'report.json'), JSON.stringify(report));
    return verify(plan, dir).problems;
  };
  assert.deepEqual(check(), []);
  report.meta.run.ids.push('extra');
  assert.ok(check().includes('wrong selection'));
  report.meta.run.ids.pop();
  for (const change of [{ status: 'skipped' }, { id: 'other' }, { act_dropped: 1 }, { flaky: true }]) {
    report.cases[0] = { id, status: 'passed', app_id: 'lingxia-showcase', ...change };
    assert.ok(check().includes(id));
  }
});

test('the summary names failing cases discovered outside the required full profile', t => {
  const dir = mkdtempSync(join(tmpdir(), 'harmony-extra-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const report = { schema_version: 1, partial: false, total: 2, filtered: false, failed: 1,
    meta: { args: { showcaseSha: 'rev' }, platform: 'harmony', run: { profile: 'isolated' } },
    cases: [{ id: 'extra-focus-case', status: 'failed' }, { id: 'other-platform', status: 'skipped' }] };
  writeFileSync(join(dir, 'report.json'), JSON.stringify(report));
  const result = verify({ sha: 'rev', ids: [], selected: [] }, dir);
  assert.ok(result.problems.includes('extra-focus-case'));
  assert.ok(!result.problems.includes('other-platform'));
});

test('a failed runner releases only its two USB routes and keeps the Harmony dev session', { skip: process.platform === 'win32' }, t => {
  const dir = mkdtempSync(join(tmpdir(), 'harmony-offline-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const stub = (name, body) => writeFileSync(join(dir, name), '#!/bin/bash\nset -eu\n' + body, { mode: 0o755 });
  stub('hdc', `
    if [[ "$*" == 'list targets -v' ]]; then echo 'usb USB Connected localhost'; exit; fi
    [[ "$1 $2" == '-t usb' ]]
    shift 2
    case "$*" in
      'shell pidof app.lingxia.lxapp.example') echo 77 ;;
      'shell hidumper -s WindowManagerService -a -a') printf 'example0 0 77 9 1\\nFocus window: 9\\n' ;;
      'shell param get const.product.model') echo Nova ;;
      'fport ls') cat "$ROUTES" ;;
      'rport '*) echo "usb $2 $3 [Reverse]" >> "$ROUTES" ;;
      'fport rm '*) grep -v "usb $3 $4 " "$ROUTES" > "$ROUTES.new"; mv "$ROUTES.new" "$ROUTES" ;;
      *) exit 2 ;;
    esac`);
  stub('lxdev', `
    if [[ $1 == --json ]]; then
      echo '{"sessions":[{"name":"local","target":"harmony","state":"ready","host_build":{"version":"test"},"context_root":"examples/lingxia-showcase","ws_url":"ws://localhost:8888"}]}'
    else
      [[ "$*" == *"--secret-arg harmonyDevice="* ]] && cp "$ROUTES" "$ROUTES.active"
      exit 9
    fi`);
  const routes = join(dir, 'routes');
  const initial = 'usb tcp:9999 tcp:8888 [Reverse]\n';
  writeFileSync(routes, initial);
  const run = spawnSync('bash', ['scripts/automation/harmony-local.sh', 'local', 'usb', 'graphics'], {
    env: { ...process.env, LX_HARMONY_HOST_ROOT: '', PATH: dir + ':' + process.env.PATH, ROUTES: routes },
    encoding: 'utf8', timeout: 30000,
  });
  const output = run.stdout.match(/^Local diagnostic evidence: (.+)$/m)?.[1];
  assert.ok(output?.startsWith(join(process.cwd(), 'examples/lingxia-showcase/conformance/test-results/local.')), run.stderr);
  t.after(() => rmSync(output, { recursive: true, force: true }));
  assert.equal(run.status, 1, run.stderr);
  assert.deepEqual(JSON.parse(readFileSync(join(output, 'summary.json'))).problems, ['no report']);
  assert.equal(readFileSync(join(output, 'exit-code'), 'utf8').trim(), '1');
  const matrix = JSON.parse(readFileSync(join(output, 'matrix.json')));
  assert.ok(matrix.rows.every(row => !row.cells.harmony.length));
  assert.equal(readFileSync(routes + '.active', 'utf8').trim().split('\n').length, 3);
  assert.equal(readFileSync(routes, 'utf8'), initial);
});

test('local reports retain each theme outcome in the matrix without upgrading missing calls to behavior', async t => {
  const { buildMatrix } = await import('./showcase-matrix.mjs');
  const dir = mkdtempSync(join(tmpdir(), 'harmony-theme-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const id = 'LOGIC-THEME-PREFERENCE-001';
  const plan = { sha: 'rev', ids: [id], selected: [id], host: { model: 'phone', sessionCheckout: 'older' } };
  const covers = ['get', 'set', 'watch'].map(member => 'lx.control.preferences.theme.' + member);
  const item = { id, status: 'passed', app_id: 'lingxia-showcase', assertions: [{ passed: true }], covers, observed: covers.slice(0, 2) };
  const report = { schema_version: 1, partial: false, total: 1, filtered: true,
    meta: { args: { showcaseSha: 'rev' }, platform: 'harmony', run: { profile: 'isolated', ids: [id] } }, cases: [item] };
  const record = () => {
    writeFileSync(join(dir, 'report.json'), JSON.stringify(report));
    return verify(plan, dir);
  };
  const missing = record();
  assert.deepEqual(missing.problems, [id]);
  item.observed = covers;
  const complete = record();
  assert.deepEqual(complete.problems, []);
  const matrix = buildMatrix(plan.sha, [missing, complete]);
  for (const member of covers) {
    const cells = matrix.rows.find(row => row.member === member).cells.harmony;
    assert.deepEqual(cells.map(c => c.status), ['invalid', 'passed']);
    assert.ok(cells.every(c => !c.readiness && c.kind === 'behavior' && c.machine === 'phone'));
  }
});

test('the graphics profile preserves video-to-editor order and reports native device loss even after recovery', t => {
  const dir = mkdtempSync(join(tmpdir(), 'harmony-graphics-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const plan = harmonyPlan('rev', 'graphics');
  const report = { schema_version: 1, partial: false, total: plan.ids.length, filtered: true,
    meta: { args: { showcaseSha: 'rev' }, platform: 'harmony', run: { profile: 'isolated', ids: plan.ids } },
    cases: plan.ids.map(id => ({ id, app_id: 'lingxia-showcase', status: 'passed',
      assertions: [{ passed: true }], renderers: ['gpu'],
      ...(id === 'TODO-RESTART-001' && { observed: ['lx.storage.get'], covers: ['lx.storage.get'] }),
      ...(id === 'VIEW-FOCUS-001' && { covers: ['view:popover'], steps: [{
        name: 'page.press', kind: 'action', status: 'passed', detail: '[data-testid="lab-type-input"]',
      }] }),
    })) };
  const read = () => {
    writeFileSync(join(dir, 'report.json'), JSON.stringify(report));
    return verify(plan, dir);
  };
  assert.deepEqual(read().problems, []);
  const editor = report.cases.at(-2);
  editor.page_health = { events: [
    { kind: 'error_log', source: 'Native', message: 'VIEW_GPU_LOST: details', run_ms: 150 },
    { kind: 'frame_gap', gap_ms: 1357, run_ms: 1507 },
  ] };
  const result = read();
  assert.deepEqual(result.problems, [editor.id]);
  assert.deepEqual(result.incidents.map(e => e.kind), ['gpu_lost', 'frame_gap']);
  assert.equal(result.incidents[1].gapMs, 1357);
  report.cases.reverse();
  assert.ok(read().problems.includes('wrong selection'));
});

test('a resumed host must retire its old overlay and paint a new one before the first toast', () => {
  const window = (id, focus = 82) => feedbackWindow('73',
    `example0 0 73 82 1 1 0 101\n${id ? `lx_gpu_overlay_-${id} 0 73 123 1001 102 0 -1` : ''}\nFocus window: ${focus}`);
  const trip = { before: window(1), away: window(null, 12), after: window(2), resumeAt: 100 };
  const sample = { firstPaint: { calledAt: 300, presentedAt: 220 }, surfaces: 1, presents: Array(10).fill({ firstMs: null }) };
  assert(resumedFeedback(trip, sample));
  for (const change of [{ after: window(2, 123) }, { after: window(1) }, { after: window(null) }, { away: window(1, 12) },
    { away: window(null) }, { after: { ...window(2), hidden: false } }]) {
    assert(!resumedFeedback({ ...trip, ...change }, sample));
  }
  for (const presentedAt of [undefined, null, 0, 99, 300, 301, '220']) {
    assert(!resumedFeedback(trip, { ...sample, firstPaint: { calledAt: 300, presentedAt } }));
  }
  assert(!resumedFeedback(trip, { ...sample, presents: Array(10).fill({ firstMs: 12 }) }));
  assert.throws(() => feedbackWindow('99', 'example0 0 73 82 1\nFocus window: 82'));
});

test('a cold toast requires a released window and a first present after the actual call', () => {
  const trip = { before: { focused: true, hidden: true, layer: 'layer-1' },
    released: { focused: true, layer: null }, releasedAt: 100 };
  const sample = { firstPaint: { calledAt: 110, presentedAt: 130 }, surfaces: 1,
    presents: [{ firstMs: 20 }, ...Array(9).fill({ firstMs: null })] };
  assert(coldFeedback(trip, sample));
  for (const change of [{ releasedAt: 120 }, { before: null }, { released: trip.before },
    { released: { focused: false, layer: null } }]) assert(!coldFeedback({ ...trip, ...change }, sample));
  for (const change of [{ firstPaint: { calledAt: 120, presentedAt: 110 } }, { surfaces: 2 },
    { presents: Array(10).fill({ firstMs: null }) }, { presents: [] }]) {
    assert(!coldFeedback(trip, { ...sample, ...change }));
  }
});

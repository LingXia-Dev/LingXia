import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { makePlan, groups, fullCases } from './showcase-plan.mjs';
import { collect, markdown, summarize } from './showcase-results.mjs';
import { assess } from './showcase-gate.mjs';

const sha = '1234';
const todo = 'examples/lingxia-showcase/lxapp/pages/todo/index.tsx';
const plan = makePlan(sha, [todo]);
const passed = id => ({ id, app_id: 'lingxia-showcase', status: 'passed' });

test('route real repo paths to packages, page tests and host cases', () => {
  assert.deepEqual(plan.suites, ['logic', 'view', 'pages']);
  assert.deepEqual(plan.ids, ['TODO-001', 'TODO-002']);
  assert.match(plan.local.at(-1), /--preset windows .*--id TODO-001 --id TODO-002/);
  for (const [path, expected] of [
    ['crates/lingxia-logic/src/storage.rs', ['todo', 'storage']],
    ['packages/liuli/core/src/Slider/Slider.tsx', ['slider']],
    ['crates/lingxia-view/src/interaction/slider.rs', ['slider']],
    ['crates/lingxia-view/src/interaction/mod.rs', ['todo', 'input', 'slider']],
    ['packages/liuli/core/src/Button/Button.tsx', ['todo', 'input', 'slider']],
    ['docs/internal/test-runner.md', []],
    ['crates/new-runtime/src/lib.rs', Object.keys(groups)],
  ]) {
    const result = makePlan(sha, [path], 3);
    assert.deepEqual(new Set(Object.keys(result.reasons)), new Set(expected), path);
    assert.equal(result.targets.length, expected.length ? 4 : 0);
    for (const name of expected) {
      for (const suite of groups[name].suites) assert.ok(result.suites.includes(suite));
      for (const id of groups[name].ids) assert.ok(result.ids.includes(id));
    }
  }
  assert.ok(makePlan(sha, []).ids.length > 0);
  assert.throws(() => makePlan(sha, [todo], 0), /shard count/);
});

test('the planned IDs still exist in the authored specs and storage argument table', () => {
  const root = new URL('../../examples/lingxia-showcase/conformance/tests/', import.meta.url);
  const read = name => readFileSync(new URL(name, root), 'utf8');
  const specs = ['api/runtime.test.ts', 'api/theme.test.ts', 'api/io-contracts.test.ts', 'api/navigation.test.ts',
    'api/nav-reuse.test.ts', 'api/network-route.test.ts', 'api/transfer.test.ts', 'input.test.ts', 'typeahead.test.ts', 'view-menus-stay.test.ts', 'controls.test.ts', 'view-range-slider.test.ts',
    'select.test.ts', 'gestures.test.ts', 'overlays.test.ts', 'view-new-rows.test.ts', 'scrolling.test.ts',
    '../../../../packages/lingxia-test/showcase/pages/todo.test.ts'].map(read).join('\n');
  const table = read('api/arguments/storage.test.ts');
  for (const id of makePlan(sha).ids) {
    if (id.startsWith('ARGS-')) assert.ok(table.includes("'storage." + id.split('-').at(-1).toLowerCase() + "':"), id);
    else assert.ok(new RegExp("id: ['\"]" + id + "['\"]").test(specs), id);
  }
});

test('full-only checks belong to their authored app and have stable IDs', () => {
  const root = new URL('../../examples/lingxia-showcase/conformance/tests/api/', import.meta.url);
  const specs = ['guest', '../todo-restart', '../pointer', '../platform/desktop/browser-page', '../platform/desktop/window-bounds',
    '../canvas', '../webview', 'runtime', 'preference-watch', 'file-handle', 'network-route', 'mocks', 'transfer', 'surface',
    'host-app', 'io-contracts', 'navigation', 'clipboard'].flatMap(name =>
    readFileSync(new URL(name + '.test.ts', root), 'utf8').split(/^test\(/m).slice(1));
  for (const id of fullCases.filter(id => !id.startsWith('ARGS-') && id !== 'UI-NAV-001')) {
    const matches = specs.filter(body => new RegExp("id: ['\"]" + id + "['\"]").test(body));
    assert.equal(matches.length, 1, id);
    if (['VIEW-WEBVIEW-001', 'LOGIC-GUEST-CONTROL'].includes(id)) assert.ok(matches[0].includes('app: CONFORMANCE_APP_ID'));
    else if (id !== 'CANVAS-LIVE-001') assert.ok(matches[0].includes(id === 'TRANSFER-UPLOAD-AUTH-001'
      ? "app: 'lingxia-showcase-web'" : 'app: SHOWCASE_APP_ID'), id);
  }
});

function fixture(t) {
  const dir = mkdtempSync(join(tmpdir(), 'quality-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  return (overrides = {}, first = false, platform = 'macos', shard = '') => {
    const out = join(dir, platform + (first ? '-attempt-1' : ''));
    mkdirSync(out, { recursive: true });
    const cases = overrides.cases ?? plan.ids.map(passed);
    const report = {
      schema_version: 1, run_id: first ? 'first' : 'latest', state: 'passed',
      meta: { platform, args: { showcaseSha: sha }, run: { profile: 'isolated', shard, tags: '["!perf"]' } },
      partial: false, filtered: true, cases, total: cases.length, ...overrides,
    };
    writeFileSync(join(out, 'report.json'), JSON.stringify(report));
    return collect(dir, sha, platform, shard);
  };
}

test('a correct filtered case is evidence for itself only', t => {
  const save = fixture(t);
  const run = save({ run_id: undefined, state: undefined,
    cases: [passed('TODO-001'), { ...passed('TODO-002'), status: 'skipped', reason: 'offline' }] });
  const summary = summarize(plan, [run], { pages: 'success' });
  assert.deepEqual(summary.targets[0].results, { 'TODO-001': 'passed', 'TODO-002': 'skipped' });
  assert.equal(summary.targets[0].first.cases[1].reason, 'offline');
  assert.equal(summary.suites.logic, 'missing');
  assert.equal(summary.suites.pages, 'success');
  assert.match(markdown(summary), /TODO-002 skipped/);
  assert.equal(summary.targets[1].problem, 'missing');
});

test('explicitly selected browser regressions survive collection without a public lx or View tag', t => {
  const save = fixture(t);
  const ids = ['BROWSER-PAGE-001', 'BROWSER-PAGE-022'];
  const meta = { platform: 'macos', args: { showcaseSha: sha }, run: { profile: 'isolated', ids: JSON.stringify(ids) } };
  const cases = ids.map(id => ({ ...passed(id), covers: ['BrowserDriver.open'] }));
  const read = cases => summarize({ ...plan, ids }, [save({ meta, cases })]).targets[0].results;
  assert.deepEqual(read(cases), { 'BROWSER-PAGE-001': 'passed', 'BROWSER-PAGE-022': 'passed' });
  assert.equal(read(cases.slice(1))[ids[0]], 'missing');
  assert.equal(read([{ ...cases[0], status: 'skipped' }])[ids[0]], 'skipped');
});

test('desktop scroll evidence requires a delivered swipe, independently of a bottom tab bar', t => {
  const id = 'VIEW-SCROLL-EDGES-001';
  assert.ok(groups.input.ids.includes(id));
  assert.ok(!groups.input.ids.includes('VIEW-SCROLL-001'));
  const save = fixture(t);
  const step = { kind: 'action', status: 'passed', name: 'gesture.swipe', detail: '' };
  const item = { ...passed(id), covers: ['view:scroll'], renderers: ['gpu'], assertions: [{ passed: true }],
    steps: [step], gestures: [{ api: 'swipe', events: 21, input: 'trackpad', delivered: 'window' }] };
  const result = overrides => summarize({ ...plan, ids: [id] }, [save({ cases: [{ ...item, ...overrides }] })]).targets[0].results[id];
  assert.equal(result({}), 'passed');
  assert.equal(result({ gestures: [] }), 'unobserved');
  assert.equal(result({ steps: [{ ...step, status: 'failed' }] }), 'unobserved');
});

test('mismatched evidence cannot supply a first pass', t => {
  const save = fixture(t);
  const one = runs => summarize(plan, runs).targets[0].results['TODO-001'];
  for (const report of [{ partial: true }, { total: 5 }, { state: 'cancelled' }, { run_errors: [{}] },
    { meta: { args: { showcaseSha: 'old' } } },
    { meta: { platform: 'windows', args: { showcaseSha: sha }, run: { profile: 'isolated' } } },
    { meta: { platform: 'macos', args: { showcaseSha: sha }, run: {} } }]) {
    assert.equal(one([save(report)]), 'incomplete');
  }
  assert.equal(one([save({ cases: [{ ...passed('TODO-001'), app_id: 'lingxia-conformance' }] })]), 'wrong app');
  assert.equal(one([save({ cases: [passed('TODO-001'), passed('TODO-001')] })]), 'duplicate');
  assert.equal(one([save(), save()]), 'duplicate');
  assert.equal(one([{ ...save(), sha: 'older' }]), 'wrong commit');
  assert.equal(one([save({ cases: [passed('TODO-002')] })]), 'missing');
});

test('a retry preserves flaky, failed and incomplete first attempts', t => {
  const save = fixture(t);
  const item = passed('TODO-001');
  const one = run => summarize(plan, [run]).targets[0].results['TODO-001'];
  assert.equal(one(save({ cases: [{ ...item, attempts: [{ status: 'failed' }, item] }] })), 'flaky');
  save({ state: 'failed', cases: [{ ...item, status: 'failed' }] }, true);
  assert.equal(one(save()), 'flaky');
  assert.equal(one(save({ cases: [passed('TODO-002')] })), 'failed');
  save({ partial: true }, true);
  assert.equal(one(save()), 'incomplete');
  save({}, true);
  assert.equal(one(save({ state: 'failed', cases: [{ ...item, status: 'timeout' }] })), 'failed');
  const cut = save({ partial: true, cases: [passed('TODO-002')] });
  assert.equal(one(cut), 'passed');
  assert.ok(cut.retry.problem);
});

test('a missing Windows shard cannot be replaced by another shard with all IDs', t => {
  const save = fixture(t);
  const full = makePlan(sha, [], 3);
  const run = save({ cases: full.ids.map(passed) }, false, 'windows', '1/3');
  const { targets } = summarize(full, [run]);
  assert.equal(targets[2].problem, 'missing');
  assert.ok(Object.values(targets[2].results).includes('missing'));
  assert.deepEqual(targets.slice(1).flatMap(target => Object.keys(target.results)).sort(), [...full.ids].sort());
});

test('only a clean owner can supply observed reads and UI actions', t => {
  const write = fixture(t);
  const selected = { ...plan, ids: ['LOGIC-003'] };
  const covers = ['lx.storage.set', 'lx.storage.get', 'lx.storage.delete'];
  const owner = { ...passed('LOGIC-003'), assertions: [{ passed: true }], covers, observed: covers };
  const read = cases => summarize(selected, [write({ cases })]);
  const correct = read([owner, { ...passed('VIEW-INPUT-001'), covers: ['view:input'], steps: [{ kind: 'action', status: 'passed', name: 'page.fill', detail: 'textbox name="One-time code"' }] }]);
  assert.equal(correct.targets[0].results['LOGIC-003'], 'passed');
  assert.deepEqual(correct.coverage.macos.view.reached, ['view:input']);
  assert.deepEqual(correct.coverage.windows.logic.reached, []);
  assert.equal(read([{ ...owner, flaky: true }]).targets[0].results['LOGIC-003'], 'flaky');
  assert.equal(read([{ ...owner, assertions: [] }]).targets[0].results['LOGIC-003'], 'no assertion');
  const forged = read([{ ...owner, observed: [] }, { ...owner, id: 'ARGS-STORAGE-SET' },
    { ...owner, id: 'SHAPE-RUNTIME' }, { ...owner, id: 'other', status: 'skipped' },
    { ...passed('VIEW-INPUT-001'), covers: ['view:input'], steps: [
      { kind: 'action', status: 'passed', name: 'page.fill', detail: 'unrelated' },
      { kind: 'step', status: 'passed', name: 'page.fill', detail: 'textbox name="One-time code"' },
    ] }]);
  assert.equal(forged.targets[0].results['LOGIC-003'], 'unobserved');
  assert.deepEqual(forged.coverage.macos.logic.reached, []);
  assert.deepEqual(forged.coverage.macos.view.reached, []);
});

test('a recovered desktop case remains flaky and contributes no first-run member evidence', t => {
  const save = fixture(t);
  const id = 'VIEW-WEBVIEW-001';
  const item = { ...passed(id), app_id: 'lingxia-conformance', covers: ['view:webview'], renderers: ['gpu'],
    assertions: [{ passed: true }], steps: [{ kind: 'action', status: 'passed', name: 'page.click', detail: '[data-testid="wv-btn-hash"]' }] };
  const meta = { platform: 'macos', args: { showcaseSha: sha }, run: { profile: 'isolated', tags: ['!perf'], ids: [id] } };
  save({ state: 'failed', cases: [{ ...item, status: 'failed' }] }, true);
  const result = cases => summarize({ sha, ids: [id], targets: plan.targets.slice(0, 1), suites: [] }, [save({ meta, cases })]);
  const ok = result([item]);
  assert.equal(ok.targets[0].results[id], 'flaky');
  assert.ok(assess(ok).passed);
  assert.deepEqual(ok.coverage.macos.view.reached, []);
  assert.ok(!assess(result([{ ...item, steps: [] }])).passed);
});

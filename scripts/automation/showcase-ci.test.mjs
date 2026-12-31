import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { test } from 'node:test';
import { argumentsById } from '../../examples/lingxia-showcase/conformance/tests/scripts/public-surface.mjs';
import { route, ciPlan } from './showcase-ci.mjs';

for (const [file, mac, win, count, id] of [
  ['docs/internal/storage.md', false, false, 0],
  ['examples/lingxia-showcase/lxapp/pages/todo/index.tsx', true, false, 1, 'TODO-001'],
  ['crates/lingxia-view/src/interaction/hit.rs', true, true, 2],
  ['packages/liuli/core/src/Slider/Slider.tsx', true, true, 2, 'VIEW-SLIDER-PRESS-001'],
  ['crates/lingxia-logic/src/storage.rs', true, true, 2],
  ['crates/lingxia/src/lib.rs', true, true, 2],
  ['crates/lingxia-platform/src/apple/mod.rs', true, false, 1],
  ['crates/lingxia-view/src/interaction/slider.rs', true, true, 2],
  ['crates/lingxia-view-apple/src/outlines.rs', true, false, 1],
  ['crates/lingxia-view-windows/src/lib.rs', false, true, 1],
  ['scripts/automation/showcase-results.mjs', true, true, 2],
  ['packages/lingxia-logic/src/store.ts', true, true, 2],
  ['crates/lingxia-lxapp/src/appservice/js_runtime.rs', true, true, 2],
  ['crates/lingxia-transfer/src/download/mod.rs', true, true, 2],
  ['examples/lingxia-showcase/lxapp/pages/media/index.tsx', true, true, 2],
  ['crates/lingxia-view/src/interaction/focus.rs', true, true, 2],
  [undefined, true, true, 2],
]) {
  test('route through the Windows matrix and plan: ' + (file ?? 'missing base'), () => {
    const paths = file && [file];
    const choice = route(paths);
    assert.equal(choice.macos, mac);
    assert.equal(choice.windows, win);
    if (id) assert.ok(choice.ids.includes(id));
    const env = { MACOS: String(mac), WINDOWS: String(win), SELECTED: choice.ids.join(' ') };
    const output = execFileSync('bash', ['scripts/ci/automation-matrix.sh'], {
      encoding: 'utf8', env: { PATH: process.env.PATH, ...env, WINDOWS_GREP: env.SELECTED },
    });
    env.SHARDS = JSON.parse(output.match(/^windows_matrix=(.*)$/m)[1]).include.length;
    const plan = ciPlan('a', paths, env);
    assert.equal(plan.targets.length, count);
    if (count) {
      assert.ok(choice.ids.length > 0 && choice.ids.length <= 50);
      assert.deepEqual(plan.ids, choice.ids);
    }
    if (id) assert.ok(plan.ids.includes(id) && plan.ids.includes('UI-NAV-001'));
  });
}

test('shared PRs exercise the native boundary and contract edits run the contract host', () => {
  const files = ['examples/lingxia-showcase/conformance/tests/contract/coverage.yaml'];
  const { ids } = route(files);
  const plan = ciPlan('sha', files, { MACOS: 'true', WINDOWS: 'true', SHARDS: '1', SELECTED: ids.join(' ') });
  for (const id of ['SHAPE-RUNTIME', 'ARGS-FS-WRITE', 'FS-HANDLE-002', 'LOGIC-LIVE-001', 'VIEW-CONTROLS-001']) {
    assert.ok(plan.ids.includes(id), id);
  }
  assert.ok(plan.suites.includes('contractHost'));
  assert.equal(plan.targets.length, 2);
});

test('narrow native changes still cover rendering, editing and nested interactions', () => {
  const { ids } = route(['crates/lingxia-logic/src/storage.rs']);
  for (const id of ['VIEW-CONTROLS-001', 'VIEW-INPUT-001', 'VIEW-NESTED-001', 'LOGIC-STORAGE-ATOMIC', 'TODO-RESTART-001']) {
    assert.ok(ids.includes(id), id);
  }
  assert.equal(route(['contracts/view/schema.json']).ids.length, new Set(route(['contracts/view/schema.json']).ids).size);
});

test('a regression edit selects its own desktop behavior', () => {
  const { ids } = route(['api/guest', 'api/file-handle', 'pointer', 'platform/desktop/browser-page',
    'platform/desktop/window-bounds'].map(name => 'examples/lingxia-showcase/conformance/tests/' + name + '.test.ts'));
  for (const id of ['FS-PICK-MULTIPLE', 'FS-PICK-IMAGES', 'LOGIC-GUEST-CONTROL', 'VIEW-POINTER-PHASES',
    'BROWSER-PAGE-001', 'BROWSER-PAGE-022', 'BROWSER-PREFERENCE-001', 'DESKTOP-WINDOW-BOUNDS']) assert.ok(ids.includes(id), id);
  assert.ok(ids.length <= 50);
});

test('picker and preference changes select their observable behavior', () => {
  const root = 'examples/lingxia-showcase/conformance/tests/api/';
  for (const path of [root + 'file-handle.test.ts', 'crates/lingxia-logic/src/media/picker.rs']) {
    assert.ok(route([path]).ids.includes('FS-PICK-IMAGES'));
  }
  for (const path of [root + 'preference-watch.test.ts', 'crates/lingxia-logic/src/display_language.rs']) {
    assert.ok(route([path]).ids.includes('LOGIC-PREFERENCE-WATCH-001'));
  }
});

test('changing a contract table runs its own cases on both desktops', async () => {
  const { readdirSync } = await import('node:fs');
  const { fullCases } = await import('./showcase-plan.mjs');
  const root = 'examples/lingxia-showcase/conformance/tests/';
  const dir = root + 'api/arguments/';
  const selected = new Set();
  for (const name of readdirSync(dir).filter(name => name.endsWith('.test.ts'))) {
    const result = route([dir + name]);
    assert.ok(result.macos && result.windows && result.ids.length <= 50, name);
    for (const id of result.ids) if (id.startsWith('ARGS-')) selected.add(id);
  }
  assert.deepEqual(selected, new Set(fullCases.filter(id => id.startsWith('ARGS-'))));
  assert.ok(route([dir + 'media.test.ts']).ids.includes('ARGS-MEDIA-PREVIEW'));
  assert.ok(route([root + 'webview.test.ts']).ids.includes('VIEW-WEBVIEW-001'));
});

test('shared and unknown table sources exercise the whole argument contract', () => {
  for (const name of ['contract.ts', 'unknown.test.ts']) {
    const result = route(['examples/lingxia-showcase/conformance/tests/api/arguments/' + name]);
    assert.deepEqual(result.ids.filter(id => id.startsWith('ARGS-')).sort(), [...argumentsById.keys()].sort());
  }
});

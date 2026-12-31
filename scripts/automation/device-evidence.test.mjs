import { test } from 'node:test';
import assert from 'node:assert/strict';
import { interactions, requiredReads } from '../../examples/lingxia-showcase/conformance/tests/scripts/public-surface.mjs';
import { deviceProblems } from './device-evidence.mjs';

test('device results must match this build and include teardown and user input', () => {
  const sha = 'a'.repeat(40);
  const entry = { app: 'lingxia-showcase', profile: 'release', started: true, exit: 0, featureCoverage: true, logicCoverage: true,
    result: { keyguardEvents: 0, anrEvents: [], actDropped: 0 } };
  const summary = { platform: 'android', device: 'test', androidTarget: { model: 'Phone', emulatorCheck: 'passed' }, rev: sha, apps: [entry] };
  const cases = ['TODO-001', 'VIEW-CONTROLS-001', 'LOGIC-003', 'LOGIC-007', 'LOGIC-THEME-PREVIEW-001', 'LOGIC-THEME-PREFERENCE-001', 'LOGIC-STORAGE-ATOMIC', 'LOGIC-FS-BINARY', 'LOGIC-LIVE-001', 'VIEW-INPUT-001', 'TRANSFER-DOWNLOAD-001', 'ORIENT-LANDSCAPE-001',
    'PHONE-PAGE-LOCK-001', 'ANDROID-PULL-GESTURE-001', 'FS-PICK-MULTIPLE', 'FS-PICK-IMAGES', 'PAGE-FLOAT-LIFE-001', 'ANDROID-PICK-DIRECTORY-001']
    .map(id => ({ id, status: 'passed', app_id: 'lingxia-showcase' }));
  for (const id of ['LOGIC-GUEST-CONTROL', 'ANDROID-MORE-ACTIONS-001']) {
    cases.push({ id, status: 'passed', app_id: 'lingxia-conformance' });
  }
  for (const item of cases) {
    item.assertions = [{ passed: true }];
    item.renderers = ['gpu'];
    item.observed = requiredReads[item.id] ?? [];
    item.covers = [...item.observed, ...Object.keys(interactions[item.id] ?? {})];
    item.steps = Object.values(interactions[item.id] ?? {}).map(([name, target]) => ({
      kind: 'action', status: 'passed', name,
      detail: target === 'One-time code' ? 'textbox name="One-time code"' : '[data-testid="' + target + '"]',
    }));
  }
  const pull = cases.find(c => c.id === 'ANDROID-PULL-GESTURE-001');
  pull.attachments = [1, 2].map(n => ({ name: `refresh-strip-${n}.json` }));
  const report = { meta: { platform: 'android', args: { showcaseSha: sha }, run: { profile: 'isolated' } },
    cases, total: cases.length, filtered: false, partial: false };
  assert.deepEqual(deviceProblems(summary, report, '0', sha, 'android'), ['GpuShareReceiverProbe', 'GpuSliderProbe']);
  const problems = (exit = '0') => deviceProblems(summary, report, exit, sha, 'android', {
    GpuShareReceiverProbe: 'PASS receiver', GpuSliderProbe: 'PASS slider',
  });
  assert.deepEqual(problems(), []);
  const secondStrip = pull.attachments.pop();
  assert.deepEqual(problems(), [pull.id]);
  pull.attachments.push(secondStrip);
  summary.androidTarget.emulatorCheck = 'unknown';
  assert.deepEqual(problems(), ['missing Android target check']);
  summary.androidTarget.emulatorCheck = 'passed';
  for (const id of ['LOGIC-THEME-PREVIEW-001', 'LOGIC-THEME-PREFERENCE-001']) {
    const theme = cases.find(c => c.id === id);
    for (const member of requiredReads[id]) {
      theme.observed = requiredReads[id].filter(name => name !== member);
      assert.deepEqual(problems(), [id]);
    }
    theme.observed = requiredReads[id];
  }
  const storage = cases.find(c => c.id === 'LOGIC-003');
  storage.observed = [];
  assert.deepEqual(problems(), ['LOGIC-003']);
  storage.observed = requiredReads[storage.id];
  const controls = cases.find(c => c.id === 'VIEW-CONTROLS-001');
  controls.renderers = ['webview'];
  assert.deepEqual(problems(), ['VIEW-CONTROLS-001']);
  controls.renderers = ['gpu'];
  controls.act_dropped = 1;
  assert.deepEqual(problems(), ['VIEW-CONTROLS-001']);
  controls.act_dropped = 0;
  const slider = cases.find(c => c.id === 'VIEW-CONTROLS-001').steps[0];
  const detail = slider.detail;
  slider.detail = detail.replace('volume', 'volume-other');
  assert.deepEqual(problems(), ['VIEW-CONTROLS-001']);
  slider.detail = detail;
  entry.logicCoverage = false;
  assert.deepEqual(problems(), ['missing Logic coverage']);
  entry.logicCoverage = true;
  cases.at(-1).app_id = 'lingxia-showcase';
  assert.deepEqual(problems(), ['ANDROID-MORE-ACTIONS-001']);
  cases.at(-1).app_id = 'lingxia-conformance';
  assert.ok(problems('1').length);
  cases[0].status = 'skipped';
  assert.ok(problems().includes('TODO-001'));
  summary.rev = 'old';
  entry.result.keyguardEvents++;
  assert.equal(problems().length, 3);
});

test('Harmony requires both window restoration and device rotation, plus a native tab round trip', () => {
  const makeCase = (id, names) => ({
    id, status: 'passed', app_id: 'lingxia-showcase', renderers: ['gpu'], assertions: [{ passed: true }],
    steps: names.map(name => ({ name, status: 'passed' })),
  });
  const back = makeCase('HARMONY-PAGE-ORIENTATION-001', ['gesture.swipe back']);
  const turn = makeCase('ORIENT-AUTO-001', ['device.turn landscape', 'device.turn portrait']);
  const tabs = makeCase('HARMONY-TAB-GESTURE-001', ['chrome.tap api', 'chrome.tap home']);
  tabs.attachments = [{ name: 'native-tab-states' }];
  const cases = [back, turn, tabs];
  const problems = () => deviceProblems({}, { cases }, '0', 'a'.repeat(40), 'harmony')
    .filter(id => cases.some(c => c.id === id));
  assert.deepEqual(problems(), []);
  turn.status = 'skipped';
  assert.deepEqual(problems(), [turn.id]);
  turn.status = 'passed';
  turn.steps.pop();
  assert.deepEqual(problems(), [turn.id]);
  back.steps[0].status = 'failed';
  tabs.steps.pop();
  assert.deepEqual(problems().sort(), cases.map(c => c.id).sort());
  tabs.steps.push({ name: 'chrome.tap home', status: 'passed' });
  tabs.attachments = [];
  assert.ok(problems().includes(tabs.id));
});

test('GPU loss and panic stay visible even if the presenter recovers and all assertions passed', () => {
  const error = message => ({ kind: 'error_log', source: 'Native', message, expected: false });
  const health = { events: [
    error("Device with 'LingXia UI' label lost at /private/path. Device is lost. Adapter: Mali"),
    error('RUST PANIC on thread lingxia-gpu-ren: Buffer is not mapped'),
    error('VIEW_GPU_LOST: failed to get mapped range'),
    { kind: 'frame_gap', gap_ms: 1357 },
    { kind: 'blank_page', opted_out: true },
    { kind: 'frame_gap', late: true },
    { ...error('VIEW_CANVAS: expected fixture'), expected: true },
  ] };
  const report = { cases: [{ id: 'TYPEAHEAD', status: 'passed', page_health: health }],
    page_health: { outside: [
      { after: 'last', event: error('VIEW_GPU_LOST: lost between tests') },
      { after: 'reset', event: error("Device with 'LingXia UI' label lost at /private/path. Out of memory. Adapter: Mali") },
    ] } };
  const problems = deviceProblems({}, report, '0', 'a'.repeat(40), 'harmony');
  assert.deepEqual(problems.filter(p => /^(TYPEAHEAD|after )/.test(p)),
    ['TYPEAHEAD gpu_lost', 'TYPEAHEAD native_panic', 'TYPEAHEAD frame_gap', 'after last gpu_lost', 'after reset gpu_lost']);
});

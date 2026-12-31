import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, renameSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import test from 'node:test';
import { harmonyEvidenceProblems } from './harmony-evidence.mjs';

function fixture(t, id) {
  const root = mkdtempSync(join(tmpdir(), 'harmony-evidence-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const item = { id, status: 'passed', app_id: 'lingxia-showcase', attempt: 0, renderers: ['gpu'],
    assertions: [], steps: [], attachments: [] };
  const report = { meta: { platform: 'harmony' }, cases: [item] };
  let sequence = 0;
  function attach(name, data) {
    const path = 'attachments/' + id + '/attempt-0/' + name;
    item.attachments.push({ name, path, sequence: ++sequence });
    const file = join(root, path);
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, JSON.stringify(data));
    return file;
  }
  const step = (name, detail) => item.steps.push({ name, detail, sequence: ++sequence, status: 'passed' });
  const check = (actual, matcher = 'toBe', expected = actual, message) =>
    item.assertions.push({ actual, matcher, expected, message, passed: true, sequence: ++sequence });
  return { item, report, root, attach, step, check, problems: () => harmonyEvidenceProblems(report, root, [id]) };
}

test('Harmony selection requires a unique clean GPU case and ordered window requests across back', t => {
  const id = 'HARMONY-PAGE-ORIENTATION-001';
  const { item, report, root, step, check, problems } = fixture(t, id);
  check('false'); check('8');
  step('nav.go', 'wifi');
  check('true'); check('2');
  step('gesture.swipe back');
  check('false'); check('8');
  assert.deepEqual(problems(), []);
  assert.equal(harmonyEvidenceProblems(report, root).length, 3);
  assert.deepEqual(harmonyEvidenceProblems(report, root, ['TODO-001']), []);
  report.cases.push(item);
  assert.deepEqual(problems(), [id]);
  report.cases.pop();
  for (const mutation of [{ flaky: true }, { renderers: [] }, { app_id: 'other' }, { status: 'skipped' }, { steps: [] }]) {
    report.cases = [{ ...item, ...mutation }];
    assert.deepEqual(problems(), [id]);
  }
  report.cases = [item];
  item.assertions.at(-1).actual = '2';
  assert.deepEqual(problems(), [id]);
});

test('both swipe samples must show the reported ring contrast and return to idle', t => {
  const id = 'HARMONY-PULL-GESTURE-001';
  const { check, step, attach, problems } = fixture(t, id);
  const baseline = Array(29).fill([255, 255, 255]);
  const frame = baseline.map((p, i) => i < 4 ? [0, 0, 0] : p);
  const points = Array.from({ length: 29 }, (_, i) => [i, 80]);
  const data = { ring: points.slice(0, 24), controls: points.slice(24), top: 80, scale: 3, baseline, frames: [frame] };
  let file;
  for (const n of [1, 2]) {
    step('gesture.swipe pull');
    check('4', 'toBeGreaterThanOrEqual', '3');
    file = attach('refresh-strip-' + n + '.json', data);
    check('"idle"');
  }
  assert.deepEqual(problems(), []);
  for (const pixels of [baseline, frame.slice(1), frame.with(0, [255, 255, 255]), frame.with(26, [0, 0, 0])]) {
    writeFileSync(file, JSON.stringify({ ...data, frames: [pixels] }));
    assert.deepEqual(problems(), [id]);
  }
});

test('tab states must match both native taps and stay in the case attempt directory', t => {
  const id = 'HARMONY-TAB-GESTURE-001';
  const { root, item, check, step, attach, problems } = fixture(t, id);
  const states = ['home', 'api', 'home'].map((page, i) => {
    if (i) step('chrome.tap ' + page);
    check('"immersive"');
    if (i === 1) check('"接口"');
    return { page, selected: i % 2, surface: [0, 0, 100, 200], title: i === 1 ? { text: '接口' } : undefined,
      tabs: ['首页', '接口'].map(text => ({ text, type: 'Text', bounds: [0, 170, 50, 190] })) };
  });
  const file = attach('native-tab-states', states);
  assert.deepEqual(problems(), []);
  for (const invalid of ['{', '[]', JSON.stringify(states.with(1, states[0]))]) {
    writeFileSync(file, invalid);
    assert.deepEqual(problems(), [id]);
  }
  writeFileSync(file, JSON.stringify(states));
  const [entry] = item.attachments;
  for (const path of [file, './' + entry.path, entry.path.replace('attempt-0', 'attempt-1/../attempt-0')]) {
    item.attachments = [{ ...entry, path }];
    assert.deepEqual(problems(), [id]);
  }
  item.attachments = [entry, entry];
  assert.deepEqual(problems(), [id]);
  item.attachments = [entry];
  const other = join(root, 'other');
  renameSync(dirname(file), other);
  assert.deepEqual(problems(), [id]);
  symlinkSync(other, dirname(file), 'junction');
  assert.deepEqual(problems(), [id]);
});

test('rotation must include a transition and match the frames in the aspect assertions', t => {
  const id = 'HARMONY-VIDEO-ROTATION-001';
  const { attach, check, problems } = fixture(t, id);
  const portrait = { width: 900, height: 1800, pictureWidth: 800, pictureHeight: 450, rotation: 0, touchesEdge: false };
  const wide = { ...portrait, width: 1800, height: 900 };
  const enter = [portrait, { ...wide, rotation: 30 }, wide, wide];
  const exit = [wide, portrait, portrait, portrait];
  const file = attach('enter-frames', enter);
  attach('exit-frames', exit);
  for (const frame of [...enter, ...exit]) check('0.001', 'toBeLessThan', '0.03', JSON.stringify(frame));
  assert.deepEqual(problems(), []);
  for (const frames of [exit, enter.with(1, wide), enter.with(2, { ...wide, pictureHeight: 800 })]) {
    writeFileSync(file, JSON.stringify(frames));
    assert.deepEqual(problems(), [id]);
  }
});

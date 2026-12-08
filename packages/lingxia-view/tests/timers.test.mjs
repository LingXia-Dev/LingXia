import { test, beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, writeFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { decode } from './support/wire.mjs';
import { h, prepare, commit, reset, dispatch, useLocal, useTimer, useEvery, runTimers, timerDue, takeHandlerFailure, hasLocalUpdates } from '../src/internal.js';
import { render as renderPage, textOf } from '@lingxia/view/testing/wire';

let reported;
beforeEach(() => { reported = []; globalThis.__lingxiaTimersDue = due => reported.push(due); reset(); reported = []; });
afterEach(() => { delete globalThis.__lingxiaTimersDue; delete globalThis.__lingxiaWarn; });

const render = view => { const out = decode(prepare(view, { env: {} })); commit(); return out; };
const byId = (nodes, id) => nodes.find(node => node.testId === id);

test('after runs once at its time, running is true until then, and a restart replaces what was pending', () => {
  let copied;
  const log = [];
  const view = () => {
    copied = useTimer();
    return h('page', {}, h('button', { 'data-testid': 'copy', onClick: () => copied.after(1500, () => log.push('fired')) }, copied.running ? 'Copied' : 'Copy'));
  };
  let nodes = render(view);
  assert.equal(byId(nodes, 'copy').text, 'Copy');
  dispatch(byId(nodes, 'copy').props.onClick);
  nodes = render(view);
  assert.equal(byId(nodes, 'copy').text, 'Copied');
  assert.deepEqual(reported, [1500], 'the host hears the earliest due time');
  runTimers(1000);
  dispatch(byId(nodes, 'copy').props.onClick);
  assert.equal(hasLocalUpdates(), false, 'a restart of a running timer renders nothing');
  assert.equal(timerDue(), 2500, 'the restart counts from its own start and replaces the first');
  assert.equal(runTimers(2499), 0, 'never early');
  assert.equal(runTimers(2500), 1);
  assert.deepEqual(log, ['fired']);
  assert.equal(render(view).find(node => node.testId === 'copy').text, 'Copy');
  assert.equal(reported.at(-1), -1, 'nothing pending');
});

test('cancel drops the pending call, and after and cancel are refused in render', () => {
  let timer;
  const log = [];
  const view = () => { timer = useTimer(); return h('page', {}, h('text', {}, String(timer.running))); };
  render(view);
  timer.after(100, () => log.push('x'));
  timer.cancel();
  timer.cancel();
  render(view);
  runTimers(1000);
  assert.deepEqual(log, []);
  assert.equal(timer.running, false);
  assert.throws(() => prepare(() => { useTimer().after(10); return h('page', {}); }, { env: {} }), /VIEW_RENDER: timer after during render/);
  assert.throws(() => prepare(() => { useTimer().cancel(); return h('page', {}); }, { env: {} }), /VIEW_RENDER: timer cancel during render/);
});

test('timers due together run by due time, then start order, in one turn', () => {
  let a, b, c;
  const log = [];
  const view = () => { a = useTimer(); b = useTimer(); c = useTimer(); return h('page', {}); };
  render(view);
  b.after(200, () => log.push('b'));
  a.after(100, () => log.push('a'));
  c.after(100, () => log.push('c'));
  assert.equal(runTimers(500), 3);
  assert.deepEqual(log, ['a', 'c', 'b']);
});

test('a callback sets state, starts timers and sees running false; a restart from it waits at least everyMs', () => {
  let timer, count;
  const view = () => { timer = useTimer(); count = useLocal(0); return h('page', {}, h('text', { 'data-testid': 'n' }, `${count.value}/${timer.running}`)); };
  render(view);
  const seen = [];
  const tick = () => { seen.push(timer.running); count.set(n => n + 1); if (count.value < 3) timer.after(0, tick); };
  timer.after(0, tick);
  assert.equal(runTimers(0), 1, 'a restart from a callback does not run in the same turn');
  assert.equal(timerDue(), 100, 'a restart from a callback waits at least everyMs');
  assert.equal(runTimers(150), 1);
  assert.equal(timerDue(), 250, 'counted from the turn the callback ran in');
  assert.equal(runTimers(250), 1);
  assert.equal(timerDue(), -1);
  assert.deepEqual(seen, [false, false, false]);
  assert.equal(byId(render(view), 'n').text, '3/false');
});

test('useEvery runs one interval after it starts, calls the latest fn, and restarts only on a new ms or enabled', () => {
  const log = [];
  let label = 'a', ms = 1000, enabled = true, tick;
  const view = () => {
    tick = useLocal(0);
    const name = label;
    useEvery(ms, () => log.push(name), { enabled });
    return h('page', {}, h('text', {}, String(tick.value)));
  };
  render(view);
  runTimers(999);
  assert.deepEqual(log, []);
  runTimers(1000);
  assert.deepEqual(log, ['a']);
  label = 'b';
  runTimers(1500); tick.set(1); render(view);
  assert.equal(timerDue(), 2000, 'a render that changes neither ms nor enabled leaves the wait alone');
  runTimers(2000);
  assert.deepEqual(log, ['a', 'b'], 'the latest render\'s fn');
  ms = 500; runTimers(2100); render(view);
  assert.equal(timerDue(), 2600, 'a new ms restarts the wait');
  enabled = false; render(view);
  assert.equal(timerDue(), -1);
  runTimers(5000);
  assert.deepEqual(log, ['a', 'b']);
  enabled = true; render(view);
  assert.equal(timerDue(), 5500, 'enabled again: one full interval');
});

test('a component that leaves takes its timers, and a call on its handle does nothing and warns once', () => {
  const warnings = [];
  globalThis.__lingxiaWarn = message => warnings.push(message);
  let shown = true, timer;
  const log = [];
  function Child() { timer = useTimer(); useEvery(100, () => log.push('every')); return h('text', {}, 'child'); }
  const view = () => h('page', {}, shown ? h(Child, {}) : null);
  render(view);
  timer.after(50, () => log.push('after'));
  shown = false; render(view);
  assert.equal(timerDue(), -1);
  runTimers(1000);
  assert.deepEqual(log, []);
  timer.after(10); timer.after(10);
  assert.equal(warnings.length, 1);
  assert.match(warnings[0], /VIEW_TIMER: after\(\) on the useTimer "~0" in .* did nothing/);
});

test('a reset drops every timer and tells the host nothing is pending', () => {
  let timer;
  render(() => { timer = useTimer(); useEvery(200, () => {}); return h('page', {}); });
  timer.after(100);
  reset();
  assert.equal(timerDue(), -1);
  assert.equal(reported.at(-1), -1);
});

test('bounds: durations, the useEvery floor and the page limit throw VIEW_TIMER', () => {
  let timer;
  render(() => { timer = useTimer(); return h('page', {}); });
  assert.throws(() => timer.after(-1), /VIEW_TIMER: after takes a duration/);
  assert.throws(() => timer.after(NaN), /VIEW_TIMER/);
  assert.throws(() => timer.after(600_001), /VIEW_TIMER: after waits at most 600000 ms/);
  assert.throws(() => timer.after(10, 'x'), /VIEW_TIMER: after takes \(ms, fn\?\)/);
  assert.throws(() => prepare(() => { useEvery(50, () => {}); return h('page', {}); }, { env: {} }), /VIEW_TIMER: useEvery repeats at most every 100 ms; got 50\. .*paintFrame/);
  assert.throws(() => prepare(() => { useEvery(100, () => {}, { enable: true }); return h('page', {}); }, { env: {} }), /VIEW_TIMER: useEvery takes options/);
  reset();
  const handles = [];
  function Many() { for (let i = 0; i < 65; i++) handles.push(useTimer()); return h('page', {}); }
  render(Many);
  for (let i = 0; i < 64; i++) handles[i].after(1000);
  assert.throws(() => handles[64].after(1000), /VIEW_TIMER: after: the page already has 64 timers pending/);
  handles[0].after(2000);
});

test('a callback that throws keeps the writes before it and fails the turn as a handler would', () => {
  let timer, count;
  render(() => { timer = useTimer(); count = useLocal(0); return h('page', {}); });
  timer.after(10, () => { count.set(1); throw Error('boom'); });
  runTimers(10);
  assert.match(takeHandlerFailure(), /VIEW_HANDLER: the useTimer .* threw: boom/);
  assert.equal(count.value, 0, 'the throwing callback\'s writes are dropped');
});

async function withPage(source, run) {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-timers-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), source);
    await run(join(root, 'page.tsx'));
  } finally { await rm(root, { recursive: true, force: true }); }
}

test('screen.advance runs timers at their time and re-renders once; nothing fires without it', () => withPage(`import { useLocal, useTimer, useEvery } from '@lingxia/view';
export function render() {
  const copied = useTimer(), draft = useLocal(''), query = useLocal(''), settle = useTimer(), ticks = useLocal(0);
  useEvery(1000, () => ticks.set(n => n + 1), { enabled: ticks.value < 3 });
  return <view>
    <button data-testid="copy" onClick={() => copied.after(1500)}>{copied.running ? 'Copied' : 'Copy'}</button>
    <input data-testid="q" aria-label="Search" bind={draft} onChange={() => settle.after(300, () => query.set(draft.value))} />
    <text data-testid="query">{query.value || '-'}</text>
    <text data-testid="ticks">{String(ticks.value)}</text>
  </view>;
}
`, async page => {
  const screen = await renderPage(page);
  const text = id => textOf(screen.getByTestId(id));
  screen.press(screen.getByTestId('copy'));
  assert.equal(text('copy'), 'Copied');
  screen.advance(1499);
  assert.equal(text('copy'), 'Copied');
  assert.equal(text('ticks'), '1');
  screen.advance(1);
  assert.equal(text('copy'), 'Copy');
  screen.type(screen.getByTestId('q'), 'l');
  screen.advance(200);
  screen.type(screen.getByTestId('q'), 'lx');
  screen.advance(299);
  assert.equal(text('query'), '-', 'each keystroke replaces the pending call');
  screen.advance(1);
  assert.equal(text('query'), 'lx');
  screen.advance(10_000);
  assert.equal(text('ticks'), '3', 'the repetition stops once enabled turns false');
}));

test('screen.advance throws when a timer callback throws', () => withPage(`import { useTimer } from '@lingxia/view';
export function render() {
  const timer = useTimer();
  return <button data-testid="go" onClick={() => timer.after(10, () => { throw Error('late'); })}>Go</button>;
}
`, async page => {
  const screen = await renderPage(page);
  screen.press(screen.getByTestId('go'));
  assert.throws(() => screen.advance(10), /VIEW_HANDLER: .* threw: late/);
}));

test('screen.advance re-renders between due times, so a repetition a timer disables stops', () => withPage(`import { useLocal, useEvery, useTimer } from '@lingxia/view';
export function render() {
  const ticks = useLocal(0), done = useLocal(false), timer = useTimer();
  useEvery(100, () => ticks.set(n => n + 1), { enabled: !done.value });
  return <view>
    <button data-testid="stop" onClick={() => timer.after(250, () => done.set(true))}>Stop</button>
    <text data-testid="ticks">{String(ticks.value)}</text>
  </view>;
}
`, async page => {
  const screen = await renderPage(page);
  screen.press(screen.getByTestId('stop'));
  screen.advance(1000);
  assert.equal(textOf(screen.getByTestId('ticks')), '2');
}));

test('a timer that keeps restarting itself fails the advance after timerRuns runs', () => withPage(`import { useTimer } from '@lingxia/view';
export function render() {
  const timer = useTimer();
  const again = () => timer.after(0, again);
  return <button data-testid="go" onClick={() => timer.after(0, again)}>Go</button>;
}
`, async page => {
  const screen = await renderPage(page);
  screen.press(screen.getByTestId('go'));
  assert.throws(() => screen.advance(600_000), /VIEW_TIMER: more than 1000 timer runs in one advance/);
}));

test('a held repeat button presses its latest onClick every 100 ms until it is let go or disabled', async () => {
  const { repeatPress, endRepeat } = await import('../src/runtime/press.js');
  const log = [];
  let n;
  const view = () => {
    n = useLocal(0);
    const at = n.value;
    return h('page', {}, h('button', { 'data-testid': 'plus', repeat: true, disabled: at >= 3, onClick: () => { log.push(at); n.set(at + 1); } }, '+'));
  };
  let nodes = render(view);
  const handle = byId(nodes, 'plus').props.onClick;
  assert.equal(byId(nodes, 'plus').props.repeat, 1);
  dispatch(handle);
  nodes = render(view);
  assert.equal(repeatPress(byId(nodes, 'plus').props.onClick), true);
  assert.equal(timerDue(), 100);
  runTimers(100);
  nodes = render(view);
  assert.deepEqual(log, [0, 1], 'the latest render\'s onClick runs');
  runTimers(200);
  nodes = render(view);
  assert.deepEqual(log, [0, 1, 2]);
  assert.equal(timerDue(), -1, 'disabled, it has no onClick and the repetition ends');
  endRepeat();
  assert.equal(repeatPress(12345), false, 'a handle that is no repeat button starts nothing');
  // Run late, as frames do, it keeps its 100 ms beat; run very late, it resumes from then.
  reset();
  const times = [];
  const beat = () => h('page', {}, h('button', { 'data-testid': 'b', repeat: true, onClick: () => times.push(1) }, '+'));
  repeatPress(byId(render(beat), 'b').props.onClick);
  runTimers(117);
  assert.equal(timerDue(), 200);
  runTimers(1000);
  assert.equal(timerDue(), 1100);
  endRepeat();
  assert.throws(() => prepare(() => h('page', {}, h('button', { repeat: true, onClick() {}, drag: 'x' }, '+')), { env: {} }), /repeats the press or drags/);
  assert.throws(() => prepare(() => h('page', {}, h('button', { repeat: true }, '+')), { env: {} }), /repeat presses onClick again while held/);
  assert.throws(() => prepare(() => h('page', {}, h('button', { repeat: true, onClick() {}, popoverTarget: 'p' }, '+')), { env: {} }), /a held popoverTarget/);
});

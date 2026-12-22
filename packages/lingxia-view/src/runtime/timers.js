// View timers: `useTimer`, a one-shot a handler starts, and `useEvery`, a repetition the render
// declares. One list, ordered by due time and then start order, on the page's shown time: the host
// counts that only while the page shows, and wakes the View when the earliest timer comes due.
import { render, page, outsideRender } from './state.js';
import { local, cellOf, hookKey, hasLocalUpdates } from './hooks.js';
import { limits } from '../generated/contract.js';
import { marksDropped } from './dropped.js';
import { failHandler, reportHandlerFailure, hasViewEvents, actionEpochNow, hasActionEpoch } from './actions.js';
import { sited } from './errors.js';

const { timerMs, everyMs, timers: maxTimers } = limits;

// Entries `{ due, seq, owner }`; an owner (a timer or a repetition) has at most one.
let list = [], seq = 0;
// The page's shown time in ms; it never goes back. `turn` is the time a timer turn stands at.
let shown = 0, turn = null, sent;

function clock() {
  if (turn !== null) return turn;
  const at = globalThis.__lingxiaShownTime?.();
  if (typeof at === 'number' && at > shown) shown = at;
  return shown;
}

// The host hears the earliest due time whenever it changes; -1 for none.
function publish() {
  if (turn !== null) return;
  const due = list.length ? list[0].due : -1;
  if (due === sent) return;
  sent = due;
  globalThis.__lingxiaTimersDue?.(due);
}

function schedule(owner, ms) { scheduleAt(owner, clock() + ms); }

function scheduleAt(owner, due) {
  const entry = { due, seq: seq++, owner };
  let at = list.length;
  while (at > 0 && list[at - 1].due > entry.due) at--;
  list.splice(at, 0, entry);
  owner.entry = entry;
  publish();
}

function unschedule(owner, quiet = false) {
  if (!owner.entry) return;
  const at = list.indexOf(owner.entry);
  if (at >= 0) list.splice(at, 1);
  owner.entry = null;
  if (!quiet) publish();
}

const show = value => { try { return (JSON.stringify(value) ?? typeof value).slice(0, 40); } catch { return typeof value; } };

// A duration in whole ms within the bounds.
function duration(ms, what, least) {
  if (typeof ms !== 'number' || !Number.isFinite(ms) || ms < 0)
    throw Error(`VIEW_TIMER: ${what} takes a duration in ms from ${least} to ${timerMs}; got ${show(ms)}`);
  const whole = Math.round(ms);
  if (whole > timerMs)
    throw Error(`VIEW_TIMER: ${what} waits at most ${timerMs} ms; for a longer wait keep the deadline and read useNow, or wait in Logic`);
  if (whole < least)
    throw Error(`VIEW_TIMER: useEvery repeats at most every ${everyMs} ms; got ${whole}. Faster repetition is motion: a transition, a spring, animate-* or a canvas paintFrame`);
  return whole;
}

function room(what) {
  if (list.length >= maxTimers)
    throw Error(`VIEW_TIMER: ${what}: the page already has ${maxTimers} timers pending`);
}

const messageOf = error => error instanceof Error ? `${error.name === 'Error' ? '' : `${error.name}: `}${error.message}` : String(error);

// A callback runs as a handler turn of its own; a throw keeps the writes made before it.
function call(owner, fn) {
  const before = new Map(page.updates);
  const fail = thrown => {
    const error = sited(thrown);
    reportHandlerFailure([owner.kind, 'timer', null], error);
    failHandler(`VIEW_HANDLER: ${owner.where} threw: ${messageOf(error)}`);
  };
  try {
    const epoch = actionEpochNow();
    const result = fn();
    if (result && typeof result.then === 'function') Promise.resolve(result).catch(thrown => { if (hasActionEpoch(epoch)) fail(thrown); });
  } catch (thrown) {
    page.updates.clear();
    for (const [cell, value] of before) page.updates.set(cell, value);
    fail(thrown);
  }
}

// From a handler; on a component that left it does nothing, and dev builds say so once.
function reach(owner, what) {
  outsideRender(`timer ${what}`);
  if (owner.mounted) return true;
  if (!owner.warned && marksDropped()) {
    owner.warned = true;
    globalThis.__lingxiaWarn?.(`VIEW_TIMER: ${what}() on ${owner.where} did nothing: its component is not on the page`);
  }
  return false;
}

// `running` is the cell; set to what it already holds, it renders nothing.
function setRunning(cell, on) {
  if (cell.value === on) page.updates.delete(cell);
  else page.updates.set(cell, on);
}

function oneShot(cell, where) {
  const timer = { kind: 'useTimer', where, entry: null, mounted: false, warned: false, fn: undefined,
    fire() {
      setRunning(cell, false);
      const fn = timer.fn;
      timer.fn = undefined;
      if (fn) call(timer, fn);
    },
    commit() { timer.mounted = true; },
    dispose() { timer.mounted = false; timer.fn = undefined; unschedule(timer); },
  };
  timer.handle = Object.freeze({
    after(ms, fn) {
      const wait = duration(ms, 'after', 0);
      if (fn !== undefined && typeof fn !== 'function') throw Error('VIEW_TIMER: after takes (ms, fn?) with fn a function');
      if (!reach(timer, 'after')) return;
      if (!timer.entry) room('after');
      unschedule(timer, true);
      timer.fn = fn;
      // From a timer callback the wait is at least everyMs, so a chain cannot spin.
      schedule(timer, turn === null ? wait : Math.max(wait, everyMs));
      setRunning(cell, true);
    },
    cancel() {
      if (!reach(timer, 'cancel') || !timer.entry) return;
      unschedule(timer);
      timer.fn = undefined;
      setRunning(cell, false);
    },
    // Read in render, it re-renders the component when it changes.
    get running() { return cell.binding.value; },
  });
  return timer;
}

/** A one-shot timer owned by the component: `after(ms, fn?)`, `cancel()` and `running`. */
export function useTimer() {
  if (arguments.length) throw Error('VIEW_TIMER: useTimer takes no arguments');
  const key = hookKey('useTimer');
  const { cell } = cellOf(local(key, false, 'timer'));
  cell.timer ??= oneShot(cell, `the useTimer ${JSON.stringify(key)} in ${render.scope}`);
  render.candidate.resources.set(cell, { resource: cell.timer, definition: null });
  return cell.timer.handle;
}

function repeat(where) {
  let definition = null;
  const every = { kind: 'useEvery', where, entry: null, mounted: false,
    fire() {
      call(every, definition.fn);
      if (every.mounted && definition.enabled && !every.entry) schedule(every, definition.ms);
    },
    commit(next) {
      const restart = !every.mounted || next.ms !== definition.ms || (next.enabled && !definition.enabled);
      definition = next; every.mounted = true;
      if (!next.enabled) unschedule(every);
      else if (restart || !every.entry) { unschedule(every, true); schedule(every, next.ms); }
    },
    dispose() { every.mounted = false; unschedule(every); },
  };
  return every;
}

/** Calls `fn` every `ms` while the component is rendered, the page shows and `enabled` is not false. */
export function useEvery(ms, fn, settings) {
  const key = hookKey('useEvery');
  if (arguments.length < 2 || arguments.length > 3 || typeof fn !== 'function') throw Error('VIEW_TIMER: useEvery takes (ms, fn, { enabled? })');
  if (settings !== undefined && (!settings || typeof settings !== 'object' || Array.isArray(settings) || Object.keys(settings).some(name => name !== 'enabled')))
    throw Error('VIEW_TIMER: useEvery takes options { enabled? }');
  const enabled = settings?.enabled ?? true;
  if (typeof enabled !== 'boolean') throw Error('VIEW_TIMER: enabled is a boolean');
  const wait = duration(ms, 'useEvery', everyMs);
  const { cell } = cellOf(local(key, null, 'every'));
  cell.every ??= repeat(`the useEvery ${JSON.stringify(key)} in ${render.scope}`);
  if (enabled && !cell.every.entry) {
    const { candidate } = render;
    candidate.timerStarts = (candidate.timerStarts ?? 0) + 1;
    if (list.length + candidate.timerStarts > maxTimers) throw Error(`VIEW_TIMER: useEvery: the page already has ${maxTimers} timers pending`);
  }
  render.candidate.resources.set(cell, { resource: cell.every, definition: { ms: wait, fn, enabled } });
}

/** A repetition no component owns, on the same clock: a held `repeat` button. Answers its stop. */
export function pageEvery(ms, what, fn) {
  room(what);
  // Each due time follows the last, not the frame that ran it; a late one resumes from now.
  let due = clock() + ms;
  const owner = { kind: what, where: what, entry: null, live: true,
    fire() {
      call(owner, fn);
      if (!owner.live || owner.entry) return;
      due = due + ms > clock() ? due + ms : clock() + ms;
      scheduleAt(owner, due);
    } };
  scheduleAt(owner, due);
  return () => { owner.live = false; unschedule(owner); };
}

/** A one-shot no component owns, on the same clock and bounds: `AbortSignal.timeout`. */
export function pageTimer(ms, what, fn) {
  const wait = duration(ms, what, 0);
  room(what);
  const owner = { kind: what, where: what, entry: null, fire() { call(owner, fn); } };
  schedule(owner, turn === null ? wait : Math.max(wait, everyMs));
}

/**
 * Native and tests: run every timer due by shown time `time`, in order, each removed before its
 * callback runs; the callbacks run at `time`. Answers how many ran. A test's step calls it once per
 * due time, rendering in between, as a device does.
 */
export function runTimers(time) {
  outsideRender('a timer turn');
  if (typeof time === 'number' && Number.isFinite(time) && time > shown) shown = time;
  const target = clock();
  let runs = 0;
  try {
    turn = target;
    while (list.length && list[0].due <= target) {
      const { owner } = list.shift();
      owner.entry = null;
      runs++;
      owner.fire();
    }
  } finally {
    turn = null;
    publish();
  }
  return runs;
}

/** The earliest due shown time, or -1. */
export const timerDue = () => list.length ? list[0].due : -1;

/** Whether a timer turn would leave anything to render or send. */
export const timersChanged = () => hasLocalUpdates() || hasViewEvents();

export function resetTimers() {
  for (const { owner } of list) owner.entry = null;
  list = []; seq = 0; shown = 0; turn = null; sent = undefined;
  publish();
}

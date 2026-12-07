// AbortController and AbortSignal as WHATWG defines them, for View engines that have neither (nor
// EventTarget). Installed as globals before page code runs, never over a native pair.
import { pageTimer } from './timers.js';
import { reportHandlerFailure, failHandler } from './actions.js';
import { sited, bridgeError } from './errors.js';
import { render } from './state.js';
import { local, cellOf, hookKey } from './hooks.js';

const named = (name, message) => {
  if (typeof globalThis.DOMException === 'function') return new globalThis.DOMException(message, name);
  const error = Error(message);
  error.name = name;
  return error;
};

const token = Symbol('AbortSignal');
// Per signal: `{ aborted, reason, listeners, algorithms, sources, dependents }`.
const slots = new WeakMap();
const signals = new WeakMap();

function slot(signal, what) {
  const own = slots.get(signal);
  if (!own) throw TypeError(`${what}: not an AbortSignal`);
  return own;
}

const created = () => new AbortSignal(token);
const listenerError = error => {
  const thrown = sited(error);
  reportHandlerFailure(['abort', 'listener', null], thrown);
  failHandler(`VIEW_HANDLER: an abort listener threw: ${thrown instanceof Error ? thrown.message : String(thrown)}`);
};

function dispatch(signal, own) {
  const event = Object.freeze({ type: 'abort', target: signal, currentTarget: signal, eventPhase: 2, bubbles: false, cancelable: false, defaultPrevented: false, isTrusted: true });
  for (const entry of own.listeners.slice()) {
    if (entry.removed || entry.type !== 'abort') continue;
    if (entry.once) remove(own, entry);
    const fn = entry.callback;
    try {
      if (typeof fn === 'function') fn.call(signal, event);
      else if (fn && typeof fn.handleEvent === 'function') fn.handleEvent(event);
    } catch (error) { listenerError(error); }
  }
}

function remove(own, entry) {
  entry.removed = true;
  const at = own.listeners.indexOf(entry);
  if (at >= 0) own.listeners.splice(at, 1);
}

// Abort steps, then the event, for a signal already marked aborted.
function finish(signal) {
  const own = slots.get(signal);
  for (const source of own.sources ?? []) slots.get(source).dependents?.delete(signal);
  own.sources = null;
  const algorithms = own.algorithms;
  own.algorithms = [];
  for (const algorithm of algorithms) algorithm();
  dispatch(signal, own);
}

function abortSignal(signal, reason) {
  const own = slots.get(signal);
  if (own.aborted) return;
  own.aborted = true;
  own.reason = reason === undefined ? named('AbortError', 'This operation was aborted') : reason;
  // Every dependent reads as aborted before any listener runs.
  const dependents = [];
  for (const dependent of own.dependents ?? []) {
    const theirs = slots.get(dependent);
    if (theirs.aborted) continue;
    theirs.aborted = true;
    theirs.reason = own.reason;
    dependents.push(dependent);
  }
  own.dependents = null;
  finish(signal);
  for (const dependent of dependents) finish(dependent);
}

const capture = options => typeof options === 'boolean' ? options : !!options?.capture;

export class AbortSignal {
  constructor(key) {
    if (key !== token) throw TypeError('Illegal constructor');
    slots.set(this, { aborted: false, reason: undefined, listeners: [], algorithms: [], sources: null, dependents: null, handler: null });
  }

  get aborted() { return slot(this, 'AbortSignal.aborted').aborted; }
  get reason() { return slot(this, 'AbortSignal.reason').reason; }

  throwIfAborted() {
    const own = slot(this, 'AbortSignal.throwIfAborted');
    if (own.aborted) throw own.reason;
  }

  get onabort() { return slot(this, 'AbortSignal.onabort').handler?.callback ?? null; }
  set onabort(fn) {
    const own = slot(this, 'AbortSignal.onabort');
    if (typeof fn !== 'function') {
      if (own.handler) remove(own, own.handler);
      own.handler = null;
    } else if (own.handler) own.handler.callback = fn;
    else own.listeners.push(own.handler = { type: 'abort', callback: fn, capture: false, once: false, removed: false });
  }

  addEventListener(type, callback, options) {
    const own = slot(this, 'AbortSignal.addEventListener');
    if (callback == null || own.aborted) return;
    const settings = typeof options === 'object' && options !== null ? options : {};
    const stop = settings.signal;
    if (stop !== undefined && slot(stop, 'addEventListener: signal').aborted) return;
    type = String(type);
    const flag = capture(options);
    if (own.listeners.some(entry => entry !== own.handler && entry.type === type && entry.callback === callback && entry.capture === flag)) return;
    const entry = { type, callback, capture: flag, once: !!settings.once, removed: false };
    // Only `abort` is ever fired; others are kept so removal pairs up as on any EventTarget.
    own.listeners.push(entry);
    if (stop !== undefined) slots.get(stop).algorithms.push(() => remove(own, entry));
  }

  removeEventListener(type, callback, options) {
    const own = slot(this, 'AbortSignal.removeEventListener');
    type = String(type);
    const flag = capture(options);
    const entry = own.listeners.find(entry => entry !== own.handler && entry.type === type && entry.callback === callback && entry.capture === flag);
    if (entry) remove(own, entry);
  }

  /** An already aborted signal. */
  static abort(reason) {
    const signal = created();
    const own = slots.get(signal);
    own.aborted = true;
    own.reason = reason === undefined ? named('AbortError', 'This operation was aborted') : reason;
    return signal;
  }

  /** Aborts with a `TimeoutError` after `ms` of the page's shown time. */
  static timeout(ms) {
    if (typeof ms !== 'number' || !Number.isFinite(ms) || ms < 0) throw TypeError('AbortSignal.timeout: ms must be a non-negative finite number');
    const signal = created();
    pageTimer(ms, 'AbortSignal.timeout', () => abortSignal(signal, named('TimeoutError', 'The operation timed out')));
    return signal;
  }

  /** Aborts with the reason of the first of `signals` to abort. */
  static any(signals) {
    if (signals == null || typeof signals[Symbol.iterator] !== 'function') throw TypeError('AbortSignal.any: expected an iterable of AbortSignals');
    const list = [...signals];
    for (const signal of list) slot(signal, 'AbortSignal.any');
    const result = created();
    const own = slots.get(result);
    const first = list.find(signal => slots.get(signal).aborted);
    if (first) {
      own.aborted = true;
      own.reason = slots.get(first).reason;
      return result;
    }
    own.sources = new Set();
    // A dependent's own sources stand in for it, so chains stay one level deep.
    for (const signal of list) for (const source of slots.get(signal).sources ?? [signal]) own.sources.add(source);
    for (const source of own.sources) (slots.get(source).dependents ??= new Set()).add(result);
    return result;
  }
}
Object.defineProperty(AbortSignal.prototype, Symbol.toStringTag, { value: 'AbortSignal', configurable: true });

export class AbortController {
  constructor() { signals.set(this, created()); }
  get signal() {
    const signal = signals.get(this);
    if (!signal) throw TypeError('AbortController.signal: not an AbortController');
    return signal;
  }
  abort(reason) { abortSignal(this.signal, reason); }
}
Object.defineProperty(AbortController.prototype, Symbol.toStringTag, { value: 'AbortController', configurable: true });

if (typeof globalThis.AbortController !== 'function') {
  for (const [name, value] of [['AbortController', AbortController], ['AbortSignal', AbortSignal]])
    Object.defineProperty(globalThis, name, { value, writable: true, configurable: true, enumerable: false });
}

/** An AbortSignal that aborts when the calling component unmounts; the same one on every render. */
export function useAbortSignal() {
  if (arguments.length) throw Error('VIEW_HOOK: useAbortSignal takes no arguments');
  const key = hookKey('useAbortSignal');
  const { cell } = cellOf(local(key, null, 'signal'));
  cell.unmount ??= unmountSignal();
  render.candidate.resources.set(cell, { resource: cell.unmount, definition: null });
  return cell.unmount.signal;
}

/** The reason every cancel the View makes carries: one `isLxError(e, 'E_ABORT')` check covers them all. */
export function abortReason(message) {
  const reason = bridgeError('E_ABORT', message);
  reason.name = 'AbortError';
  return reason;
}

function unmountSignal() {
  // The engine's own pair when it has one, so the signal is what page code calls an AbortSignal.
  const controller = new globalThis.AbortController();
  return {
    signal: controller.signal,
    commit() {},
    dispose() { controller.abort(abortReason('The component unmounted')); },
  };
}

import { immutable, isPlainObject, jsonStringBytes, has } from './data.js';
import { bridgeError, codeShaped, throwableCode } from './errors.js';
import { outsideRender } from './state.js';
import { createStream } from './stream.js';
import { createChannel } from './channel.js';
import { createLeaveGuards } from './leave-guard.js';
import { snapActionSettled } from './snap.js';
import { mark, unmark, FAILURE, REQUESTS, ERRORS, AUTOMATION } from './host-words.js';

// Page actions, streams and channels share one bounded queue of plain messages that the
// native session walks into typed Logic events; every reset invalidates what the old page issued.
let actionPage = '';
// Names tooling probes on any object (awaiting, JSON, inspectors, test matchers): unknown, not a failure.
const probes = new Set(['then', 'toJSON', 'constructor', 'prototype', '__proto__', 'toString', 'valueOf', 'inspect', 'nodeType', 'tagName', '$$typeof', 'asymmetricMatch', '_isMockFunction', '@@__IMMUTABLE_ITERABLE__@@', '@@__IMMUTABLE_RECORD__@@']);
/** A frozen catalog that names an action the build did not see; before the catalog arrives a read waits as undefined. */
const catalog = (built, arrived) => new Proxy(Object.freeze(built), {
  get(target, key) {
    if (!arrived || typeof key === 'symbol' || has(target, key) || probes.has(key)) return target[key];
    throw Error(`VIEW_ACTION: \`${key}\` is not an action of ${actionPage || 'this page'}: the build did not see it`);
  },
});
/** The page the catalog belongs to, for the unknown-action message. */
export function setActionPage(page) { if (typeof page === 'string') actionPage = page; }
let actions = catalog(Object.create(null), false), actionEpoch = 0, nextRequest = 1;
let requests = [], actionErrors = [];
const queue = request => { requests.push(request); mark(REQUESTS); };
const pendingActions = new Map();
const activeChannels = new Map();
const actionModes = new WeakMap();
const actionNames = new WeakMap();
const closedChannels = Object.freeze({ open() { throw Error('VIEW_CHANNEL: bridge not ready'); } });
let channels = closedChannels;

export function report(error) {
  if (actionErrors.length < 32) { actionErrors.push(String(error).slice(0, 2048)); mark(ERRORS); }
}

// Loud (a dev build or under automation): the first handler that failed after it returned
// fails the page, as a throw from it would. Quiet: it is logged and the page stays.
let handlerFailure = '', loud = true;
export function setLoudFailures(on) { loud = on === true; }
export function loudFailures() { return loud; }
export function failHandler(message) { if (loud) { handlerFailure ||= message.slice(0, 2048); mark(FAILURE); } else report(message); }
export function takeHandlerFailure() { const result = handlerFailure; handlerFailure = ''; unmark(FAILURE); return result; }

/** A handler that threw or rejected also goes to Logic, which reports it to `App.onError`. */
export function reportHandlerFailure(site, error) {
  if (requests.length >= 512) return;
  const isError = error instanceof Error;
  queue({
    kind: 'failure',
    prop: site ? String(site[0]) : '',
    testId: site && typeof site[2] === 'string' ? site[2] : null,
    action: typeof error?.action === 'string' ? error.action : null,
    name: isError ? error.name : 'Error',
    message: (isError ? error.uiMessage ?? error.message : String(error)).slice(0, 2048),
  });
}

export const leaveGuards = createLeaveGuards(callLeaveHost, report, message => failHandler(message));

/** The current catalog; Views capture it when created. */
export function currentActions() { return { actions, channels }; }

/** The catalog name and mode of an action reference, if it belongs to the current catalog. */
export function actionInfo(action) {
  const name = actionNames.get(action);
  return name !== undefined && has(actions, name) && actions[name] === action ? { name, mode: actionModes.get(action) } : undefined;
}

export function cancelActions() {
  actionEpoch++;
  leaveGuards.reset();
  sentTitle = undefined;
  const pending = [...pendingActions.values()];
  pendingActions.clear(); requests = []; actions = catalog(Object.create(null), false);
  const oldChannels = [...activeChannels.values()]; activeChannels.clear();
  channels = closedChannels;
  for (const { reject } of pending) reject(bridgeError('E_ABORT', 'Page reset'));
  for (const entry of oldChannels) {
    const error = bridgeError('E_ABORT', 'Page reset');
    entry.reject(error); entry.channel.reject(error);
  }
}

export function resetActions() { cancelActions(); actionErrors = []; handlerFailure = ''; }

/** Events the runtime made: `onClick={actions.refresh}` calls the action without one. */
export const pressEvents = new WeakSet();

const made = event => { Object.freeze(event); pressEvents.add(event); return event; };
const stamp = timeStamp => typeof timeStamp === 'number' ? timeStamp : Date.now();

/** An event that tells only when the host took it, in epoch ms. */
export const timeEvent = timeStamp => made({ timeStamp: stamp(timeStamp) });

const clickSources = new Set(['touch', 'mouse', 'pen', 'keyboard', 'assistive']);
/**
 * A `ClickEvent` from the host's click: its source, modifier keys and click count, and the `<text>` with an
 * id it landed on. A click described by nothing more is one touch with no modifier keys.
 */
export const pressEvent = (timeStamp, click) => {
  const event = {
    timeStamp: stamp(timeStamp),
    shiftKey: click?.shiftKey === true, altKey: click?.altKey === true, metaKey: click?.metaKey === true, ctrlKey: click?.ctrlKey === true,
    detail: Number.isInteger(click?.detail) && click.detail > 0 ? click.detail : 1,
    source: clickSources.has(click?.source) ? click.source : 'touch',
  };
  const text = click?.text;
  if (text && typeof text.id === 'string' && Number.isInteger(text.offset)) event.text = Object.freeze({ id: text.id, offset: text.offset });
  return made(event);
};

const isSignal = value => typeof globalThis.AbortSignal === 'function' && value instanceof globalThis.AbortSignal;

/**
 * A call's payload and signal. A second argument is `{ signal? }`; a lone one is that only when it is
 * `{ signal }` and nothing else, so a payload with a `signal` field of its own stays a payload.
 */
export function callArguments(args) {
  if (args.length > 2) throw Error('VIEW_ACTION: expected (payload?, { signal? })');
  let [params, options] = args;
  if (args.length === 1 && isPlainObject(params) && Object.keys(params).length === 1 && isSignal(params.signal)) [params, options] = [undefined, params];
  if (pressEvents.has(params)) params = undefined;
  if (options !== undefined && !(isPlainObject(options) && Object.keys(options).every(key => key === 'signal') && (options.signal === undefined || isSignal(options.signal))))
    throw Error('VIEW_ACTION: call options are { signal?: AbortSignal }');
  return { params, signal: options?.signal };
}

function admit(what) {
  if (pendingActions.size + activeChannels.size >= 256 || requests.length >= 256) throw Error(`VIEW_LIMIT: too many pending ${what}`);
}

// An action's promise knows whether its caller observed it (await, then, catch, finally).
class ActionPromise extends Promise {
  static get [Symbol.species]() { return Promise; }
  then(onFulfilled, onRejected) {
    this.handled = true;
    return super.then(onFulfilled, onRejected);
  }
}

const kindOf = value => value === null ? 'null' : typeof value === 'number' ? String(value)
  : typeof value !== 'object' ? typeof value : Array.isArray(value) ? 'array' : value.constructor?.name ?? 'object';

function charge(budget, bytes) {
  if ((budget.left -= bytes) < 0) throw Error(`VIEW_LIMIT: ${budget.what} payload too large (65536 JSON bytes)`);
}

// JSON's rule: an `undefined` field is left out and an `undefined` element is `null`.
function payload(value, refuse, path, depth, budget, ancestors) {
  if (depth > 64) throw Error('VIEW_LOCAL: value too deep');
  if (value === null || typeof value === 'string' || typeof value === 'boolean' || (typeof value === 'number' && Number.isFinite(value))) {
    charge(budget, typeof value === 'string' ? jsonStringBytes(value, budget.left) : String(value).length);
    return value;
  }
  const array = Array.isArray(value);
  const isObj = !array && isPlainObject(value);
  if (array || isObj) {
    const here = path ? (path.startsWith('[') ? `argument${path}` : `argument.${path}`) : 'argument';
    if (ancestors.has(value)) {
      throw Error(`${codeOf(budget.what)}: ${budget.who} payload field ${here} refers back to ${ancestors.get(value)}; send a value without cycles`);
    }
    ancestors.set(value, here);
    try {
      charge(budget, 2); // braces or brackets
      if (array) {
        const out = [];
        for (let i = 0; i < value.length; i++) {
          if (i) charge(budget, 1);
          out.push(payload(value[i] ?? null, refuse, `${path}[${i}]`, depth + 1, budget, ancestors));
        }
        return Object.freeze(out);
      }
      const out = {};
      let first = true;
      for (const k of Object.keys(value)) {
        if (budget.fields-- === 0) throw Error(`VIEW_LIMIT: ${budget.what} payload exceeds 65536 object fields`);
        const v = value[k];
        if (v === undefined) continue;
        charge(budget, jsonStringBytes(k, budget.left) + (first ? 1 : 2));
        first = false;
        const nextPath = /^[A-Za-z_$][A-Za-z0-9_$]*$/.test(k) ? (path ? `${path}.${k}` : k) : `${path}[${JSON.stringify(k)}]`;
        const item = payload(v, refuse, nextPath, depth + 1, budget, ancestors);
        if (k === '__proto__') Object.defineProperty(out, k, { value: item, writable: true, enumerable: true, configurable: true });
        else out[k] = item;
      }
      return Object.freeze(out);
    } finally { ancestors.delete(value); }
  }
  throw refuse(path, kindOf(value));
}
const codeOf = what => what === 'read' ? 'VIEW_READ' : what === 'action' ? 'VIEW_ACTION' : 'VIEW_CHANNEL';
const bounded = (value, what, who) => payload(value, (path, kind) =>
  Error(`${codeOf(what)}: ${who} payload ${path ? `field ${path}` : 'value'} is not JSON (${kind})`),
  '', 0, { left: 65536, fields: 65536, what, who }, new Map());
/** What a call, a read or a channel sends for `params`, by one rule, so moving between them keeps it. */
export const callParams = (value, what, who) => value === undefined ? undefined : bounded(value, what, who);

const show = value => {
  if (typeof value === 'number') return String(value);
  try { return (JSON.stringify(value) ?? typeof value).slice(0, 40); }
  catch { return typeof value; }
};

// Native supplies the same compiled action catalog used by WebView pages, after ready.
export function configureActions(metadata) {
  outsideRender('configure actions');
  const names = metadata?.__names, modes = metadata?.__modes;
  if (!Array.isArray(names) || names.length > 256 || !modes || typeof modes !== 'object' ||
      names.some(name => typeof name !== 'string' || !name || name.length > 256 || !has(modes, name) || !['call', 'stream'].includes(modes[name])) ||
      new Set(names).size !== names.length)
    throw Error(`VIEW_ACTION: action catalog takes { __names: 0..256 unique non-empty strings (<= 256 chars), __modes: Record<name, 'call'|'stream'> }; got ${show(metadata)}`);
  cancelActions();
  const epoch = actionEpoch, built = Object.create(null);
  const reportLive = cause => { if (epoch === actionEpoch) report(cause); };
  for (const name of names) built[name] = (...args) => {
    outsideRender('action');
    if (epoch !== actionEpoch) throw bridgeError('E_ABORT', 'Stale page action');
    const { params: input, signal } = callArguments(args);
    admit('actions');
    const params = input !== undefined ? bounded(input, 'action', name) : undefined;
    const id = `ui-action:${nextRequest++}`;
    const encoded = { kind: 'req', id, method: name, params };
    // Logic is told of a cancel as a stream's `cancel()` tells it; the call rejects with the reason.
    const cancel = cause => {
      if (!pendingActions.has(id)) return false;
      // Reserve a bounded cancellation slot for every admitted request.
      if (requests.length >= 512) throw Error('VIEW_LIMIT: too many pending cancellations');
      queue({ kind: 'cancel', id });
      const entry = pendingActions.get(id);
      pendingActions.delete(id);
      entry.reject(cause);
      return true;
    };
    let canceled = false;
    const onAbort = () => { canceled = true; cancel(signal.reason); };
    const release = () => signal?.removeEventListener('abort', onAbort);
    if (modes[name] === 'stream') {
      const stream = createStream(id, cause => cancel(cause ?? bridgeError('E_ABORT', 'Stream canceled')), reportLive, bridgeError);
      // Aborted before it was sent: nothing reaches Logic.
      if (signal?.aborted) { stream.reject(signal.reason); return stream.handle; }
      pendingActions.set(id, { ...stream, sequence: -1 });
      queue(encoded);
      if (signal) {
        signal.addEventListener('abort', onAbort, { once: true });
        Promise.prototype.then.call(stream.handle.result, release, release);
      }
      return stream.handle;
    }
    let settle;
    const promise = new ActionPromise((resolve, reject) => { settle = { resolve, reject }; });
    pendingActions.set(id, {
      resolve(value) { release(); settle.resolve(value); },
      reject(cause) {
        release();
        // Abort reasons belong to the caller and may be shared or frozen.
        if (!canceled && cause instanceof Error && cause.action === undefined) cause.action = name;
        settle.reject(cause);
        // Nobody awaited or caught it: the page log shows it instead of the failure vanishing.
        Promise.resolve().then(() => {
          if (!promise.handled && !canceled && cause?.code !== 'E_ABORT') {
            reportLive(`Unhandled rejection of action '${name}': ${cause?.message ?? String(cause)}`);
          }
        });
      },
    });
    Promise.prototype.then.call(promise, undefined, () => {});
    if (signal?.aborted) {
      // Aborted before it was sent: nothing reaches Logic.
      pendingActions.delete(id);
      settle.reject(signal.reason);
      return promise;
    }
    queue(encoded);
    signal?.addEventListener('abort', onAbort, { once: true });
    return promise;
  };
  for (const name of names) { actionModes.set(built[name], modes[name]); actionNames.set(built[name], name); }
  actions = catalog(built, true);
  channels = Object.freeze({
    open(topic, params) {
      outsideRender('channel');
      if (epoch !== actionEpoch) throw bridgeError('E_ABORT', 'Stale page channel');
      if (typeof topic !== 'string' || !has(built, topic) || topic.includes('.') || modes[topic] !== 'call')
        throw Error('VIEW_CHANNEL: expected a page channel handler');
      admit('channels');
      const id = `ui-channel:${nextRequest++}`;
      const encoded = { kind: 'ch.open', id, topic, params: params === undefined ? undefined : bounded(params, 'channel', topic) };
      let outgoing = 0;
      const channel = createChannel(id, payload => {
        outsideRender('channel send');
        const entry = activeChannels.get(id);
        if (epoch !== actionEpoch || !entry?.open) throw bridgeError('BRIDGE_STREAM_CLOSED', 'Channel is closed');
        if (requests.length >= 256) throw Error('VIEW_LIMIT: too many pending channel frames');
        queue({ kind: 'ch.data', id, seq: outgoing, payload: bounded(payload, 'channel', topic) });
        outgoing++;
      }, (failed, cause) => {
        outsideRender('channel close');
        if (!activeChannels.has(id)) return;
        // A limit the View hit itself reaches Logic as it is when its code is the framework's (a full
        // backlog is E_QUOTA), else as E_INTERNAL with its own code in `data`.
        const wire = !cause ? (failed === undefined ? undefined : closeError(failed))
          : throwableCode(cause.code) ? { code: cause.code, message: cause.message, ...(cause.reason === undefined ? {} : { reason: cause.reason }) }
          : { code: 'E_INTERNAL', message: cause.message, data: { code: cause.code, message: cause.message } };
        if (requests.length >= 512) throw Error('VIEW_LIMIT: too many pending cancellations');
        queue(wire === undefined ? { kind: 'ch.close', id } : { kind: 'ch.close', id, error: wire });
        activeChannels.delete(id);
        if (cause) channel.reject(cause);
        else channel.closedHere(wire && Object.freeze(bridgeError(wire.code, wire.message, wire.data, wire.reason)));
      }, reportLive, bridgeError);
      const promise = new Promise((resolve, reject) => activeChannels.set(id, { channel, resolve, reject, open: false, sequence: -1 }));
      promise.catch(() => {});
      queue(encoded);
      return promise;
    },
  });
}

function callLeaveHost(method, params) {
  outsideRender('leave control');
  if (!['navigation.setLeaveGuard', 'navigation.leave', 'navigation.setTitle'].includes(method)) throw Error('VIEW_LEAVE: invalid control');
  admit('actions');
  const id = `ui-action:${nextRequest++}`;
  // Nothing renders from the title's reply, so it does not ask for a frame.
  const quiet = method === 'navigation.setTitle';
  const promise = new Promise((resolve, reject) => pendingActions.set(id, { resolve, reject, quiet }));
  promise.catch(() => {});
  queue({ kind: 'req', id, method: `host.${method}`, params });
  return promise;
}

/** A `<link to>` press: Logic navigates; a failure reports like a failed action. */
export function requestNavigation(to) {
  outsideRender('link');
  admit('actions');
  const id = `ui-action:${nextRequest++}`;
  const promise = new Promise((resolve, reject) => pendingActions.set(id, { resolve, reject }));
  promise.catch(report);
  queue({ kind: 'req', id, method: 'nav.go', params: bounded(to, 'link') });
}

/** `copy(text)` from a handler: Logic puts the text on the system clipboard; settles when it has. */
export function requestCopy(text) {
  outsideRender('copy');
  if (typeof text !== 'string') throw Error('VIEW_PROP: copy takes a string');
  admit('actions');
  const id = `ui-action:${nextRequest++}`;
  const promise = new Promise((resolve, reject) => pendingActions.set(id, { resolve: () => resolve(), reject }));
  queue({ kind: 'req', id, method: 'clipboard.writeText', params: bounded({ text }, 'copy') });
  return promise;
}

// The `<page title>` last sent to the host; `undefined` until the page first declares one.
let sentTitle;
/** Sends a changed `<page title>` to the host navigation bar; `null` restores the configured title. */
export function syncPageTitle(title) {
  const next = typeof title === 'string' ? title : null;
  if (next === sentTitle || (sentTitle === undefined && next === null)) return;
  sentTitle = next;
  try { callLeaveHost('navigation.setTitle', { title: next }).catch(report); } catch (error) { report(error); }
}

export function requestLeave(reason) {
  outsideRender('leave request');
  leaveGuards.request(reason);
}

/** What the View sends Logic since the last call, in order: plain objects the native session walks. */
export function takeViewEvents() { const result = requests; requests = []; unmark(REQUESTS); return result; }
export const hasViewEvents = () => requests.length > 0;

// The same messages as frame text, for the package's JS tests.
const frameCaps = { req: m => m.method.startsWith('host.') ? 'host' : 'page', 'ch.open': () => 'page' };
export function takeActionRequests() {
  return takeViewEvents().map(message => {
    const frame = { v: 2, ...message };
    if (frameCaps[message.kind]) frame.cap = frameCaps[message.kind](message);
    return JSON.stringify(frame);
  });
}

// Test automation calls a page action exactly as `view.actions[name](payload)` would.
let automationResults = [];
const result = entry => { automationResults.push(entry); mark(AUTOMATION); };
const automationError = (call, error) => result({ call, error: {
  code: typeof error?.code === 'string' ? error.code : 'VIEW_ACTION', message: String(error?.message ?? error) } });
export function automationAction(call, name, payload) {
  const action = typeof name === 'string' && has(actions, name) ? actions[name] : undefined;
  if (!action) return automationError(call, { code: 'VIEW_ACTION', message: `no page action ${JSON.stringify(name)}` });
  if (actionModes.get(action) !== 'call') return automationError(call, { code: 'VIEW_ACTION', message: `${name} streams; automation calls only call actions` });
  try {
    (payload === undefined ? action() : action(payload)).then(
      value => result({ call, value: value === undefined ? null : value }),
      error => automationError(call, error));
  } catch (error) { automationError(call, error); }
}
export function takeAutomationResults() { const result = automationResults; automationResults = []; unmark(AUTOMATION); return JSON.stringify(result); }
export function takeActionErrors() { const result = actionErrors; actionErrors = []; unmark(ERRORS); return result; }
/** The serial the next action or request takes; `actionPending(serial)` while it awaits Logic. */
export function actionSerial() { return nextRequest; }
export function actionPending(serial) { return pendingActions.has(`ui-action:${serial}`); }
export function hasActionEpoch(epoch) { return epoch === actionEpoch; }
export function actionEpochNow() { return actionEpoch; }

// A View-side `channel.close(error)`: the `{ code, message, reason?, data? }` sent to Logic.
function closeError(failed) {
  const { code, message, reason, data } = failed ?? {};
  if (typeof code !== 'string' || code.length > 256 || (message !== undefined && (typeof message !== 'string' || message.length > 2048)) ||
      (reason !== undefined && (typeof reason !== 'string' || reason.length > 256)))
    throw Error('VIEW_CHANNEL: close takes { code: string, message?: string, reason?: string, data? }');
  // The grammar `LxError` holds Logic's codes to, which the type states only in part.
  if (loud && !throwableCode(code))
    throw Error(`VIEW_CHANNEL: '${code}' is not an error code: use an E_ code LingXia defines, or the app's own in upper snake case without E_, BRIDGE_ or VIEW_`);
  return { code, message: message ?? code, ...(reason === undefined ? {} : { reason }), ...(data === undefined ? {} : { data: bounded(data, 'channel', 'close') }) };
}

// A reply's `code` is the `E_` string; `reason` names the business case. A code outside the
// grammar is E_INTERNAL, with what arrived in `data`.
const failure = ({ error }) => {
  const code = error?.code, message = typeof error?.message === 'string' ? error.message : undefined;
  if (typeof code !== 'string') return bridgeError('E_INTERNAL', message);
  if (!codeShaped(code)) return bridgeError('E_INTERNAL', message, Object.freeze({ code, ...(message === undefined ? {} : { message }) }));
  return bridgeError(code, message,
    error?.data === undefined ? undefined : immutable(error.data),
    typeof error?.reason === 'string' ? error.reason : undefined);
};

export function receiveActionResponse(frame) {
  outsideRender('response');
  if (frame?.v === 2 && ['ch.ack', 'ch.data', 'ch.close'].includes(frame.kind)) return receiveChannelFrame(frame);
  if (frame?.v !== 2 || !['res', 'event'].includes(frame.kind) || typeof frame.id !== 'string' ||
      (frame.kind === 'res' && typeof frame.ok !== 'boolean') ||
      (frame.kind === 'event' && (!Number.isSafeInteger(frame.seq) || frame.seq < 0)))
    throw Error(`VIEW_ACTION: response takes { v: 2, kind: 'res'|'event', id: string, ok: boolean | seq: integer >= 0 }; got ${show(frame)}`);
  const pending = pendingActions.get(frame.id);
  if (!pending) return false;
  if (frame.kind === 'event') {
    if (!pending.push) throw Error('VIEW_STREAM: event for unary action');
    if (frame.seq <= pending.sequence || (pending.sequence === -1 && frame.seq !== 0))
      throw Error('VIEW_STREAM: invalid sequence');
    const value = immutable(frame.payload ?? null);
    pending.sequence = frame.seq;
    pending.push(value);
    return true;
  }
  // Validate before settling so a malformed reply cannot consume the live request.
  const value = frame.ok ? immutable(frame.result ?? null) : failure(frame);
  pendingActions.delete(frame.id);
  if (frame.ok) pending.resolve(value); else pending.reject(value);
  snapActionSettled(Number(frame.id.slice('ui-action:'.length)), frame.ok);
  return !pending.quiet;
}

function receiveChannelFrame(frame) {
  if (typeof frame.id !== 'string' ||
      (frame.kind === 'ch.ack' && typeof frame.ok !== 'boolean') ||
      (frame.kind === 'ch.data' && (!Number.isSafeInteger(frame.seq) || frame.seq < 0)) ||
      (frame.kind === 'ch.close' && frame.error !== undefined && typeof frame.error?.code !== 'string'))
    throw Error(`VIEW_CHANNEL: frame takes { v: 2, kind: 'ch.ack'|'ch.data'|'ch.close', id: string, ok?: boolean, seq?: integer >= 0, error?: { code: string, message?: string, reason?: string, data? } }; got ${show(frame)}`);
  const entry = activeChannels.get(frame.id);
  if (!entry) return false;
  if (frame.kind === 'ch.ack') {
    if (entry.open) throw Error('VIEW_CHANNEL: duplicate acknowledgement');
    if (frame.ok) { entry.open = true; entry.resolve(entry.channel.handle); }
    else {
      const cause = failure(frame);
      activeChannels.delete(frame.id); entry.reject(cause); entry.channel.reject(cause);
    }
    return true;
  }
  if (!entry.open) throw Error('VIEW_CHANNEL: frame before acknowledgement');
  if (frame.kind === 'ch.close') {
    activeChannels.delete(frame.id); entry.channel.finish(frame.error === undefined ? undefined : failure(frame));
  } else {
    if (frame.seq <= entry.sequence || (entry.sequence === -1 && frame.seq !== 0))
      throw Error('VIEW_CHANNEL: invalid sequence');
    const value = immutable(frame.payload ?? null);
    entry.sequence = frame.seq; entry.channel.push(value);
  }
  return true;
}

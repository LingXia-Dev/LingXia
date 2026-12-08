import { applyPatch, immutable, shared } from './data.js';
import { render, page, outsideRender } from './state.js';
import { actionInfo, currentActions, leaveGuards, report } from './actions.js';
import { actionResource, readResource } from './resources.js';
import { channelResource } from './channel-resource.js';
import { noteRead, noteView, noteContext, noteEnv } from './memo.js';
import { classesReadTheme, classesReadSizeClass, classesReadViewport } from '../style/classes.js';
import { createContext, lookup } from './context.js';
import { clockStep } from './clock.js';
import { h } from './nodes.js';

const SIZE_CLASS_CONTEXT_ID = '@lingxia/view:SizeClassScope';
const SizeClassContext = createContext(null);
Object.defineProperty(SizeClassContext, '__lxid', { value: SIZE_CLASS_CONTEXT_ID });

/** Overrides `env.sizeClass` and `regular:` class matching for its subtree. */
export function SizeClassScope({ value, children }) {
  if (value !== 'compact' && value !== 'regular')
    throw Error('VIEW_PROP: SizeClassScope value must be "compact" or "regular"');
  return h(SizeClassContext.Provider, { value }, children);
}

/** Active `SizeClassScope` value in the current render context chain, or undefined. */
export function scopedSizeClass(contexts = render.contexts, track = true) {
  const entry = lookup(contexts, SIZE_CLASS_CONTEXT_ID);
  if (!entry) return undefined;
  if (track) noteContext(SIZE_CLASS_CONTEXT_ID, SizeClassContext, entry.value);
  return entry.value;
}

const bindings = new WeakMap();

/** The cell behind a `useLocal` binding, if it is one. */
export function cellOf(binding) { return bindings.get(binding); }

/** Compiled hook calls push their site's key around the call, so keys compose through custom hooks. */
export function hookIn(key) { render.hookPath.push(key); }
export function hookOut(value) { render.hookPath.pop(); return value; }

/**
 * The key of the hook call now running, claimed once per scope and render: the compiler's site
 * path, else (code the compiler did not see) its order among such calls in the scope.
 */
export function hookKey(what) {
  if (!render.active || render.scope === null) throw Error(`VIEW_SCOPE: ${what} outside render`);
  const { candidate, scope, hookPath } = render;
  let key;
  if (hookPath.length) key = hookPath.join('/');
  else {
    const counts = candidate.hookOrder ??= new Map();
    const order = counts.get(scope) ?? 0;
    counts.set(scope, order + 1);
    key = `~${order}`;
  }
  const site = `${scope}\u0000${key}`;
  if (candidate.hookSites.has(site))
    throw Error(`VIEW_HOOK: ${what} at ${JSON.stringify(key)} ran twice in one render of ${scope}; call a function that holds hooks once, or make it a component`);
  candidate.hookSites.add(site);
  return key;
}

/** One cell per `kind` and key in the scope now rendering; a plain local has no kind. */
export function local(key, initial, kind = '') {
  if (!render.active || render.scope === null || typeof key !== 'string' || !key || key.length > 1024)
    throw Error('VIEW_SCOPE: invalid local state');
  const { candidate, scope } = render;
  const id = JSON.stringify(kind ? [scope, kind, key] : [scope, key]);
  const cell = candidate.locals.get(id) ?? render.lookupLocals?.get(id) ?? page.locals.get(id) ?? page.pending.get(id) ?? { value: immutable(initial, 0, true) };
  candidate.locals.set(id, cell);
  for (const collector of render.collectors) collector.set(id, cell);
  // One binding per cell, so a closure that captured it stays equal across renders.
  if (cell.binding) return cell.binding;
  const where = `${JSON.stringify(key)} in ${scope}`;
  const binding = cell.binding = Object.freeze({
    get value() {
      if (render.active) noteRead(cell);
      return page.updates.has(cell) ? page.updates.get(cell) : cell.value;
    },
    set(value) {
      outsideRender('state mutation');
      // A cell of the prepared candidate takes the value when that candidate commits; an unmounted
      // cell has no reader, so a late result lands nowhere.
      if (page.locals.get(id) !== cell && render.candidate?.locals.get(id) !== cell) return;
      if (typeof value === 'function') value = value(page.updates.has(cell) ? page.updates.get(cell) : cell.value);
      page.updates.set(cell, immutable(value, 0, true));
      cell.echo = undefined;
      // A value from elsewhere: the editor starts a new history, not an undo step.
      if (cell.selection?.length === 4) cell.selection = cell.selection.slice(0, 3);
    },
    focus() {
      outsideRender('focus');
      if (page.locals.get(id) !== cell) throw Error(`VIEW_LOCAL: ${where} is no longer mounted`);
      // The bound editor sends the bumped request; re-rendering with the current value carries it.
      cell.focus = (cell.focus ?? 0) + 1;
      page.updates.set(cell, page.updates.has(cell) ? page.updates.get(cell) : cell.value);
    },
    showPicker() {
      outsideRender('showPicker');
      if (page.locals.get(id) !== cell) throw Error(`VIEW_LOCAL: ${where} is no longer mounted`);
      cell.picker = (cell.picker ?? 0) + 1;
      page.updates.set(cell, page.updates.has(cell) ? page.updates.get(cell) : cell.value);
    },
    setSelection(start, end) {
      outsideRender('setSelection');
      const value = editorValue(id, cell, where, 'setSelection');
      selectionRange(value, start, end, 'setSelection');
      // After a replaceRange in the same handler, still part of its undo step.
      const pageEdit = cell.selection?.length === 4 && page.updates.has(cell);
      cell.selection = [(cell.selection?.[0] ?? 0) + 1, start, end, ...(pageEdit ? [1] : [])];
      page.updates.set(cell, value);
    },
    replaceRange(start, end, text) {
      outsideRender('replaceRange');
      const value = editorValue(id, cell, where, 'replaceRange');
      selectionRange(value, start, end, 'replaceRange');
      if (typeof text !== 'string') throw Error('VIEW_LOCAL: replaceRange takes (start, end, text) with text a string');
      const at = start + text.length;
      // One undo step on the focused editor, unless a set() in this handler already changed the value.
      const pending = page.updates.has(cell) ? page.updates.get(cell) : cell.value;
      const pageEdit = pending === cell.value || pending === cell.echo || cell.selection?.length === 4;
      cell.selection = [(cell.selection?.[0] ?? 0) + 1, at, at, ...(pageEdit ? [1] : [])];
      page.updates.set(cell, immutable(value.slice(0, start) + text + value.slice(end), 0, true));
    },
  });
  bindings.set(binding, { key: id, cell });
  return binding;
}

/** A bound editor's change: the editor already shows it, so a replaceRange after it stays a page edit. */
export function editorEcho(binding, value) {
  binding.set(value);
  const entry = bindings.get(binding);
  if (entry && typeof value === 'string') entry.cell.echo = value;
}

// A text cell's latest value, for the selection calls on the editor bound to it.
function editorValue(id, cell, where, call) {
  if (page.locals.get(id) !== cell) throw Error(`VIEW_LOCAL: ${where} is no longer mounted`);
  const value = page.updates.has(cell) ? page.updates.get(cell) : cell.value;
  if (typeof value !== 'string') throw Error(`VIEW_LOCAL: ${call} belongs to a text cell bound to an editor`);
  return value;
}

// UTF-16 offsets that keep a surrogate pair whole, as the editor's own selection does.
function selectionRange(value, start, end, call) {
  const splits = at => at > 0 && at < value.length && /[\uD800-\uDBFF]/.test(value[at - 1]) && /[\uDC00-\uDFFF]/.test(value[at]);
  if (!Number.isInteger(start) || !Number.isInteger(end) || start < 0 || start > end || end > value.length || splits(start) || splits(end))
    throw Error(`VIEW_LOCAL: ${call} takes UTF-16 offsets 0 <= start <= end <= ${value.length} that split no character; got ${start}, ${end}`);
}

/** React's `{ current }`: one per component instance, kept across renders; setting it never renders. */
export function useRef(initial) {
  if (arguments.length !== 1) throw Error('VIEW_LOCAL: useRef takes (initial)');
  const { cell } = bindings.get(local(hookKey('useRef'), null));
  // A hot swap brings the value over as data.
  return cell.ref ??= Object.seal({ current: cell.imported ? JSON.parse(JSON.stringify(cell.value)) : initial });
}

/** A cell of JSON state keyed by its call site. */
export function useLocal(initial) {
  if (arguments.length !== 1) throw Error('VIEW_LOCAL: useLocal takes (initial)');
  return local(hookKey('useLocal'), initial);
}
// Two 32-bit FNV-1a passes with different seeds: an id collision would fail the page with VIEW_ID.
function hashId(text) {
  let a = 0x811c9dc5, b = 0x9747b28c;
  for (let i = 0; i < text.length; i++) {
    const c = text.charCodeAt(i);
    a = Math.imul(a ^ c, 0x01000193) >>> 0;
    b = Math.imul(b ^ c, 0x01000193) >>> 0;
  }
  return a.toString(36) + b.toString(36);
}

/** An id unique to the call site's component instance. */
export function useId() {
  const text = `${render.scope}\u0000${hookKey('useId')}`;
  let id = ids.get(text);
  if (id === undefined) {
    // Scope paths run long in a deep page, and every render asks again for the same ids.
    if (ids.size >= 4096) ids.delete(ids.keys().next().value);
    ids.set(text, id = `lx-${hashId(text)}`);
  }
  return id;
}

/** A page-unique name for a hook's native object, from its scope and key. */
export const siteName = key => `lx-${hashId(`${render.scope}\u0000${key}`)}`;
const ids = new Map();

export function hasLocalUpdates() { return page.updates.size > 0 || page.invalidated === true; }

export function useView() {
  if (!render.active) throw Error('VIEW_SCOPE: useView outside render');
  return viewTracked(authorView(render.view));
}

// What a page and `useView()` see: Logic's `data` and `actions`. The environment is `useEnv()`'s.
const authorViews = new WeakMap();
export function authorView(view) {
  if (!view || typeof view !== 'object') return view;
  let author = authorViews.get(view);
  if (!author) authorViews.set(view, author = Object.freeze({ data: view.data, actions: view.actions, channels: view.channels }));
  return author;
}

// Any read of the View (`data`, `actions`, its keys) is a read of the whole View: its subtree
// re-runs on every render.
const trackedViews = new WeakMap();
function viewTracked(view) {
  let proxy = trackedViews.get(view);
  if (proxy) return proxy;
  const whole = () => { render.readsView = true; noteView(); };
  proxy = new Proxy(view, {
    get(target, key, receiver) { whole(); return Reflect.get(target, key, receiver); },
    has(target, key) { whole(); return Reflect.has(target, key); },
    ownKeys(target) { whole(); return Reflect.ownKeys(target); },
    getOwnPropertyDescriptor(target, key) { whole(); return Reflect.getOwnPropertyDescriptor(target, key); },
    set() { throw TypeError('VIEW_SCOPE: the View is read-only'); },
    defineProperty() { throw TypeError('VIEW_SCOPE: the View is read-only'); },
    deleteProperty() { throw TypeError('VIEW_SCOPE: the View is read-only'); },
  });
  trackedViews.set(view, proxy);
  return proxy;
}

/** The environment alone: a component re-runs only when a field it read changes. */
export function useEnv() {
  if (!render.active) throw Error('VIEW_SCOPE: useEnv outside render');
  return fieldTracked(scopedEnv()?.env ?? render.view.env);
}

const tracked = new WeakMap();
// Each field read names itself; listing the keys (a spread, `Object.keys`) reads them all.
function fieldTracked(env) {
  if (!env || typeof env !== 'object') return env;
  let proxy = tracked.get(env);
  if (!proxy) tracked.set(env, proxy = new Proxy(env, {
    get(target, key, receiver) {
      if (typeof key === 'string' && !comparing) noteEnv(key);
      return Reflect.get(target, key, receiver);
    },
    has(target, key) {
      if (typeof key === 'string' && !comparing) noteEnv(key);
      return Reflect.has(target, key);
    },
    ownKeys(target) {
      if (!comparing) noteEnv('*');
      return Reflect.ownKeys(target);
    },
  }));
  return proxy;
}

// The environment under the nearest SizeClassScope, or undefined when no scope changes it.
function scopedEnv() {
  const scoped = scopedSizeClass();
  const raw = envOf(render.view);
  if (!scoped || !raw || raw.sizeClass === scoped) return undefined;
  const base = Object.freeze({ ...raw, sizeClass: scoped });
  const env = rawEnvs.has(render.view) ? new Proxy(base, {
    get(target, key, receiver) {
      if (!comparing) markRead(key, true);
      return Reflect.get(target, key, receiver);
    },
    has(target, key) {
      if (!comparing) markRead(key, true);
      return Reflect.has(target, key);
    },
    ownKeys(target) {
      if (!comparing) { hostContextRead = true; appearanceRead = true; viewportRead = true; capsuleRead = true; }
      return Reflect.ownKeys(target);
    },
  }) : base;
  return { env, base };
}

// Before the catalog arrives a page renders with no actions; resources wait for it.
function pageAction(action, code, modes) {
  if (action === undefined && !Object.keys(render.view.actions).length) return undefined;
  const info = typeof action === 'function' ? actionInfo(action) : undefined;
  if (!info || !modes.includes(info.mode) || info.name.includes('.'))
    throw Error(`${code}: expected ${modes.length > 1 ? 'an' : 'a unary'} action from view.actions`);
  return { action, name: info.name, stream: info.mode === 'stream' };
}

// Options are a plain object of known keys, so a misspelt one is an error, not a no-op.
function options(value, keys, code, shape) {
  if (value === undefined) return {};
  if (!value || typeof value !== 'object' || Array.isArray(value) || Object.keys(value).some(key => !keys.includes(key)))
    throw Error(`${code}: expected ${shape}`);
  if (value.enabled !== undefined && typeof value.enabled !== 'boolean') throw Error(`${code}: enabled is a boolean`);
  if (value.onData !== undefined && typeof value.onData !== 'function') throw Error(`${code}: onData is a function`);
  return value;
}

function own(key, initial, kind, create, definition) {
  const binding = local(key, initial, kind);
  const { key: id, cell } = bindings.get(binding);
  // Resources settle asynchronously; once their cell unmounts the update has no reader.
  const state = { get value() { return binding.value; }, set(value) {
    if (page.locals.get(id) === cell || render.candidate?.locals.get(id) === cell) binding.set(value);
  } };
  const resource = page.resources.get(cell) ?? create(state);
  render.candidate.resources.set(cell, { resource, definition });
  return resource;
}

const guard = (what, fn) => (...args) => { outsideRender(what); return fn(...args); };
const inFlight = status => status === 'pending' || status === 'streaming' || status === 'connecting';

// A resource's fields read live from its state; `value` is left out while `onData` takes the items.
// One object per resource and shape, so a closure or memo prop that holds it stays equal across renders.
const views = new WeakMap();
function view(resource, fields, methods) {
  let shapes = views.get(resource);
  if (!shapes) views.set(resource, shapes = new Map());
  const shape = fields.join();
  if (!shapes.has(shape)) shapes.set(shape, build(resource, fields, methods()));
  return shapes.get(shape);
}
function build(resource, fields, methods) {
  const out = {};
  for (const field of fields) Object.defineProperty(out, field, { enumerable: true, get: () => resource.state[field] });
  Object.defineProperty(out, 'pending', { enumerable: true, get: () => inFlight(resource.state.status) });
  return Object.freeze(Object.assign(out, methods));
}

/** Loads a Logic action after commit, and again when `params` (as JSON) change; a stream's `value` is its latest item. */
export function useRead(action, settings) {
  const key = hookKey('useRead');
  if (arguments.length > 2) throw Error('VIEW_READ: useRead takes (action, { params, enabled })');
  const { params, enabled = true } = options(settings, ['params', 'enabled'], 'VIEW_READ', '{ params?, enabled? }');
  const target = pageAction(action, 'VIEW_READ', ['call', 'stream']);
  const payload = params === undefined ? undefined : immutable(params);
  const resource = own(key, { status: 'idle', stale: false, value: null, result: null, error: null }, 'read', state => readResource(state, report),
    { action: target?.action, stream: target?.stream, paused: !enabled, params: payload, key: JSON.stringify(payload) });
  return view(resource, target?.stream ? ['status', 'stale', 'value', 'result', 'error'] : ['status', 'stale', 'value', 'error'],
    () => ({ reload: guard('read reload', resource.reload) }));
}

/** One action run from handlers, with `cancel`; a stream adds `onData`. */
export function useAction(action, settings) {
  const key = hookKey('useAction');
  if (arguments.length > 2) throw Error('VIEW_ACTION: useAction takes (action, { onData })');
  const target = pageAction(action, 'VIEW_ACTION', ['call', 'stream']);
  const { onData } = options(settings, target?.stream === false ? [] : ['onData'], 'VIEW_ACTION', target?.stream === false ? 'no options for a unary action' : '{ onData? }');
  const resource = own(key, { status: 'idle', value: null, result: null, error: null }, 'action', state => actionResource(state, report), { action: target?.action, stream: target?.stream, onData });
  const methods = () => ({ run: guard('action run', resource.run), cancel: guard('action cancel', resource.cancel) });
  if (!target?.stream) return view(resource, ['status', 'value', 'error'], methods);
  return view(resource, onData ? ['status', 'result', 'error'] : ['status', 'value', 'result', 'error'], methods);
}

/** A two-way channel to a Logic action, open while mounted; reopens when `params` change. */
export function useChannel(action, settings) {
  const key = hookKey('useChannel');
  if (arguments.length > 2) throw Error('VIEW_CHANNEL: useChannel takes (action, { params, onData })');
  const { params: given, onData } = options(settings, ['params', 'onData'], 'VIEW_CHANNEL', '{ params?, onData? }');
  const target = pageAction(action, 'VIEW_CHANNEL', ['call']);
  const params = given === undefined ? undefined : immutable(given);
  const resource = own(key, { status: 'closed', value: null, error: null }, 'channel',
    state => channelResource(state, report),
    { topic: target?.name, params, key: JSON.stringify(params), onData, channels: render.view.channels });
  return view(resource, onData ? ['status', 'error'] : ['status', 'value', 'error'], () => ({
    connect: guard('channel resource mutation', resource.connect),
    close: guard('channel resource mutation', resource.close),
    send: guard('channel resource mutation', resource.send),
  }));
}

/** While `enabled`, Back and Home ask the page before it leaves. */
export function useConfirmLeave(settings) {
  const key = hookKey('useConfirmLeave');
  const { enabled = true } = options(settings, ['enabled'], 'VIEW_LEAVE', '{ enabled? }');
  const resource = own(key, { leaving: null, requests: 0, error: null }, 'leave', leaveGuards.resource, { enabled });
  if (views.has(resource)) return views.get(resource);
  const out = Object.freeze({
    get leaving() { return resource.state.leaving; },
    get requests() { return resource.state.requests; },
    get error() { return resource.state.error; },
    answer: guard('leave mutation', resource.answer), request: guard('leave mutation', resource.request),
  });
  views.set(resource, out);
  return out;
}

/** LIFO back-navigation handler (intercepts Back only, never Home). */
export function useBackHandler(onBack, settings) {
  const key = hookKey('useBackHandler');
  if (typeof onBack !== 'function') throw Error('VIEW_BACK: useBackHandler takes (onBack, { enabled })');
  const { enabled = true } = options(settings, ['enabled'], 'VIEW_BACK', '{ enabled? }');
  own(key, null, 'back', leaveGuards.backHandler, { enabled, onBack });
}

// The host pushes these when the lxapp's surface changes; it repaints only pages whose View read one.
const hostContextKeys = new Set(['sizeClass', 'canDock']);
let hostContextRead = false;
// Whether page code ever read the appearance; kept across renders, since a recalled component does not read again.
const appearanceKeys = new Set(['appearance', 'highContrast']);
let appearanceRead = false;
let viewportRead = false;
let capsuleRead = false;
export function noteViewportRead() { viewportRead = true; }
// The host-facing read flags for one environment key; a SizeClassScope's own `sizeClass` is not the host's.
function markRead(key, scoped = false) {
  if (hostContextKeys.has(key) && !(scoped && key === 'sizeClass')) hostContextRead = true;
  if (appearanceKeys.has(key)) appearanceRead = true;
  if (key === 'viewport') viewportRead = true;
  if (key === 'capsule') capsuleRead = true;
}
// Memo comparing a View or an environment passed as a prop is the runtime looking, not the page reading.
let comparing = 0;
export function withoutReads(compare) {
  comparing++;
  try { return compare(); } finally { comparing--; }
}
const rawEnvs = new WeakMap();
// The data the last view froze: a new one shares its unchanged parts.
let lastData;
// The native replica revision `lastData` matches; null until a whole tree arrives.
let lastRevision = null;

/** Brings `lastData` from revision `from` to `revision` by replaying the replica's ops; false when
 *  this isolate is not at `from`, and the host then sends the whole tree. */
export function syncData(from, revision, ops) {
  if (lastData === undefined || lastRevision !== from) return false;
  try {
    lastData = applyPatch(lastData, ops);
  } catch {
    lastRevision = null;
    return false;
  }
  lastRevision = revision;
  return true;
}

/** Adds logical `inlineStart` / `inlineEnd` fields to an edges object based on direction. */
export function withLogicalEdges(edges, rtl) {
  if (!edges || typeof edges !== 'object') return edges;
  const inlineStart = rtl ? edges.right : edges.left;
  const inlineEnd = rtl ? edges.left : edges.right;
  if (edges.inlineStart === inlineStart && edges.inlineEnd === inlineEnd) return edges;
  return Object.freeze({
    ...edges,
    inlineStart,
    inlineEnd,
  });
}

/** Normalizes `insets`, `safeArea`, and `hinge` on an environment snapshot. */
export function normalizeEnv(env) {
  if (!env || typeof env !== 'object') return env;
  const rtl = env.direction === 'rtl';
  const insets = env.insets ? withLogicalEdges(env.insets, rtl) : undefined;
  const safeArea = env.safeArea ? withLogicalEdges(env.safeArea, rtl) : undefined;
  if (insets === env.insets && safeArea === env.safeArea && env.hinge !== undefined) return env;
  return {
    ...env,
    ...(insets ? { insets } : {}),
    ...(safeArea ? { safeArea } : {}),
    ...(env.hinge === undefined ? { hinge: null } : {}),
  };
}

/** Ensures raw `{ env }` test inputs carry normalized logical edges and `hinge: null`. */
export function ensureNormalizedView(view) {
  if (!view || typeof view !== 'object' || rawEnvs.has(view) || !view.env || typeof view.env !== 'object') return view;
  const env = normalizeEnv(view.env);
  return env === view.env ? view : { ...view, env };
}

/** `data` undefined: the isolate's own copy, already synced by `syncData`. */
export function createView(data, env, revision) {
  const { actions, channels } = currentActions();
  hostContextRead = false;
  // A host that does not report the capsule shows none.
  const withCapsule = env && typeof env === 'object' && !Object.hasOwn(env, 'capsule') ? { ...env, capsule: null } : env;
  const frozen = immutable(normalizeEnv(withCapsule));
  const watched = frozen && typeof frozen === 'object' ? new Proxy(frozen, {
    get(target, key, receiver) {
      if (!comparing) markRead(key);
      return Reflect.get(target, key, receiver);
    },
    has(target, key) {
      if (!comparing) markRead(key);
      return Reflect.has(target, key);
    },
    ownKeys(target) {
      if (!comparing) { hostContextRead = true; appearanceRead = true; viewportRead = true; capsuleRead = true; }
      return Reflect.ownKeys(target);
    },
  }) : frozen;
  const view = Object.freeze({ data: data === undefined ? lastData : shared(data, lastData), env: watched, actions, channels });
  if (data !== undefined) lastRevision = typeof revision === 'number' ? revision : null;
  lastData = view.data;
  rawEnvs.set(view, frozen);
  return view;
}

/** The environment without read tracking, for the runtime's own lowering. */
export const envOf = view => (view && rawEnvs.get(view)) ?? view?.env;
/** What of the environment the page depends on, for the host: 1 host context, 2 the appearance, 4/8 the clock (second/minute), 16 viewport, 64 capsule. */
export const envReads = () => ((hostContextRead || classesReadSizeClass()) ? 1 : 0)
  | (appearanceRead || classesReadTheme() ? 2 : 0)
  | (clockStep() === 1000 ? 4 : clockStep() ? 8 : 0)
  | ((viewportRead || classesReadViewport()) ? 16 : 0)
  | (capsuleRead ? 64 : 0);
export function resetEnvReads() { appearanceRead = false; viewportRead = false; capsuleRead = false; }

import { applyPatch, immutable, shared } from './data.js';
import { render, page, outsideRender } from './state.js';
import { actionInfo, callParams, currentActions, leaveGuards, report } from './actions.js';
import { actionResource, readResource } from './resources.js';
import { sensorDefinition, sensorResource } from './sensors.js';
import { channelResource } from './channel-resource.js';
import { noteRead, noteView, noteContext, noteEnv } from './memo.js';
import { classesReadTheme, classesReadSizeClass, classesReadViewport } from '../style/classes.js';
import { createContext, lookup } from './context.js';
import { clockStep } from './clock.js';
import { h } from './nodes.js';
import { freshScope } from './hot-swap.js';

const SIZE_CLASS_CONTEXT_ID = '@lingxia/view:SizeClassScope';
const SizeClassContext = createContext(null);
Object.defineProperty(SizeClassContext, '__lxid', { value: SIZE_CLASS_CONTEXT_ID });

/** Overrides `env.sizeClass` and `regular:` class matching for its subtree; `"page"` ends any outer scope. */
export function SizeClassScope({ value, children }) {
  if (value !== 'compact' && value !== 'regular' && value !== 'page')
    throw Error('VIEW_PROP: SizeClassScope value must be "compact", "regular" or "page"');
  // A null entry masks the outer scopes, as a <dialog>'s layer does.
  return h(SizeClassContext.Provider, { value: value === 'page' ? null : value }, children);
}

/** Active `SizeClassScope` value in the current render context chain, or undefined. */
export function scopedSizeClass(contexts = render.contexts, track = true) {
  const entry = lookup(contexts, SIZE_CLASS_CONTEXT_ID);
  if (!entry) return undefined;
  if (track) noteContext(SIZE_CLASS_CONTEXT_ID, SizeClassContext, entry.value);
  return entry.value;
}

/** The chain without its SizeClassScope, for a subtree laid out against the page: a <dialog>'s top layer. */
export function pageSized(contexts) {
  return lookup(contexts, SIZE_CLASS_CONTEXT_ID) ? { id: SIZE_CLASS_CONTEXT_ID, value: null, next: contexts } : contexts;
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
  // A scope a hot swap remounts takes none of the cells it had.
  const kept = page.swap !== null && freshScope(scope) ? undefined : render.lookupLocals?.get(id) ?? page.locals.get(id) ?? page.pending.get(id);
  const cell = candidate.locals.get(id) ?? kept ?? newCell(initial);
  candidate.locals.set(id, cell);
  for (const collector of render.collectors) collector.set(id, cell);
  // One binding per cell, so a closure that captured it stays equal across renders.
  if (cell.binding) return cell.binding;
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
      // A value from elsewhere: an editor's replaceRange before it in this handler is no longer one undo step.
      cell.writes = (cell.writes ?? 0) + 1;
    },
  });
  bindings.set(binding, { key: id, cell });
  return binding;
}

function newCell(initial) {
  const cell = { value: immutable(initial, 0, true) };
  if (render.sig !== undefined) cell.sig = render.sig;
  return cell;
}

/** A bound editor's change: the editor already shows it, so a replaceRange after it stays a page edit. */
export function editorEcho(binding, value) {
  binding.set(value);
  const entry = bindings.get(binding);
  if (entry && typeof value === 'string') entry.cell.echo = value;
}

const boundEditors = new WeakMap();

/** The `onChange` of an editor bound to `binding`: the cell takes the text, then the page hears it. */
export function editorChange(binding, heard) {
  const change = (value, event) => { editorEcho(binding, value); return heard?.(value, event); };
  boundEditors.set(change, binding);
  return change;
}

/**
 * The text `onChange` left in the cell of a bound editor that reported `value`, when it set another;
 * undefined otherwise. A `replaceRange` is not one: it goes to the editor as an edit of its own.
 */
export function editorLeft(change, value) {
  const binding = boundEditors.get(change);
  if (!binding) return undefined;
  const { cell } = bindings.get(binding);
  const left = page.updates.has(cell) ? page.updates.get(cell) : cell.value;
  return cell.echo === undefined && left !== value && typeof left === 'string' ? left : undefined;
}

/**
 * The text an editor's `bind` or `defaultValue` cell holds now, and whether it is still the editor's
 * own: unchanged in this handler, or the editor's echo. `writes` counts the cell's `set()`s.
 */
export function editorText(binding) {
  const { cell } = bindings.get(binding);
  const value = page.updates.has(cell) ? page.updates.get(cell) : cell.value;
  return { value, own: value === cell.value || value === cell.echo, writes: cell.writes ?? 0 };
}

/** An editor's `replaceRange` writing its cell: unlike `set()`, it stays the editor's undo step. */
export function editorWrite(binding, value) {
  const { cell } = bindings.get(binding);
  page.updates.set(cell, immutable(value, 0, true));
}

/** React's `{ current }`: one per component instance, kept across renders; setting it never renders. */
export function useRef(initial) {
  if (arguments.length !== 1) throw Error('VIEW_LOCAL: useRef takes (initial)');
  const { cell } = bindings.get(local(hookKey('useRef'), null));
  return cell.ref ??= Object.seal({ current: initial });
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
  if (!author) authorViews.set(view, author = Object.freeze({ data: view.data, actions: view.actions }));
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

const resourceCells = new WeakMap();
function own(key, initial, kind, create, definition) {
  const binding = local(key, initial, kind);
  const { key: id, cell } = bindings.get(binding);
  // Resources settle asynchronously; once their cell unmounts the update has no reader.
  const state = { get value() { return binding.value; }, set(value) {
    if (page.locals.get(id) === cell || render.candidate?.locals.get(id) === cell) binding.set(value);
  } };
  const resource = page.resources.get(cell) ?? create(state);
  resourceCells.set(resource, cell);
  render.candidate.resources.set(cell, { resource, definition });
  return resource;
}

function readResourceState(resource) {
  if (render.active && !comparing) {
    const cell = resourceCells.get(resource);
    if (cell) noteRead(cell);
  }
  return resource.state;
}

function markResourceDirty(resource) {
  const cell = resourceCells.get(resource);
  if (cell && render.candidate) (render.candidate.dirty ??= new Set()).add(cell);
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
  for (const field of fields) Object.defineProperty(out, field, { enumerable: true, get: () => readResourceState(resource)[field] });
  Object.defineProperty(out, 'pending', { enumerable: true, get: () => inFlight(readResourceState(resource).status) });
  return Object.freeze(Object.defineProperties(out, Object.getOwnPropertyDescriptors(methods)));
}

/** Loads a Logic action after commit, and again when `params` (as JSON) change; a stream's `value` is its latest item. */
export function useRead(action, settings) {
  const key = hookKey('useRead');
  if (arguments.length > 2) throw Error('VIEW_READ: useRead takes (action, { params, enabled })');
  const { params, enabled = true } = options(settings, ['params', 'enabled'], 'VIEW_READ', '{ params?, enabled? }');
  const target = pageAction(action, 'VIEW_READ', ['call', 'stream']);
  const payload = callParams(params, 'read', target?.name ?? 'useRead');
  const definition = { action: target?.action, stream: target?.stream, paused: !enabled, params: payload, key: JSON.stringify(payload) };
  const resource = own(key, { status: 'idle', stale: false, value: null, result: null, error: null }, 'read', state => readResource(state, report), definition);
  if (resource.render(definition)) markResourceDirty(resource);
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
  const params = callParams(given, 'channel', target?.name ?? 'useChannel');
  const resource = own(key, { status: 'closed', value: null, error: null }, 'channel',
    state => channelResource(state, report),
    { topic: target?.name, params, key: JSON.stringify(params), onData, channels: render.view.channels });
  if (resource.render({ topic: target?.name, key: JSON.stringify(params) })) markResourceDirty(resource);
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
  const resource = own(key, { leaving: null, error: null }, 'leave', leaveGuards.resource, { enabled });
  if (views.has(resource)) return views.get(resource);
  const out = Object.freeze({
    get leaving() { return readResourceState(resource).leaving; },
    get error() { return readResourceState(resource).error; },
    leave: guard('leave mutation', resource.leave), stay: guard('leave mutation', resource.stay),
    request: guard('leave mutation', resource.request),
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

// The host pushes these when the lxapp's surface changes; it repaints only pages whose View read one, kept across renders as the appearance is.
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

const SUNDAY_REGIONS = new Set(['AG', 'AS', 'BR', 'BS', 'BT', 'BW', 'BZ', 'CA', 'CO', 'DM', 'DO', 'ET', 'GT', 'GU', 'HK', 'HN', 'ID', 'IL', 'IN', 'JM', 'JP', 'KE', 'KH', 'KR', 'LA', 'MH', 'MM', 'MO', 'MT', 'MX', 'MZ', 'NI', 'NP', 'PA', 'PE', 'PH', 'PK', 'PR', 'PT', 'PY', 'SA', 'SG', 'SV', 'TH', 'TT', 'TW', 'UM', 'US', 'VE', 'VI', 'WS', 'YE', 'ZA', 'ZW']);
const SATURDAY_REGIONS = new Set(['AE', 'AF', 'BH', 'DJ', 'DZ', 'EG', 'IQ', 'IR', 'JO', 'KW', 'LY', 'OM', 'QA', 'SD', 'SY']);
const TWELVE_HOUR_REGIONS = new Set(['AE', 'AU', 'BD', 'BH', 'CA', 'CO', 'DO', 'EG', 'GT', 'HK', 'HN', 'IN', 'IQ', 'JO', 'KR', 'KW', 'MX', 'MY', 'NI', 'NZ', 'OM', 'PA', 'PH', 'PK', 'PR', 'QA', 'SA', 'SV', 'TW', 'US', 'VE']);

function localeRegion(locale) {
  const parts = typeof locale === 'string' ? locale.split(/[-_]/) : [];
  const language = (parts[0] ?? '').toLowerCase();
  let script;
  for (let i = 1; i < parts.length; i++) {
    const part = parts[i];
    if (/^[A-Za-z]{2}$/.test(part)) return part.toUpperCase();
    if (part.length === 4) script = part.toLowerCase();
  }
  if (language === 'zh') return script === 'hant' ? 'TW' : 'CN';
  if (language === 'ja') return 'JP';
  if (language === 'ko') return 'KR';
  if (language === 'he' || language === 'iw') return 'IL';
  if (language === 'ar') return 'EG';
  if (language === 'hi') return 'IN';
  if (language === 'pt') return 'BR';
  if (language === 'en' || language === '') return 'US';
  return '';
}

const localeDefaultsCache = new Map();
function localeDefaults(locale) {
  const key = typeof locale === 'string' ? locale : '';
  let entry = localeDefaultsCache.get(key);
  if (entry === undefined) {
    const region = localeRegion(key);
    entry = {
      hourCycle: TWELVE_HOUR_REGIONS.has(region) ? 'h12' : 'h23',
      firstWeekday: SUNDAY_REGIONS.has(region) ? 7 : SATURDAY_REGIONS.has(region) ? 6 : 1,
    };
    if (localeDefaultsCache.size >= 32) localeDefaultsCache.delete(localeDefaultsCache.keys().next().value);
    localeDefaultsCache.set(key, entry);
  }
  return entry;
}

const normalizedEnvs = new WeakSet();

/** Normalizes logical edges and fills contract defaults for optional environment fields. */
export function normalizeEnv(env) {
  if (!env || typeof env !== 'object' || normalizedEnvs.has(env)) return env;
  const rtl = env.direction === 'rtl';
  const insets = env.insets ? withLogicalEdges(env.insets, rtl) : undefined;
  const safeArea = env.safeArea ? withLogicalEdges(env.safeArea, rtl) : insets;
  const hinge = env.hinge ?? null;
  const capsule = env.capsule ?? null;
  const reducedMotion = env.reducedMotion ?? (env.motionScale === 0 ? true : false);
  const highContrast = env.highContrast ?? false;
  const motionScale = env.motionScale ?? 1;
  const timeZone = env.timeZone ?? 'UTC';
  let hourCycle = env.hourCycle;
  let firstWeekday = env.firstWeekday;
  if (hourCycle === undefined || firstWeekday === undefined) {
    const defaults = localeDefaults(env.language);
    hourCycle ??= defaults.hourCycle;
    firstWeekday ??= defaults.firstWeekday;
  }
  const textScale = env.textScale ?? 1;
  const canDock = env.canDock ?? false;
  const sizeClass = env.sizeClass ?? (env.viewport && typeof env.viewport.width === 'number'
    ? (env.viewport.width < 600 ? 'compact' : 'regular') : undefined);
  if (insets === env.insets && safeArea === env.safeArea && env.hinge === hinge && env.capsule === capsule &&
      env.reducedMotion === reducedMotion && env.highContrast === highContrast && env.motionScale === motionScale &&
      env.timeZone === timeZone && env.hourCycle === hourCycle && env.firstWeekday === firstWeekday &&
      env.textScale === textScale && env.canDock === canDock && env.sizeClass === sizeClass) {
    normalizedEnvs.add(env);
    return env;
  }
  const out = {
    ...env,
    hinge,
    capsule,
    reducedMotion,
    highContrast,
    motionScale,
    timeZone,
    hourCycle,
    firstWeekday,
    textScale,
    canDock,
  };
  if (insets !== undefined) out.insets = insets;
  if (safeArea !== undefined) out.safeArea = safeArea;
  if (sizeClass !== undefined) out.sizeClass = sizeClass;
  normalizedEnvs.add(out);
  return out;
}

/** Ensures raw `{ env }` test inputs carry normalized logical edges and contract defaults. */
export function ensureNormalizedView(view) {
  if (!view || typeof view !== 'object' || rawEnvs.has(view) || !view.env || typeof view.env !== 'object') return view;
  const env = normalizeEnv(view.env);
  return env === view.env ? view : { ...view, env };
}

/** `data` undefined: the isolate's own copy, already synced by `syncData`. */
export function createView(data, env, revision) {
  const { actions, channels } = currentActions();
  const frozen = immutable(normalizeEnv(env));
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
export function resetEnvReads() { hostContextRead = false; appearanceRead = false; viewportRead = false; capsuleRead = false; }

function useSensor(kind, name, options) {
  const definition = sensorDefinition(kind, name, options);
  const resource = own(hookKey(name), null, name, sensorResource, definition);
  if (resource.render(definition)) markResourceDirty(resource);
  return view(resource, definition.mode === 'frame' ? ['status', 'error'] : ['status', 'error', 'value'],
    () => definition.mode === 'frame' ? { get current() { return resource.current; } } : {});
}

export function useMotion(options = {}) { return useSensor('motion', 'useMotion', options); }
export function useCompass(options = {}) { return useSensor('compass', 'useCompass', options); }

// A component re-runs only when something it was built from changed: its props, its place, the
// cells it declared or read, or the environment fields it or its lowering read. Otherwise the
// subtree it resolved last time stands.
import { render, page } from './state.js';
import { now, spent } from './profile.js';
import { brand, currentArena } from './nodes.js';
import { envOf, withoutReads } from './hooks.js';
import { handlesIssued, skipHandle } from './elements.js';
import { sliceable } from './encode.js';
import { lookup } from './context.js';
import { noteClock } from './clock.js';
import { layerMark, layerSince, layerStill, replayLayer } from './toplayer.js';

// Comparing two prop sets stops after this many objects; past it they count as different.
const compareBudget = 256;

const stamps = new WeakMap();
// The parts of the view every resolution reads besides props and the environment: the catalog.
function viewStamp(view) {
  let stamp = stamps.get(view);
  if (!stamp) stamps.set(view, stamp = { actions: view?.actions, channels: view?.channels });
  return stamp;
}
const sameView = (a, b) => a.actions === b.actions && a.channels === b.channels;

// One environment field as JSON, `*` the whole environment; once per view and field.
const envValues = new WeakMap();
function envValue(view, key) {
  let values = envValues.get(view);
  if (!values) envValues.set(view, values = new Map());
  let value = values.get(key);
  if (value === undefined) {
    const env = envOf(view);
    values.set(key, value = JSON.stringify((key === '*' ? env : env?.[key]) ?? null));
  }
  return value;
}
function sameEnv(fields, view) {
  for (const [key, value] of fields) if (envValue(view, key) !== value) return false;
  return true;
}

function same(a, b, old, budget) {
  if (Object.is(a, b)) return true;
  if (typeof a !== 'object' || typeof b !== 'object' || a === null || b === null || --budget.left < 0) return false;
  const nodeA = brand in a, nodeB = brand in b;
  if (nodeA || nodeB) {
    if (!nodeA || !nodeB) return false;
    const x = currentArena()[a[brand][1]], y = old[b[brand][1]];
    return Boolean(x && y) && x[0] === y[0] && sameFields(x[1], y[1], old, budget) && same(x[2], y[2], old, budget);
  }
  if (Array.isArray(a)) {
    if (!Array.isArray(b) || a.length !== b.length) return false;
    for (let i = 0; i < a.length; i++) if (!same(a[i], b[i], old, budget)) return false;
    return true;
  }
  if (Object.getPrototypeOf(a) !== Object.prototype || Object.getPrototypeOf(b) !== Object.prototype) return false;
  return sameFields(a, b, old, budget);
}

function sameFields(a, b, old, budget) {
  let count = 0;
  for (const key in a) {
    count++;
    if (!Object.prototype.hasOwnProperty.call(b, key) || !same(a[key], b[key], old, budget)) return false;
  }
  for (const key in b) count--;
  return count === 0;
}

const contextKeys = ['tag', 'direction', 'inControl', 'inText', 'inLink', 'inLinkButton', 'inGrid'];
function sameContext(a, b, old) {
  for (let i = 0; i < contextKeys.length; i++) if (a[contextKeys[i]] !== b[contextKeys[i]]) return false;
  const budget = { left: compareBudget };
  return same(a.typography, b.typography, old, budget) && same(a.extra, b.extra, old, budget) && same(a.every, b.every, old, budget) &&
    same(a.sibling, b.sibling, old, budget) && same(a.popovers, b.popovers, old, budget);
}

// Context values the subtree read must equal what the current providers supply.
function sameContexts(reads, chain, old, budget) {
  for (const [id, read] of reads) {
    const entry = lookup(chain, id);
    if (!same(entry ? entry.value : read.context.defaultValue, read.value, old, budget)) return false;
  }
  return true;
}

// A list renders its rows later from the providers it captured, so every one of them counts.
function sameChain(a, b, old, budget) {
  for (; a || b; a = a.next, b = b.next) if (!a || !b || a.id !== b.id || !same(a.value, b.value, old, budget)) return false;
  return true;
}

/** Hands context reads to the enclosing frame when they resolve through the same provider there. */
function passContexts(reads, chain, outer) {
  for (const [id, read] of reads) if (!outer.contextReads.has(id) && lookup(chain, id) === lookup(outer.contexts, id)) outer.contextReads.set(id, read);
}


/** The subtree `scope` resolved last time, when nothing it was built from changed; else undefined. */
export function recall(scope, tag, props, children, parent) {
  const since = now();
  try { return recallTimed(scope, tag, props, children, parent); } finally { spent('recall', since); }
}

function recallTimed(scope, tag, props, children, parent) {
  const record = render.recall?.get(scope);
  if (!record || record.tag !== tag || tag.__lxVolatile || !sameView(record.view, viewStamp(render.view)) || !sameEnv(record.env, render.view)) return undefined;
  if (record.layer && !layerStill(record.layer)) return undefined;
  // An evicted row keeps its cells, but its old node may still carry a spent focus request.
  for (const [cell, ref] of record.refs) if (page.committed?.refs.get(cell) !== ref || render.candidate.refs.has(cell)) return undefined;
  const dirty = render.candidate?.dirty;
  for (const cell of record.reads) if (page.updates.has(cell) || dirty?.has(cell)) return undefined;
  for (const cell of record.cells.values()) if (page.updates.has(cell) || dirty?.has(cell)) return undefined;
  const budget = { left: compareBudget };
  if (!withoutReads(() => sameFields(props, record.props, record.arena, budget) && same(children, record.children, record.arena, budget) &&
      sameContext(parent, record.parent, record.arena) && sameContexts(record.contextReads, parent.contexts, record.arena, budget) &&
      (!record.lists || sameChain(parent.contexts, record.parent.contexts, record.arena, budget)))) return undefined;
  // Its closed popovers and triggers are in this render's layer, as running it would have put them.
  if (record.layer) replayLayer(record.layer);
  // A list's copy is what this render encodes and commits, so the next recall starts from it.
  const fresh = { ...record, props, children, parent, arena: currentArena(), result: record.lists ? reuseResult(record.result) : record.result };
  keep(fresh);
  for (const ref of record.refs.values()) noteRef(ref);
  const frame = render.frames[render.frames.length - 1];
  if (frame) {
    frame.nested.push(fresh);
    for (const cell of record.reads) frame.reads.add(cell);
    for (const key of record.env.keys()) frame.env.add(key);
    addFields(frame.fields, record.fields);
    passContexts(record.contextReads, parent.contexts, frame);
  }
  // The hook that owns a field it read may have run again and cleared its reads.
  for (const [target, fields] of record.fields) for (const field of fields) target.add(field);
  for (const cell of record.reads) noteClock(cell);
  for (const [key, cell] of record.cells) {
    render.candidate.locals.set(key, cell);
    for (const collector of render.collectors) collector.set(key, cell);
  }
  // Enclosing rows and components see the callbacks and lists this subtree holds.
  if (record.handles) skipHandle();
  if (record.lists) render.lists++;
  return fresh.result;
}

const reuseResult = result => result.fragment ? { fragment: result.fragment.map(entry => entry.node ? { ...entry, node: reuse(entry.node) } : entry) } : reuse(result);

// Encoding writes list state into the node, so a reused list gets its own copy, keeping only the
// rows that read nothing but their item.
function reuse(node) {
  let children = node.children;
  for (let i = 0; i < children.length; i++) {
    const child = reuse(node.children[i]);
    if (child === node.children[i]) continue;
    if (children === node.children) children = children.slice();
    children[i] = child;
  }
  if (!node.list) return children === node.children ? node : { ...node, children };
  // A window pass encodes a copy of the tree, so the rows it built are in the committed list, not this node's.
  const list = page.committed?.lists.get(node.identity) ?? node.list;
  const { pure } = list, cache = new Map();
  for (const [i, row] of list.cache) if (pure.has(i)) cache.set(i, row);
  return { ...node, children, list: { ...list, states: new Map(list.states), cache, pure: new Set(cache.keys()),
    reusable: null, request: undefined, anchorChanged: false, anchorCache: null } };
}

function keep(record) {
  render.candidate.memo.set(record.scope, record);
  for (const [key, entry] of record.closures) render.candidate.closures?.set(key, entry);
  // A recalled subtree did not run again: its canvases stay as it resolved them.
  for (const [cell, entry] of record.canvases) render.candidate.canvases.set(cell, entry);
  for (const [identity, view] of record.webViews) render.candidate.webViews.set(identity, view);
  for (const nested of record.nested) keep(nested);
}

/** Starts tracking what the component at `scope` builds from. */
export function enter(scope, contexts) {
  const frame = { scope, contexts, contextReads: new Map(), cells: new Map(), reads: new Set(), env: new Set(), fields: new Map(), view: false, nested: [], closures: [], canvases: new Map(), refs: new Map(), webViews: new Map(), handles: handlesIssued(), top: layerMark(), lists: render.lists };
  render.frames.push(frame);
  render.collectors.push(frame.cells);
  return frame;
}

/** A cell's value read during render: whoever read it re-runs when it changes. */
export function noteRead(cell) {
  render.cellReads++;
  const frame = render.frames[render.frames.length - 1];
  if (frame) frame.reads.add(cell);
}

export function noteRef(ref) {
  noteRead(ref.cell);
  render.candidate.refs.set(ref.cell, ref);
  for (const frame of render.frames) frame.refs.set(ref.cell, ref);
}

/** A `<webview>` this render draws: a subtree that is recalled draws it again. */
export function noteWebView(identity, view) {
  render.candidate.webViews.set(identity, view);
  for (const frame of render.frames) frame.webViews.set(identity, view);
}

/** A field of a hook's state read during render, recorded in `target`: recalling the reading subtree reads it again. */
export function noteField(target, field) {
  target.add(field);
  const frame = render.frames[render.frames.length - 1];
  if (!frame) return;
  let fields = frame.fields.get(target);
  if (!fields) frame.fields.set(target, fields = new Set());
  fields.add(field);
}

function addFields(into, from) {
  for (const [target, fields] of from) {
    let set = into.get(target);
    if (!set) into.set(target, set = new Set());
    for (const field of fields) set.add(field);
  }
}

/** A context read during render: the reading subtrees re-run when its value changes. */
export function noteContext(id, context, value) {
  render.contextReads++;
  const frame = render.frames[render.frames.length - 1];
  if (frame && !frame.contextReads.has(id)) frame.contextReads.set(id, { context, value });
}

/** Environment fields read during render, by page code or lowering (`*`: all): the reading subtrees re-run when one changes. */
export function noteEnv(keys) {
  const frame = render.frames[render.frames.length - 1];
  if (!frame) return;
  if (typeof keys === 'string') frame.env.add(keys);
  else for (let i = 0; i < keys.length; i++) frame.env.add(keys[i]);
}

/** The View read during render: the reading subtrees re-run on every render. */
export function noteView() {
  const frame = render.frames[render.frames.length - 1];
  if (frame) frame.view = true;
}

/** Ends `frame`, also when its component threw; enclosing frames take what it read. */
export function leave(frame) {
  render.frames.splice(render.frames.lastIndexOf(frame), 1);
  render.collectors.splice(render.collectors.lastIndexOf(frame.cells), 1);
  const outer = render.frames[render.frames.length - 1];
  if (outer) { for (const cell of frame.reads) outer.reads.add(cell); for (const key of frame.env) outer.env.add(key); addFields(outer.fields, frame.fields); outer.view ||= frame.view; passContexts(frame.contextReads, frame.contexts, outer); }
}

/** Remembers the subtree `frame` resolved, when it can stand in for a later render. */
export function remember(frame, tag, props, children, parent, result) {
  const layer = layerSince(frame.top);
  if (frame.view || result?.unresolved || layer === null || !render.candidate.memo) return;
  const record = { scope: frame.scope, tag, props, children, parent, arena: currentArena(), result,
    cells: frame.cells, reads: frame.reads, fields: frame.fields, contextReads: frame.contextReads, nested: frame.nested, closures: frame.closures, canvases: frame.canvases, refs: frame.refs, webViews: frame.webViews, view: viewStamp(render.view),
    env: new Map([...(frame.env.has('*') ? ['*'] : frame.env)].map(key => [key, envValue(render.view, key)])),
    handles: handlesIssued() !== frame.handles, lists: render.lists !== frame.lists, layer };
  render.candidate.memo.set(frame.scope, record);
  render.frames[render.frames.length - 1]?.nested.push(record);
  if (result && !record.lists) for (const node of result.fragment ? result.fragment.map(entry => entry.node) : [result]) if (node) sliceable.add(node);
}

/**
 * A closure made during render (wrapped by the compiler): the function an earlier render made at
 * the same place, while everything it captured holds the same values; else `fn`.
 */
export function stableClosure(site, fn, captured) {
  const { candidate } = render;
  if (!render.active || !candidate?.closures) return fn;
  const base = `${render.scope}\u0000${site}`;
  const seen = candidate.closureCounts.get(base) ?? 0;
  candidate.closureCounts.set(base, seen + 1);
  const key = seen ? `${base}\u0000${seen}` : base;
  const old = render.recallClosures?.get(key);
  const entry = old && old.captured.length === captured.length && old.captured.every((value, i) => Object.is(value, captured[i]))
    ? old : { fn, captured };
  candidate.closures.set(key, entry);
  render.frames[render.frames.length - 1]?.closures.push([key, entry]);
  return entry.fn;
}

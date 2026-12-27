import { tags, field, state as stateIds, viewAbi, viewContract } from '../generated/wire.js';
import { limits } from '../generated/contract.js';
import { utf8Bytes } from './data.js';
import { now, spent } from './profile.js';
import { render } from './state.js';
import { readNode, isNode } from './nodes.js';
import { keyPayload, settled } from './keys.js';

import { resolveNode, handlesIssued, liftedFrom, withOwners } from './elements.js';
import { finishTopLayerRow, layerMark, rowLayer, dropRowLayer, keepRowLayer } from './toplayer.js';

/** A copy encoding may write into; `spent` drops the list requests a committed tree already sent. */
export function copyTree(node, spent = false) {
  // Encoding mutates list windows/maps only; ordinary resolved nodes can be shared.
  let children = node.children;
  for (let i = 0; i < children.length; i++) {
    const child = copyTree(node.children[i], spent);
    if (child === node.children[i]) continue;
    if (children === node.children) children = children.slice();
    children[i] = child;
  }
  if (node.list) return { ...node, children, list: { ...node.list, states: new Map(node.list.states), cache: new Map(node.list.cache), pure: new Set(node.list.pure),
    ...(spent ? { request: undefined } : {}) } };
  return children === node.children ? node : { ...node, children };
}

export function retainCells(cells) {
  for (const [key, cell] of cells) {
    render.candidate.locals.set(key, cell);
    for (const collector of render.collectors) collector.set(key, cell);
  }
}

// The field ids this runtime writes belong to its own contract. A page's header names the contract
// its compiler loaded, which a warm compiler started before a regen still holds while it bundles
// the new runtime: the runtime checks the host itself, so such a page fails as VIEW_COMPAT.
const host = globalThis.__lingxiaViewHost;
if (host && (host.viewAbi !== viewAbi || host.contract !== viewContract)) {
  throw Error(`VIEW_COMPAT: this View runtime writes View contract ${viewAbi}/${viewContract}, but the native host has ${host.viewAbi}/${host.contract}; rebuild the lxapp (restart lingxia dev) and the app with the same LingXia version`);
}

const initialWindow = count => ({ start: 0, end: Math.min(1, count), leading: 0, trailing: Math.max(0, count - 1) * 64 });

// Encoded subtrees by resolved node. Resolved nodes do not change, so a node a later render
// reuses (a recalled component, a cached row) copies its encoding instead of writing it again.
const slices = new WeakMap();
/** Nodes worth keeping an encoding for: what a later render is likely to reuse whole. */
export const sliceable = new WeakSet();
/** `node`'s encoding no longer stands: a node inside it changed after it was resolved. */
export function dropSlice(node) { slices.delete(node); }

// Buffers are numbered (a trailing header); the host decodes each and acknowledges the last one it
// holds. A reused subtree written in that buffer goes as a reference to its nodes there.
const WIRE_SERIAL = -3, WIRE_REUSE = -2;
let wireSerial = 0, wireHeld = 0;
/** The host decoded buffer `serial` and keeps its nodes for the next one to reference. */
export function wireAck(serial) { wireHeld = serial; }
/** The host keeps no earlier buffer (a reset page): write every subtree in full. */
export function wireReset() { wireHeld = 0; }

// A node written in a buffer the host holds goes as a patch of its record there: the fields that
// changed and the ids of those it lost. By buffer serial, each node's offset and full field pairs.
const WIRE_PATCH = -4;
const sentNodes = new Map();
const seenAt = new Int32Array(1024), seenEpoch = new Uint32Array(1024), keptEpoch = new Uint32Array(1024);
let epoch = 0;
const changedPairs = [], goneIds = [];

// Equal as the host decodes them: the runtime builds state styles and similar small values afresh.
function same(a, b, depth) {
  if (a === b) return true;
  if (typeof a !== 'object' || typeof b !== 'object' || a === null || b === null || depth > 4) return false;
  const array = Array.isArray(a);
  if (array !== Array.isArray(b)) return false;
  if (array) {
    if (a.length !== b.length) return false;
    for (let i = 0; i < a.length; i++) if (!same(a[i], b[i], depth + 1)) return false;
    return true;
  }
  let count = 0;
  for (const key in a) { if (!(key in b) || !same(a[key], b[key], depth + 1)) return false; count++; }
  for (const key in b) count--;
  return count === 0;
}

/**
 * Appends to `changedPairs` and `goneIds` how the pairs `output[from, to)` (flat `[id, value, ...]`)
 * differ from `before[since, until)`; false if an id is out of range.
 */
function diffPairs(before, since, until, output, from, to) {
  if (++epoch === 0xffffffff) { epoch = 1; seenEpoch.fill(0); keptEpoch.fill(0); }
  for (let i = since; i < until; i += 2) { const id = before[i]; seenEpoch[id] = epoch; seenAt[id] = i + 1; }
  for (let i = from; i < to; i += 2) {
    const id = output[i];
    if (!(id >= 0 && id < 1024)) return false;
    if (seenEpoch[id] === epoch) {
      keptEpoch[id] = epoch;
      const was = before[seenAt[id]], value = output[i + 1];
      if (was === value || (typeof was === 'object' && same(was, value, 0))) continue;
    }
    changedPairs.push(id, output[i + 1]);
  }
  for (let i = since; i < until; i += 2) if (keptEpoch[before[i]] !== epoch) goneIds.push(before[i]);
  return true;
}

// How one class combination's frozen fields change into another's, worked out once for every node
// that flips between them: `[changed pairs, gone ids]`.
const fieldChanges = new WeakMap();
function fieldsDiff(was, now, before, own, output, start, length) {
  let changes = fieldChanges.get(was);
  if (!changes) fieldChanges.set(was, changes = new WeakMap());
  let diff = changes.get(now);
  if (!diff) {
    const changed = changedPairs.length, gone = goneIds.length;
    if (!diffPairs(before, 0, own, output, start, start + length)) return false;
    diff = [changedPairs.slice(changed), goneIds.slice(gone)];
    changes.set(now, diff);
    return true;
  }
  for (let i = 0; i < diff[0].length; i++) changedPairs.push(diff[0][i]);
  for (let i = 0; i < diff[1].length; i++) goneIds.push(diff[1][i]);
  return true;
}

/**
 * A list's keys as the wire sends them: whole, or as `[head, tail, ...keys]` when the host still
 * holds the buffer that sent them last, keeping that roster's first `head` and last `tail` keys.
 */
function keyChange(list, keys, serial) {
  const sent = list.sentKeys;
  // A mutable array may change in place: keep a copy to compare with.
  list.sentKeys = { keys: settled(keys) ? keys : keys.slice(), serial };
  if (!sent || !wireHeld || sent.serial !== wireHeld) return keys;
  const before = sent.keys, most = Math.min(before.length, keys.length);
  let head = 0, tail = 0;
  if (before === keys) head = keys.length;
  else {
    while (head < most && before[head] === keys[head]) head++;
    while (tail < most - head && before[before.length - 1 - tail] === keys[keys.length - 1 - tail]) tail++;
  }
  return [head, tail, ...keys.slice(head, keys.length - tail)];
}

/** The flat wire buffer of a resolved tree; list rows render for the requested windows. */
export function encodeTree(tree, windows) {
  const { candidate } = render;
  const put = (key, value) => { output.push(field[key], value); };
  const serial = ++wireSerial;
  for (const held of sentNodes.keys()) if (held < wireHeld || !wireHeld) sentNodes.delete(held);
  const from = wireHeld ? sentNodes.get(wireHeld) : undefined, nodes = new Map();
  // Patches written: a slice holding one stands only as a reference to the buffer it was cut from.
  let patches = 0;
  const output = []; let count = 0, animationBytes = 0, itemKeyBytes = 0, dataBytes = 0;
  // Header offsets, registered callbacks, lists written and the deepest level, for cutting slices.
  const heads = [], handled = []; let lists = 0, deepest = 0;
  const paste = (slice, parent, depth) => {
    if (depth + slice.depth > limits.depth || (count += slice.nodes) > limits.nodes) throw Error('VIEW_LIMIT: candidate too large');
    if ((animationBytes += slice.animationBytes) > limits.animationBytes) throw Error('VIEW_ANIMATION: page payload budget exceeded');
    if ((dataBytes += slice.dataBytes) > limits.dataAttributeBytes) throw Error('VIEW_PROP: data-* page budget exceeded');
    for (let i = 0; i < slice.handlers.length; i++) { const entry = slice.handlers[i]; candidate.callbacks.set(entry[0], entry[1]); handled.push(entry); }
    const base = output.length, values = slice.values;
    deepest = Math.max(deepest, depth + slice.depth);
    if (slice.serial === wireHeld && wireHeld) {
      output.push(WIRE_REUSE, parent, slice.serial, slice.offset, slice.nodes, 0);
      slice.serial = serial; slice.offset = base;
      // Its nodes are not in this buffer, so no slice cut around it can stand alone.
      heads.push(-1);
      return;
    }
    slice.serial = serial; slice.offset = base;
    for (let i = 0; i < values.length; i++) output.push(values[i]);
    output[base + 1] = parent;
    for (let i = 0; i < slice.heads.length; i++) {
      const at = slice.heads[i];
      if (at) output[base + at + 1] += base;
      heads.push(base + at);
    }
  };
  const write = (node, parent, depth) => {
    const slice = slices.get(node);
    if (slice && (!slice.patched || (wireHeld && slice.serial === wireHeld))) return paste(slice, parent, depth);
    if (!sliceable.has(node)) return writeNode(node, parent, depth);
    const index = output.length, mark = { heads: heads.length, handled: handled.length, lists, deepest, count, animationBytes, dataBytes, patches };
    deepest = depth;
    writeNode(node, parent, depth);
    const heads2 = heads.slice(mark.heads);
    if (lists === mark.lists && !heads2.includes(-1)) {
      const values = output.slice(index), at = heads2.map(head => head - index);
      for (let i = 1; i < at.length; i++) values[at[i] + 1] -= index;
      slices.set(node, { values, heads: at, handlers: handled.slice(mark.handled), depth: deepest - depth, nodes: count - mark.count,
        animationBytes: animationBytes - mark.animationBytes, dataBytes: dataBytes - mark.dataBytes,
        serial, offset: index, patched: patches !== mark.patches });
    }
    deepest = Math.max(deepest, mark.deepest);
  };
  const writeNode = (node, parent, depth) => {
    if (depth > limits.depth || ++count > limits.nodes) throw Error('VIEW_LIMIT: candidate too large');
    deepest = Math.max(deepest, depth);
    const { tag, props, identity, fields, states, wire, handlers } = node;
    // Field pairs go straight after the node's header; its pair count is filled in last.
    const index = output.length;
    heads.push(index);
    output.push(tags[tag], parent, props.key ?? '', props.testId ?? '', node.text, 0);
    const start = output.length;
    for (const key in fields) {
      const value = fields[key];
      if (key === 'animation') {
        animationBytes += utf8Bytes(JSON.stringify(value), 32768);
        if (animationBytes > limits.animationBytes) throw Error('VIEW_ANIMATION: page payload budget exceeded');
      }
      output.push(field[key], value);
    }
    const own = output.length - start;
    const stateEntries = [];
    for (const key in states) {
      const style = states[key], pairs = [];
      for (const name in style) pairs.push(field[name], style[name]);
      if (pairs.length) stateEntries.push(stateIds[key], pairs);
    }
    if (stateEntries.length) put('stateStyles', stateEntries);
    for (let i = 0; i < wire.length; i++) {
      const key = wire[i][0], value = wire[i][1];
      if (key === 'dataAttributes') {
        dataBytes += utf8Bytes(JSON.stringify(value), limits.dataAttributeBytes);
        if (dataBytes > limits.dataAttributeBytes) throw Error('VIEW_PROP: data-* page budget exceeded');
      }
      put(key, value);
    }
    for (let i = 0; i < handlers.length; i++) {
      const handler = handlers[i];
      candidate.callbacks.set(handler[1], handler[2]); handled.push([handler[1], handler[2]]); output.push(field[handler[0]], handler[1]);
    }
    if (node.rowIndex !== undefined) put('listRowIndex', node.rowIndex);
    if (node.slot !== undefined) put('childSlot', node.slot);
    let window, seededAnchor = false;
    if (node.list) {
      lists++;
      window = windows[identity] ?? node.list.window ?? initialWindow(props.count);
      if (!Number.isSafeInteger(window.start) || !Number.isSafeInteger(window.end) || window.start < 0 ||
          window.end < window.start || window.end > Math.max(props.count, node.list.previousCount) ||
          ![window.leading, window.trailing].every(v => Number.isFinite(v) && v >= 0 && v <= 1638400000) ||
          (window.pinned !== undefined && (!Number.isSafeInteger(window.pinned) || window.pinned < 0 || (window.pinned >= window.start && window.pinned < window.end) ||
            !(Number.isFinite(window.pinnedSpacer) && window.pinnedSpacer >= 0 && window.pinnedSpacer <= 1638400000)))) throw Error('VIEW_LIST: invalid window');
      // A full render may shrink the list before native can reconcile its old window.
      if (window.end > props.count || window.pinned >= props.count) window = initialWindow(props.count);
      const typography = node.list.rowSource ? JSON.stringify(node.typography ?? null) : undefined;
      if (node.list.reusable && node.list.reusable.typography === typography) {
        node.list.cache = new Map(node.list.reusable.rows);
        node.list.pure = new Set(node.list.reusable.rows.keys());
      }
      node.list.reusable = null;
      node.list.typography = typography;
      const { move } = node.list;
      const target = move === 'end' || move?.end ? props.count - 1 : Math.min(move?.index ?? 0, props.count - 1);
      // A glide scrolls natively: the window follows the scroll, not the target.
      if (node.list.anchorChanged && !move?.durationMs && props.count > 0 && (target < window.start || target >= window.end)) {
        // Keep old geometry only until native chooses the destination window.
        // These rows cannot be committed for an anchor outside this window.
        node.list.cache = new Map([...node.list.anchorCache].filter(([i, row]) =>
          props.itemKeys === undefined || row.props.key === `key:${JSON.stringify(props.itemKeys[i])}`));
        seededAnchor = true;
        node.list.stale = true;
      }
      node.list.anchorChanged = false;
      node.list.anchorCache = null;
      node.list.previousCount = props.count;
      node.list.window = { ...window };
      put('listId', identity); put('listCount', props.count); put('listLeading', window.leading); put('listTrailing', window.trailing);
      if (window.pinned !== undefined) put('listPinnedSpacer', window.pinnedSpacer);
      if (props.itemKeys !== undefined) {
        const { bytes } = keyPayload(props.itemKeys);
        itemKeyBytes += bytes;
        if (itemKeyBytes > limits.itemKeyBytes) throw Error('VIEW_LIST: itemKeys page budget exceeded');
        put('listItemKeys', keyChange(node.list, props.itemKeys, serial));
      }
      if (props.anchor !== undefined) put('listAnchor', props.anchor);
      if (node.list.request) put('listScroll', node.list.request);
      candidate.lists.set(identity, node.list);
    }
    output[start - 1] = (output.length - start) / 2;
    if (!node.list) { patch(node, index, start, own, parent); const children = node.children; for (let i = 0; i < children.length; i++) write(children[i], index, depth + 1); return; }
    writeRows(node, window, index, depth, write);
    // Even overlapping destination rows must resolve against this render's props. Their top-layer
    // entries stay until the window pass that replaces them, so a commit without one keeps what it drew.
    if (seededAnchor) { node.list.stale = false; node.list.seeded = [...node.list.cache.values()]; node.list.cache.clear(); }
  };
  // `node`, written in full at `index` with its pairs from `start`, goes as a patch of its record in
  // the held buffer when that is no larger; the next buffer patches against what this one holds.
  // A class combination's lowered fields are one frozen object: the same one as before writes the same pairs.
  // A node's pairs open with its own fields; when both nodes' fields are frozen class combinations,
  // that part's diff is the combinations'.
  const differs = (base, fields, own, start) => {
    changedPairs.length = 0; goneIds.length = 0;
    const end = output.length, before = base.pairs;
    if (!fields || !base.fields) return diffPairs(before, 0, before.length, output, start, end);
    if (base.fields !== fields && !fieldsDiff(base.fields, fields, before, base.own, output, start, own)) return false;
    return diffPairs(before, base.own, before.length, output, start + own, end);
  };
  const patch = (node, index, start, own, parent) => {
    const identity = node.identity, base = from?.get(identity);
    const header = output[index], key = output[index + 2], testId = output[index + 3], text = output[index + 4];
    const fields = Object.isFrozen(node.fields) ? node.fields : null;
    if (base && base.header === header && base.key === key && base.testId === testId && base.text === text &&
        differs(base, fields, own, start) && changedPairs.length + goneIds.length <= output.length - start) {
      const pairs = changedPairs.length || goneIds.length ? output.slice(start) : base.pairs;
      output.length = index;
      output.push(WIRE_PATCH, parent, wireHeld, base.offset, changedPairs.length / 2, goneIds.length);
      for (let i = 0; i < changedPairs.length; i++) output.push(changedPairs[i]);
      for (let i = 0; i < goneIds.length; i++) output.push(goneIds[i]);
      nodes.set(identity, { header, key, testId, text, offset: index, pairs, fields, own });
      patches++;
    } else nodes.set(identity, { header, key, testId, text, offset: index, pairs: output.slice(start), fields, own });
  };
  write(tree, -1, 0);
  if (candidate.topLayer?.interests.length > 1) inTreeOrder(candidate.topLayer.interests, tree);
  output.push(WIRE_SERIAL, serial, '', '', '', 0);
  sentNodes.set(serial, nodes);
  return output;
}

// What each built row added to the layer, by row node: a row leaving the window takes it out,
// with the rows of every List inside it, which recorded their own.
const rowLayers = new WeakMap();
function dropRow(node) {
  // An old row kept for anchor geometry may already have yielded its handle to a new node.
  if (node.ref && render.candidate.refs.get(node.ref.cell) === node.ref) render.candidate.refs.delete(node.ref.cell);
  const layer = rowLayers.get(node);
  if (layer) dropRowLayer(layer);
  if (node.list) for (const row of node.list.cache.values()) dropRow(row);
  for (const child of node.children) dropRow(child);
}

// The core counts a hint's triggers in tree order, but rows register theirs as they render, after the
// page's own and as a window pass builds them: put them back in the order the tree holds them.
function inTreeOrder(interests, tree) {
  const order = new Map();
  let at = 0;
  const visit = node => {
    // A row and the node it renders share an identity: the first is its place.
    if (!order.has(node.identity)) order.set(node.identity, at++);
    if (node.list) for (const i of [...node.list.cache.keys()].sort((a, b) => a - b)) visit(node.list.cache.get(i));
    else for (const child of node.children) visit(child);
  };
  visit(tree);
  interests.sort((a, b) => (order.get(a.identity) ?? at) - (order.get(b.identity) ?? at));
}

function writeRows(node, window, index, depth, write) {
  if (node.list.seeded) { for (const row of node.list.seeded) dropRow(row); node.list.seeded = null; }
  const visibleKeys = new Set();
  // A row the engine pins (lifted, or moved by a key) stays built apart from the window, in its place in the row order.
  const { pinned } = window;
  const built = i => (i >= window.start && i < window.end) || i === pinned;
  for (const [i, row] of node.list.cache) if (!built(i)) { dropRow(row); node.list.cache.delete(i); node.list.pure.delete(i); }
  const rows = Array.from({ length: window.end - window.start }, (_, at) => window.start + at);
  if (pinned !== undefined) pinned < window.start ? rows.unshift(pinned) : rows.push(pinned);
  for (const i of rows) {
    const cells = new Map(); render.collectors.push(cells);
    try {
      let row = node.list.cache.get(i), key = node.list.states.get(i)?.key, judge, outerView;
      if (!row) {
        const { candidate } = render, handles = handlesIssued(), declarations = candidate.hookSites.size, resources = candidate.resources.size;
        const reads = render.cellReads, contextReads = render.contextReads;
        outerView = render.readsView;
        render.readsView = false;
        const mark = layerMark();
        ({ row, key } = renderRow(node, i, cells, depth));
        finishTopLayerRow(row);
        const layer = rowLayer(mark);
        if (layer) rowLayers.set(row, layer);
        // Reusable in a later render only if it holds no state, callback, resource or top-layer entry (whose open
        // state lives outside the row) and read no state, context or View; judged after writing it, so the rows
        // of a List inside it count.
        judge = () => cells.size === 0 && !layer && !render.readsView && handlesIssued() === handles && render.cellReads === reads &&
          render.contextReads === contextReads && candidate.hookSites.size === declarations && candidate.resources.size === resources;
      } else {
        const layer = rowLayers.get(row);
        if (layer) keepRowLayer(layer, node.list.stale === true);
        row = copyTree(row);
        if (layer) rowLayers.set(row, layer);
        retainCells(node.list.states.get(i).locals);
      }
      if (visibleKeys.has(key)) throw Error('VIEW_KEY: duplicate list row');
      visibleKeys.add(key);
      sliceable.add(row);
      write(row, index, depth + 1);
      if (judge) {
        if (judge()) node.list.pure.add(i); else node.list.pure.delete(i);
        // A row of a List inside another's row: what it read counts toward the outer row too.
        render.readsView = outerView || render.readsView;
      }
      node.list.cache.set(i, row);
      node.list.states.set(i, { key, locals: cells });
    } finally { render.collectors.pop(); }
  }
  // Rows outside the window keep an entry only for state to come back to.
  for (const [i, state] of node.list.states) {
    if (state.locals.size) retainCells(state.locals);
    else if (!built(i)) node.list.states.delete(i);
  }
}

export function renderRow(node, i, cells, depth) {
  const since = now();
  try { return withOwners(node.list.owners ?? [], () => renderRowTimed(node, i, cells, depth)); } finally { spent('rows', since); }
}

function renderRowTimed(node, i, cells, depth) {
  const { props, identity } = node;
  const suppliedKey = props.itemKeys?.[i];
  const previous = render.scope, outerContexts = render.contexts, outerPath = render.hookPath, outerSig = render.sig;
  // A row's cells go with the component around its list, which a hot swap remounts by scope.
  render.contexts = node.list.contexts; render.hookPath = []; render.sig = undefined;
  render.scope = suppliedKey === undefined ? `${identity}/row:${i}` : `${identity}/row/key:${JSON.stringify(suppliedKey)}`;
  try {
    const value = props.row(i);
    render.contexts = outerContexts;
    const declared = isNode(value) ? readNode(value)[1].key : undefined;
    if (declared !== undefined && typeof declared !== 'string') throw Error('VIEW_KEY: expected string');
    if (suppliedKey === undefined && declared !== undefined && cells.size > 0)
      throw Error('VIEW_LIST: keyed row factory hooks require itemKeys; alternatively move hooks into a keyed component');
    if (suppliedKey !== undefined && declared !== undefined && suppliedKey !== declared) throw Error('VIEW_LIST: row key does not match itemKeys');
    const rowKey = suppliedKey ?? declared;
    const key = rowKey === undefined ? `index:${i}` : `key:${JSON.stringify(rowKey)}`;
    render.scope = `${identity}/row/${key}`;
    const fields = {};
    if (props.height) {
      const height = props.height(i);
      if (!Number.isFinite(height) || height < 0 || height > 16384) throw Error('VIEW_LIST: invalid row height');
      fields.height = height;
    }
    // Rows are siblings in the list, so structural variants see their row index.
    const content = resolveNode(value, render.scope, depth + 2, { typography: node.typography, sibling: { index: i, count: props.count },
      direction: node.list.direction, contexts: node.list.contexts, inGrid: node.list.inGrid });
    if (content?.fragment) throw Error('VIEW_LIST: a row returns one node; wrap its fragment in <view>');
    const row = { tag: 'view', element: 'view', props: { key }, fields, states: {}, wire: [], handlers: [], identity: render.scope,
      rowIndex: i, text: '', children: content === null ? [] : [content, ...liftedFrom(content, 'row')] };
    return { row, key };
  } finally { render.scope = previous; render.contexts = outerContexts; render.hookPath = outerPath; render.sig = outerSig; }
}

// Element handles (`useElement`, and the element half of `useCanvas`): never null, attached to one
// element by `ref`. A call on a handle whose element left the page does nothing.
import { render, page, outsideRender } from './state.js';
import { local, cellOf, hookKey, siteName } from './hooks.js';
import { reveal } from './reveal.js';
import { noteRead } from './memo.js';
import { marksDropped } from './dropped.js';

const sources = new WeakMap(), kinds = new WeakMap();
let attached = new Set();
const pendingFocus = new Set();

/** The element half every handle has: `box`, `focus()` and `reveal()`. */
export function elementMembers(cell, describe) {
  cell.describe = describe;
  const reach = what => {
    outsideRender(what);
    if (attached.has(cell)) return true;
    // A handler that continues after an await may outlive its element; dev builds say so once.
    if (!cell.warned && marksDropped()) {
      cell.warned = true;
      globalThis.__lingxiaWarn?.(`VIEW_REF: ${what}() on ${describe()} did nothing: its element is not on the page`);
    }
    return false;
  };
  return {
    // Read in render it subscribes, so the reader re-renders when the box changes (a frame behind).
    box: { enumerable: true, get: () => { if (render.active) { noteRead(cell); cell.boxRead = true; } return cell.box ?? null; } },
    focus: { enumerable: true, value() {
      outsideRender('focus');
      // An element the render this handler causes brings on (a panel's first control) takes it then.
      if (!attached.has(cell)) pendingFocus.add(cell);
      cell.focusCount = (cell.focusCount ?? 0) + 1;
      // The element sends the bumped request; re-rendering whoever attached it carries it.
      page.updates.set(cell, page.updates.has(cell) ? page.updates.get(cell) : cell.value);
    } },
    reveal: { enumerable: true, value(options) {
      if (reach('reveal')) reveal(cell.elementId, options);
    } },
  };
}

/** A layout report for the element `cell`'s handle is attached to: its `box`, and a render for any reader. */
export function layoutReached(cell, size) {
  const held = cell.box;
  if (held && Object.keys(size).every(key => held[key] === size[key])) return;
  cell.box = Object.freeze(size);
  if (cell.boxRead) page.updates.set(cell, page.updates.has(cell) ? page.updates.get(cell) : cell.value);
}

/** Registers `handle` as a `kind` handle over `cell`. */
export function registerHandle(handle, cell, kind) { sources.set(handle, cell); kinds.set(handle, kind); }

/** The cell behind a `useCanvas` handle, or undefined. */
export const canvasSource = handle => kinds.get(handle) === 'canvas' ? sources.get(handle) : undefined;

export function useElement() {
  if (arguments.length) throw Error('VIEW_REF: useElement takes no arguments');
  const key = hookKey('useElement');
  const { cell } = cellOf(local(key, null, 'element'));
  if (cell.handle) return cell.handle;
  cell.elementName = siteName(key);
  const handle = cell.handle = Object.freeze(Object.defineProperties({}, elementMembers(cell, () => `the useElement handle ${JSON.stringify(key)}`)));
  registerHandle(handle, cell, 'element');
  return handle;
}

/**
 * Attaches the handle in `props.ref` to the element resolving now: the matching kind, one element
 * per handle. Wires its id (the author's or the handle's own) and any pending focus request.
 */
export function attachRef(tag, props, wire) {
  const kind = kinds.get(props.ref), cell = sources.get(props.ref);
  if (tag === 'canvas' ? kind !== 'canvas' : kind !== 'element')
    throw Error(tag === 'canvas' ? 'VIEW_CANVAS: ref takes the handle useCanvas() returns'
      : kind === 'canvas' ? `VIEW_REF: a useCanvas handle attaches to a <canvas>; a <${tag}> takes useElement()`
      : `VIEW_REF: ref on <${tag}> takes the handle useElement() returns`);
  const { candidate } = render;
  if (candidate.refs.has(cell)) throw Error(kind === 'canvas' ? 'VIEW_CANVAS: a useCanvas handle attaches to one <canvas>' : 'VIEW_REF: a useElement handle attaches to one element');
  for (const refs of [candidate.refs, ...render.frames.map(frame => frame.refs)]) refs.set(cell, true);
  noteRead(cell);
  cell.elementId = props.id ?? cell.elementName;
  if (props.id === undefined) wire('elementId', cell.elementName);
  return cell;
}

/** The handles the committed page attached. */
export function commitRefs(refs) {
  attached = new Set(refs.keys());
  // A request whose element did not come with the commit lapses, so a later mount does not take it.
  for (const cell of pendingFocus) if (!attached.has(cell)) {
    cell.focusCount -= 1;
    if (!cell.warned && marksDropped()) {
      cell.warned = true;
      globalThis.__lingxiaWarn?.(`VIEW_REF: focus() on ${cell.describe()} did nothing: its element is not on the page`);
    }
  }
  pendingFocus.clear();
}
export function resetRefs() { attached = new Set(); pendingFocus.clear(); }

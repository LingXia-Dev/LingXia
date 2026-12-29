// Element handles (`useElement`, `useEditor`, `useList`, and the element half of `useCanvas`): never null,
// attached to one element by `ref`. A call on a handle whose element left the page does nothing.
import { render, page, outsideRender } from './state.js';
import { local, cellOf, hookKey, siteName, editorText, editorWrite } from './hooks.js';
import { reveal } from './reveal.js';
import { noteRead, noteRef } from './memo.js';
import { marksDropped } from './dropped.js';

const sources = new WeakMap(), kinds = new WeakMap();
let attached = new Map();
const pendingFocus = new Set(), pendingSelection = new Map(), pendingScroll = new Set();
// Page-wide, so an editor mounting with a handle's request can tell a new one from one it predates.
let selectionSeq = 0;
// Never reset: the wire anchor's `seq`, so native sees each request as a change.
let scrollSeq = 0;

/** The element half every handle has: `box`, `focus()` and `reveal()`. */
export function elementMembers(cell, describe) {
  cell.describe = describe;
  const reach = reacher(cell, describe);
  return {
    // Read in render it subscribes, so the reader re-renders when the box changes (a frame behind).
    box: { enumerable: true, get: () => { if (render.active) { noteRead(cell); cell.boxRead = true; } return cell.box ?? null; } },
    focus: { enumerable: true, value() {
      outsideRender('focus');
      // An element the render this handler causes brings on (a panel's first control) takes it then.
      if (!attached.has(cell)) pendingFocus.add(cell);
      cell.focusCount = (cell.focusCount ?? 0) + 1;
      // The element sends the bumped request; re-rendering whoever attached it carries it.
      touch(cell);
    } },
    reveal: { enumerable: true, value(options) {
      if (reach('reveal')) reveal(attached.get(cell).id, options);
    } },
  };
}

const touch = cell => page.updates.set(cell, page.updates.has(cell) ? page.updates.get(cell) : cell.value);

// True when the handle's element is on the page; otherwise the call does nothing.
function reacher(cell, describe) {
  return what => {
    outsideRender(what);
    if (attached.has(cell)) return true;
    // A handler that continues after an await may outlive its element; dev builds say so once.
    if (!cell.warned && marksDropped()) {
      cell.warned = true;
      globalThis.__lingxiaWarn?.(`VIEW_REF: ${what}() on ${describe()} did nothing: its element is not on the page`);
    }
    return false;
  };
}

// UTF-16 offsets that keep a surrogate pair whole, as the editor's own selection does.
function checkRange(value, start, end, call) {
  const splits = at => at > 0 && at < value.length && /[\uD800-\uDBFF]/.test(value[at - 1]) && /[\uDC00-\uDFFF]/.test(value[at]);
  if (!Number.isInteger(start) || !Number.isInteger(end) || start < 0 || start > end || end > value.length || splits(start) || splits(end))
    throw Error(`VIEW_INPUT: ${call} takes UTF-16 offsets 0 <= start <= end <= ${value.length} that split no character; got ${start}, ${end}`);
}

/**
 * The commands of the editor a `useEditor` handle is attached to. Its request is
 * `[seq, start, end]`, plus a `1` while it is the editor's own undo step (a `replaceRange`).
 */
function editorMembers(cell, describe) {
  const reach = reacher(cell, describe);
  // The attached editor and the text it holds as this handler sees it.
  const target = call => {
    if (!reach(call)) return null;
    const editor = cell.editor;
    if (editor.binding) return { editor, ...editorText(editor.binding) };
    if (typeof editor.value !== 'string')
      throw Error(`VIEW_INPUT: ${call}() needs ${describe()}'s editor to hold its text with value, bind or defaultValue`);
    return { editor, value: editor.sent ?? editor.value, own: true };
  };
  const request = (start, end, edit, check = false) => {
    cell.selection = [++selectionSeq, start, end, ...(edit ? [1] : [])];
    const editor = attached.has(cell) ? cell.editor : undefined;
    const bound = editor?.binding && editorText(editor.binding);
    cell.writesAt = bound?.writes ?? 0;
    pendingSelection.set(cell, { check, range: cell.selection, input: page.input ?? editor?.onChange,
      value: page.input ? undefined : bound?.value ?? editor?.sent ?? editor?.value });
    touch(cell);
  };
  return {
    showPicker: { enumerable: true, value() {
      if (!reach('showPicker')) return;
      cell.picker = (cell.picker ?? 0) + 1;
      touch(cell);
    } },
    setSelection: { enumerable: true, value(start, end) {
      // An editor the render this handler causes brings on takes the range then; its text is checked there.
      if (!attached.has(cell)) {
        outsideRender('setSelection');
        request(start, end, false, true);
        return;
      }
      const at = target('setSelection');
      if (!at) return;
      // Past the end it can only mean the text this handler still sets, seen in the render.
      const later = end > at.value.length && (!!page.input || (!cell.editor.binding && cell.editor.sent === undefined));
      checkRange(later ? { length: Infinity } : at.value, start, end, 'setSelection');
      // After a replaceRange in the same handler, still part of its undo step.
      request(start, end, cell.selection?.length === 4 && page.updates.has(cell) && liveEdit(cell), later);
    } },
    replaceRange: { enumerable: true, value(start, end, text) {
      const at = target('replaceRange');
      if (!at) return;
      checkRange(at.value, start, end, 'replaceRange');
      if (typeof text !== 'string') throw Error('VIEW_INPUT: replaceRange takes (start, end, text) with text a string');
      const next = at.value.slice(0, start) + text + at.value.slice(end);
      const { editor } = at;
      // A value set in this handler before it makes this a new history, not an undo step.
      const own = at.own || (cell.selection?.length === 4 && page.updates.has(cell) && liveEdit(cell));
      if (editor.binding) editorWrite(editor.binding, next);
      else {
        if (typeof editor.onChange !== 'function') throw Error(`VIEW_INPUT: replaceRange() on ${describe()}'s editor needs onChange beside value`);
        editor.sent = next;
        editor.onChange(next, Object.freeze({ composing: false, timeStamp: page.eventTime ?? Date.now() }));
      }
      request(start + text.length, start + text.length, own);
    } },
  };
}

const badDuration = durationMs => durationMs !== undefined && (!Number.isFinite(durationMs) || durationMs < 0 || durationMs > 60000);

/** `<List>`'s commands. A request rides the render it causes; the list applies it in `listState`. */
function listMembers(cell) {
  const ask = (target, durationMs) => {
    // A list the render this handler causes brings on takes it then.
    if (!attached.has(cell)) pendingScroll.add(cell);
    cell.scroll = { seq: ++scrollSeq, ...target, ...(durationMs ? { durationMs } : {}) };
    touch(cell);
  };
  return {
    scrollToIndex: { enumerable: true, value(index, options) {
      outsideRender('scrollToIndex');
      if (!Number.isSafeInteger(index) || index < 0) throw Error(`VIEW_PROP: scrollToIndex takes a row index, an integer from 0; got ${index}`);
      const { align = 'start', durationMs, ...rest } = options ?? {};
      if ((options !== undefined && (options === null || typeof options !== 'object')) || Object.keys(rest).length || !['start', 'end'].includes(align) || badDuration(durationMs))
        throw Error('VIEW_PROP: scrollToIndex options are { align?: "start" | "end", durationMs?: 0 to 60000 }');
      ask({ index, align }, durationMs);
    } },
    scrollToEnd: { enumerable: true, value(options) {
      outsideRender('scrollToEnd');
      const { durationMs, ...rest } = options ?? {};
      if ((options !== undefined && (options === null || typeof options !== 'object')) || Object.keys(rest).length || badDuration(durationMs))
        throw Error('VIEW_PROP: scrollToEnd options are { durationMs?: 0 to 60000 }');
      ask({ end: true }, durationMs);
    } },
  };
}

/**
 * The anchor request of the `useList` handle `cell` for a list resolving now, or undefined. A list
 * mounting takes only one asked for before it came, never one another list of the handle took.
 */
export function scrollRequest(cell, mounting) {
  return cell?.scroll && (!mounting || pendingScroll.has(cell)) ? cell.scroll : undefined;
}

// The handle's last replaceRange is still the editor's own: no set() of its cell since.
const liveEdit = cell => !cell.editor.binding || editorText(cell.editor.binding).writes === cell.writesAt;

// The first answer is the text the handler left. Later inputs can reach the same
// callback before the render that mounts the editor taking the selection.
export function inputAnswered(input, value) {
  if (!pendingSelection.size) return;
  for (const pending of pendingSelection.values()) {
    if (pending.input !== input) continue;
    const old = pending.value;
    pending.value = value;
    if (old === undefined || old === value) continue;
    const [seq, start, end] = pending.range;
    if (end > old.length) continue;
    const extra = value.length - old.length;
    // Among identical letters prefer an insertion at the requested caret.
    if (extra > 0 && value.startsWith(old.slice(0, start)) && value.endsWith(old.slice(start))) {
      pending.range = [seq, start + extra, end + extra];
      continue;
    }
    let left = 0, right = old.length, tail = value.length;
    while (left < right && left < tail && old.codePointAt(left) === value.codePointAt(left))
      left += old.codePointAt(left) > 0xffff ? 2 : 1;
    while (right > left && tail > left && old[right - 1] === value[tail - 1]) { right--; tail--; }
    if (right < old.length && /[\uDC00-\uDFFF]/.test(old[right])) { right++; tail++; }
    // A caret follows an insertion. A range excludes insertions at either edge.
    const from = start < left ? start : start >= right ? start + tail - right : left;
    const to = end <= left ? end : end >= right ? end + tail - right : tail;
    pending.range = [seq, from, start === end ? from : Math.max(from, to)];
  }
}

/** The selection request of an editor `cell` wires: its undo-step mark lapses once its cell was set. */
export function editorRequest(cell) {
  let request = cell.selection;
  if (!request) return undefined;
  const pending = pendingSelection.get(cell);
  if (pending) {
    const { binding, value } = cell.editor;
    const text = binding ? editorText(binding).value : typeof value === 'string' ? value : '';
    if (pending.value === text) request = cell.selection = pending.range;
    if (pending.check) checkRange(text, request[1], request[2], 'setSelection');
  }
  return request.length === 4 && !liveEdit(cell) ? request.slice(0, 3) : request;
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

/** The `<input>` / `<textarea>` handle: the element's members and the editor's commands. */
export function useEditor() {
  if (arguments.length) throw Error('VIEW_REF: useEditor takes no arguments');
  const key = hookKey('useEditor');
  const { cell } = cellOf(local(key, null, 'editor'));
  if (cell.handle) return cell.handle;
  cell.elementName = siteName(key);
  const describe = () => `the useEditor handle ${JSON.stringify(key)}`;
  const handle = cell.handle = Object.freeze(Object.defineProperties({}, { ...elementMembers(cell, describe), ...editorMembers(cell, describe) }));
  registerHandle(handle, cell, 'editor');
  return handle;
}

/** `<List>`'s handle: the element's members, `scrollToIndex` and `scrollToEnd`. */
export function useList() {
  if (arguments.length) throw Error('VIEW_REF: useList takes no arguments');
  const key = hookKey('useList');
  const { cell } = cellOf(local(key, null, 'list'));
  if (cell.handle) return cell.handle;
  cell.elementName = siteName(key);
  const describe = () => `the useList handle ${JSON.stringify(key)}`;
  const handle = cell.handle = Object.freeze(Object.defineProperties({}, { ...elementMembers(cell, describe), ...listMembers(cell) }));
  registerHandle(handle, cell, 'list');
  return handle;
}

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
export function attachRef(tag, props, wire, binding, canvasMode) {
  const kind = kinds.get(props.ref), cell = sources.get(props.ref);
  const editor = tag === 'input' || tag === 'textarea', list = tag === 'list';
  const name = list ? '<List>' : `<${tag}>`;
  // A canvas's handle follows the kind it mounted as: a WebGPU canvas has no 2D drawing to record.
  const gpu = canvasMode === 'webgpu';
  if (tag === 'canvas' ? kind !== (gpu ? 'element' : 'canvas') : kind !== 'element' && !(kind === 'editor' && editor) && !(kind === 'list' && list))
    throw Error(tag === 'canvas' ? (gpu
      ? `VIEW_CANVAS: a context="webgpu" canvas takes useElement() as its ref; ${kind === 'canvas' ? "useCanvas() draws a 2D canvas, and this one's engine draws through onContext" : 'it has no 2D handle'}`
      : `VIEW_CANVAS: ref takes the handle useCanvas() returns${kind === 'element' ? '; useElement() fits a context="webgpu" canvas' : ''}`)
      : kind === 'canvas' ? `VIEW_REF: a useCanvas handle attaches to a <canvas>; a ${name} takes useElement()`
      : kind === 'editor' ? `VIEW_REF: a useEditor handle attaches to an <input> or <textarea>; a ${name} takes useElement()`
      : kind === 'list' ? `VIEW_REF: a useList handle attaches to a <List>; a ${name} takes useElement()`
      : `VIEW_REF: ref on ${name} takes the handle ${editor ? 'useElement() or useEditor()' : list ? 'useElement() or useList()' : 'useElement()'} returns`);
  const { candidate } = render;
  if (candidate.refs.has(cell)) throw Error(kind === 'canvas' ? 'VIEW_CANVAS: a useCanvas handle attaches to one <canvas>' : `VIEW_REF: a ${kind === 'editor' ? 'useEditor' : kind === 'list' ? 'useList' : 'useElement'} handle attaches to one element`);
  // The editor's text as this render gives it: its cell, or the controlled value and onChange.
  if (kind === 'editor') cell.editor = { binding, value: props.value, onChange: props.onChange };
  const ref = { cell, id: props.id ?? cell.elementName };
  noteRef(ref);
  if (props.id === undefined) wire('elementId', cell.elementName);
  return ref;
}

/** The handles the committed page attached. */
export function commitRefs(refs) {
  const before = attached;
  attached = refs;
  // A request whose element did not come with the commit lapses, so a later mount does not take it.
  for (const cell of pendingFocus) if (!attached.has(cell)) {
    cell.focusCount -= 1;
    if (!cell.warned && marksDropped()) {
      cell.warned = true;
      globalThis.__lingxiaWarn?.(`VIEW_REF: focus() on ${cell.describe()} did nothing: its element is not on the page`);
    }
  }
  pendingFocus.clear();
  // A handle leaves its focus requests behind with its element: a later mount starts clean.
  for (const cell of before.keys()) if (!attached.has(cell)) { cell.focusLeft = cell.focusCount; cell.scroll = undefined; }
  for (const [cell, request] of pendingSelection) if (request.check && !attached.has(cell)) {
    cell.selection = undefined;
    if (!cell.warned && marksDropped()) {
      cell.warned = true;
      globalThis.__lingxiaWarn?.(`VIEW_REF: setSelection() on ${cell.describe()} did nothing: its element is not on the page`);
    }
  }
  pendingSelection.clear();
  for (const cell of pendingScroll) if (!attached.has(cell)) {
    const asked = cell.scroll?.end ? 'scrollToEnd' : 'scrollToIndex';
    cell.scroll = undefined;
    if (!cell.warned && marksDropped()) {
      cell.warned = true;
      globalThis.__lingxiaWarn?.(`VIEW_REF: ${asked}() on ${cell.describe()} did nothing: its <List> is not on the page`);
    }
  }
  pendingScroll.clear();
}
export function resetRefs() { attached = new Map(); pendingFocus.clear(); pendingSelection.clear(); pendingScroll.clear(); }

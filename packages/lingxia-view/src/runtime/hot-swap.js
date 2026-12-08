// Dev builds only: a new page module takes over the committed local state of the
// one it replaces, so an edit keeps what the page was showing.
import { page } from './state.js';
import { immutable } from './data.js';

function exportState() {
  const locals = [];
  // Resource cells (three-part keys) restart with their resource; plain locals carry over.
  // A set not yet committed by a frame is the newest state, so it travels too.
  for (const [key, cell] of page.locals) {
    if (JSON.parse(key).length !== 2) continue;
    if (!cell.ref) { locals.push([key, page.updates.has(cell) ? page.updates.get(cell) : cell.value]); continue; }
    // The new module runs in a new isolate, so a ref crosses only as data that parses back the
    // same; anything else would arrive changed, so it starts again from its initial value.
    const held = notData(cell.ref.current, 'current', new Set());
    if (held === null) locals.push([key, cell.ref.current]);
    else console.warn(`VIEW_SWAP: useRef in ${JSON.parse(key)[0] || 'the page'} holds ${held}; it starts again from its initial value`);
  }
  return JSON.stringify(locals);
}

// What in `value` is not JSON data, as `<what> at <path>`, or null when all of it is.
function notData(value, path, seen) {
  if (value === null || typeof value === 'string' || typeof value === 'boolean') return null;
  if (typeof value === 'number') return Number.isFinite(value) ? null : `${value} at ${path}`;
  if (typeof value !== 'object') return `${typeof value === 'function' ? 'a function' : typeof value} at ${path}`;
  if (seen.has(value)) return `a cycle at ${path}`;
  const proto = Object.getPrototypeOf(value), array = Array.isArray(value);
  if (array ? proto !== Array.prototype : proto !== Object.prototype && proto !== null) return `a ${proto?.constructor?.name || 'non-plain object'} at ${path}`;
  if (Object.getOwnPropertySymbols(value).length) return `a symbol key at ${path}`;
  seen.add(value);
  const keys = array ? Array.from(value.keys()) : Object.keys(value);
  for (const key of keys) {
    const inner = array ? `${path}[${key}]` : `${path}.${key}`;
    if (!array && Object.getOwnPropertyDescriptor(value, key).get) return `a getter at ${inner}`;
    const found = notData(value[key], inner, seen);
    if (found !== null) return found;
  }
  seen.delete(value);
  return null;
}

function importState(text) {
  for (const [key, value] of JSON.parse(text)) page.locals.set(key, { value: immutable(value, 0, true), imported: true });
}

export function enableHotSwap() {
  Object.assign(globalThis, { __lingxiaExportState: exportState, __lingxiaImportState: importState });
}

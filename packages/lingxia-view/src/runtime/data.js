// JSON-shaped values cross the View boundary frozen; nothing else crosses it.

// QuickJS answers Object.isFrozen by walking every own property, so a long array costs its length
// on each ask; what the runtime froze, and anything once found frozen, is remembered instead.
const frozen = new WeakSet();
export function freeze(value) {
  Object.freeze(value);
  frozen.add(value);
  return value;
}
export function isFrozen(value) {
  if (value === null || typeof value !== 'object') return true;
  if (frozen.has(value)) return true;
  // Anything still extensible is not frozen, which the engine answers at once.
  if (Object.isExtensible(value) || !Object.isFrozen(value)) return false;
  frozen.add(value);
  return true;
}

/** The array a patched array grew from by appends alone: each frozen array to the one it extends. */
const extensions = new WeakMap();
export const extended = items => extensions.get(items);

export const isPlainObject = value => {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return false;
  const proto = Object.getPrototypeOf(value);
  return proto === Object.prototype || proto === null;
};

export function immutable(value, depth = 0, omitUndefined = false, budget) {
  if (depth > 64) throw Error('VIEW_LOCAL: value too deep');
  // `budget` bounds what crosses to Logic as UTF-8 JSON bytes, including escapes.
  if (budget && (budget.left -= typeof value === 'string' ? jsonStringBytes(value, budget.left) : 8) < 0) throw Error(`VIEW_LIMIT: ${budget.what} payload too large`);
  if (value === null || typeof value === 'string' || typeof value === 'boolean') return value;
  if (typeof value === 'number' && Number.isFinite(value)) return value;
  if (Array.isArray(value)) return freeze(value.map(v => immutable(v, depth + 1, omitUndefined, budget)));
  const proto = value && typeof value === 'object' ? Object.getPrototypeOf(value) : undefined;
  if (proto === Object.prototype || proto === null) {
    // One plain loop: each appended row passes here, and interpreted engines pay per intermediate array.
    const out = {};
    for (const k of Object.keys(value)) {
      const v = value[k];
      if (omitUndefined && v === undefined) continue;
      if (budget && (budget.left -= jsonStringBytes(k, budget.left) + 1) < 0) throw Error(`VIEW_LIMIT: ${budget.what} payload too large`);
      const item = immutable(v, depth + 1, omitUndefined, budget);
      // A `__proto__` key stays data.
      if (k === '__proto__') define(out, k, item); else out[k] = item;
    }
    return freeze(out);
  }
  throw Error('VIEW_LOCAL: expected JSON value');
}

/** `immutable(value)` that hands back `previous`'s frozen parts wherever they hold the same value,
 *  so a patched page's unchanged data keeps its identity and what was built from it can stand. */
export function shared(value, previous, depth = 0) {
  if (depth > 64) throw Error('VIEW_LOCAL: value too deep');
  if (previous === undefined || value === null || typeof value !== 'object') return immutable(value, depth);
  if (Array.isArray(value)) {
    const old = Array.isArray(previous) ? previous : [];
    // An empty array over anything but an array is a change, not the old value.
    let same = Array.isArray(previous) && old.length === value.length;
    const next = value.map((v, i) => { const item = shared(v, old[i], depth + 1); same &&= item === old[i]; return item; });
    return same ? previous : freeze(next);
  }
  if (!isPlainObject(value)) return immutable(value, depth);
  const old = isPlainObject(previous) ? previous : null;
  const entries = [];
  let same = old !== null;
  for (const key of Object.keys(value)) {
    const had = old !== null && Object.prototype.hasOwnProperty.call(old, key);
    const item = shared(value[key], had ? old[key] : undefined, depth + 1);
    entries.push([key, item]);
    same &&= had && item === old[key];
  }
  // fromEntries defines own keys, so a `__proto__` key stays data.
  return same && entries.length === Object.keys(old).length ? old : freeze(Object.fromEntries(entries));
}

/** Replays JSON Patch ops (add/replace/remove) the native replica already applied, copying only
 *  the containers on each op's path; everything else keeps its frozen identity. */
export function applyPatch(root, ops) {
  // Each copy made here maps to the array it copied, while every op on it appends at its end.
  const fresh = new Map();
  for (const op of ops) {
    if (op.path === '') {
      root = op.op === 'remove' ? freeze({}) : shared(op.value, root);
      continue;
    }
    const tokens = op.path.slice(1).split('/');
    if (op.path.includes('~')) for (let i = 0; i < tokens.length; i++) tokens[i] = tokens[i].replace(/~1/g, '/').replace(/~0/g, '~');
    root = patchAt(root, tokens, 0, op, fresh);
  }
  for (const [container, origin] of fresh) {
    freeze(container);
    if (origin) extensions.set(container, origin);
  }
  return root;
}

function patchAt(node, tokens, i, op, fresh) {
  const key = tokens[i];
  const array = Array.isArray(node);
  if (i === tokens.length - 1) return patchLeaf(node, array, key, op, fresh);
  const slot = array ? Number(key) : key;
  const had = array || has(node, key);
  let child = had ? node[slot] : undefined;
  // The replica creates a missing container on the way, an array before a numeric token.
  if (child === undefined && !array) child = /^\d+$/.test(tokens[i + 1]) ? [] : {};
  const next = patchAt(child, tokens, i + 1, op, fresh);
  if (had && next === node[slot]) return node;
  const copy = mutable(node, fresh);
  if (array) fresh.set(copy, null);
  define(copy, slot, next);
  if (!had) sortKeys(copy);
  return copy;
}

function patchLeaf(node, array, key, op, fresh) {
  if (array) {
    const index = key === '-' ? node.length : Number(key);
    if (op.op === 'remove' && index >= node.length) return node;
    const copy = mutable(node, fresh);
    if (op.op !== 'add' || index < copy.length) fresh.set(copy, null);
    if (op.op === 'add' && index >= copy.length) copy.push(immutable(op.value));
    else if (op.op === 'add') copy.splice(index, 0, immutable(op.value));
    else if (op.op === 'remove') copy.splice(index, 1);
    else {
      while (copy.length < index) copy.push(null);
      copy[index] = shared(op.value, node[index]);
    }
    return copy;
  }
  const had = has(node, key);
  if (op.op === 'remove') {
    if (!had) return node;
    const copy = mutable(node, fresh);
    delete copy[key];
    return copy;
  }
  const value = shared(op.value, had ? node[key] : undefined);
  if (had && value === node[key]) return node;
  const copy = mutable(node, fresh);
  define(copy, key, value);
  if (!had) sortKeys(copy);
  return copy;
}

// The replica's objects iterate in code point order (as its whole tree arrives); a replayed new
// key takes the same place.
function sortKeys(object) {
  const entries = Object.entries(object).sort(([a], [b]) => compareKeys(a, b));
  for (const [key] of entries) delete object[key];
  for (const [key, value] of entries) define(object, key, value);
}

function compareKeys(a, b) {
  for (let i = 0; i < a.length && i < b.length; i++) {
    const x = a.codePointAt(i), y = b.codePointAt(i);
    if (x !== y) return x - y;
    if (x > 0xffff) i++;
  }
  return a.length - b.length;
}

function mutable(node, fresh) {
  if (fresh.has(node)) return node;
  // fromEntries defines own keys, so a `__proto__` key stays data.
  const copy = Array.isArray(node) ? node.slice() : Object.fromEntries(Object.entries(node));
  fresh.set(copy, Array.isArray(node) && frozen.has(node) ? node : null);
  return copy;
}

function define(target, key, value) {
  Object.defineProperty(target, key, { value, writable: true, enumerable: true, configurable: true });
}

// UTF-8 byte length of `JSON.stringify(value)` including surrounding quotes and JSON escapes.
export function jsonStringBytes(value, limit = Infinity) {
  const len = value.length;
  if (len + 2 > limit) return Infinity;
  let bytes = 2;
  for (let i = 0; i < len; i++) {
    const c = value.charCodeAt(i);
    if (c >= 0x20 && c <= 0x7e && c !== 0x22 && c !== 0x5c) {
      bytes += 1;
      continue;
    }
    if (c === 0x22 || c === 0x5c || c === 0x08 || c === 0x0c || c === 0x0a || c === 0x0d || c === 0x09) bytes += 2;
    else if (c < 0x20) bytes += 6;
    else if (c < 0x80) bytes += 1;
    else if (c < 0x800) bytes += 2;
    else if (c >= 0xd800 && c <= 0xdbff && i + 1 < len && (value.charCodeAt(i + 1) & 0xfc00) === 0xdc00) {
      bytes += 4;
      i++;
    } else if (c >= 0xd800 && c <= 0xdfff) bytes += 6;
    else bytes += 3;
    if (bytes > limit) return Infinity;
  }
  return bytes;
}

/** How many bytes `text` is as UTF-8. */
export const utf8Length = text => { let n = 0; for (const ch of text) { const c = ch.codePointAt(0); n += c < 0x80 ? 1 : c < 0x800 ? 2 : c < 0x10000 ? 3 : 4; } return n; };

// View isolates do not require the browser TextEncoder API.
export function utf8Bytes(value, limit) {
  if (value.length > limit) return Infinity;
  if (/^[\x00-\x7f]*$/.test(value)) return value.length;
  let bytes = 0;
  for (const char of value) {
    const c = char.codePointAt(0);
    if (c >= 0xD800 && c <= 0xDFFF) return Infinity;
    bytes += c < 0x80 ? 1 : c < 0x800 ? 2 : c < 0x10000 ? 3 : 4;
    if (bytes > limit) return Infinity;
  }
  return bytes;
}

export function validInputText(value) {
  return typeof value === 'string' && utf8Bytes(value, 65536) <= 65536;
}

// Pasted or dropped files as the page reads them: frozen, `name` only when the platform knew it.
export const hostFiles = files => Object.freeze(files.map(({ path, type, name, size }) =>
  Object.freeze({ path, type, ...(typeof name === 'string' ? { name } : {}), size })));

export const has = (object, key) => Object.prototype.hasOwnProperty.call(object, key);

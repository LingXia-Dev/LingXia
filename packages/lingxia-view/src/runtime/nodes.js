import { render } from './state.js';
import { counted } from './profile.js';
import { cx } from './cx.js';

// JSX produces handles into a per-render arena; a handle from another render is stale.
let arena = [], epoch = 0;
export const brand = Symbol('ui candidate');

export function resetArena() { arena = []; epoch++; }
export function clearArena() { arena = []; }
/** The current render's records; a memo record keeps the one its props point into. */
export const currentArena = () => arena;

/** `[tag, props, children, location]` of a handle from the current render. */
export function readNode(node) {
  const ref = node[brand], offset = ref[1];
  if (ref[0] !== epoch || !arena[offset]) throw Error('VIEW_STALE: candidate from another render');
  return arena[offset];
}

export const isNode = value => Boolean(value && typeof value === 'object' && brand in value);
export const nodeKey = value => isNode(value) ? readNode(value)[1].key : undefined;

function push(record) {
  if (!render.active) throw Error('VIEW_SCOPE: JSX outside render');
  if (arena.length >= 16384) throw Error('VIEW_LIMIT: candidate arena too large');
  counted('h');
  const handle = { [brand]: [epoch, arena.length] };
  arena.push(record);
  return handle;
}

export function h(tag, props, ...children) {
  const { children: supplied, __loc: location, ...attributes } = props ?? {};
  // A numeric id is the commonest list key; it is the same key as its string.
  if (typeof attributes.key === 'number' && Number.isFinite(attributes.key)) attributes.key = String(attributes.key);
  return push([tag, attributes, children.length ? children : supplied === undefined ? [] : [supplied], location]);
}

/** An element's intrinsic tag or component; undefined for anything that is not an element. */
export const elementType = child => isNode(child) ? readNode(child)[0] : undefined;
export const elementKey = child => { const key = nodeKey(child); return key === undefined || key === null ? undefined : String(key); };

const tagName = tag => typeof tag === 'string' ? `<${tag}>` : `<${tag?.name || 'component'}>`;

/** A copy of `element` with `props` over its own; key, children and location stay the original's. */
export function cloneElement(element, props, options) {
  if (!isNode(element)) throw Error('VIEW_PROP: cloneElement takes one element; use childrenToArray first');
  const [tag, own, children, location] = readNode(element);
  if (props === null || typeof props !== 'object' || Array.isArray(props)) throw Error('VIEW_PROP: cloneElement takes a props object');
  if ('key' in props || 'children' in props) throw Error('VIEW_PROP: cloneElement does not change key or children');
  const override = options?.override ?? [];
  if (!Array.isArray(override)) throw Error('VIEW_PROP: cloneElement override takes an array of handler names');
  const merged = { ...own };
  for (const name of Object.keys(props)) {
    // The original's handler is not readable, so it cannot be composed: replacing it must be explicit.
    if ((/^on[A-Z]/.test(name) || /[a-z]Action$/.test(name)) && own[name] !== undefined && !override.includes(name)) {
      throw Error(`VIEW_PROP: cloneElement would replace ${name} on ${tagName(tag)}; pass { override: ["${name}"] } to replace it`);
    }
    merged[name] = name === 'className' ? cx(own.className, props.className) : props[name];
  }
  return push([tag, merged, children, location]);
}

/** `<>…</>` and `<Fragment key>`: its children stand in its place among its parent's. */
export function Fragment() { throw Error('VIEW_FRAGMENT: a fragment is not a component'); }
export const isFragment = value => isNode(value) && readNode(value)[0] === Fragment;

const kept = child => child !== null && child !== undefined && typeof child !== 'boolean' && child !== '';

/**
 * The children a parent lays out, with arrays and fragments opened, each with its identity part:
 * `slot` is its index among the authored children, holes (`cond && <X/>` while false, null)
 * included, and `i.j` inside an array or fragment, so a child that appears or disappears leaves
 * its siblings' identity, local state and semantics alone. Inside a keyed fragment a child is
 * named by the fragment's key and its own key or position instead, so the group moves together.
 */
export function entries(children, prefix = '', scope, depth = 0, result = []) {
  if (depth > 128) throw Error('VIEW_LIMIT: children too deep');
  for (let index = 0; index < children.length; index++) {
    // Sparse arrays keep forEach's meaning: a hole is skipped, not a child.
    if (!(index in children)) continue;
    const child = children[index];
    if (result.length >= 16384) throw Error('VIEW_LIMIT: too many children');
    const slot = prefix ? `${prefix}.${index}` : String(index);
    if (Array.isArray(child)) { entries(child, slot, scope, depth + 1, result); continue; }
    if (isFragment(child)) {
      const record = readNode(child), props = record[1];
      if (props.key !== undefined && typeof props.key !== 'string') throw Error('VIEW_KEY: a key is a string or a number');
      const named = props.key === undefined ? scope : grouped(scope, slot, props.key);
      entries(record[2], props.key === undefined ? slot : '', named, depth + 1, result);
      continue;
    }
    if (!kept(child)) continue;
    const key = nodeKey(child);
    if (!scope) result.push({ child, slot, key });
    else result.push({ child, key: JSON.stringify([scope, key ?? `#${slot}`]) });
  }
  return result;
}
// A keyed fragment inside another one is named by both keys.
const grouped = (scope, slot, key) => scope === undefined ? key : JSON.stringify([scope, key ?? `#${slot}`]);

// Booleans, nullish values and empty strings render nothing, so `{text && <x/>}` is safe.
export function flatten(children) { return entries(children).map(entry => entry.child); }

export function childrenToArray(children) { return flatten([children]); }

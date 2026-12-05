import { pressChange, changeEnd, pressEnd } from './press.js';
import { elements, kindOf, admission, limits, commonProps, authoringRules } from '../generated/contract.js';
import { foldInsets, clearOfFold } from './fold.js';
import { resolveClasses, classGeneration, classesUseSizeClass, classEnvFields, classNodeReads, usesViewportUnits, VIEWPORT_FIELDS } from '../style/classes.js';
import { classElementProblem, gridProblem, gridRefuses, tagHint } from '../style/hints.js';
import { lowerStyle, paintOnly, mergeStyle } from '../style/lower.js';
import { h, readNode, isNode, isFragment, entries } from './nodes.js';
import { render, page } from './state.js';
import { cellOf, local, envOf, scopedSizeClass, noteViewportRead } from './hooks.js';
import { attachRef } from './element.js';
import { located } from './errors.js';
import { pageFamily } from './fonts.js';
import { requestNavigation } from './actions.js';
import { has, validInputText, isFrozen } from './data.js';
import { fieldOptions, field as fieldIds, ignorableFields } from '../generated/wire.js';
import * as check from './validate.js';
import { defaultSeries } from '../style/color.js';
import { dropValue, isolatesRefusals, resetDropped } from './dropped.js';
import { keyPositions } from './keys.js';
import { expand, invokerHandler, interestTrigger, popoverScope, dragClose, scrimMark, presenceStyle, backdropOwner, panelMark } from './toplayer.js';
import { rangeSlider, thumbMark } from './range.js';
import { recall, enter, leave, remember, noteEnv, noteRead } from './memo.js';
import { isProvider, provide } from './context.js';
import { playerName, videoStatus, fullscreenHandler } from './video.js';
import { boxBinding } from './box.js';
import { canvasCell, resolveCanvas, canvasLayout } from './canvas.js';
import { shownInDialog } from './fullscreen.js';
import { fieldText } from './calendar.js';
import { resolveWebView } from './webview.js';
import { controlledSnap, snapSettled } from './snap.js';

const videoFlags = [['videoMuted', 'muted'], ['videoLoop', 'loop']];
const videoEvents = [['loadedmetadata', 'onLoadedMetadata'], ['play', 'onPlay'], ['playing', 'onPlaying'], ['pause', 'onPause'],
  ['waiting', 'onWaiting'], ['seeked', 'onSeeked'], ['timeupdate', 'onTimeUpdate'], ['ended', 'onEnded'], ['error', 'onError'],
  ['ratechange', 'onRateChange'], ['volumechange', 'onVolumeChange'], ['qualitychange', 'onQualityChange']];

const common = new Set(commonProps);
const semanticStates = { pressed: 'statePressed', selected: 'stateSelected', expanded: 'stateExpanded', busy: 'stateBusy', invalid: 'stateInvalid', required: 'stateRequired', checked: 'stateChecked' };
const accepts = (field, tag) => admission.fields[field].includes(kindOf(tag).wire);
const acceptsState = (name, tag) => admission.states[name].includes(kindOf(tag).wire);
// An older host would refuse a field it lacks; an accessibility-only (ignorable) one is left out instead.
const ignorable = new Set(ignorableFields);
const warned = new Set();
function dropped(key) {
  const host = globalThis.__lingxiaViewHost;
  if (!ignorable.has(key) || !host || fieldIds[key] <= host.maxField) return false;
  if (!warned.has(key) && typeof globalThis.__lingxiaWarn === 'function') {
    warned.add(key);
    globalThis.__lingxiaWarn(`VIEW_COMPAT: the native host predates ${key}; it is left out of this page's semantics`);
  }
  return true;
}
// Dev sessions: `showPicker()` on a cell whose editor opens no picker, once per editor.
const warnedPicker = new Set();
function warnNoPicker(identity, tag, keyboard) {
  if (warnedPicker.has(identity) || typeof globalThis.__lingxiaWarn !== 'function') return;
  warnedPicker.add(identity);
  globalThis.__lingxiaWarn(`VIEW_INPUT: showPicker() does nothing on <${tag}${keyboard ? ` type="${keyboard}"` : ''}>; only a date or time editor opens a picker`);
}
// Elements that take input of their own; they may sit inside a pressable control.
const interactiveTags = new Set(['button', 'link', 'checkbox', 'switch', 'radio', 'input', 'textarea', 'select', 'slider', 'webview']);
const bindCodes = { input: 'VIEW_INPUT', textarea: 'VIEW_INPUT', checkbox: 'VIEW_CHECK', switch: 'VIEW_CHECK', slider: 'VIEW_SLIDER', radio: 'VIEW_RADIO', select: 'VIEW_SELECT' };
const optionStyle = ['fontSize', 'fontWeight', 'fontFamily', 'lineHeight', 'color', 'background'];
// A component's id keys its local state and nodes. The compiler stamps each top-level component
// with `__lxid` (module path and declaration name), which survives minification and hot swaps; a
// component without one falls back to its function name, numbered only when names repeat.
const componentIds = new WeakMap(), componentNames = new Map();
let nextHandle = 1;
function componentId(tag) {
  if (typeof tag.__lxid === 'string') return tag.__lxid;
  let id = componentIds.get(tag);
  if (id !== undefined) return id;
  const name = tag.name || 'anonymous';
  const count = (componentNames.get(name) ?? 0) + 1;
  componentNames.set(name, count);
  id = count === 1 ? name : `${name}#${count}`;
  componentIds.set(tag, id);
  return id;
}

const handle = () => nextHandle++;
/** Handles issued so far: a row that issued none holds no callback. */
export const handlesIssued = () => nextHandle;
/** Marks callbacks as issued without issuing one: a recalled subtree carries its own. */
export const skipHandle = () => { nextHandle++; };
const pointerCrossing = ['onPointerEnter', 'onPointerLeave'];
const boxTags = new Set(['view', 'popover', 'text', 'button', 'vector', 'plot', 'scroll', 'canvas']);
const editorKeys = new Set([
  'ArrowUp', 'ArrowDown', 'Enter', 'Escape', 'Home', 'End', 'PageUp', 'PageDown',
  'Backspace', 'Tab', 'Shift+Tab',
  'Mod+B', 'Mod+I', 'Mod+K', 'Mod+1', 'Mod+2', 'Mod+3', 'Mod+4', 'Mod+0', 'Mod+/',
]);
const pointerTags = new Set(['view', 'popover', 'button', 'vector', 'canvas']), pointerAxes = new Set(['x', 'y', 'both']);
const callbackOf = (callback, kind = 'void', isolated = false, press = undefined, site = undefined) => ({ callback, kind, isolated, press, site });

const dataProp = /^data-[a-z][a-z0-9-]*$/;

/** The element's data-* props as `data-*` variants read them: present unless false or nullish. */
function dataOf(props) {
  let data;
  for (const key in props) {
    const value = props[key];
    if (!key.startsWith('data-') || !dataProp.test(key) || value === false || value == null) continue;
    (data ??= {})[key.slice(5)] = value === true ? '' : String(value);
  }
  return data;
}

const linkKeys = ['page', 'tab', 'app', 'url', 'back'];
/** A `<link to>` target: one of `lx.nav.go`'s, or `{ back: n }`. Checked here so a typo fails at render. */
function linkTarget(to, props) {
  if (props.onClick !== undefined || props.popoverTarget !== undefined) throw Error('VIEW_PROP: a link takes to, onClick or popoverTarget, not two');
  if (!to || typeof to !== 'object' || Array.isArray(to)) throw Error('VIEW_PROP: to is a target object');
  const named = linkKeys.filter(key => to[key] !== undefined && !(key === 'page' && to.app !== undefined));
  if (named.length !== 1) throw Error('VIEW_PROP: to names exactly one of page, tab, app, url or back');
  const [key] = named;
  if (key === 'back' ? !Number.isInteger(to.back) || to.back < 1 : typeof to[key] !== 'string' || !to[key])
    throw Error(`VIEW_PROP: to.${key} must be ${key === 'back' ? 'a positive integer' : 'a non-empty string'}`);
  return to;
}

function admit(tag, element, props) {
  let data = 0;
  for (const key in props) {
    if (common.has(key) || has(element.props, key)) continue;
    const value = props[key];
    if (dataProp.test(key)) {
      if (!['string', 'number', 'boolean'].includes(typeof value) && value != null) throw Error(`VIEW_PROP: ${key} must be a string, number or boolean`);
      if (typeof value === 'string' && value.length > 256) throw Error(`VIEW_PROP: ${key} exceeds 256 characters`);
      if (++data > 16) throw Error('VIEW_PROP: more than 16 data-* props');
      continue;
    }
    if (element.binding && (key === 'bind' || key === 'value' || key === 'defaultValue' || key === element.binding.event || key === element.binding.end)) continue;
    throw Error(`VIEW_PROP: ${key} is not a property of <${tag}>${key === 'onPinch' || key === 'onWheel' ? '; wrap it in a <view>' : ''}`);
  }
  if (props.key !== undefined && typeof props.key !== 'string') throw Error('VIEW_PROP: key must be a string');
  if (props['data-testid'] !== undefined && typeof props['data-testid'] !== 'string') throw Error('VIEW_PROP: data-testid must be a string');
  if (props.disabled !== undefined && typeof props.disabled !== 'boolean') throw Error('VIEW_PROP: disabled');
  if (props.style !== undefined && (!props.style || typeof props.style !== 'object' || Array.isArray(props.style))) throw Error('VIEW_PROP: style');
}

const nativeDefaultTags = new Set(['checkbox', 'switch', 'slider', 'select']);

function bind(tag, element, props, identity) {
  const { type, event } = element.binding;
  const code = bindCodes[tag];
  if (props.bind !== undefined) {
    const cell = cellOf(props.bind);
    if (!cell || render.candidate.locals.get(cell.key) !== cell.cell || typeof props.bind.value !== type || props.value !== undefined || props.defaultValue !== undefined)
      throw Error(`${code}: bind requires a mounted ${type} useLocal cell without value or defaultValue`);
    if (props[event] !== undefined && typeof props[event] !== 'function') throw Error(`${code}: ${event}`);
    // The cell takes each change first; a handler beside it hears the change after and may rewrite the cell.
    const binding = props.bind, heard = props[event];
    props.value = binding.value;
    props[event] = heard ? value => { binding.set(value); heard(value); } : value => binding.set(value);
  } else if (props.defaultValue !== undefined && !nativeDefaultTags.has(tag)) {
    if (typeof props.defaultValue !== type) throw Error(`${code}: defaultValue must be ${type}`);
    if (props.value !== undefined) throw Error(`${code}: defaultValue starts a control without value or bind`);
    const binding = local(identity, props.defaultValue, 'default');
    const heard = props[event];
    props.value = binding.value;
    props[event] = heard ? value => { binding.set(value); heard(value); } : value => binding.set(value);
  }
  if (props[event] !== undefined && typeof props[event] !== 'function') throw Error(`${code}: ${event}`);
}

// The lowered style of class-only nodes repeats across a page; it depends on
// nothing but these inputs, so one lowering serves every node that shares them.
const lowered = new Map();
let loweredEnv = null, loweredClasses = classGeneration;
// Keys lowered since the last `takeLowered`, and the lowerings a previous isolate of this module took.
const fresh = new Set();
let seeded = null;
// The only env fields lowering may read: each is in the key, so a seed from another isolate holds.
const loweringFields = ['appearance', 'viewport', 'pointer', 'reducedMotion', 'highContrast', 'insets', 'safeArea', 'keyboard', 'sizeClass', 'hinge'];
// A dialog is raised above the host's bars, so inside it `vh` and the insets are the device's safe
// area, and it keeps to one screen of a dual-screen device.
const loweringEnv = (env, scoped, modal, direction) => {
  const base = Object.fromEntries(loweringFields.map(name => [name, env?.[name]]));
  if (scoped) base.sizeClass = scoped;
  if (modal && base.safeArea) base.insets = base.safeArea;
  const fold = modal ? foldInsets(base, direction === 'rtl') : null;
  if (fold) base.insets = clearOfFold(base.insets, fold, direction === 'rtl');
  return base;
};
// A view's environment is frozen, so its key is computed once per environment, not per node.
let keyedEnv = {}, keyedEnvKey;
function envKey(env) {
  if (env !== keyedEnv) {
    keyedEnv = env;
    keyedEnvKey = JSON.stringify(loweringFields.map(name => env?.[name]));
  }
  return keyedEnvKey;
}

// A list row arrives by index and leaves by its key; `current` is the last child at or past the top.
export function visibleEvent({ items = [], timeStamp }, keys) {
  const shown = items.map(({ id, index, ratio, top }) => Object.freeze(index === undefined
    ? { id: String(id), ratio, top } : { id: keys ? String(keys[index]) : String(index), index, ratio, top }));
  let current = shown[0];
  for (const item of shown) if (item.top <= 0) current = item;
  return Object.freeze({ items: Object.freeze(shown), ...(current ? { current: current.id } : {}),
    timeStamp: typeof timeStamp === 'number' ? timeStamp : Date.now() });
}

/** Lowered styles for the current env once any is new since the last take, as JSON; '' otherwise. */
export function takeLowered() {
  if (!fresh.size) return '';
  fresh.clear();
  // A set this large would not be kept, so it is not serialized either.
  if (lowered.size > 400) return '';
  return JSON.stringify({ env: loweredEnv, entries: [...lowered].filter(([, style]) => portable(style)) });
}

// Whether JSON carries a style unchanged. The only fields it may drop are these, read solely by value.
const droppable = new Set(['children', 'every', 'release', 'descendants']);
function portable(style) {
  return Object.entries(style).every(([name, value]) => value === undefined ? droppable.has(name)
    : name === 'typography' ? Object.entries(value).every(([field, size]) => size === undefined ? field === 'lineHeight' : plainJson(size))
    : plainJson(value));
}

function plainJson(value) {
  if (value === null || typeof value === 'string' || typeof value === 'boolean') return true;
  if (typeof value === 'number') return Number.isFinite(value) && !Object.is(value, -0);
  if (Array.isArray(value)) return value.every(plainJson);
  if (typeof value !== 'object' || Object.getPrototypeOf(value) !== Object.prototype) return false;
  return Object.values(value).every(plainJson);
}

/** Lowerings a previous isolate of this module took; false when `text` is not such a list. */
export function seedLowered(text) {
  let value;
  try { value = JSON.parse(text); } catch { return false; }
  const entry = item => Array.isArray(item) && item.length === 2 && typeof item[0] === 'string' && item[1] !== null && typeof item[1] === 'object';
  if (typeof value?.env !== 'string' || !Array.isArray(value.entries) || !value.entries.every(entry)) return false;
  seeded = value;
  // A module configures its class table before it is seeded, and the seed was taken under that table.
  if (loweredClasses !== classGeneration) {
    loweredClasses = classGeneration;
    loweredEnv = null;
  }
  if (value.env === loweredEnv) for (const [key, style] of value.entries) if (!lowered.has(key)) lowered.set(key, style);
  return true;
}

const warnedClamp = new Set();
const refuseStyle = (name, message) => dropValue(`${message}; ${name} was left off its node`);
export function resetStyleWarnings() { warnedClamp.clear(); resetDropped(); }

function nodeStyle(tag, props, data, extra, inherited, direction, structure, every, sizeClass, identity, modal) {
  if (typeof props.className === 'string') noteEnv(classEnvFields(props.className));
  if (usesViewportUnits(props.style) || usesViewportUnits(extra) || usesViewportUnits(every)) {
    noteViewportRead();
    noteEnv(VIEWPORT_FIELDS);
  }
  // A flat inline style of plain values caches with the classes, keyed by its content: a table's
  // per-column widths would otherwise lower every cell on every render.
  const inline = props.style === undefined ? '' : flatStyleKey(props.style);
  if (inline === null || extra !== undefined || every !== undefined || props.className === undefined) return lowerNodeStyle(tag, props, data, extra, inherited, direction, structure, every, sizeClass, identity, modal);
  const environment = envKey(envOf(render.view));
  if (loweredClasses !== classGeneration) {
    // A new class table: what was lowered, here or by a previous isolate, read the old one.
    loweredClasses = classGeneration;
    seeded = null;
    loweredEnv = null;
  }
  if (environment !== loweredEnv) {
    lowered.clear();
    fresh.clear();
    loweredEnv = environment;
    if (seeded?.env === environment) for (const [key, style] of seeded.entries) lowered.set(key, style);
  }
  // An inherited line height may be a multiplier object; it keys by value, not as "[object Object]".
  // Sibling structure and data-* attributes key it only where its classes read them.
  const reads = classNodeReads(props.className);
  const key = `${tag}\u0000${props.className}\u0000${reads & 2 && data ? JSON.stringify(data) : ''}\u0000${props.disabled === true}\u0000${mixedCheckbox(tag, props)}\u0000${direction}\u0000${sizeClass ?? ''}\u0000${reads & 1 ? (structure ?? []).join(",") : ''}\u0000${inherited.fontSize}\u0000${JSON.stringify(inherited.lineHeight)}\u0000${inherited.fontWeight ?? ''}\u0000${inline}\u0000${modal ? 1 : 0}`;
  let style = lowered.get(key);
  if (!style) {
    style = lowerNodeStyle(tag, props, data, extra, inherited, direction, structure, undefined, sizeClass, identity, modal);
    fresh.add(key);
    if (lowered.size >= 2048) lowered.delete(lowered.keys().next().value);
    lowered.set(key, style);
  } else if (style.clampWarnings?.length && typeof globalThis.__lingxiaWarn === 'function') {
    for (const [name, message] of style.clampWarnings) {
      const warnKey = `${identity ?? ''}\u0000${name}`;
      if (warnedClamp.has(warnKey)) continue;
      warnedClamp.add(warnKey);
      globalThis.__lingxiaWarn(message);
    }
  }
  // Callers may edit the fields of their node (an image's fit moves to its own field).
  return { ...style, fields: { ...style.fields } };
}

// The class token that set `key`, for an error that names what the author wrote.
function authoredClass(className, key, env) {
  for (const token of className.split(/\s+/).filter(Boolean)) {
    const one = resolveClasses(token, env);
    if (one?.base && key in one.base || one?.disabled && key in one.disabled) return token;
  }
  return className;
}

const fieldTags = new Set(['input', 'textarea', 'select']);
const runTags = new Set(['span', 'link']);
const disabledField = { color: 'text-muted', backgroundColor: 'surface-sunken', borderColor: 'line' };
// A player's box is black before its first frame and behind letterboxing, as native players are.
const videoBacking = { backgroundColor: '#000000' };

// `indeterminate:` follows a checkbox's own mixed state.
const mixedCheckbox = (tag, props) => tag === 'checkbox' && props.indeterminate === true;

// Classes, then the parent's child rule, then inline style; `disabled:` replaces the class cascade.
function flatStyleKey(style) {
  if (style === null || typeof style !== 'object') return null;
  let key = '';
  for (const name in style) {
    const value = style[name];
    if (value !== undefined && typeof value !== 'string' && typeof value !== 'number') return null;
    key += `${name}:${value};`;
  }
  return key;
}

function lowerNodeStyle(tag, props, data, extra, inherited, direction, structure, every, sizeClass, identity, modal) {
  const env = { ...loweringEnv(envOf(render.view), sizeClass, modal, direction), direction, structure, data, indeterminate: mixedCheckbox(tag, props) };
  const classes = resolveClasses(props.className, env);
  // A run takes the size of `text-sm` but not the line height paired with it.
  if (classes?.pairedLeading && runTags.has(tag)) delete classes.base.lineHeight;
  const disabled = props.disabled === true;
  // A disabled editor without `disabled:` classes still reads as disabled: muted roles over its classes.
  const muted = disabled && !classes?.disabled && fieldTags.has(tag) ? disabledField : undefined;
  const base = disabled && classes?.disabled ? classes.disabled : classes?.base;
  const stray = base && Object.keys(base).find(key => !kindOf(tag).style.includes(key) && !(props.style && key in props.style));
  if (stray) throw Error(classElementProblem(authoredClass(props.className, stray, env), stray, tag));
  const author = mergeStyle(direction, tag === 'video' ? videoBacking : undefined, extra, base, every, muted, props.style);
  const flexOnly = author?.display === 'grid' && base && gridRefuses(Object.keys(base).filter(key => !(props.style && key in props.style)));
  if (flexOnly) throw Error(gridProblem(authoredClass(props.className, flexOnly, env), flexOnly));
  // A box is a flex column; `flex` alone asks for a row, as `display: flex` does in CSS.
  if ((tag === 'view' || tag === 'page') && (author?.display === 'flex' || author?.display === 'inline-flex') && author.flexDirection === undefined)
    author.flexDirection = 'row';
  const clampWarnings = [];
  const warn = typeof globalThis.__lingxiaWarn === 'function' ? (name, message) => {
    clampWarnings.push([name, message]);
    const key = `${identity ?? ''}\u0000${name}`;
    if (warnedClamp.has(key)) return;
    warnedClamp.add(key);
    globalThis.__lingxiaWarn(message);
  } : undefined;
  const refuse = isolatesRefusals() ? refuseStyle : undefined;
  const { fields, typography } = lowerStyle(tag, author, env, inherited, warn, refuse);
  const states = {};
  const state = (name, wire, allowed, requirement) => {
    const delta = classes?.[name];
    if (!delta || !Object.keys(delta).length) return;
    if (!allowed) throw Error(`VIEW_STYLE: ${name}: requires ${requirement}, not <${tag}>`);
    paintOnly(name, tag, delta);
    states[wire] = lowerStyle(tag, delta, env, { fontSize: typography.fontSize }, undefined, refuse).fields;
  };
  const takesFocus =
    ['button', 'checkbox', 'switch', 'radio', 'slider', 'link', 'select', 'input', 'textarea', 'search', 'link-box'].includes(tag) ||
    props.tabIndex === -1 ||
    props.drag !== undefined ||
    (props.onPointer !== undefined && props['aria-valuenow'] !== undefined) ||
    props.onPinch !== undefined;
  state('focus', 'focus', acceptsState('focus', tag), 'an editor or <select>');
  state('focusVisible', 'focusVisible', acceptsState('focusVisible', tag) && takesFocus, 'an element that takes focus');
  if (!disabled) {
    state('active', 'pressed', acceptsState('pressed', tag), 'a control');
    state('hover', 'hover', true);
  }
  // Presence: the paint an element enters from and leaves toward, with its own transition.
  state('starting', 'starting', true);
  state('exit', 'exit', true);
  // A dialog's backdrop takes its presence from the dialog's `backdrop:` classes and defaults.
  const presence = props[presenceStyle];
  if (presence) for (const name of ['starting', 'exit']) {
    if (!presence[name] || !Object.keys(presence[name]).length) continue;
    paintOnly(`backdrop:${name}`, tag, presence[name]);
    states[name] = lowerStyle(tag, presence[name], env, { fontSize: typography.fontSize }, undefined, refuse).fields;
  }
  state('focusWithin', 'focusWithin', true);
  state('groupActive', 'groupPressed', true);
  // The side of its anchor an anchored popover ended on, after any flip, for it and its subtree.
  for (const side of ['Top', 'Bottom', 'Start', 'End']) {
    const delta = classes?.[`side${side}`];
    if (!delta || !Object.keys(delta).length) continue;
    paintOnly(`side-${side.toLowerCase()}`, tag, delta);
    states[`side${side}`] = lowerStyle(tag, delta, env, { fontSize: typography.fontSize }, undefined, refuse).fields;
  }
  // The core paints `checked:` while the control reads checked, bound or not, and `has-checked:`
  // while a descendant does; each lays over the base before any interaction state.
  const checked = classes?.checked && (disabled ? classes.checked.disabled : classes.checked.base);
  if (checked && Object.keys(checked).length) {
    if (!acceptsState('checked', tag)) throw Error(`VIEW_STYLE: checked: requires a <checkbox>, <switch> or radio option, not <${tag}>`);
    paintOnly('checked', tag, checked);
    states.checked = lowerStyle(tag, checked, env, { fontSize: typography.fontSize }, undefined, refuse).fields;
  }
  if (classes?.hasChecked && Object.keys(classes.hasChecked).length) {
    paintOnly('has-checked', tag, classes.hasChecked);
    states.hasChecked = lowerStyle(tag, classes.hasChecked, env, { fontSize: typography.fontSize }, undefined, refuse).fields;
  }
  if (classes?.backdrop && !props[backdropOwner]) throw Error(`VIEW_STYLE: backdrop: styles the backdrop of a <dialog> or a light-dismiss popover, not <${tag}>`);
  // `has-disabled:` depends on descendants, known once the children resolve.
  const hasDisabled = classes?.hasDisabled && Object.keys(classes.hasDisabled).length ? classes.hasDisabled : undefined;
  if (hasDisabled) paintOnly('has-disabled', tag, hasDisabled);
  const descendants = hasDisabled ? lowerStyle(tag, hasDisabled, env, { fontSize: typography.fontSize }, undefined, refuse).fields : undefined;
  return { fields, states, typography, author, children: classes?.children, every: classes?.every, descendants, release: classes?.release, ...(clampWarnings.length ? { clampWarnings } : {}) };
}

/** The tag `List` renders; page code reaches the list element only through it. */
export const listTag = Object.freeze({});

export function resolveNode(node, identity, depth = 0, parent = {}) {
  if (depth > limits.depth) throw Error('VIEW_LIMIT: children too deep');
  if (node == null || typeof node === 'boolean' || node === '') return null;
  if (typeof node === 'string' || typeof node === 'number') node = h('text', {}, node);
  // A component's fragment (or array): its parent lays the children out in its place.
  if (Array.isArray(node)) return { fragment: entries(node) };
  if (isFragment(node)) return { fragment: entries([node]).map(entry => entry.slot ? { ...entry, slot: entry.slot.slice(2) } : entry) };
  if (!isNode(node)) throw Error('VIEW_ROOT: expected one node');
  const record = readNode(node);
  const authored = record[0], original = record[1], children = record[2], location = record[3];
  // `<List>` renders the list element, which page code cannot name.
  if (authored === 'list') throw located(Error('VIEW_TAG: <list> is not an element; use <List> from @lingxia/view'), `<list>${location ? ` (${location})` : ''}`);
  const tag = authored === listTag ? 'list' : authored;
  // Where a render that never returns was, for VIEW_TIMEOUT.
  if (location) render.site = `${typeof tag === 'function' ? tag.name || '<anonymous>' : `<${tag}>`} (${location})`;
  if (typeof tag === 'function') {
    // A keyed component another component returns has no sibling slot to carry its key; the scope
    // does, so a new key starts fresh state there too.
    const own = original.key === undefined || identity.endsWith(`/key:${JSON.stringify(original.key)}`) ? '' : `/key:${JSON.stringify(original.key)}`;
    const previous = render.scope, scope = `${identity}${own}/component:${componentId(tag)}`, outerPath = render.hookPath;
    render.scope = scope; render.hookPath = [];
    const supplied = children.length === 0 ? undefined : children.length === 1 ? children[0] : children;
    try {
      if (isProvider(tag)) return provide(tag, original, children, parent.contexts,
        (child, contexts) => resolveNode(child, scope, depth + 1, { ...parent, contexts }));
      const recalled = recall(scope, tag, original, children, parent);
      if (recalled !== undefined) return recalled;
      const frame = enter(scope, parent.contexts);
      const outerContexts = render.contexts;
      let result;
      try {
        render.contexts = parent.contexts;
        const output = tag({ ...original, children: supplied });
        render.contexts = outerContexts;
        result = resolveNode(output, scope, depth + 1, parent);
      }
      finally { render.contexts = outerContexts; leave(frame); }
      remember(frame, tag, original, children, parent, result);
      return result;
    }
    catch (error) { throw located(error, `${tag.name || '<anonymous>'}${location ? ` (${location})` : ''}`); }
    finally { render.scope = previous; render.hookPath = outerPath; }
  }
  try {
    // Checked as authored, so a closed popover or dialog fails too; its expanded panel is not re-checked.
    if (!original[panelMark]) authoredRules(tag, original, parent);
    // An open <dialog> or popover becomes a top-layer box; a closed one renders nothing.
    let expansion = expand(tag, original, children, identity, parent);
    if (expansion === null) return null;
    if (tag === 'slider' && (original.values !== undefined || (original.bind !== undefined && original.thumbLabels !== undefined))) expansion = rangeSlider(original);
    if (expansion) {
      const result = resolveNode(expansion.node, identity, depth + 1, { ...parent, extra: undefined, every: undefined, sibling: undefined });
      expansion.finish(result);
      return result;
    }
    return resolveElement(tag, original, children, identity, depth, parent);
  }
  catch (error) { throw located(error, `<${tag}>${location ? ` (${location})` : ''}`); }
}

// The first strong directional character of authored content: Hebrew, Arabic and the other
// right-to-left scripts are rtl, any other letter ltr; `undefined` when there is none.
const rtlScripts = /[\u0590-\u08FF\uFB1D-\uFDFF\uFE70-\uFEFF]/u;
function strongDirection(children, depth = 0) {
  for (const child of Array.isArray(children) ? children : [children]) {
    if (typeof child === 'string') {
      const letter = child.match(/\p{L}/u)?.[0];
      if (letter) return rtlScripts.test(letter) ? 'rtl' : 'ltr';
    } else if (Array.isArray(child) && depth < 32) {
      const found = strongDirection(child, depth + 1);
      if (found) return found;
    } else if (isNode(child) && depth < 32) {
      const found = strongDirection(readNode(child)[2], depth + 1);
      if (found) return found;
    }
  }
  return undefined;
}

// DOM-named accessibility props as the runtime carries them.
const ariaNames = [['aria-label', 'accessibilityLabel'], ['aria-hidden', 'accessibilityHidden'], ['aria-live', 'accessibilityLiveRegion'],
  ['aria-valuenow', 'ariaValueNow'], ['aria-valuemin', 'ariaValueMin'], ['aria-valuemax', 'ariaValueMax'], ['aria-valuetext', 'ariaValueText'],
  ['aria-level', 'ariaLevel'], ['aria-modal', 'ariaModal']];
const ariaStates = [['aria-pressed', 'pressed'], ['aria-selected', 'selected'], ['aria-expanded', 'expanded'], ['aria-busy', 'busy'],
  ['aria-invalid', 'invalid'], ['aria-required', 'required'], ['aria-checked', 'checked']];
function ariaProps(props) {
  for (let i = 0; i < ariaNames.length; i++) {
    const authored = ariaNames[i][0];
    if (!(authored in props)) continue;
    const value = props[authored];
    delete props[authored];
    // An empty name names nothing: it is no label, not an invalid one.
    if (authored === 'aria-label' && typeof value === 'string' && !value.trim()) continue;
    props[ariaNames[i][1]] = value;
  }
  let state;
  for (let i = 0; i < ariaStates.length; i++) {
    const authored = ariaStates[i][0];
    if (props[authored] === undefined) continue;
    (state ??= {})[ariaStates[i][1]] = props[authored];
    delete props[authored];
  }
  if (state) props.accessibilityState = state;
}

function resolveElement(tag, original, children, identity, depth, parent) {
  if (typeof tag !== 'string' || !has(elements, tag)) throw Error(`VIEW_TAG: ${String(tag)}${tagHint(tag)}`);
  // Outside <text> a <link> is a block link: a pressable box of any content.
  const block = tag === 'link' && !parent.inText;
  const kind = block ? 'link-box' : tag;
  const element = kindOf(kind);
  if (block && parent.inBlockLink) throw Error('VIEW_LINK: a block link cannot sit inside another block link');
  const props = { ...original };
  admit(tag, element, props);
  // `data-testid` names the node for automation; it is not one of the data-* variant attributes.
  if (props['data-testid'] !== undefined) { props.testId = props['data-testid']; delete props['data-testid']; }
  ariaProps(props);
  // Controls nest inside a pressable control and take presses in their own bounds; scrolls and webviews do not.
  if (parent.inControl && (tag === 'scroll' || tag === 'list' || tag === 'webview'))
    throw Error(`VIEW_BUTTON: a ${tag === 'webview' ? '<webview>' : 'scroll or list'} cannot sit inside a pressable control`);
  if (element.binding) bind(tag, element, props, identity);
  const editor = tag === 'input' || tag === 'textarea';
  if (props.dir !== undefined && !['ltr', 'rtl', 'auto'].includes(props.dir)) throw Error('VIEW_PROP: dir must be "ltr", "rtl" or "auto"');
  // `dir` overrides the direction inherited from the environment for its subtree. `auto` takes the
  // direction of the content's first strong character, as in HTML; an editor follows its live text.
  const own = props.dir === 'auto' && !editor ? strongDirection(children) : props.dir === 'auto' ? undefined : props.dir;
  if (props.dir === 'auto' && !editor) props.dir = own;
  if (own === undefined && parent.direction === undefined) noteEnv('direction');
  const direction = own ?? parent.direction ?? (envOf(render.view)?.direction === 'rtl' ? 'rtl' : 'ltr');
  const authored = entries(children), flat = authored.map(entry => entry.child);
  // The data-* props as variants and automation read them; nothing below changes them.
  const data = dataOf(props);
  // The root takes the theme's `--font-sans`, as preflight gives the document's root; its classes and style still win.
  const rootFamily = !parent.typography && pageFamily && element.style.includes('fontFamily') ? { fontFamily: pageFamily } : undefined;
  // A memoized component re-renders when a scope its classes' `regular:`/`compact:` read changes.
  const scopedSize = scopedSizeClass(parent.contexts, classesUseSizeClass(props.className));
  const style = nodeStyle(kind, props, data, parent.extra ?? rootFamily, parent.typography ?? { fontSize: 14 }, direction, structure(parent.sibling, flat), parent.every, scopedSize, identity, parent.inDialog || tag === 'dialog');
  const inline = child => typeof child === 'string' || typeof child === 'number';
  if (admission.tags[element.wire].parent === 'text' && !parent.inText) throw Error(`VIEW_TEXT: <${tag}> belongs inside <text>; wrap it in a <text>`);
  if (tag === 'link' && parent.inLink) throw Error('VIEW_TEXT: links do not nest');
  const composed = element.children === 'content' && flat.some(child => !inline(child));
  const runs = element.children === 'runs' && flat.some(child => !inline(child));
  const leaf = element.children === 'text' || (element.children === 'content' && !composed) || (element.children === 'runs' && !runs);
  if (leaf && flat.some(child => typeof child !== 'string' && typeof child !== 'number')) throw Error(`VIEW_CHILD: <${tag}> accepts only text`);
  if (element.children === 'none' && flat.length) throw Error(`VIEW_CHILD: <${tag}> takes no children`);
  const disabled = props.disabled === true;
  // A search field draws its magnifier and search keyboard natively, as its own wire tag.
  const result = { tag: tag === 'input' && props.type === 'search' ? 'search' : element.wire, element: tag, props, fields: style.fields, states: style.states, typography: style.typography,
    identity, text: leaf ? flat.join('') : '', wire: [], handlers: [], children: [] };
  const wire = (key, value) => { if (!dropped(key)) result.wire.push([key, value]); };
  const on = (key, callback, kind, isolated) => result.handlers.push([key, handle(), callbackOf(callback, kind, isolated, undefined, [key, tag, props.testId])]);
  if (disabled) wire('enabled', 0);
  // Declarative `<page title>` sets the page's navigation bar title.
  if (tag === 'page' && props.title !== undefined) {
    if (typeof props.title !== 'string') throw Error('VIEW_PROP: <page> title must be a string');
    // Commit also sends it to the host navigation bar.
    wire('pageTitle', props.title);
  }
  // `bleed` lets a direct child of `<page>` extend to the physical screen edge.
  if (props.bleed !== undefined && props.bleed !== false) {
    if (parent.tag !== 'page') {
      throw Error('VIEW_BLEED_PARENT: bleed is only allowed on direct children of <page>');
    }
    const mode = props.bleed === true ? 'all' : props.bleed;
    if (!['all', 'top', 'bottom', 'horizontal'].includes(mode)) {
      throw Error('VIEW_PROP: bleed must be boolean, "top", "bottom" or "horizontal"');
    }
    wire('bleed', mode);
  }
  // Authored data-* props reach automation (getAttribute, [data-x] selectors), never semantics.
  if (data) wire('dataAttributes', data);
  if (props.dir !== undefined) wire('direction', props.dir);
  semantics(tag, props, wire);
  const refCell = props.ref === undefined ? undefined : attachRef(tag, props, wire);
  if (refCell) {
    const total = (refCell.focusCount ?? 0) + (props.bind !== undefined ? (cellOf(props.bind)?.cell.focus ?? 0) : 0);
    if (total > 0) wire('focusRequest', total);
  }
  if (props.drag !== undefined) dragElement(tag, props, wire, on, style.release, `${identity}#drag`);
  // A snapping scroll's index: `snapIndex` from the page's own state, told back through `onSnapChange`.
  if (tag === 'scroll' && props.snapIndex !== undefined) {
    const { snapIndex, onSnapChange } = props;
    if (!Number.isInteger(snapIndex) || snapIndex < 0) throw Error('VIEW_PROP: snapIndex is a snap point index, an integer from 0');
    if (onSnapChange !== undefined && typeof onSnapChange !== 'function') throw Error('VIEW_PROP: onSnapChange takes a function');
    const key = `${identity}#scroll`;
    wire('snapIndex', controlledSnap(key, snapIndex));
    if (onSnapChange) on('onSnapChange', payload => {
      const index = Number(payload);
      if (!Number.isInteger(index) || index < 0) return;
      snapSettled(key, index, snapIndex, index !== snapIndex ? () => onSnapChange(index) : undefined);
    }, 'text');
  }
  // A snapping scroll's `snapBind`: the index of the snap point it rests on, two-way.
  if (tag === 'scroll' && props.snapBind !== undefined) {
    const cell = props.snapBind, bound = cellOf(cell);
    if (!bound || render.candidate.locals.get(bound.key) !== bound.cell || !Number.isInteger(cell.value) || cell.value < 0)
      throw Error('VIEW_PROP: snapBind on a <scroll> takes a mounted useLocal cell holding a snap index');
    wire('snapIndex', cell.value);
    on('onSnapChange', payload => {
      const index = Number(payload);
      if (Number.isInteger(index) && index >= 0 && cell.value !== index) cell.set(index);
    }, 'text');
  }
  if (props[scrimMark]) wire('dragScrim', 1);
  // A fine pointer crossing the box; a finger never hovers, so touch fires neither.
  for (const key of pointerCrossing) {
    if (props[key] === undefined) continue;
    if (tag !== 'view' && tag !== 'button') throw Error(`VIEW_PROP: ${key} belongs to a <view> or <button>`);
    if (typeof props[key] !== 'function') throw Error(`VIEW_PROP: ${key} takes a function`);
    on(key, props[key]);
  }
  // Where a pointer is over the element; it observes, so a button inside still gets its click.
  // Which props need which is schema.json's rules, checked in authoredRules.
  if (props.onPointer !== undefined || props.pointerAxis !== undefined || props.multiPointer !== undefined) {
    if (!pointerTags.has(tag)) throw Error('VIEW_PROP: onPointer belongs to a <view>, <popover>, <button>, <vector> or <canvas>');
    const { onPointer, pointerAxis = 'both', multiPointer } = props;
    if (onPointer !== undefined && typeof onPointer !== 'function') throw Error('VIEW_PROP: onPointer takes a function');
    if (multiPointer !== undefined && typeof multiPointer !== 'boolean') throw Error('VIEW_PROP: multiPointer is a boolean');
    if (!pointerAxes.has(pointerAxis)) throw Error('VIEW_PROP: pointerAxis must be "x", "y" or "both"');
    if (onPointer !== undefined) on('onPointer', payload => onPointer(Object.freeze(JSON.parse(payload))), 'text');
    if (pointerAxis !== 'both') wire('pointerAxis', pointerAxis);
    if (multiPointer) wire('multiPointer', 1);
  }
  // Zoom gestures and the wheel: each prop declares itself, so the engine arbitrates from the frame alone.
  for (const key of ['onPinch', 'onWheel']) {
    if (props[key] === undefined) continue;
    if (typeof props[key] !== 'function') throw Error(`VIEW_PROP: ${key} takes a function`);
    if (parent.inControl) throw Error(`VIEW_BUTTON: ${key} cannot sit inside a pressable control; put it on a <view> around the control`);
    const handler = props[key];
    on(key, payload => handler(Object.freeze(JSON.parse(payload))), 'text');
  }
  // A grid that pages: PageUp and PageDown ask for the previous or next page (a calendar's month).
  if (props.onPage !== undefined) {
    const { onPage } = props;
    if (typeof onPage !== 'function') throw Error('VIEW_PROP: onPage takes a function');
    on('onPage', direction => onPage(direction), 'text');
  }
  // A request for the element's own menu: a long press, a secondary click, the Menu key.
  if (props.onContextMenu !== undefined) {
    if (!['view', 'button', 'link', 'text'].includes(tag)) throw Error('VIEW_PROP: onContextMenu belongs to a <view>, <button>, <link> or <text>');
    const { onContextMenu } = props;
    if (typeof onContextMenu !== 'function') throw Error('VIEW_PROP: onContextMenu takes a function');
    on('onContextMenu', payload => onContextMenu(Object.freeze(JSON.parse(payload))), 'text');
  }
  // The element's content box once laid out, and after each change.
  // A canvas always hears its layout: `paint` and `onFrame` get the size from it.
  // A handle's `box` reads the same report, on the elements that lay out a box.
  if (props.onLayout !== undefined || props.box !== undefined || tag === 'canvas' || (refCell && boxTags.has(tag))) {
    if (!boxTags.has(tag)) throw Error('VIEW_PROP: onLayout and box belong to a <view>, <popover>, <text>, <button>, <vector>, <plot>, <scroll> or <canvas>');
    const { onLayout } = props;
    if (onLayout !== undefined && typeof onLayout !== 'function') throw Error('VIEW_PROP: onLayout takes a function');
    const binding = props.box === undefined ? undefined : boxBinding(props.box);
    if (props.box !== undefined && !binding) throw Error('VIEW_PROP: box takes the handle useBox() returns');
    const sized = tag === 'canvas' ? canvasCell(props, identity) : undefined;
    on('onLayout', payload => {
      const { width, height, minContentWidth, maxContentWidth } = JSON.parse(payload);
      const size = { width, height, minContentWidth, maxContentWidth }, held = binding?.value;
      if (sized) canvasLayout(sized, width, height);
      if (refCell) refCell.box = Object.freeze(size);
      if (binding && !(held && Object.keys(size).every(key => held[key] === size[key]))) binding.set(size);
      onLayout?.(size);
    }, 'text');
  }
  if (props.inert !== undefined) {
    if (tag !== 'view') throw Error('VIEW_PROP: inert belongs to a <view>');
    if (typeof props.inert !== 'boolean') throw Error('VIEW_PROP: inert is a boolean');
    if (props.inert) wire('inert', 1);
  }
  if (props['aria-actions'] !== undefined) {
    // The ids of the controls behind a swipe row: assistive tech offers them as the row's own actions.
    const ids = typeof props['aria-actions'] === 'string' ? props['aria-actions'].trim().split(/\s+/) : [];
    if (!ids.length || ids.length > 8 || ids.some(id => !id || id.length > 256)) throw Error('VIEW_PROP: aria-actions lists 1..8 element ids');
    wire('ariaActions', ids.join(' '));
  }
  if (props['aria-describedby'] !== undefined) {
    // Elements whose text is read after this one's name: a hint, or the error of an invalid field.
    const ids = typeof props['aria-describedby'] === 'string' ? props['aria-describedby'].trim().split(/\s+/) : [];
    if (!ids.length || ids.length > 8 || ids.some(id => !id || id.length > 256)) throw Error('VIEW_PROP: aria-describedby lists 1..8 element ids');
    wire('ariaDescribedBy', ids.join(' '));
  }
  if (props.id !== undefined) {
    if (typeof props.id !== 'string' || !props.id.length || props.id.length > 256 || /\s/.test(props.id)) throw Error('VIEW_ID: an id is 1..256 characters without spaces');
    wire('elementId', props.id);
  }
  if (tag === 'dialog') {
    if (!props.accessibilityLabel) throw Error('VIEW_A11Y: <dialog> needs an accessible name; add aria-label="…"');
    wire('role', props.role ?? 'dialog');
    wire('modal', 1);
  }
  // Focus reaching or leaving it; a disabled element takes no focus.
  const focusEvents = () => {
    for (const name of ['onFocus', 'onBlur']) {
      if (props[name] === undefined) continue;
      if (typeof props[name] !== 'function') throw Error(`VIEW_PROP: ${name} takes a function`);
      if (!disabled) on(name, props[name], 'focus');
    }
  };
  switch (tag) {
    case 'link': {
      check.label(props.accessibilityLabel, 'VIEW_TEXT');
      if (props.onClick !== undefined && typeof props.onClick !== 'function') throw Error('VIEW_PROP: onClick');
      if (props.accessibilityLabel !== undefined) wire('accessibilityLabel', props.accessibilityLabel);
      const to = props.to === undefined ? undefined : linkTarget(props.to, props);
      if (!to && props.onClick === undefined && props.popoverTarget === undefined && props.interestFor === undefined) throw Error('VIEW_LINK: a <link> needs to, onClick, popoverTarget or interestFor, disabled or not; disabled only stops the press');
      // A menu's navigation row closes its menu as it follows `to`.
      const click = invokerHandler(to ? { ...props, onClick: () => requestNavigation(to) } : props, identity, parent.popovers ?? []);
      interestTrigger(props, identity, parent.popovers ?? []);
      if (props.interestFor !== undefined) wire('interestFor', props.interestFor);
      if (click && !disabled) on('onClick', click, 'press');
      focusEvents();
      break;
    }
    case 'button': {
      check.label(props.accessibilityLabel, 'VIEW_BUTTON');
      if (props.onClick !== undefined && typeof props.onClick !== 'function') throw Error('VIEW_PROP: onClick');
      if (props.accessibilityLabel !== undefined) wire('accessibilityLabel', props.accessibilityLabel);
      const click = invokerHandler(props, identity, parent.popovers ?? []);
      interestTrigger(props, identity, parent.popovers ?? []);
      if (props.interestFor !== undefined) wire('interestFor', props.interestFor);
      if (props.keepsFocus !== undefined && typeof props.keepsFocus !== 'boolean') throw Error('VIEW_PROP: keepsFocus is a boolean');
      if (props.keepsFocus) wire('keepsFocus', 1);
      if (click && !disabled) on('onClick', click, 'press');
      focusEvents();
      break;
    }
    case 'checkbox': case 'switch':
      check.label(props.accessibilityLabel, 'VIEW_CHECK');
      if (props.value !== undefined && typeof props.value !== 'boolean') throw Error('VIEW_CHECK: value must be boolean');
      if (props.accessibilityLabel !== undefined) wire('accessibilityLabel', props.accessibilityLabel);
      // Unbound (no value or bind): the core keeps the checked state and paints it.
      if (props.value !== undefined) wire('checked', +props.value);
      if (props.defaultValue !== undefined) {
        if (typeof props.defaultValue !== 'boolean') throw Error('VIEW_CHECK: defaultValue must be boolean');
        if (props.value !== undefined) throw Error('VIEW_CHECK: defaultValue starts a control without value or bind');
        // The core takes it once per element; a later change does nothing.
        wire('defaultValue', +props.defaultValue);
      }
      if (props.indeterminate !== undefined) {
        if (tag !== 'checkbox' || typeof props.indeterminate !== 'boolean') throw Error('VIEW_CHECK: indeterminate is a boolean on a <checkbox>');
        if (props.indeterminate) wire('mixed', 1);
      }
      // The core sends an unbound control's new value; a controlled press sends none, and on a
      // mixed checkbox it checks, as in the DOM (the page clears `indeterminate`). An unbound
      // control needs the handler even without onChange, or it draws disabled.
      if (!disabled && (props.onChange || props.value === undefined)) {
        const { onChange, value, indeterminate } = props;
        on('onCheckedChange', next => onChange?.(next ?? (indeterminate === true || !value)), 'check');
      }
      break;
    case 'slider': {
      check.slider(props);
      // One thumb of two stops at the other.
      const thumb = props[thumbMark];
      const within = value => !thumb ? value : thumb.upper ? Math.max(value, thumb.other) : Math.min(value, thumb.other);
      const unbound = props.value === undefined;
      if (!unbound) { props.value = within(props.value); wire('sliderValue', props.value); }
      if (props.defaultValue !== undefined) {
        if (!unbound) throw Error('VIEW_SLIDER: defaultValue starts a slider without value or bind');
        // The core takes it once per element; a later change does nothing.
        wire('defaultValue', check.sliderDefault(props));
      }
      for (const [key, name] of [['sliderMin', 'min'], ['sliderMax', 'max'], ['sliderStep', 'step'], ['accessibilityLabel', 'accessibilityLabel']])
        wire(key, props[name]);
      if (thumb) { wire('sliderOther', thumb.other); wire('sliderThumb', thumb.upper ? 'upper' : 'lower'); }
      if (props.secondaryValue !== undefined) wire('sliderSecondary', check.sliderSecondary(props));
      const { onChange, onChangeEnd, onPressChange } = props;
      if (onChangeEnd !== undefined && typeof onChangeEnd !== 'function') throw Error('VIEW_SLIDER: onChangeEnd takes a function');
      // An unbound slider needs the handler even without a callback, or it draws disabled; the core
      // sends it only a changed, snapped value.
      if ((onChange || onChangeEnd || unbound) && !disabled) on('onSliderChange', value => {
        const next = within(check.sliderValue(props, value));
        if (!unbound && next === props.value) return;
        onChange?.(next);
        if (onChangeEnd) changeEnd(identity, next, onChangeEnd);
      }, 'number');
      if (onPressChange !== undefined || onChangeEnd) {
        if (onPressChange !== undefined && typeof onPressChange !== 'function') throw Error('VIEW_SLIDER: onPressChange takes a function');
        const report = pressed => {
          if (onChangeEnd) pressEnd(identity, pressed, onChangeEnd);
          return onPressChange?.(pressed);
        };
        // Kept while disabled: a press that a disable ends still reaches its current callback.
        result.handlers.push(['onSliderPress', handle(),
          callbackOf(() => pressChange(identity, report), 'void', false, { identity, callback: report })]);
      }
      break;
    }
    case 'input': case 'textarea':
      check.label(props.accessibilityLabel, 'VIEW_INPUT');
      if (!validInputText(props.value === undefined ? '' : props.value) || !validInputText(props.placeholder === undefined ? '' : props.placeholder)) throw Error('VIEW_INPUT: invalid text');
      if (props.autoFocus !== undefined && typeof props.autoFocus !== 'boolean') throw Error('VIEW_INPUT: autoFocus');
      const { keyboard, secure, inputFilter } = check.editorKind(tag, props);
      const attributes = check.editor(tag, props, keyboard);
      if (props.onSubmit !== undefined && typeof props.onSubmit !== 'function') throw Error('VIEW_INPUT: onSubmit');
      if (props.accessibilityLabel !== undefined) wire('accessibilityLabel', props.accessibilityLabel);
      // Unbound, the editor keeps the user's text: an empty value would make it controlled.
      if (props.value !== undefined) wire('inputValue', props.value);
      if (props.placeholder !== undefined) wire('placeholder', props.placeholder);
      if (keyboard !== undefined) wire('keyboard', keyboard);
      if (inputFilter !== undefined) wire('inputFilter', inputFilter);
      if (keyboard === 'date' || keyboard === 'time') {
        // Shown in the user's clock and sized to its widest value; the bound value stays ISO.
        const env = envOf(render.view);
        noteEnv(['language', 'hourCycle']);
        const shown = fieldText(keyboard, props.value ?? '', {
          seconds: typeof props.step === 'number' && props.step < 60,
          language: env?.language,
          hourCycle: env?.hourCycle,
        });
        // Unbound, the field shows the user's pick; its width never depends on the value.
        if (props.value !== undefined) wire('displayValue', shown.displayValue);
        wire('sizeText', shown.sizeText);
      }
      if (secure) wire('secure', 1);
      if (props.autoFocus !== undefined) wire('autoFocus', +props.autoFocus);
      // A textarea whose Return key names an action submits instead of breaking the line.
      if (tag === 'textarea' && ['done', 'go', 'search', 'send'].includes(props.enterKeyHint)) wire('submitOnEnter', 1);
      if (props.bind !== undefined && cellOf(props.bind).cell.focus && props.ref === undefined) wire('focusRequest', cellOf(props.bind).cell.focus);
      if (props.bind !== undefined && cellOf(props.bind).cell.selection) wire('selectionRequest', cellOf(props.bind).cell.selection);
      if (props.bind !== undefined && cellOf(props.bind).cell.picker) {
        const request = cellOf(props.bind).cell.picker;
        if (keyboard === 'date' || keyboard === 'time') { if (!disabled && props.readOnly !== true) wire('pickerRequest', request); }
        else warnNoPicker(identity, tag, keyboard);
      }
      for (const [key, value] of attributes) wire(key, value);
      if (tag === 'textarea') {
        const { rows, maxRows } = props;
        const valid = value => value === undefined || (Number.isInteger(value) && value >= 1 && value <= 100);
        if (!valid(rows) || !valid(maxRows) || (maxRows !== undefined && (rows === undefined || maxRows < rows)))
          throw Error('VIEW_INPUT: rows and maxRows are integers 1..100, maxRows needs rows and is at least rows');
        if (rows !== undefined) wire('rows', rows);
        if (maxRows !== undefined) wire('maxRows', maxRows);
      }
      if (!disabled) for (const name of ['onInput', 'onSubmit']) if (props[name]) on(name, props[name], 'text');
      // Keys the page takes from the editor: the map's keys are the capture set.
      if (props.onKeyDown !== undefined) {
        const map = props.onKeyDown, keys = map && typeof map === 'object' ? Object.keys(map) : null;
        if (!keys || !keys.length || keys.some(key => !editorKeys.has(key) || typeof map[key] !== 'function'))
          throw Error(`VIEW_INPUT: onKeyDown maps ${[...editorKeys].join(', ')} to functions`);
        if (!disabled) {
          wire('keyMap', keys.join(' '));
          on('onKeyDown', key => (Object.hasOwn(map, key) ? map[key]() !== false : false), 'key');
        }
      }
      if (props.onSelectionChange !== undefined) {
        if (typeof props.onSelectionChange !== 'function') throw Error('VIEW_INPUT: onSelectionChange takes a function');
        const { onSelectionChange } = props;
        if (!disabled) on('onSelectionChange', payload => {
          const { start, end, caret, rects } = JSON.parse(payload);
          onSelectionChange({ start, end, caret, rects });
        }, 'text');
      }
      if (props.onPaste !== undefined) {
        if (typeof props.onPaste !== 'function') throw Error('VIEW_INPUT: onPaste takes a function');
        if (!disabled && props.readOnly !== true) on('onPaste', props.onPaste, 'paste');
      }
      // The caret entered or left the editor.
      focusEvents();
      break;
    case 'select': {
      check.label(props.accessibilityLabel, 'VIEW_SELECT');
      const options = selectOptions(props);
      if (props.value !== undefined && typeof props.value !== 'string') throw Error('VIEW_SELECT: value must be a string');
      if (props.placeholder !== undefined && !validInputText(props.placeholder)) {
        let got;
        if (typeof props.placeholder === 'number') got = String(props.placeholder);
        else {
          try { got = (JSON.stringify(props.placeholder) ?? typeof props.placeholder).slice(0, 40); }
          catch { got = typeof props.placeholder; }
        }
        throw Error(`VIEW_SELECT: placeholder takes a UTF-8 string up to 65536 bytes; got ${got}`);
      }
      if (props.defaultValue !== undefined && (props.value !== undefined || !options.some(option => option.value === props.defaultValue)))
        throw Error('VIEW_SELECT: defaultValue names an option of a select without value or bind');
      // The core takes the default once per element and shows each later choice itself.
      const chosen = options.find(option => option.value === (props.value ?? props.defaultValue));
      // The box shows the chosen label, else the placeholder in placeholder colour.
      result.text = chosen?.label ?? props.placeholder ?? '';
      if (props.accessibilityLabel !== undefined) wire('accessibilityLabel', props.accessibilityLabel);
      // Unbound (no value or bind): the core keeps the choice and shows its label.
      const unbound = props.value === undefined;
      if (!unbound) wire('inputValue', chosen ? chosen.value : '');
      else if (props.defaultValue !== undefined) wire('defaultValue', props.defaultValue);
      if (props.placeholder !== undefined) wire('placeholder', props.placeholder);
      if (props.endInset !== undefined) {
        if (typeof props.endInset !== 'number' || !Number.isFinite(props.endInset) || props.endInset < 0) {
          throw Error('VIEW_SELECT: endInset must be a non-negative number');
        }
        wire('endInset', props.endInset);
      }
      wire('selectOptions', options);
      // The core sends an unbound select only a new choice; without onChange it still needs the handler.
      if ((props.onChange || unbound) && !disabled) {
        const { onChange } = props;
        on('onSelect', value => { if (unbound || value !== props.value) onChange?.(value); }, 'text');
      }
      break;
    }
    case 'image':
      check.image(props);
      wire('imageSrc', props.src);
      if (props.alt !== undefined) wire('imageAlt', props.alt);
      if (props.retryKey !== undefined) wire('imageRetryKey', props.retryKey);
      if (props.placeholder !== undefined) wire('imagePlaceholder', props.placeholder);
      if (props.onLoad) on('onImageLoad', props.onLoad, 'void', true);
      if (props.onError) on('onImageError', props.onError, 'void', true);
      break;
    case 'video': {
      check.video(props);
      const name = props.player === undefined ? undefined : playerName(props.player);
      if (props.player !== undefined && name === undefined) throw Error('VIEW_VIDEO: player takes the handle useVideo() returns');
      const source = props.src ?? props.sources;
      if (source === undefined && name === undefined) throw Error(`VIEW_PROP: ${authoringRules.exclusive.videoSource.missing}`);
      if (props.src !== undefined) wire('videoSrc', props.src);
      if (props.sources !== undefined) wire('videoSources', props.sources.map(({ src, label }) => ({ src, label })));
      // A named player is the page's; a bare <video> owns one keyed by its place in the tree.
      wire('videoPlayer', name === undefined ? `el:${identity}` : `name:${name}`);
      if (name !== undefined && parent.inDialog) shownInDialog(name);
      if (props.poster !== undefined) wire('videoPoster', props.poster);
      // Without autoPlay a player waits on its first frame, as HTML's; `paused` wins over it.
      if (source !== undefined) wire('videoPaused', +(props.paused ?? !props.autoPlay));
      for (const [key, prop] of videoFlags) if (props[prop] !== undefined) wire(key, +props[prop]);
      if (props.playbackRate !== undefined) wire('videoRate', props.playbackRate);
      if (props.volume !== undefined) wire('videoVolume', props.volume);
      if (props.accessibilityLabel !== undefined) { check.label(props.accessibilityLabel, 'VIEW_VIDEO'); wire('accessibilityLabel', props.accessibilityLabel); }
      if (name !== undefined && props.onFullscreenChange !== undefined) {
        if (typeof props.onFullscreenChange !== 'function') throw Error('VIEW_VIDEO: onFullscreenChange takes a function');
        fullscreenHandler(name, props.onFullscreenChange);
      }
      const handlers = videoEvents.filter(([, prop]) => props[prop]);
      if (name !== undefined || handlers.length) on('onVideoEvent', payload => {
        const { status, events, timeStamp = Date.now() } = JSON.parse(payload);
        if (name !== undefined) videoStatus(name, status);
        for (const { type, ...detail } of events) {
          const handler = props[videoEvents.find(([event]) => event === type)?.[1]];
          if (handler) handler(Object.freeze({ ...(type === 'error' ? status.error : detail), timeStamp }));
        }
      }, 'text', true);
      break;
    }
    case 'webview':
      check.webview(props);
      wire('accessibilityLabel', props.accessibilityLabel);
      resolveWebView(props, identity, parent, wire, on);
      break;
    case 'canvas': {
      check.label(props.accessibilityLabel, 'VIEW_CANVAS', true);
      wire('accessibilityLabel', props.accessibilityLabel);
      wire('canvasDrawing', resolveCanvas(props, identity));
      break;
    }
    case 'vector': {
      const fit = result.fields.imageFit; delete result.fields.imageFit;
      wire('vectorSource', check.vector(props, fit));
      break;
    }
    case 'plot': {
      check.plot(props);
      wire('plotValues', props.values); wire('plotKind', props.kind);
      wire('plotColors', check.plotColors(props.colors, defaultSeries)); wire('accessibilityLabel', props.accessibilityLabel);
      for (const name of ['smooth', 'area']) if (props[name] !== undefined) wire(`plot${name[0].toUpperCase()}${name.slice(1)}`, +props[name]);
      for (const [key, name] of [['plotDomainMin', 'domainMin'], ['plotDomainMax', 'domainMax'], ['plotMarkerEmphasisScale', 'markerEmphasisScale'], ['plotSelectedIndex', 'selectedIndex']])
        if (props[name] !== undefined) wire(key, props[name]);
      if (props.pieLayout !== undefined) wire('plotPieLayout', props.pieLayout);
      if (props.onSelect) { const { onSelect, values } = props; on('onPlotSelect', index => {
        if (Number.isInteger(index) && index >= -1 && index < values.length) onSelect(index);
      }, 'number'); }
      const count = props.values.length, points = (count - 1) * (props.smooth ? 8 : 1) + 1;
      result.plotWork = props.kind === 'pie' ? 256 + count : props.kind === 'line'
        ? points * (props.area ? 2 : 1) + 2 * count + (props.area ? 2 : 0) : 8 * count;
      break;
    }
    case 'radio':
      check.label(props.accessibilityLabel, 'VIEW_RADIO');
      if (props.value !== undefined && (typeof props.value !== 'string' || props.value.length > 256)) throw Error('VIEW_RADIO: invalid value');
      if (props.accessibilityLabel !== undefined) wire('accessibilityLabel', props.accessibilityLabel);
      result.children = radioOptions(props, identity, result.fields, disabled);
      break;
  }
  if (tag === 'scroll' || tag === 'list') for (const name of ['onReachStart', 'onReachEnd']) {
    if (props[name] === undefined) continue;
    if (typeof props[name] !== 'function') throw Error(`VIEW_PROP: ${name}`);
    on(name, props[name]);
  }
  if ((tag === 'scroll' || tag === 'list') && props.onScrollEdge !== undefined) {
    const { onScrollEdge } = props;
    if (typeof onScrollEdge !== 'function') throw Error('VIEW_PROP: onScrollEdge takes a function');
    on('onScrollEdge', payload => {
      const { edge, at } = JSON.parse(payload);
      if ((edge === 'start' || edge === 'end') && typeof at === 'boolean') onScrollEdge(Object.freeze({ edge, at }));
    }, 'text');
  }
  if ((tag === 'scroll' || tag === 'list') && props.onVisibleChange !== undefined) {
    const { onVisibleChange, itemKeys } = props;
    if (typeof onVisibleChange !== 'function') throw Error('VIEW_PROP: onVisibleChange takes a function');
    on('onVisibleChange', payload => onVisibleChange(visibleEvent(JSON.parse(payload), tag === 'list' ? itemKeys : undefined)), 'text');
  }
  if (tag === 'list') {
    check.listKeys(props);
    result.list = listState(props, identity, direction, parent.contexts);
    render.lists++;
  } else if (runs) {
    // Nested spans flatten into one run list; inner runs layer over the outer span's style.
    const extra = tag === 'span' || tag === 'link' ? style.author : undefined;
    // A popover or dialog a run's component returns beside it takes no inline space: it is lifted
    // out and placed after the paragraph, where the top layer draws it anyway.
    const lifted = [];
    const runOf = (child, slot, key, inFragment, nesting) => {
      if (nesting > 128) throw Error('VIEW_LIMIT: children too deep');
      const part = slot === undefined ? `key:${JSON.stringify(key)}` : `position:${slot}`;
      const run = resolveNode(inline(child) ? h('span', {}, child) : child, `${identity}/${tag}/${part}`, depth + 1, {
        tag, typography: style.typography, direction, extra, inText: true, inControl: parent.inControl, inLink: parent.inLink || tag === 'link',
        inDialog: parent.inDialog, popovers: parent.popovers, contexts: parent.contexts,
      });
      if (run === null) return [];
      if (run.fragment) return run.fragment.flatMap(inner => key === undefined
        ? runOf(inner.child, inner.slot === undefined ? undefined : `${slot}.${inner.slot}`, inner.key, true, nesting + 1)
        : runOf(inner.child, undefined, JSON.stringify([key, inner.key ?? `#${inner.slot}`]), true, nesting + 1));
      if (run.lifted) lifted.push(...run.lifted);
      if (run.wire.some(([name]) => name === 'topLayer')) { lifted.push(run); return []; }
      if (inFragment && run.element !== 'span' && run.element !== 'link')
        throw Error(`VIEW_TEXT: a component inside <${tag}> returns a <${run.element}> beside its text; with text it may return <span>, <link>, a popover or a <dialog>`);
      return (run.element === 'span' || run.element === 'link') && run.children.length ? run.children : [run];
    };
    result.children = flat.flatMap((child, position) => runOf(child, authored[position].slot, authored[position].key, false, 0));
    if (lifted.length) result.lifted = lifted;
    // A styled link becomes consecutive link pieces sharing one handle, label and pressed style.
    if (tag === 'link') result.children = result.children.map((piece, i) => ({
      ...piece, tag: 'link', element: 'link', states: result.states, handlers: result.handlers.map(entry => [...entry]),
      // The first piece stands for the whole link, so it answers to the link's test id.
      props: i === 0 && props.testId !== undefined ? { ...piece.props, testId: props.testId } : piece.props,
      wire: [...piece.wire, ...result.wire.filter(([key]) => i === 0 || key !== 'accessibilityLabel')],
    }));
  } else if (!leaf && tag !== 'radio') {
    // Placed children and, for unkeyed ones, the slot they were authored at.
    const keys = new Set(), last = flat.length - 1, placed = [], slots = [];
    const place = ({ child, slot: at, key }, position, nesting) => {
      if (nesting > 128) throw Error('VIEW_LIMIT: children too deep');
      if (key !== undefined && typeof key !== 'string') throw Error('VIEW_KEY: expected string');
      if (key !== undefined && keys.has(key)) throw Error(`VIEW_KEY: duplicate sibling key ${JSON.stringify(key)} under <${tag}>`);
      if (key !== undefined) keys.add(key);
      const part = key === undefined ? `position:${at}` : `key:${JSON.stringify(key)}`;
      const node = resolveNode(child, `${identity}/${tag}/${part}`, depth + 1, {
        tag, typography: style.typography, direction, extra: position < last ? style.children : undefined, every: style.every,
        sibling: { index: position, count: flat.length },
        inControl: parent.inControl || admission.tags[element.wire].children === 'content',
        inBlockLink: parent.inBlockLink || block,
        inDialog: parent.inDialog || tag === 'dialog',
        popovers: props[popoverScope] ?? parent.popovers, contexts: parent.contexts,
      });
      // A component's fragment opens in its place, named under the component's slot or key.
      if (node?.fragment) {
        for (const inner of node.fragment) place(key === undefined
          ? { ...inner, slot: inner.slot === undefined ? undefined : `${at}.${inner.slot}`, key: inner.key }
          : { child: inner.child, key: JSON.stringify([key, inner.key ?? `#${inner.slot}`]) }, position, nesting + 1);
        return;
      }
      if (node === null) return;
      if (key === undefined) { placed.push(node); slots.push(at); }
      else {
        // Inside a keyed fragment the wire key is the composed one native names the node by.
        placed.push(node.props.key === key ? node : { ...node, props: { ...node.props, key } });
        slots.push(undefined);
      }
      for (const layer of liftedFrom(node, key === undefined ? `position:${at}` : `key:${key}`)) { placed.push(layer); slots.push(undefined); }
    };
    for (let position = 0; position < authored.length; position++) place(authored[position], position, 0);
    result.children = placed;
    // A pressable control around nothing but another control adds a second target for one action.
    if ((tag === 'button' || tag === 'checkbox') && result.children.length === 1 && interactiveTags.has(result.children[0].tag))
      throw Error(`VIEW_BUTTON: <${tag}> holds only a <${result.children[0].tag}>; put the action on that control`);
    // Native names an unkeyed child by its rendered position; where a hole moved it, send the slot.
    for (let ordinal = 0; ordinal < placed.length; ordinal++) {
      const at = slots[ordinal];
      if (at !== undefined && at !== String(ordinal)) placed[ordinal] = { ...placed[ordinal], slot: at };
    }
  }
  if (style.descendants && result.children.some(holdsDisabled)) Object.assign(result.fields, style.descendants);
  return result;
}

/** The top-layer parts a paragraph lifted out, keyed by where each sits so it keeps its place as others open and close. */
export function liftedFrom(node, part) {
  return (node.lifted ?? []).map(layer => ({ ...layer, props: { ...layer.props, key: `lx-lifted:${part}${layer.identity.slice(node.identity.length)}` } }));
}

// Whether a resolved node or one below it is disabled.
const holdsDisabled = node => node.props?.disabled === true || (node.children ?? []).some(holdsDisabled);

// The structural pseudo-classes a node matches: position among its siblings, or no content.
function structure(sibling, flat) {
  const out = flat.length ? [] : ['empty'];
  if (!sibling) return out;
  const { index, count } = sibling;
  if (index === 0) out.push('first');
  if (index === count - 1) out.push('last');
  if (count === 1) out.push('only');
  out.push(index % 2 === 0 ? 'odd' : 'even');
  return out;
}

// A progressbar's amount: `aria-valuenow` within min (0) and max (100); without it, indeterminate.
function progressValues(role, props, wire, tag) {
  const { ariaValueNow: now, ariaValueMin: min, ariaValueMax: max, ariaValueText: text } = props;
  if (now === undefined && min === undefined && max === undefined && text === undefined) return;
  // A slider has its own value and range; it may only say how the value reads.
  if (tag === 'slider' && now === undefined && min === undefined && max === undefined) {
    if (typeof text !== 'string') throw Error('VIEW_PROP: aria-valuetext must be a string');
    wire('ariaValueText', text);
    return;
  }
  // An `onPointer` element reports the value its handler steps.
  // A combobox says what is chosen; it has no number.
  if (role === 'combobox') {
    if (typeof text !== 'string') throw Error('VIEW_PROP: aria-valuetext must be a string');
    wire('ariaValueText', text);
    return;
  }
  const number = (value, name) => {
    if (value !== undefined && (typeof value !== 'number' || !Number.isFinite(value))) throw Error(`VIEW_PROP: ${name} must be a finite number`);
  };
  number(now, 'aria-valuenow'); number(min, 'aria-valuemin'); number(max, 'aria-valuemax');
  if ((min ?? 0) >= (max ?? 100)) throw Error('VIEW_PROP: aria-valuemin must be below aria-valuemax');
  if (text !== undefined && typeof text !== 'string') throw Error('VIEW_PROP: aria-valuetext must be a string');
  if (now !== undefined) wire('ariaValueNow', now);
  if (min !== undefined) wire('ariaValueMin', min);
  if (max !== undefined) wire('ariaValueMax', max);
  if (text !== undefined) wire('ariaValueText', text);
}

// schema.json `rules`: where a role goes, what an element's role allows and what a prop needs.
// A prop that is present but empty counts as absent, as an empty aria-label names nothing.
const present = value => value !== undefined && value !== false && !(typeof value === 'string' && !value.trim());
const breaks = (rule, kind, role, props) => (rule.tags && !rule.tags.includes(kind)) || (rule.role && !rule.role.includes(role))
  || rule.with?.some(name => !present(props[name])) || (rule.not && Object.keys(rule.not).some(name => rule.not[name].includes(props[name])))
  || rule.any?.every(alternative => breaks(alternative, kind, role, props))
  || rule.without?.some(name => present(props[name]));
function authoredRules(tag, props, parent) {
  if (typeof tag !== 'string' || !has(elements, tag)) return;
  const kind = tag === 'link' && !parent.inText ? 'link-box' : tag;
  // A run inside <text> takes only its run props; the <text> carries the rest.
  const run = has(authoringRules.run, kind) ? authoringRules.run[kind] : undefined;
  if (run) for (const key in props)
    if (props[key] !== undefined && common.has(key) && !run.includes(key)) throw Error(`VIEW_PROP: <${tag}> is a run of its <text>; put ${key} on the <text>`);
  const only = authoringRules.elementRole[kind];
  const role = props.role ?? only?.implied;
  if (props.role !== undefined) {
    // A role's own rule names where it goes, which says more than the element's list.
    for (const rule of has(authoringRules.role, role) ? authoringRules.role[role] : [])
      if (breaks(rule, kind, role, props)) throw Error(`VIEW_PROP: ${rule.error}`);
    if (only && !only.roles.includes(props.role)) throw Error(`VIEW_PROP: ${only.error}`);
  }
  for (const name in authoringRules.prop) {
    const value = props[name];
    if (value === undefined) continue;
    for (const rule of authoringRules.prop[name])
      if ((!rule.on || rule.on.includes(kind)) && (!('value' in rule) || rule.value === value) && breaks(rule, kind, role, props)) throw Error(`VIEW_PROP: ${rule.error}`);
  }
}

function semantics(tag, props, wire) {
  const { role, headingLevel, ariaLevel, accessibilityHidden, accessibilityLiveRegion } = props;
  if (role !== undefined) {
    if (!fieldOptions.role.includes(role)) throw Error(`VIEW_PROP: role must be one of ${fieldOptions.role.join(', ')}`);
    // A <dialog> wires its own role.
    if (tag !== 'dialog') wire('role', role);
  }
  if (props.ariaModal !== undefined) {
    if (typeof props.ariaModal !== 'boolean') throw Error('VIEW_PROP: aria-modal is a boolean');
    if (tag !== 'dialog' && props.ariaModal) wire('modal', 1);
  }
  progressValues(role, props, wire, tag);
  const idOf = name => {
    const value = props[name];
    if (typeof value !== 'string' || !value.length || value.length > 256 || /\s/.test(value)) throw Error(`VIEW_ID: ${name} names an element id`);
    return value;
  };
  if (props['aria-activedescendant'] !== undefined) {
    wire('ariaActiveDescendant', idOf('aria-activedescendant'));
  }
  if (props['aria-controls'] !== undefined || props['aria-autocomplete'] !== undefined) {
    if (props['aria-controls'] !== undefined) {
      const ids = typeof props['aria-controls'] === 'string' ? props['aria-controls'].trim().split(/\s+/) : [];
      if (!ids.length || ids.length > 8 || ids.some(id => !id || id.length > 256)) throw Error('VIEW_ID: aria-controls lists 1..8 element ids');
      wire('ariaControls', ids.join(' '));
    }
    if (props['aria-autocomplete'] !== undefined) {
      if (!['list', 'none'].includes(props['aria-autocomplete'])) throw Error('VIEW_PROP: aria-autocomplete is "list" or "none"');
      wire('ariaAutocomplete', props['aria-autocomplete']);
    }
  }
  const current = props['aria-current'];
  if (current !== undefined && current !== false) {
    if (current !== true && current !== 'page' && current !== 'step') throw Error('VIEW_PROP: aria-current is "page", "step" or a boolean');
    wire('ariaCurrent', String(current));
  }
  if (headingLevel !== undefined) {
    if (!Number.isInteger(headingLevel) || headingLevel < 1 || headingLevel > 6) throw Error('VIEW_PROP: headingLevel is an integer 1..6');
    wire('headingLevel', headingLevel);
  }
  if (ariaLevel !== undefined) {
    if (!Number.isInteger(ariaLevel) || ariaLevel < 1 || ariaLevel > 32) throw Error('VIEW_PROP: aria-level is an integer 1..32');
    wire('ariaLevel', ariaLevel);
  }
  if (props.tabIndex !== undefined) {
    if (props.tabIndex !== -1) throw Error('VIEW_PROP: tabIndex must be -1');
    wire('tabIndex', -1);
  }
  if (accessibilityHidden !== undefined) {
    if (typeof accessibilityHidden !== 'boolean') throw Error('VIEW_PROP: aria-hidden must be boolean');
    if (accessibilityHidden) wire('accessibilityHidden', 1);
  }
  if (accessibilityLiveRegion !== undefined) {
    if (!fieldOptions.accessibilityLiveRegion.includes(accessibilityLiveRegion)) throw Error('VIEW_PROP: aria-live must be off, polite or assertive');
    wire('accessibilityLiveRegion', accessibilityLiveRegion);
  }
  const { accessibilityState: state } = props;
  if (state !== undefined) {
    if (!state || typeof state !== 'object' || Array.isArray(state)) throw Error('VIEW_PROP: accessibilityState must be an object');
    for (const [name, value] of Object.entries(state)) {
      if (!has(semanticStates, name)) throw Error(`VIEW_PROP: accessibilityState.${name}; known: ${Object.keys(semanticStates).join(', ')}`);
      if (value === undefined) continue;
      // Partly checked: announced as mixed, on a checkbox item only.
      if (name === 'checked' && value === 'mixed') {
        wire(semanticStates[name], 0); wire('mixed', 1);
        continue;
      }
      if (typeof value !== 'boolean') throw Error(`VIEW_PROP: aria-${name} must be boolean`);
      wire(semanticStates[name], +value);
    }
  }
  // Containers and text take a label here; controls wire their own.
  if (['view', 'page', 'text', 'dialog', 'popover', 'list'].includes(tag) && props.accessibilityLabel !== undefined) {
    check.label(props.accessibilityLabel, 'VIEW_PROP');
    wire('accessibilityLabel', props.accessibilityLabel);
  }
}

// `drag="x|y"`: the host moves the element with the finger between its snap points (offsets
// from where layout put it, px or % of its own size) and springs it to one on release.
const dragPoint = /^-?\d+(\.\d+)?%$/;
function dragElement(tag, props, wire, on, release, key) {
  const { drag: axis, dragSnapPoints: points = [0], snapBind: cell, snapIndex, onSnapChange, onDragStart, onDragEnd } = props;
  if (axis !== 'x' && axis !== 'y') throw Error('VIEW_PROP: drag is "x" or "y"');
  if (!Array.isArray(points) || !points.length || points.length > limits.dragSnapPoints ||
      points.some(point => typeof point === 'number' ? !Number.isFinite(point) || Math.abs(point) > limits.styleNumber
        : typeof point !== 'string' || !dragPoint.test(point) || Math.abs(parseFloat(point)) > 1000))
    throw Error(`VIEW_PROP: dragSnapPoints are 1..${limits.dragSnapPoints} offsets in px or %`);
  if (tag !== 'dialog' && tag !== 'button' && !props.accessibilityLabel)
    throw Error('VIEW_A11Y: an element with drag needs aria-label, so assistive tech can move it');
  for (const [name, value] of [['onDragStart', onDragStart], ['onDragEnd', onDragEnd], ['onSnapChange', onSnapChange]])
    if (value !== undefined && typeof value !== 'function') throw Error(`VIEW_PROP: ${name}`);
  let index = 0;
  if (cell !== undefined) {
    const bound = cellOf(cell);
    if (!bound || render.candidate.locals.get(bound.key) !== bound.cell || typeof cell.value !== 'number')
      throw Error('VIEW_PROP: bind on a drag element takes a mounted number useLocal cell');
    index = cell.value;
  } else if (snapIndex !== undefined) index = snapIndex;
  if (!Number.isInteger(index) || index < 0 || index >= points.length) throw Error('VIEW_PROP: the bound snap index is out of range');
  const sent = cell === undefined && snapIndex !== undefined ? controlledSnap(key, index) : index;
  wire('drag', { axis, points, index: sent, ...(release ? { release } : {}) });
  const close = props[dragClose];
  on('onDragEvent', payload => {
    const event = JSON.parse(payload);
    if (event.phase === 'start') onDragStart?.();
    else if (event.phase === 'end') onDragEnd?.({ index: event.index, velocity: event.velocity });
    else if (event.phase === 'settle' && Number.isInteger(event.index) && event.index >= 0 && event.index < points.length) {
      if (cell !== undefined && cell.value !== event.index) cell.set(event.index);
      else if (snapIndex !== undefined) {
        snapSettled(key, event.index, index, onSnapChange && event.index !== index ? () => onSnapChange(event.index) : undefined);
      } else if (onSnapChange && event.index !== index) onSnapChange(event.index);
      // A dialog that came to rest wholly off screen is dismissed.
      if (event.hidden === true) close?.();
    }
  }, 'text');
}

// A select's options, validated like a radio group's and sent whole.
function selectOptions(props) {
  if (!Array.isArray(props.options) || !props.options.length || props.options.length > 64) throw Error('VIEW_SELECT: expected 1..64 options');
  const values = new Set();
  return props.options.map(option => {
    if (!option || typeof option !== 'object' || Object.keys(option).some(k => !['value', 'label', 'disabled', 'data-testid'].includes(k)) ||
        typeof option.value !== 'string' || !option.value.length || option.value.length > 256 || values.has(option.value) ||
        typeof option.label !== 'string' || !validInputText(option.label) || (option.disabled !== undefined && typeof option.disabled !== 'boolean'))
      throw Error('VIEW_SELECT: invalid or duplicate option');
    values.add(option.value);
    return option.disabled ? { value: option.value, label: option.label, disabled: true } : { value: option.value, label: option.label };
  });
}

function radioOptions(props, identity, fields, disabled) {
  if (!Array.isArray(props.options) || !props.options.length || props.options.length > 64) throw Error('VIEW_RADIO: expected 1..64 options');
  const values = new Set();
  const style = Object.fromEntries(Object.entries(fields).filter(([name]) => optionStyle.includes(name)));
  return props.options.map(option => {
    if (!option || typeof option !== 'object' || Object.keys(option).some(k => !['value', 'label', 'disabled', 'data-testid'].includes(k)) ||
        typeof option.value !== 'string' || !option.value.length || option.value.length > 256 || values.has(option.value) ||
        typeof option.label !== 'string' || (option.disabled !== undefined && typeof option.disabled !== 'boolean') ||
        (option['data-testid'] !== undefined && typeof option['data-testid'] !== 'string')) throw Error('VIEW_RADIO: invalid or duplicate option');
    values.add(option.value);
    const { value } = option, selected = props.value === value, enabled = !disabled && option.disabled !== true;
    const child = { tag: 'radio-option', element: 'radio-option', identity: `${identity}/radio/key:${JSON.stringify(value)}`,
      props: { key: value, testId: option['data-testid'] }, fields: style, states: {}, text: option.label,
      wire: [...(enabled ? [] : [['enabled', 0]]), ['checked', +selected]], handlers: [], children: [] };
    if (enabled && props.onChange) child.handlers.push(['onCheckedChange', handle(), callbackOf(() => { if (!selected) return props.onChange(value); })]);
    return child;
  });
}

/** The committed list's pure rows a full render may reuse, when nothing they were built from changed:
 *  over new items (a patched, filtered or grown array), a row whose frozen item is the same object
 *  at the same index stands. */
function reusableRows(old, props, rowEnv, direction) {
  const source = props.row?.__lxRows, before = old?.rowSource;
  if (!source || !before || before.site !== source.site || before.height !== source.height ||
      old.rowEnv !== rowEnv || old.direction !== direction || !old.pure?.size) return null;
  const same = before.items === source.items;
  const rows = new Map();
  // Under a new count, the old and new last rows change `last:`/`only:`, so they render again.
  const recount = old.count !== props.count;
  for (const i of old.pure) {
    if (!old.cache.has(i) || i >= props.count || (recount && (i === old.count - 1 || i === props.count - 1))) continue;
    const item = source.items[i];
    if (same || (item === before.items[i] && isFrozen(item))) rows.set(i, old.cache.get(i));
  }
  return rows.size ? { rows, typography: old.typography } : null;
}

// Rows render after resolution, so the list keeps the direction and providers they sit under.
function listState(props, identity, direction, contexts) {
  const old = page.committed?.lists.get(identity);
  const rowSource = props.row?.__lxRows, rowEnv = rowSource ? JSON.stringify(envOf(render.view) ?? null) : undefined;
  // Rows render later, against the whole environment.
  if (rowSource) {
    noteViewportRead();
    noteEnv('*');
  }
  const anchor = props.anchor === undefined ? null : JSON.stringify(props.anchor);
  // Row state is remapped by key only when there is some; a fresh list needs no positions.
  const positions = props.itemKeys && old?.states?.size ? keyPositions(props.itemKeys) : null;
  const states = positions
    ? new Map([...(old?.states ?? [])].flatMap(([, state]) => positions.has(state.key) ? [[positions.get(state.key), state]] : []))
    : new Map([...(old?.states ?? [])].filter(([i]) => i < props.count));
  const anchorChanged = Boolean(old && old.count === props.count && anchor !== null && anchor !== old.anchor);
  if (anchorChanged && !props.anchor.duration) render.candidate?.movedAnchors?.set(identity, anchor);
  return { count: props.count, previousCount: old?.count ?? props.count, anchor, anchorChanged,
    anchorCache: old?.cache ?? null,
    states, cache: new Map(), pure: new Set(), reusable: reusableRows(old, props, rowEnv, direction), rowSource, rowEnv, direction, contexts,
    window: old?.window ? { ...old.window, start: Math.min(old.window.start, props.count), end: Math.min(old.window.end, props.count) } : null };
}

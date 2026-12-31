import { pressChange, changeEnd, pressEnd, sliderValue } from './press.js';
import { elements, kindOf, admission, limits, commonProps, authoringRules, contentsStyle } from '../generated/contract.js';
import { foldInsets, clearOfFold } from './fold.js';
import { resolveClasses, classGeneration, classesUseSizeClass, classEnvFields, classNodeReads, usesViewportUnits, VIEWPORT_FIELDS } from '../style/classes.js';
import { classElementProblem, glassBackdropProblem, glassMergeProblem, glassPresence, gridProblem, gridRefuses, styleValueProblem, tagHint } from '../style/hints.js';
import { lowerStyle, paintOnly, mergeStyle } from '../style/lower.js';
import { h, readNode, isNode, isFragment, entries } from './nodes.js';
import { render, page } from './state.js';
import { cellOf, editorEcho, editorChange, local, envOf, scopedSizeClass, noteViewportRead, pageSized } from './hooks.js';
import { attachRef, editorRequest, layoutReached, scrollRequest } from './element.js';
import { located, hostFailure } from './errors.js';
import { pageFamily } from './fonts.js';
import { requestNavigation } from './actions.js';
import { has, validInputText, isFrozen, utf8Bytes, hostFiles } from './data.js';
import { fieldOptions } from '../generated/wire.js';
import * as check from './validate.js';
import { dropValue, isolatesRefusals, resetDropped } from './dropped.js';
import { keyPositions } from './keys.js';
import { isEditorChord } from './key-commands.js';
import { expand, invokerHandler, interestTrigger, popoverScope, dragClose, scrimMark, spotlightMark, presenceStyle, backdropOwner, panelMark } from './toplayer.js';
import { rangeSlider, thumbMark } from './range.js';
import { recall, enter, leave, remember, noteEnv, noteRead } from './memo.js';
import { isProvider, provide } from './context.js';
import { playerName, videoStatus, videoError, fullscreenHandler } from './video.js';
import { canvasCell, resolveCanvas, canvasLayout } from './canvas.js';
import { canvasKind, resolveWebGPUCanvas } from './gpu-canvas.js';
import { shownInDialog } from './fullscreen.js';
import { enterScope } from './hot-swap.js';
import { fieldText } from './calendar.js';
import { resolveWebView } from './webview.js';
import { controlledSnap, snapSettled } from './snap.js';
import { scrollEdgeCallback } from './scroll-edge.js';

const videoFlags = [['videoMuted', 'muted'], ['videoLoop', 'loop']];
const videoEvents = [['loadedmetadata', 'onLoadedMetadata'], ['play', 'onPlay'], ['playing', 'onPlaying'], ['pause', 'onPause'],
  ['waiting', 'onWaiting'], ['seeked', 'onSeeked'], ['timeupdate', 'onTimeUpdate'], ['ended', 'onEnded'], ['error', 'onError'],
  ['ratechange', 'onRateChange'], ['volumechange', 'onVolumeChange'], ['qualitychange', 'onQualityChange']];

const common = new Set(commonProps);
const semanticStates = { pressed: 'ariaPressed', selected: 'ariaSelected', expanded: 'ariaExpanded', busy: 'ariaBusy', invalid: 'ariaInvalid', required: 'ariaRequired', checked: 'ariaChecked' };
const accepts = (field, tag) => admission.fields[field].includes(kindOf(tag).wire);
const acceptsState = (name, tag) => admission.states[name].includes(kindOf(tag).wire);
// Dev sessions: `showPicker()` on a cell whose editor opens no picker, once per editor.
const warnedPicker = new Set();
function warnNoPicker(identity, tag, keyboard) {
  if (warnedPicker.has(identity) || typeof globalThis.__lingxiaWarn !== 'function') return;
  warnedPicker.add(identity);
  globalThis.__lingxiaWarn(`VIEW_INPUT: showPicker() does nothing on <${tag}${keyboard ? ` type="${keyboard}"` : ''}>; only a date or time editor opens a picker`);
}
// Elements that take input of their own; they may sit inside a pressable control.
const interactiveTags = new Set(['button', 'link', 'checkbox', 'switch', 'input', 'textarea', 'select', 'slider', 'webview']);
const bindCodes = { input: 'VIEW_INPUT', textarea: 'VIEW_INPUT', checkbox: 'VIEW_CHECK', switch: 'VIEW_CHECK', slider: 'VIEW_SLIDER', select: 'VIEW_SELECT' };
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

/** Dev hot swap: the names numbered so far, cleared so the new module's functions number as the old ones did. */
export function takeComponentNames() {
  const taken = new Map(componentNames);
  componentNames.clear();
  return taken;
}
export function restoreComponentNames(names) {
  componentNames.clear();
  for (const [name, count] of names) componentNames.set(name, count);
}

const handle = () => nextHandle++;
// The callback changes on every render; what it began and has not ended belongs to the element.
// `takes` says what still reaches the last callback once the element dropped it.
function reportFor(identity, tag, takes) {
  const key = `${identity}/${tag}`;
  return page.committed?.reports.get(key) ?? { key, active: new Set(), takes };
}
// A dropped onPointer hears only the end of a press it heard begin.
function endsPointer(payload) {
  const { phase, pointerId } = JSON.parse(payload);
  return (phase === 'up' || phase === 'cancel') && this.active.has(pointerId);
}
function takesSpace(held) { return held === true || this.active.size > 0; }
/** Handles issued so far: a row that issued none holds no callback. */
export const handlesIssued = () => nextHandle;
/** Marks callbacks as issued without issuing one: a recalled subtree carries its own. */
export const skipHandle = () => { nextHandle++; };
const pointerCrossing = ['onPointerEnter', 'onPointerLeave'];
// The host's input reports, in its own keys, as the page hears them: web names, every modifier present.
const modifierKeys = (shift, alt, meta, ctrl) => ({ shiftKey: shift === true, altKey: alt === true, metaKey: meta === true, ctrlKey: ctrl === true });
const pinchEvent = ({ dx, dy, pointer, ...event }) => Object.freeze({ ...event, panX: dx, panY: dy, source: pointer });
const wheelEvent = ({ dx, dy, shift, alt, meta, ctrl, ...event }) => Object.freeze({ ...event, deltaX: dx, deltaY: dy, ...modifierKeys(shift, alt, meta, ctrl) });
const boxTags = new Set(['view', 'popover', 'dialog', 'text', 'button', 'vector', 'scroll', 'list', 'canvas', 'image', 'input', 'textarea', 'checkbox', 'switch', 'slider', 'select', 'video', 'webview']);
// An editor's `keys` take these, `Mod+Shift+<A-Z>` and every `useKeyCommand` chord.
const editingKeys = new Set([
  'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Shift+ArrowUp', 'Shift+ArrowDown',
  'Enter', 'Shift+Enter', 'Escape', 'Home', 'End', 'PageUp', 'PageDown', 'Backspace', 'Delete', 'Tab', 'Shift+Tab',
]);
const shiftLetterKey = /^Mod\+Shift\+[A-Y]$/;
const pointerTags = new Set(['view', 'popover', 'button', 'vector', 'canvas']), pointerAxes = new Set(['x', 'y', 'both', 'none']);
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

// Which of resolveElement's prop-gated blocks a key can reach. A node that sets none of a group's
// keys skips that group, whose blocks would all be no-ops: most nodes set only className and a key.
const RARE = 1, ARIA = 2, SEMANTIC = 4, DATA = 8;
const rareKeys = ['title', 'bleed', 'interestFor', 'ref', 'drag', 'snapIndex', 'snapBind', ...pointerCrossing,
  'onPointer', 'onAdjust', 'pointerAxis', 'multiPointer', 'middleButton', 'pointerHold', 'onPinch', 'onWheel', 'onPageTurn',
  'onContextMenu', 'onReorder', 'onDrop', 'onDropOver', 'reorderHandle', 'reorderFixed', 'onLayout', 'inert',
  'aria-actions', 'aria-describedby', 'id', 'glassId'];
const semanticKeys = ['role', 'tabIndex', 'accessibilityState', 'ariaLabel', 'ariaHidden', 'ariaLive', 'ariaValueNow',
  'ariaValueMin', 'ariaValueMax', 'ariaValueText', 'ariaLevel', 'ariaModal', 'ariaDisabled'];
const keyBits = new Map();
function bitsOf(key) {
  let bits = keyBits.get(key);
  if (bits !== undefined) return bits;
  bits = (rareKeys.includes(key) ? RARE : 0) | (semanticKeys.includes(key) ? SEMANTIC : 0)
    | (key.startsWith('aria-') ? ARIA : 0) | (key.startsWith('data-') && key !== 'data-testid' ? DATA : 0);
  // Authored data-* names are open-ended: past the cap they are classified each time.
  if (keyBits.size < 1024) keyBits.set(key, bits);
  return bits;
}

/** Checks the props an element takes; returns the groups of its keys, see `bitsOf`. */
function admit(tag, element, props) {
  let data = 0, bits = 0;
  for (const key in props) {
    bits |= bitsOf(key);
    if (common.has(key) || has(element.props, key)) continue;
    const value = props[key];
    if (dataProp.test(key)) {
      if (!['string', 'number', 'boolean'].includes(typeof value) && value != null) throw Error(`VIEW_PROP: ${key} must be a string, number or boolean`);
      if (typeof value === 'string' && value.length > 256) throw Error(`VIEW_PROP: ${key} exceeds 256 characters`);
      if (++data > 16) throw Error('VIEW_PROP: more than 16 data-* props');
      continue;
    }
    if (element.binding && (key === 'bind' || key === 'value' || key === 'defaultValue' || key === element.binding.event || key === element.binding.end)) continue;
    if (element.open && key === 'bind') continue;
    throw Error(`VIEW_PROP: ${key} is not a property of <${tag}>${key === 'onPinch' || key === 'onWheel' ? '; wrap it in a <view>' : ''}`);
  }
  if (props.key !== undefined && typeof props.key !== 'string') throw Error('VIEW_PROP: a key is a string or a number');
  if (props['data-testid'] !== undefined && typeof props['data-testid'] !== 'string') throw Error('VIEW_PROP: data-testid must be a string');
  if (props.disabled !== undefined && typeof props.disabled !== 'boolean') throw Error('VIEW_PROP: disabled');
  if (props.style !== undefined && (!props.style || typeof props.style !== 'object' || Array.isArray(props.style))) throw Error('VIEW_PROP: style');
  return bits;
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
    props[event] = tag === 'input' || tag === 'textarea' ? editorChange(binding, heard)
      : heard ? value => { editorEcho(binding, value); heard(value); } : value => editorEcho(binding, value);
    return binding;
  } else if (props.defaultValue !== undefined && !nativeDefaultTags.has(tag)) {
    if (typeof props.defaultValue !== type) throw Error(`${code}: defaultValue must be ${type}`);
    if (props.value !== undefined) throw Error(`${code}: defaultValue starts a control without value or bind`);
    const binding = local(identity, props.defaultValue, 'default');
    const heard = props[event];
    props.value = binding.value;
    props[event] = editorChange(binding, heard);
    return binding;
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
export function resetStyleWarnings() { warnedClamp.clear(); resetDropped(); owners.length = 0; }

// `sibling` and `flat` give the structural pseudo-classes, built only where a key or a lowering reads them.
function nodeStyle(tag, props, data, extra, inherited, direction, sibling, flat, every, sizeClass, identity, modal) {
  const info = typeof props.className === 'string' ? classInfo(props.className) : undefined;
  if (info) noteEnv(info.envFields);
  if (usesViewportUnits(props.style) || usesViewportUnits(extra) || usesViewportUnits(every)) {
    noteViewportRead();
    noteEnv(VIEWPORT_FIELDS);
  }
  // Fast path: an unstyled <span> (e.g. plain inline runs) needs no class resolution or lowering.
  if (tag === 'span' && props.className === undefined && props.style === undefined && extra === undefined && every === undefined && !props[presenceStyle]) {
    return { fields: {}, states: {}, typography: inherited, author: undefined, children: undefined, every: undefined, release: undefined };
  }
  // A flat inline style (and flat inherited run style) caches with the classes, keyed by content.
  // `display: 'contents'` bypasses the cache so `contentsRefusal` validates every element's props.
  const inline = props.style === undefined ? '' : flatStyleKey(props.style);
  const extraKey = extra === undefined ? '' : flatStyleKey(extra);
  if (
    inline === null ||
    extraKey === null ||
    every !== undefined ||
    (props.className !== undefined && typeof props.className !== 'string') ||
    props[presenceStyle] ||
    props.style?.display === 'contents' ||
    extra?.display === 'contents'
  ) {
    return lowerNodeStyle(tag, props, data, extra, inherited, direction, structure(sibling, flat), every, sizeClass, identity, modal);
  }
  const environment = envKey(envOf(render.view));
  if (loweredClasses !== classGeneration) {
    // A new class table: what was lowered, here or by a previous isolate, read the old one.
    loweredClasses = classGeneration;
    seeded = null;
    loweredEnv = null;
  }
  if (environment !== loweredEnv) {
    loweredGeneration++;
    lowered.clear();
    fresh.clear();
    loweredEnv = environment;
    if (seeded?.env === environment) for (const [key, style] of seeded.entries) lowered.set(key, style);
  }
  // An inherited line height may be a multiplier object; it keys by value, not as "[object Object]".
  // Sibling structure and data-* attributes key it only where its classes read them.
  const className = props.className ?? '';
  const reads = info ? info.reads : 0;
  const lineHeight = inherited.lineHeight;
  // What the classes do not fix: the cascade keys on these after the class string.
  const dataPart = reads & 2 && data ? JSON.stringify(data) : '', state = stateOf(props), mixed = mixedCheckbox(tag, props);
  const sized = sizeClass ?? '', structural = reads & 1 ? structure(sibling, flat).join(",") : '', fontSize = inherited.fontSize;
  const height = typeof lineHeight === 'object' && lineHeight !== null ? JSON.stringify(lineHeight) : lineHeight;
  const weight = inherited.fontWeight ?? '', dialog = modal ? 1 : 0;
  // Nodes with one class string share its lowerings: the long key is built only on a miss.
  const near = info ?? unclassed;
  if (near.generation !== loweredGeneration) {
    near.generation = loweredGeneration;
    near.styles.clear();
    near.last = undefined;
  }
  // Siblings and list rows repeat a class string with the same inputs: the last one answers without a key.
  const last = near.last;
  if (last !== undefined && last.tag === tag && last.dataPart === dataPart && last.state === state && last.mixed === mixed
    && last.direction === direction && last.sized === sized && last.structural === structural && last.fontSize === fontSize
    && last.height === height && last.weight === weight && last.inline === inline && last.extraKey === extraKey && last.dialog === dialog)
    return warnClamped(last.style, identity);
  const rest = `${dataPart}\u0000${state}\u0000${mixed}\u0000${direction}\u0000${sized}\u0000${structural}\u0000${fontSize}\u0000${height}\u0000${weight}\u0000${inline}\u0000${extraKey}\u0000${dialog}`;
  const nearKey = `${tag}\u0000${rest}`;
  let style = near.styles.get(nearKey);
  if (style) {
    near.last = { tag, dataPart, state, mixed, direction, sized, structural, fontSize, height, weight, inline, extraKey, dialog, style };
    return warnClamped(style, identity);
  }
  const key = `${tag}\u0000${className}\u0000${rest}`;
  style = lowered.get(key);
  if (!style) {
    style = lowerNodeStyle(tag, props, data, extra, inherited, direction, structure(sibling, flat), undefined, sizeClass, identity, modal);
    fresh.add(key);
    if (lowered.size >= 2048) lowered.delete(lowered.keys().next().value);
    // Shared by every node with these classes: a caller that changes its node's fields copies them.
    Object.freeze(style.fields);
    lowered.set(key, style);
  } else warnClamped(style, identity);
  if (near.styles.size >= 256) near.styles.clear();
  near.styles.set(nearKey, style);
  near.last = { tag, dataPart, state, mixed, direction, sized, structural, fontSize, height, weight, inline, extraKey, dialog, style };
  return style;
}

function warnClamped(style, identity) {
  if (style.clampWarnings?.length && typeof globalThis.__lingxiaWarn === 'function') {
    for (const [name, message] of style.clampWarnings) {
      const warnKey = `${identity ?? ''}\u0000${name}`;
      if (warnedClamp.has(warnKey)) continue;
      warnedClamp.add(warnKey);
      globalThis.__lingxiaWarn(message);
    }
  }
  return style;
}

// Each class string nodes carry, looked up once per node: what its rules read, and its
// lowerings by the rest of the cascade key under the current environment.
const classInfos = new Map();
let infoClasses = classGeneration, loweredGeneration = 0;
const unclassed = { generation: -1, styles: new Map(), last: undefined };
// Siblings rendered from one template repeat a class string: the last one answers without a lookup.
let lastClassName, lastInfo;
function classInfo(className) {
  if (infoClasses !== classGeneration) {
    infoClasses = classGeneration;
    classInfos.clear();
    lastClassName = undefined;
  }
  if (className === lastClassName) return lastInfo;
  let info = classInfos.get(className);
  if (info === undefined) {
    if (classInfos.size >= 1024) classInfos.clear();
    info = { envFields: classEnvFields(className), reads: className ? classNodeReads(className) : 0, generation: -1, styles: new Map(), last: undefined };
    classInfos.set(className, info);
  }
  lastClassName = className; lastInfo = info;
  return info;
}

// The class token that set `key`, for an error that names what the author wrote.
function authoredClass(className, key, env) {
  for (const token of className.split(/\s+/).filter(Boolean)) {
    const one = resolveClasses(token, env);
    if (one?.base && key in one.base || one?.disabled && key in one.disabled || one?.readOnly && key in one.readOnly) return token;
  }
  return className;
}

const fieldTags = new Set(['input', 'textarea', 'select']);
const runTags = new Set(['span', 'link']);
const disabledField = { color: 'text-muted', backgroundColor: 'surface-sunken', borderColor: 'line' };
// A player's box is black before its first frame and behind letterboxing, as native players are.
const videoBacking = { backgroundColor: '#000000' };

// `disabled:` also matches `aria-disabled`; `read-only:` a read-only editor, checkbox or switch.
const disabledStyle = props => props.disabled === true || props.ariaDisabled === true;
const stateOf = props => disabledStyle(props) ? 'disabled' : props.readOnly === true ? 'readOnly' : '';

// `indeterminate:` follows a checkbox's own mixed state.
const mixedCheckbox = (tag, props) => tag === 'checkbox' && props.indeterminate === true;

// Classes, then the parent's child rule, then inline style; `disabled:` replaces the class cascade.
function flatStyleKey(style) {
  if (style === null || typeof style !== 'object' || Array.isArray(style)) return null;
  const proto = Object.getPrototypeOf(style);
  if (proto !== Object.prototype && proto !== null) return null;
  let key = '';
  for (const name in style) {
    if (!Object.prototype.hasOwnProperty.call(style, name)) continue;
    const value = style[name];
    if (value === undefined) key += `${name}:u\u0001`;
    else if (typeof value === 'number') key += `${name}:n${value}\u0001`;
    else if (typeof value === 'string') key += `${name}:s${JSON.stringify(value)}\u0001`;
    else return null;
  }
  return key;
}

function lowerNodeStyle(tag, props, data, extra, inherited, direction, structure, every, sizeClass, identity, modal) {
  const env = { ...loweringEnv(envOf(render.view), sizeClass, modal, direction), direction, structure, data, indeterminate: mixedCheckbox(tag, props) };
  const classes = resolveClasses(props.className, env);
  // A run takes the size of `text-sm` but not the line height paired with it.
  if (classes?.pairedLeading && runTags.has(tag)) delete classes.base.lineHeight;
  const disabled = disabledStyle(props), readOnly = !disabled && props.readOnly === true;
  // A disabled editor without `disabled:` classes still reads as disabled: muted roles over its classes.
  const muted = disabled && !classes?.disabled && fieldTags.has(tag) ? disabledField : undefined;
  const base = disabled && classes?.disabled ? classes.disabled : readOnly && classes?.readOnly ? classes.readOnly : classes?.base;
  const stray = base && Object.keys(base).find(key => !kindOf(tag).style.includes(key) && !(props.style && key in props.style));
  if (stray) throw Error(classElementProblem(authoredClass(props.className, stray, env), stray, tag));
  const author = mergeStyle(direction, tag === 'video' ? videoBacking : undefined, extra, base, every, muted, props.style);
  const flexOnly = author?.display === 'grid' && base && gridRefuses(Object.keys(base).filter(key => !(props.style && key in props.style)));
  if (flexOnly) throw Error(gridProblem(authoredClass(props.className, flexOnly, env), flexOnly));
  const mergeProblem = author?.glassMerge === undefined ? undefined : styleValueProblem('glassMerge', author.glassMerge);
  if (mergeProblem) throw Error(mergeProblem);
  if (author?.display === 'contents') contentsRefusal(tag, props, author, extra, classes);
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
  // The build refuses this on an element of the app's own; here a class may have come through a component.
  const joins = (style, state) => {
    if (fields.glassMerge === undefined) return;
    const problem = glassMergeProblem(author, style);
    if (!problem) return;
    delete fields.glassMerge;
    warn?.('glassMerge', `VIEW_STYLE: ${state ? `${state}: ` : ''}${problem}. Its glass children stay apart`);
  };
  joins(author);
  const paints = (name, delta) => {
    paintOnly(name, tag, delta);
    joins(delta, name);
  };
  const states = {};
  const state = (name, wire, allowed, requirement) => {
    const delta = classes?.[name];
    if (!delta || !Object.keys(delta).length) return;
    if (!allowed) throw Error(`VIEW_STYLE: ${name}: requires ${requirement}, not <${tag}>`);
    paints(name, delta);
    states[wire] = lowerStyle(tag, delta, env, { fontSize: typography.fontSize }, undefined, refuse).fields;
  };
  const takesFocus =
    ['button', 'checkbox', 'switch', 'slider', 'link', 'select', 'input', 'textarea'].includes(tag) ||
    props.tabIndex === -1 ||
    props.drag !== undefined ||
    (props.onAdjust !== undefined && props.ariaValueNow !== undefined) ||
    props.onPinch !== undefined;
  state('focus', 'focus', acceptsState('focus', tag), 'an editor or <select>');
  state('focusVisible', 'focusVisible', acceptsState('focusVisible', tag) && takesFocus, 'an element that takes focus');
  // `active:cursor-*` is its own field: any element holding a press or drag shows it, control or not.
  const activeCursor = classes?.active?.cursor;
  if (activeCursor !== undefined) {
    const { cursor, ...paint } = classes.active;
    classes.active = paint;
    if (!disabled && !readOnly) fields.cursorActive = lowerStyle(tag, { cursor }, env, undefined, undefined, refuse).fields.cursor;
  }
  if (!disabled) {
    if (!readOnly) state('active', 'pressed', acceptsState('pressed', tag), 'a control');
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
    paints(`side-${side.toLowerCase()}`, delta);
    states[`side${side}`] = lowerStyle(tag, delta, env, { fontSize: typography.fontSize }, undefined, refuse).fields;
  }
  // The core paints `checked:` while the control reads checked, bound or not, and `has-checked:`
  // while a descendant does; each lays over the base before any interaction state.
  const checked = classes?.checked && (disabled ? classes.checked.disabled : readOnly ? classes.checked.readOnly : classes.checked.base);
  if (checked && Object.keys(checked).length) {
    if (!acceptsState('checked', tag)) throw Error(`VIEW_STYLE: checked: requires a <checkbox> or <switch>, not <${tag}>`);
    paints('checked', checked);
    states.checked = lowerStyle(tag, checked, env, { fontSize: typography.fontSize }, undefined, refuse).fields;
  }
  if (classes?.hasChecked && Object.keys(classes.hasChecked).length) {
    paints('has-checked', classes.hasChecked);
    states.hasChecked = lowerStyle(tag, classes.hasChecked, env, { fontSize: typography.fontSize }, undefined, refuse).fields;
  }
  if (classes?.backdrop && !props[backdropOwner]) throw Error(`VIEW_STYLE: backdrop: styles the backdrop of a <dialog>, a light-dismiss popover or a spotlight, not <${tag}>`);
  if (classes?.backdrop?.base && glassPresence(Object.keys(classes.backdrop.base))) throw Error(`VIEW_STYLE: backdrop: ${glassBackdropProblem}`);
  // `has-disabled:` depends on descendants, known once the children resolve.
  const hasDisabled = classes?.hasDisabled && Object.keys(classes.hasDisabled).length ? classes.hasDisabled : undefined;
  if (hasDisabled) paints('has-disabled', hasDisabled);
  const descendants = hasDisabled ? lowerStyle(tag, hasDisabled, env, { fontSize: typography.fontSize }, undefined, refuse).fields : undefined;
  return { fields, states, typography, author, children: classes?.children, every: classes?.every, descendants, release: classes?.release, ...(clampWarnings.length ? { clampWarnings } : {}) };
}

const spacedContents = 'VIEW_STYLE: space-*/divide-* with a display: contents child: use gap; a contents child takes no margin or divider';
const contentsInput = ['onPointer', 'onPointerEnter', 'onPointerLeave', 'onDrop', 'onDropOver', 'onContextMenu', 'onWheel', 'onPinch', 'onAdjust', 'drag', 'onReorder', 'reorderHandle', 'reorderFixed',
  'onFocus', 'onBlur', 'onKeyDown', 'tabIndex', 'onLayout', 'ref', 'anchorName', 'interestFor'];
const contentsStates = ['hover', 'active', 'focus', 'focusVisible', 'focusWithin', 'groupActive', 'starting', 'exit', 'hasChecked', 'hasDisabled'];
const stateClass = { focusVisible: 'focus-visible', focusWithin: 'focus-within', groupActive: 'group-active', hasChecked: 'has-checked', hasDisabled: 'has-disabled' };

/** A `display: contents` view draws no box: it takes text styles for its children and nothing to press. */
function contentsRefusal(tag, props, author, extra, classes) {
  if (tag !== 'view') throw Error(`VIEW_STYLE: display: contents applies only to <view>, not <${tag}>`);
  if (extra && Object.keys(extra).some(key => !contentsStyle.includes(key))) throw Error(spacedContents);
  const boxed = Object.keys(author).find(key => !contentsStyle.includes(key));
  if (boxed) throw Error(`VIEW_STYLE: display: contents draws no box and takes only text styles; ${boxed} goes on its children, or on the parent that lays them out`);
  const input = contentsInput.find(name => props[name] !== undefined)
    ?? contentsStates.filter(name => classes?.[name] && Object.keys(classes[name]).length).map(name => `${stateClass[name] ?? name}:`)[0];
  if (input) throw Error(`VIEW_STYLE: display: contents draws no box to press, focus, hover, measure or anchor; put ${input} on its children`);
}

/** The tag `List` renders; page code reaches the list element only through it. */
export const listTag = Object.freeze({});
const relocated = (node, location) => { const [tag, props, children] = readNode(node); return h(tag, { ...props, __loc: location }, ...children); };

const inline = child => typeof child === 'string' || typeof child === 'number';

/** An editor's runs only style its value: they spell it exactly, and none is a link. */
function editorRuns(tag, value, runs) {
  if (runs.some(run => run.element === 'link')) throw Error('VIEW_PROP: a <link> cannot sit in an editor; style the run and offer the link from the caret');
  const spelled = runs.map(run => run.text).join('');
  if (spelled === value) {
    let edge = 0;
    for (const run of runs) {
      edge += run.text.length;
      if (edge < value.length && /[\uD800-\uDBFF]/.test(value[edge - 1]) && /[\uDC00-\uDFFF]/.test(value[edge]))
        throw Error(`VIEW_PROP: a run of <${tag}> ends inside a character at offset ${edge}; cut runs between characters`);
    }
    return;
  }
  let at = 0;
  while (at < spelled.length && spelled[at] === value[at]) at++;
  const near = text => JSON.stringify(text.slice(at, at + 16));
  throw Error(`VIEW_PROP: the runs of <${tag}> spell ${near(spelled)} where its value has ${near(value)} at offset ${at}; build them from the same render's value`);
}

/**
 * Gives each shorthand run this holder holds directly its group: the holder's text, as the run's
 * start within it and its length. At the editor, groups become `[start, end]` in the value.
 */
function shorthandGroups(runs, editor) {
  const total = runs.reduce((sum, run) => sum + run.text.length, 0);
  let at = 0;
  return runs.map(run => {
    const own = run.group === undefined && (run.shorthand || run.props?.shorthand === true);
    const group = own ? (editor ? [0, run.text.length] : [-at, total]) : run.group;
    const placed = own ? { ...run, shorthand: true, group } : run;
    if (editor && placed.shorthand) {
      const start = at + group[0];
      placed.wire = [...placed.wire, ['shorthand', [start, start + group[1]]]];
    }
    at += run.text.length;
    return placed;
  });
}

/** Where a fragment entry sits among its parent's children: its slot, or its composed key. */
function entrySite(site, inner) {
  return site.key === undefined
    ? { slot: inner.slot === undefined ? undefined : `${site.slot}.${inner.slot}`, key: inner.key }
    : { slot: undefined, key: JSON.stringify([site.key, inner.key ?? `#${inner.slot}`]) };
}

/** The identity part a child is named by: a run prefers its slot, a placed child its key. */
const sitePart = (run, slot, key) => (run ? slot === undefined : key !== undefined) ? `key:${JSON.stringify(key)}` : `position:${slot}`;

// A component's fragment resolves where the component sits, as its parent would place each child, so
// the component is remembered with it and a Provider around it scopes every child. Its children sit at
// the parent's depth; nested fragments count against their own limit.
function openFragment(fragment, site, parent) {
  if (site.nesting > 128) throw Error('VIEW_LIMIT: children too deep');
  const out = [];
  for (const inner of fragment) {
    const at = entrySite(site, inner);
    const child = site.run && inline(inner.child) ? h('span', {}, inner.child) : inner.child;
    const node = resolveNode(child, `${site.base}${sitePart(site.run, at.slot, at.key)}`, site.depth, parent, { ...site, ...at, nesting: site.nesting + 1 });
    // A keyed component that opens into a fragment still holds its key among the parent's children.
    if (node?.fragment) out.push({ node: null, key: at.key, claimOnly: true }, ...node.fragment);
    else out.push({ node, ...at });
  }
  return { fragment: out };
}

/**
 * `site` is where a parent places this child (`base` its identity prefix, `slot` or `key`, `run`
 * inside a paragraph, the `depth` it places at, fragment `nesting`); without one a component's fragment comes back unresolved, for the caller to refuse.
 */
// Dev builds: the components being rendered, outermost first, each as `Name (where it was written)`.
const owners = [];
// Elements the accessibility rules judge: a dev build tells them where each was written.
const judged = new Set(['button', 'checkbox', 'switch', 'slider', 'input', 'textarea', 'select', 'image', 'webview', 'link']);
// Props that make any element a keyboard stop the rules can flag.
const focusing = ['onClick', 'onPinch', 'onPointer', 'onAdjust', 'drag', 'reorderHandle', 'interestFor', 'ariaDisabled'];
const sourceOf = location => [location, ...owners.slice(-3).reverse()].join(' in ');
/** A List's rows render after its components return, so they run under the owners saved with the list. */
export function withOwners(saved, run) {
  const outer = owners.splice(0, owners.length, ...saved);
  try { return run(); } finally { owners.splice(0, owners.length, ...outer); }
}

export function resolveNode(node, identity, depth = 0, parent = {}, site = undefined) {
  if (depth > limits.depth) throw Error('VIEW_LIMIT: children too deep');
  if (node == null || typeof node === 'boolean' || node === '') return null;
  if (typeof node === 'string' || typeof node === 'number') node = h('text', {}, node);
  if (Array.isArray(node) || isFragment(node)) {
    const fragment = Array.isArray(node) ? entries(node) : entries([node]).map(entry => entry.slot ? { ...entry, slot: entry.slot.slice(2) } : entry);
    return site ? openFragment(fragment, site, parent) : { fragment, unresolved: true };
  }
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
    const previous = render.scope, scope = `${identity}${own}/component:${componentId(tag)}`, outerPath = render.hookPath, outerSig = render.sig;
    render.scope = scope; render.hookPath = [];
    if (!isProvider(tag)) render.sig = enterScope(scope, tag);
    // `<List>` is the runtime's own: its call site goes on the list element, not on the owners.
    const isList = tag.__lxid === '@lingxia/view#List';
    const owned = location !== undefined && !isProvider(tag) && !isList;
    if (owned) owners.push(`${tag.name || '<anonymous>'} (${location})`);
    const supplied = children.length === 0 ? undefined : children.length === 1 ? children[0] : children;
    try {
      // Each one called and not recalled is what a test reads as `lastRender().components`.
      if (isProvider(tag)) {
        if (render.candidate) render.candidate.components++;
        return provide(tag, original, children, parent.contexts,
          (child, contexts) => resolveNode(child, scope, depth + 1, { ...parent, contexts }, site));
      }
      const recalled = recall(scope, tag, original, children, parent);
      if (recalled !== undefined) return recalled;
      if (render.candidate) render.candidate.components++;
      const frame = enter(scope, parent.contexts);
      const outerContexts = render.contexts;
      let result;
      try {
        render.contexts = parent.contexts;
        const made = tag({ ...original, children: supplied });
        const output = isList && location !== undefined ? relocated(made, location) : made;
        render.contexts = outerContexts;
        result = resolveNode(output, scope, depth + 1, parent, site);
      }
      finally { render.contexts = outerContexts; leave(frame); }
      remember(frame, tag, original, children, parent, result);
      return result;
    }
    catch (error) { throw located(error, `${tag.name || '<anonymous>'}${location ? ` (${location})` : ''}`); }
    finally { if (owned) owners.pop(); render.scope = previous; render.hookPath = outerPath; render.sig = outerSig; }
  }
  try {
    // Checked as authored, so a closed popover or dialog fails too; its expanded panel is not re-checked.
    if (!original[panelMark]) authoredRules(tag, original, parent);
    // An open <dialog> or popover becomes a top-layer box; a closed one renders nothing.
    let expansion = expand(tag, original, children, identity, parent, location);
    if (expansion === null) return null;
    if (tag === 'slider' && (original.values !== undefined || (original.bind !== undefined && original.thumbLabels !== undefined))) expansion = rangeSlider(original, location);
    if (expansion) {
      // A dialog covers the page, so its content reads the page's size class, not the opener's scope.
      const contexts = tag === 'dialog' ? pageSized(parent.contexts) : parent.contexts;
      const result = resolveNode(expansion.node, identity, depth + 1, { ...parent, contexts, extra: undefined, every: undefined, sibling: undefined });
      expansion.finish(result);
      return result;
    }
    return resolveElement(tag, original, children, identity, depth, parent, location);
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
const ariaNames = [['aria-label', 'ariaLabel'], ['aria-hidden', 'ariaHidden'], ['aria-live', 'ariaLive'],
  ['aria-valuenow', 'ariaValueNow'], ['aria-valuemin', 'ariaValueMin'], ['aria-valuemax', 'ariaValueMax'], ['aria-valuetext', 'ariaValueText'],
  ['aria-level', 'ariaLevel'], ['aria-modal', 'ariaModal'], ['aria-disabled', 'ariaDisabled']];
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

// Focus reaching or leaving it; a disabled element takes no focus.
function focusEvents(props, disabled, on) {
  for (const name of ['onFocus', 'onBlur']) {
    if (props[name] === undefined) continue;
    if (typeof props[name] !== 'function') throw Error(`VIEW_PROP: ${name} takes a function`);
    if (!disabled) on(name, props[name], 'focus');
  }
}

function resolveElement(tag, original, children, identity, depth, parent, location) {
  if (typeof tag !== 'string' || !has(elements, tag)) throw Error(`VIEW_TAG: ${String(tag)}${tagHint(tag)}`);
  if (tag === 'link' && !parent.inText) throw Error('VIEW_PROP: a <link> is a run inside <text>; a block that navigates is <button to>');
  const kind = tag;
  const element = kindOf(kind);
  // A link button never sits inside another: one press would follow two links.
  const linked = tag === 'button' && original.to !== undefined;
  if (linked && parent.inLinkButton) throw Error('VIEW_LINK: a <button to> cannot sit inside another');
  const props = { ...original };
  const bits = admit(tag, element, props);
  // `data-testid` names the node for automation; it is not one of the data-* variant attributes.
  if (props['data-testid'] !== undefined) { props.testId = props['data-testid']; delete props['data-testid']; }
  if (bits & ARIA) ariaProps(props);
  // Controls nest inside a pressable control and take presses in their own bounds; scrolls and webviews do not.
  if (parent.inControl && (tag === 'scroll' || tag === 'list' || tag === 'webview'))
    throw Error(`VIEW_BUTTON: a <${tag === 'list' ? 'List' : tag}> cannot sit inside a pressable control; put it beside the control`);
  // The cell an editor's `bind` or `defaultValue` writes, for its `useEditor` handle.
  const binding = element.binding ? bind(tag, element, props, identity) : undefined;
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
  const data = bits & DATA ? dataOf(props) : undefined;
  // The root takes the theme's `--font-sans`, as preflight gives the document's root; its classes and style still win.
  // It also says the gap beside Chinese out loud: the host takes a page that says nothing for one built before there was any.
  const root = parent.typography ? undefined : {
    ...(pageFamily && element.style.includes('fontFamily') && { fontFamily: pageFamily }),
    ...(element.style.includes('textAutospace') && { textAutospace: 'normal' }),
  };
  // A memoized component re-renders when a scope its classes' `regular:`/`compact:` read changes.
  const scopedSize = scopedSizeClass(parent.contexts, classesUseSizeClass(props.className));
  const style = nodeStyle(kind, props, data, parent.extra ?? root, parent.typography ?? { fontSize: 14 }, direction, parent.sibling, flat, parent.every, scopedSize, identity, parent.inDialog || tag === 'dialog');
  if (admission.tags[element.wire].parent !== undefined && !parent.inText) throw Error(`VIEW_TEXT: <${tag}> belongs inside <text>; wrap it in a <text>`);
  if (tag === 'link' && parent.inLink) throw Error('VIEW_TEXT: links do not nest');
  if (props.shorthand !== undefined) {
    if (typeof props.shorthand !== 'boolean') throw Error('VIEW_PROP: shorthand is a boolean');
    if (props.shorthand && !parent.inEditor) throw Error("VIEW_PROP: shorthand goes on a <span> inside an editor's runs");
    if (props.shorthand && parent.inShorthand) throw Error('VIEW_PROP: a shorthand <span> cannot sit inside another; the outer one already hides its text');
  }
  const composed = element.children === 'content' && flat.some(child => !inline(child));
  // An editor's children are runs over its value, plain strings included.
  const runs = element.children === 'runs' && (editor ? flat.length > 0 : flat.some(child => !inline(child)));
  const leaf = element.children === 'text' || (element.children === 'content' && !composed) || (element.children === 'runs' && !runs);
  if (leaf && flat.some(child => typeof child !== 'string' && typeof child !== 'number')) throw Error(`VIEW_CHILD: <${tag}> accepts only text`);
  if (element.children === 'none' && flat.length) throw Error(`VIEW_CHILD: <${tag}> takes no children`);
  const disabled = props.disabled === true;
  const result = { tag: element.wire, element: tag, props, fields: style.fields, states: style.states, typography: style.typography,
    identity, text: leaf ? flat.join('') : '', wire: [], handlers: [], children: [] };
  if (leaf && overText(result.text)) throw textTooLong(tag);
  const wire = (key, value) => { result.wire.push([key, value]); };
  const on = (key, callback, kind, isolated) => result.handlers.push([key, handle(), callbackOf(callback, kind, isolated, undefined, [key, tag, props.testId])]);
  if (disabled) wire('enabled', 0);
  // A canvas always hears its layout; the top layer marks its backdrop button's scrim and spotlight with symbols.
  const rare = bits & RARE || tag === 'canvas' || (tag === 'button' && (props[scrimMark] || props[spotlightMark] !== undefined));
  // Declarative `<page title>` sets the page's navigation bar title.
  if (rare && tag === 'page' && props.title !== undefined) {
    if (typeof props.title !== 'string') throw Error('VIEW_PROP: <page> title must be a string');
    // Commit also sends it to the host navigation bar.
    wire('pageTitle', props.title);
  }
  // `bleed` lets a direct child of `<page>` extend to the physical screen edge.
  if (rare && props.bleed !== undefined && props.bleed !== false) {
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
  if (bits & (ARIA | SEMANTIC)) semantics(tag, props, wire, parent);
  let refCell;
  if (rare) {
    // Text and views take interest by hover alone (and a long press); the hint stays out of their accessible description.
    if ((tag === 'text' || tag === 'view') && props.interestFor !== undefined) {
      interestTrigger(props, identity, parent.popovers ?? [], true);
      wire('interestFor', props.interestFor);
    }
    if (props.ref !== undefined) {
      result.ref = attachRef(tag, props, wire, binding, tag === 'canvas' ? canvasKind(props, canvasCell(props, identity)) : undefined);
      refCell = result.ref.cell;
    }
    if (refCell?.focusCount > (refCell?.focusLeft ?? 0)) wire('focusRequest', refCell.focusCount);
    if (props.drag !== undefined) dragElement(tag, props, wire, on, style.release, `${identity}#drag`);
    // A snapping scroll's index: `snapIndex` from the page's own state, told back through `onSnapIndexChange`.
    if (tag === 'scroll' && props.snapIndex !== undefined) {
      const { snapIndex, onSnapIndexChange } = props;
      if (!Number.isInteger(snapIndex) || snapIndex < 0) throw Error('VIEW_PROP: snapIndex is a snap point index, an integer from 0');
      if (onSnapIndexChange !== undefined && typeof onSnapIndexChange !== 'function') throw Error('VIEW_PROP: onSnapIndexChange takes a function');
      const key = `${identity}#scroll`;
      wire('snapIndex', controlledSnap(key, snapIndex));
      if (onSnapIndexChange) on('onSnapChange', payload => {
        const index = Number(payload);
        if (!Number.isInteger(index) || index < 0) return;
        snapSettled(key, index, snapIndex, index !== snapIndex ? () => onSnapIndexChange(index) : undefined);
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
    if (props[spotlightMark] !== undefined) wire('spotlight', props[spotlightMark]);
    // A fine pointer crossing the box; a finger never hovers, so touch fires neither.
    for (const key of pointerCrossing) {
      if (props[key] === undefined) continue;
      if (tag !== 'view' && tag !== 'button') throw Error(`VIEW_PROP: ${key} belongs to a <view> or <button>`);
      if (typeof props[key] !== 'function') throw Error(`VIEW_PROP: ${key} takes a function`);
      on(key, props[key]);
    }
    // Where a pointer is over the element; it observes, so a button inside still gets its click.
    // Which props need which is schema.json's rules, checked in authoredRules. An element with `onAdjust` and
    // `aria-valuenow` is a keyboard stop: its steps share the pointer's wire handler.
    if (props.onPointer !== undefined || props.onAdjust !== undefined || props.pointerAxis !== undefined || props.multiPointer !== undefined || props.middleButton !== undefined || props.pointerHold !== undefined) {
      if (!pointerTags.has(tag)) throw Error('VIEW_PROP: onPointer and onAdjust belong to a <view>, <popover>, <button>, <vector> or <canvas>');
      const { onPointer, onAdjust, pointerAxis = 'both', multiPointer, middleButton, pointerHold } = props;
      if (onPointer !== undefined && typeof onPointer !== 'function') throw Error('VIEW_PROP: onPointer takes a function');
      if (onAdjust !== undefined && typeof onAdjust !== 'function') throw Error('VIEW_PROP: onAdjust takes a function');
      if (multiPointer !== undefined && typeof multiPointer !== 'boolean') throw Error('VIEW_PROP: multiPointer is a boolean');
      if (middleButton !== undefined && typeof middleButton !== 'boolean') throw Error('VIEW_PROP: middleButton is a boolean');
      if (pointerHold !== undefined && typeof pointerHold !== 'boolean') throw Error('VIEW_PROP: pointerHold is a boolean');
      if (!pointerAxes.has(pointerAxis)) throw Error('VIEW_PROP: pointerAxis must be "x", "y", "both" or "none"');
      if (onPointer !== undefined || onAdjust !== undefined) {
        const report = reportFor(identity, tag, endsPointer);
        const callback = (payload, timeStamp) => {
          const { phase, pointer, shift, alt, meta, ctrl, ...event } = JSON.parse(payload);
          if (phase === 'increment' || phase === 'decrement') return onAdjust?.(Object.freeze({ direction: phase, timeStamp }));
          if (phase === 'down') report.active.add(event.pointerId);
          if (phase === 'cancel' || phase === 'up') report.active.delete(event.pointerId);
          return onPointer?.(Object.freeze({ timeStamp, phase, ...event, pointerType: pointer, ...modifierKeys(shift, alt, meta, ctrl) }));
        };
        result.handlers.push(['onPointer', handle(), { ...callbackOf(callback, 'text', false, undefined, ['onPointer', tag, props.testId]), report }]);
      }
      if (pointerAxis !== 'both') wire('pointerAxis', pointerAxis);
      if (middleButton) wire('middleButton', 1);
      if (multiPointer) wire('multiPointer', 1);
      if (pointerHold) wire('pointerHold', 1);
    }
    // Zoom gestures and the wheel: each prop declares itself, so the engine arbitrates from the frame alone.
    for (const key of ['onPinch', 'onWheel']) {
      if (props[key] === undefined) continue;
      if (typeof props[key] !== 'function') throw Error(`VIEW_PROP: ${key} takes a function`);
      if (parent.inControl) throw Error(`VIEW_BUTTON: ${key} cannot sit inside a pressable control; put it on a <view> around the control`);
      const handler = props[key];
      on(key, payload => handler(key === 'onPinch' ? pinchEvent(JSON.parse(payload)) : wheelEvent(JSON.parse(payload))), 'text');
    }
    // A grid that pages: PageUp and PageDown ask for the previous or next page (a calendar's month).
    if (props.onPageTurn !== undefined) {
      const { onPageTurn } = props;
      if (typeof onPageTurn !== 'function') throw Error('VIEW_PROP: onPageTurn takes a function');
      on('onPage', (direction, timeStamp) => onPageTurn(Object.freeze({ direction, timeStamp })), 'text');
    }
    // A request for the element's own menu: a long press, a secondary click, the Menu key.
    if (props.onContextMenu !== undefined) {
      if (!['view', 'button', 'link', 'text'].includes(tag)) throw Error('VIEW_PROP: onContextMenu belongs to a <view>, <button>, <link> or <text>');
      const { onContextMenu } = props;
      if (typeof onContextMenu !== 'function') throw Error('VIEW_PROP: onContextMenu takes a function');
      if (!props.ariaDisabled) on('onContextMenu', (payload, timeStamp) => {
        const { x, y, pageX, pageY, pointer } = JSON.parse(payload);
        return onContextMenu(Object.freeze({ x, y, pageX, pageY, source: pointer, timeStamp }));
      }, 'text');
    }
    // Children the user drags or moves by keys into another place: the engine moves them on screen
    // and reports the drop; the page reorders its data.
    if (props.onReorder !== undefined) {
      const { onReorder } = props;
      if (typeof onReorder !== 'function') throw Error('VIEW_PROP: onReorder takes a function');
      on('onReorder', (payload, timeStamp) => {
        const { fromIndex, toIndex } = JSON.parse(payload);
        onReorder(Object.freeze({ fromIndex, toIndex, timeStamp }));
      }, 'text');
    }
    // Files dragged in from the desktop; the platform copies them into the app's temp storage first.
    if (props.onDrop !== undefined || props.onDropOver !== undefined) {
      if (tag !== 'view') throw Error('VIEW_PROP: onDrop and onDropOver belong to a <view>');
      const { onDrop, onDropOver } = props;
      if (typeof onDrop !== 'function') throw Error('VIEW_PROP: onDrop takes a function');
      if (onDropOver !== undefined && typeof onDropOver !== 'function') throw Error('VIEW_PROP: onDropOver takes a function');
      on('onDrop', (payload, timeStamp) => {
        const { files, omitted = [] } = JSON.parse(payload);
        onDrop(Object.freeze({ files: hostFiles(files), omitted: Object.freeze([...omitted]), timeStamp }));
      }, 'text');
      if (onDropOver) on('onDropOver', (payload, timeStamp) => onDropOver(Object.freeze({ over: JSON.parse(payload).over === true, timeStamp })), 'text');
    }
    if (props.reorderHandle !== undefined) {
      if (typeof props.reorderHandle !== 'boolean') throw Error('VIEW_PROP: reorderHandle is a boolean');
      if (props.reorderHandle) wire('reorderHandle', 1);
    }
    if (props.reorderFixed !== undefined) {
      if (typeof props.reorderFixed !== 'boolean') throw Error('VIEW_PROP: reorderFixed is a boolean');
      if (props.reorderFixed) wire('reorderFixed', 1);
    }
    // The element's content box once laid out, and after each change.
    // A canvas always hears its layout: `paint` and `paintFrame` get the size from it.
    // A handle's `box` reads the same report, on every element that lays out a box.
    if (props.onLayout !== undefined || tag === 'canvas' || (refCell && boxTags.has(tag))) {
      if (!boxTags.has(tag)) throw Error(`VIEW_PROP: onLayout belongs to an element with a box; <${tag}> has none`);
      const { onLayout } = props;
      if (onLayout !== undefined && typeof onLayout !== 'function') throw Error('VIEW_PROP: onLayout takes a function');
      const sized = tag === 'canvas' ? canvasCell(props, identity) : undefined;
      on('onLayout', (payload, timeStamp) => {
        const { width, height, minContentWidth, maxContentWidth, truncated = false, scale } = JSON.parse(payload);
        const size = { width, height, minContentWidth, maxContentWidth, truncated };
        if (sized) canvasLayout(sized, width, height, scale);
        if (refCell) layoutReached(refCell, size);
        onLayout?.(Object.freeze({ ...size, timeStamp }));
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
    if (props.glassId !== undefined) {
      if (typeof props.glassId !== 'string' || !props.glassId.length || utf8Bytes(props.glassId, 256) > 256 || /\s/.test(props.glassId)) throw Error('VIEW_ID: glassId is 1..256 UTF-8 bytes without spaces');
      wire('glassId', props.glassId);
    }
    if (props.id !== undefined) {
      if (typeof props.id !== 'string' || !props.id.length || props.id.length > 256 || /\s/.test(props.id)) throw Error('VIEW_ID: an id is 1..256 characters without spaces');
      wire('elementId', props.id);
    }
  }
  if (tag === 'dialog') {
    if (!props.ariaLabel) throw Error('VIEW_A11Y: <dialog> needs an accessible name; add aria-label="…"');
    wire('role', props.role ?? 'dialog');
    wire('modal', 1);
  }
  // A dev build says where each element the accessibility rules judge was written: a control,
  // an element with a role (as wired, so a dialog's default counts) or one a handler makes a stop;
  // and each text, which a warning about its overflow names.
  if (location !== undefined && (tag === 'text' || judged.has(tag) || focusing.some(name => props[name] !== undefined) || result.wire.some(([key]) => key === 'role')))
    wire('sourceLocation', sourceOf(location));

  switch (tag) {
    case 'link': {
      check.label(props.ariaLabel, 'VIEW_TEXT');
      if (props.onClick !== undefined && typeof props.onClick !== 'function') throw Error('VIEW_PROP: onClick');
      if (props.ariaLabel !== undefined) wire('ariaLabel', props.ariaLabel);
      const to = props.to === undefined ? undefined : linkTarget(props.to, props);
      if (!to && props.onClick === undefined && props.popoverTarget === undefined && props.interestFor === undefined) throw Error('VIEW_LINK: a <link> needs to, onClick, popoverTarget or interestFor, disabled or not; disabled only stops the press');
      // A menu's navigation row closes its menu as it follows `to`.
      const click = invokerHandler(to ? { ...props, onClick: () => requestNavigation(to) } : props, identity, parent.popovers ?? []);
      interestTrigger(props, identity, parent.popovers ?? []);
      if (props.interestFor !== undefined) wire('interestFor', props.interestFor);
      if (click && !disabled && !props.ariaDisabled) on('onClick', click, 'press');
      focusEvents(props, disabled, on);
      break;
    }
    case 'button': {
      check.label(props.ariaLabel, 'VIEW_BUTTON');
      if (props.onClick !== undefined && typeof props.onClick !== 'function') throw Error('VIEW_PROP: onClick');
      if (props.ariaLabel !== undefined) wire('ariaLabel', props.ariaLabel);
      const to = props.to === undefined ? undefined : linkTarget(props.to, props);
      if (to) wire('link', 1);
      // A menu's navigation row closes its menu as it follows `to`.
      const click = invokerHandler(to ? { ...props, onClick: () => requestNavigation(to) } : props, identity, parent.popovers ?? []);
      interestTrigger(props, identity, parent.popovers ?? []);
      if (props.interestFor !== undefined) wire('interestFor', props.interestFor);
      if (props.keepFocus !== undefined && typeof props.keepFocus !== 'boolean') throw Error('VIEW_PROP: keepFocus is a boolean');
      if (props.keepFocus) wire('keepFocus', 1);
      if (props.repeat !== undefined && typeof props.repeat !== 'boolean') throw Error('VIEW_PROP: repeat is a boolean');
      if (props.repeat) wire('repeat', 1);
      if (props.readOnly !== undefined) {
        if (typeof props.readOnly !== 'boolean' || props.role !== 'radio') throw Error('VIEW_PROP: readOnly is a boolean on a <button role="radio">');
        if (props.readOnly) wire('readOnly', 1);
      }
      if (click && !disabled && !props.ariaDisabled) {
        // A held repeat button presses its current onClick, whatever render last gave it.
        if (props.repeat) result.handlers.push(['onClick', handle(), callbackOf(click, 'press', false, { identity, callback: click }, ['onClick', tag, props.testId])]);
        else on('onClick', click, 'press');
      }
      focusEvents(props, disabled, on);
      break;
    }
    case 'checkbox': case 'switch':
      check.label(props.ariaLabel, 'VIEW_CHECK');
      if (props.value !== undefined && typeof props.value !== 'boolean') throw Error('VIEW_CHECK: value must be boolean');
      if (props.ariaLabel !== undefined) wire('ariaLabel', props.ariaLabel);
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
      if (props.readOnly !== undefined && typeof props.readOnly !== 'boolean') throw Error('VIEW_CHECK: readOnly is a boolean');
      if (props.readOnly) wire('readOnly', 1);
      if (props.trackPlacement !== undefined) {
        if (tag !== 'switch' || (props.trackPlacement !== 'start' && props.trackPlacement !== 'end')) throw Error('VIEW_CHECK: trackPlacement is "start" or "end" on a <switch>');
        if (props.trackPlacement === 'start') wire('trackStart', 1);
      }
      // The core sends an unbound control's new value; a controlled press sends none, and on a
      // mixed checkbox it checks, as in the DOM (the page clears `indeterminate`). An unbound
      // control needs the handler even without onChange, or it draws disabled.
      if (!disabled && !props.readOnly && (props.onChange || props.value === undefined)) {
        const { onChange, value, indeterminate } = props;
        on('onCheckedChange', next => onChange?.(next ?? (indeterminate === true || !value)), 'check');
      }
      break;
    case 'slider': {
      check.slider(props);
      if (props.orientation !== undefined && props.orientation !== 'horizontal' && props.orientation !== 'vertical')
        throw Error('VIEW_SLIDER: orientation is "horizontal" or "vertical"');
      if (props.orientation === 'vertical') wire('vertical', 1);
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
      for (const [key, name] of [['sliderMin', 'min'], ['sliderMax', 'max'], ['sliderStep', 'step'], ['ariaLabel', 'ariaLabel']])
        wire(key, props[name]);
      if (thumb) { wire('sliderOther', thumb.other); wire('sliderThumb', thumb.upper ? 'upper' : 'lower'); }
      if (props.bufferedValue !== undefined) wire('sliderSecondary', check.sliderSecondary(props));
      const { onChange, onChangeEnd, onPressChange } = props;
      if (onChangeEnd !== undefined && typeof onChangeEnd !== 'function') throw Error('VIEW_SLIDER: onChangeEnd takes a function');
      // An unbound slider needs the handler even without a callback, or it draws disabled; the core
      // sends it only a changed, snapped value.
      if ((onChange || onChangeEnd || unbound) && !disabled) on('onSliderChange', value => {
        const next = within(check.sliderValue(props, value));
        if (!unbound && next === sliderValue(identity, props.value)) return;
        onChange?.(next);
        if (onChangeEnd) changeEnd(identity, next, onChangeEnd);
      }, 'number');
      if (onPressChange !== undefined || onChangeEnd) {
        if (onPressChange !== undefined && typeof onPressChange !== 'function') throw Error('VIEW_SLIDER: onPressChange takes a function');
        const report = pressed => {
          if (onChangeEnd) pressEnd(identity, pressed, onChangeEnd);
          return onPressChange?.(Object.freeze({ pressed, timeStamp: Date.now() }));
        };
        // Kept while disabled: a press that a disable ends still reaches its current callback.
        result.handlers.push(['onSliderPress', handle(),
          callbackOf(() => pressChange(identity, report), 'void', false, { identity, callback: report })]);
      }
      break;
    }
    case 'input': case 'textarea':
      check.label(props.ariaLabel, 'VIEW_INPUT');
      if (!validInputText(props.value === undefined ? '' : props.value) || !validInputText(props.placeholder === undefined ? '' : props.placeholder)) throw Error('VIEW_INPUT: invalid text');
      if (props.autoFocus !== undefined && typeof props.autoFocus !== 'boolean') throw Error('VIEW_INPUT: autoFocus');
      const { keyboard, secure, inputFilter } = check.editorKind(tag, props);
      const attributes = check.editor(tag, props, keyboard);
      if (props.onSubmit !== undefined && typeof props.onSubmit !== 'function') throw Error('VIEW_INPUT: onSubmit');
      if (props.ariaLabel !== undefined) wire('ariaLabel', props.ariaLabel);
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
      if (flat.length) {
        if (props.value === undefined) throw Error(`VIEW_PROP: runs on <${tag}> describe its value; give it value or bind`);
        if (['password', 'number', 'date', 'time'].includes(props.type))
          throw Error(`VIEW_PROP: <input type="${props.type}"> shows ${props.type === 'password' ? 'a mask' : 'its own form of the value'}; it takes no runs`);
      }
      if (secure) wire('secure', 1);
      if (props.autoFocus !== undefined) wire('autoFocus', +props.autoFocus);
      // A textarea whose Return key names an action submits instead of breaking the line.
      if (tag === 'textarea' && ['done', 'go', 'search', 'send'].includes(props.enterKeyHint)) wire('submitOnEnter', 1);
      // A `useEditor` handle's commands.
      const selection = refCell && editorRequest(refCell);
      if (selection) wire('selectionRequest', selection);
      if (refCell?.picker) {
        if (keyboard === 'date' || keyboard === 'time') { if (!disabled && props.readOnly !== true) wire('pickerRequest', refCell.picker); }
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
      if (!disabled && props.onChange) on('onInput', props.onChange, 'input');
      if (!disabled && props.onSubmit) { const { onSubmit } = props; on('onSubmit', (value, timeStamp) => onSubmit(Object.freeze({ value, timeStamp })), 'text'); }
      if (props.heldKeys !== undefined) {
        const map = props.heldKeys, { names, error } = authoringRules.key.heldKeys;
        if (!map || typeof map !== 'object' || Array.isArray(map) ||
            Object.keys(map).some(key => !names.includes(key) || typeof map[key] !== 'function'))
          throw Error(`VIEW_INPUT: ${error}`);
        if (!disabled && Object.hasOwn(map, 'Space')) {
          const { Space } = map;
          const report = reportFor(identity, tag, takesSpace);
          const callback = (held, timeStamp) => {
            if (held) report.active.add('Space'); else report.active.delete('Space');
            return Space(Object.freeze({ key: 'Space', held, timeStamp }));
          };
          result.handlers.push(['onHeldSpace', handle(), { ...callbackOf(callback, 'check', false, undefined, ['heldKeys', tag, props.testId]), report }]);
        }
      }
      // Keys the page takes from the editor: the map's keys are the capture set.
      if (props.keys !== undefined) {
        const map = props.keys, keys = map && typeof map === 'object' ? Object.keys(map) : null;
        const refused = keys?.find(key => has(authoringRules.key.keys, key));
        if (refused) throw Error(`VIEW_INPUT: ${authoringRules.key.keys[refused]}`);
        if (!keys || !keys.length || keys.some(key => !(editingKeys.has(key) || shiftLetterKey.test(key) || isEditorChord(key)) || typeof map[key] !== 'function'))
          throw Error(`VIEW_INPUT: keys maps ${[...editingKeys].join(', ')}, Mod+Shift+<A-Y> or a useKeyCommand chord to functions`);
        if (!disabled) {
          wire('keyMap', keys.join(' '));
          // Named `keys` in failures: the page wrote no onKeyDown.
          result.handlers.push(['onKeyDown', handle(), callbackOf(event => { if (Object.hasOwn(map, event.key)) return map[event.key](event); }, 'key', false, undefined, ['keys', tag, props.testId])]);
        }
      }
      if (props.onSelectionChange !== undefined) {
        if (typeof props.onSelectionChange !== 'function') throw Error('VIEW_INPUT: onSelectionChange takes a function');
        const { onSelectionChange } = props;
        if (!disabled) on('onSelectionChange', (payload, timeStamp) => {
          const { start, end, caret, rects, line, lineCount } = JSON.parse(payload);
          onSelectionChange(Object.freeze({ start, end, caret, rects, ...(line === undefined ? {} : { line, lineCount }), timeStamp }));
        }, 'text');
      }
      if (props.onPaste !== undefined) {
        if (typeof props.onPaste !== 'function') throw Error('VIEW_INPUT: onPaste takes a function');
        if (!disabled && props.readOnly !== true) on('onPaste', props.onPaste, 'paste');
      }
      for (const name of ['onUndo', 'onRedo']) if (props[name] !== undefined) {
        if (typeof props[name] !== 'function') throw Error(`VIEW_INPUT: ${name} takes a function`);
        // A read-only editor has nothing to undo: its undo is the page's.
        if (!disabled && props.readOnly !== true) on(name, props[name], 'command');
      }
      for (const name of ['onCopy', 'onCut']) if (props[name] !== undefined) {
        if (typeof props[name] !== 'function') throw Error(`VIEW_INPUT: ${name} takes a function`);
        // What a password field holds leaves it no way, and a read-only one cuts nothing.
        if (!disabled && !secure && (name === 'onCopy' || props.readOnly !== true)) on(name, props[name], 'command');
      }
      if (props.onSelectAll !== undefined) {
        if (typeof props.onSelectAll !== 'function') throw Error('VIEW_INPUT: onSelectAll takes a function');
        if (!disabled) on('onSelectAll', props.onSelectAll, 'command');
      }
      for (const name of ['canUndo', 'canRedo', 'canCopy']) if (props[name] !== undefined) {
        if (typeof props[name] !== 'boolean') throw Error(`VIEW_INPUT: ${name} takes a boolean`);
        wire(name, +props[name]);
      }
      // The caret entered or left the editor.
      focusEvents(props, disabled, on);
      break;
    case 'select': {
      check.label(props.ariaLabel, 'VIEW_SELECT');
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
      // The box shows the chosen label, else the placeholder in placeholder color.
      result.text = chosen?.label ?? props.placeholder ?? '';
      if (props.ariaLabel !== undefined) wire('ariaLabel', props.ariaLabel);
      // Unbound (no value or bind): the core keeps the choice and shows its label.
      const unbound = props.value === undefined;
      if (!unbound) wire('inputValue', chosen ? chosen.value : '');
      else if (props.defaultValue !== undefined) wire('defaultValue', props.defaultValue);
      if (props.placeholder !== undefined) wire('placeholder', props.placeholder);
      wire('selectOptions', options);
      // The core sends an unbound select only a new choice; without onChange it still needs the handler.
      if ((props.onChange || unbound) && !disabled) {
        const { onChange } = props;
        on('onSelect', value => { if (unbound || value !== props.value) onChange?.(value); }, 'text');
      }
      focusEvents(props, disabled, on);
      break;
    }
    case 'image':
      check.image(props);
      wire('imageSrc', props.src);
      if (props.alt !== undefined) wire('imageAlt', props.alt);
      if (props.retryKey !== undefined) wire('imageRetryKey', props.retryKey);
      if (props.placeholder !== undefined) wire('imagePlaceholder', props.placeholder);
      if (props.onLoad) on('onImageLoad', props.onLoad, 'void', true);
      if (props.onError) {
        const { onError } = props;
        on('onImageError', (payload, timeStamp) => {
          onError(Object.freeze({ error: hostFailure(JSON.parse(payload)), timeStamp }));
        }, 'text', true);
      }
      break;
    case 'video': {
      check.video(props);
      const name = props.player === undefined ? undefined : playerName(props.player);
      if (props.player !== undefined && name === undefined) throw Error('VIEW_VIDEO: player on <video> takes the handle useVideo() returns');
      const source = props.src ?? props.sources;
      if (source === undefined && name === undefined) throw Error(`VIEW_PROP: ${authoringRules.exclusive.videoSource.missing}`);
      if (props.src !== undefined) wire('videoSrc', props.src);
      if (props.sources !== undefined) wire('videoSources', props.sources.map(({ src, label }) => ({ src, label })));
      // A named player is the page's; a bare <video> owns one keyed by its place in the tree.
      wire('videoPlayer', name === undefined ? `el:${identity}` : `name:${name}`);
      if (name !== undefined && parent.inDialog) shownInDialog(name);
      if (props.poster !== undefined) wire('videoPoster', props.poster);
      // Without autoPlay a player waits on its first frame, as HTML's.
      if (source !== undefined) wire('videoPaused', +!props.autoPlay);
      for (const [key, prop] of videoFlags) if (props[prop] !== undefined) wire(key, +props[prop]);
      if (props.ariaLabel !== undefined) { check.label(props.ariaLabel, 'VIEW_VIDEO'); wire('ariaLabel', props.ariaLabel); }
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
          if (handler) handler(Object.freeze(type === 'error' ? { error: videoError(status.error), timeStamp } : { ...detail, timeStamp }));
        }
      }, 'text', true);
      break;
    }
    case 'webview':
      check.webview(props);
      wire('ariaLabel', props.ariaLabel);
      resolveWebView(props, identity, parent, wire, on);
      break;
    case 'canvas': {
      check.label(props.ariaLabel, 'VIEW_CANVAS', true);
      wire('ariaLabel', props.ariaLabel);
      const cell = canvasCell(props, identity);
      const gpu = canvasKind(props, cell) === 'webgpu' ? resolveWebGPUCanvas(props, cell) : undefined;
      wire('canvasDrawing', resolveCanvas(props, identity, gpu));
      break;
    }
    case 'vector': {
      const { imageFit: fit, ...fields } = result.fields;
      result.fields = fields;
      wire('vectorSource', check.vector(props, fit));
      break;
    }
  }
  if ((tag === 'scroll' || tag === 'list') && props.scrollEdgeAction !== undefined) {
    const { scrollEdgeAction } = props;
    if (typeof scrollEdgeAction !== 'function') throw Error('VIEW_PROP: scrollEdgeAction takes a function');
    on('scrollEdgeAction', scrollEdgeCallback(identity, scrollEdgeAction, ['scrollEdgeAction', tag, props.testId]), 'text');
  }
  if ((tag === 'scroll' || tag === 'list') && props.onVisibleChange !== undefined) {
    const { onVisibleChange, itemKeys } = props;
    if (typeof onVisibleChange !== 'function') throw Error('VIEW_PROP: onVisibleChange takes a function');
    on('onVisibleChange', payload => onVisibleChange(visibleEvent(JSON.parse(payload), tag === 'list' ? itemKeys : undefined)), 'text');
  }
  if (tag === 'list') {
    check.listKeys(props);
    result.list = listState(props, identity, direction, parent.contexts, refCell);
    result.list.inGrid = parent.inGrid || props.role === 'grid';
    render.lists++;
  } else if (runs) {
    // Nested spans flatten into one run list; inner runs layer over the outer span's style.
    const extra = tag === 'span' || tag === 'link' ? style.author : undefined;
    // A popover or dialog a run's component returns beside it takes no inline space: it is lifted
    // out and placed after the paragraph, where the top layer draws it anyway.
    const lifted = [];
    const runParent = {
      tag, typography: style.typography, direction, extra, inText: true, inControl: parent.inControl, inLink: parent.inLink || tag === 'link',
      inDialog: parent.inDialog, popovers: parent.popovers, contexts: parent.contexts,
      inEditor: parent.inEditor || editor, inShorthand: parent.inShorthand || props.shorthand === true,
    };
    const runOf = (child, slot, key) => {
      if (inline(child) && extra === undefined) {
        if (depth + 1 > limits.depth) throw Error('VIEW_LIMIT: children too deep');
        const text = String(child);
        if (overText(text)) throw textTooLong('span');
        return [{
          tag: 'span', element: 'span', props: {}, fields: {}, states: {}, typography: style.typography,
          identity: `${identity}/${tag}/${sitePart(true, slot, key)}`, text, wire: [], handlers: [], children: [],
        }];
      }
      const run = resolveNode(inline(child) ? h('span', {}, child) : child, `${identity}/${tag}/${sitePart(true, slot, key)}`, depth + 1, runParent,
        { base: `${identity}/${tag}/`, slot, key, run: true, depth: depth + 1, nesting: 0 });
      return run?.fragment ? run.fragment.flatMap(entry => entry.claimOnly ? [] : takeRun(entry.node, true)) : takeRun(run, false);
    };
    const takeRun = (run, inFragment) => {
      if (run === null) return [];
      if (run.lifted) lifted.push(...run.lifted);
      if (run.wire.some(([name]) => name === 'topLayer')) { lifted.push(run); return []; }
      if (inFragment && run.element !== 'span' && run.element !== 'link')
        throw Error(`VIEW_TEXT: a component inside <${tag}> returns a <${run.element}> beside its text; with text it may return <span>, <link>, a popover or a <dialog>`);
      return (run.element === 'span' || run.element === 'link') && run.children.length ? run.children : [run];
    };
    result.children = flat.flatMap((child, position) => runOf(child, authored[position].slot, authored[position].key));
    if (props.shorthand === true) result.children = result.children.map(run => ({ ...run, shorthand: true }));
    else if (tag === 'span' || editor) result.children = shorthandGroups(result.children, editor);
    if (editor) editorRuns(tag, props.value, result.children);
    // The host counts every run of one <text> together.
    if (!parent.inText && overText(result.children.map(run => run.text).join(''))) throw textTooLong(tag);
    if (lifted.length) result.lifted = lifted;
    // A styled link becomes consecutive link pieces sharing one handle, label and pressed style.
    if (tag === 'link') result.children = result.children.map((piece, i) => ({
      ...piece, tag: 'link', element: 'link', states: result.states, handlers: result.handlers.map(entry => [...entry]),
      // The first piece stands for the whole link, so it answers to the link's test id.
      props: i === 0 && props.testId !== undefined ? { ...piece.props, testId: props.testId } : piece.props,
      wire: [...piece.wire, ...result.wire.filter(([key]) => i === 0 || key !== 'ariaLabel')],
    }));
  } else if (!leaf) {
    // Placed children and, for unkeyed ones, the slot they were authored at.
    const keys = new Set(), last = flat.length - 1, placed = [], slots = [];
    const claim = key => {
      if (key !== undefined && typeof key !== 'string') throw Error('VIEW_KEY: expected string');
      if (key !== undefined && keys.has(key)) throw Error(`VIEW_KEY: duplicate sibling key ${JSON.stringify(key)} under <${tag}>`);
      if (key !== undefined) keys.add(key);
    };
    // Plain sibling boxes resolve alike: one class string, the same parent and no children give
    // the same node, so a list of them (a class flip over hundreds) resolves each string once.
    const resolvedAlike = new Map();
    const place = ({ child, slot: at, key }, position) => {
      claim(key);
      const alike = plainBox(child) ? `${readNode(child)[1].className ?? ''}\u0000${position < last}` : undefined;
      const twin = alike === undefined ? undefined : resolvedAlike.get(alike);
      if (twin) {
        take({ ...twin, identity: `${identity}/${tag}/${sitePart(false, at, key)}`, props: { ...twin.props, key }, wire: [...twin.wire], handlers: [], children: [] }, at, key);
        return;
      }
      const node = resolveNode(child, `${identity}/${tag}/${sitePart(false, at, key)}`, depth + 1, {
        tag, typography: style.typography, direction, extra: position < last ? style.children : undefined, every: style.every,
        sibling: { index: position, count: flat.length },
        inControl: parent.inControl || admission.tags[element.wire].children === 'content',
        inLinkButton: parent.inLinkButton || linked,
        inDialog: parent.inDialog || tag === 'dialog',
        inGrid: parent.inGrid || props.role === 'grid',
        popovers: props[popoverScope] ?? parent.popovers, contexts: parent.contexts,
      }, { base: `${identity}/${tag}/`, slot: at, key, run: false, depth: depth + 1, nesting: 0 });
      // A component's fragment opens in its place, each child named under the component's slot or key.
      if (node?.fragment) for (const entry of node.fragment) { claim(entry.key); if (!entry.claimOnly) take(entry.node, entry.slot, entry.key); }
      else {
        if (alike !== undefined && node !== null && !node.lifted) resolvedAlike.set(alike, node);
        take(node, at, key);
      }
    };
    const take = (node, at, key) => {
      if (node === null) return;
      if (key === undefined) { placed.push(node); slots.push(at); }
      else {
        // Inside a keyed fragment the wire key is the composed one native names the node by.
        placed.push(node.props.key === key ? node : { ...node, props: { ...node.props, key } });
        slots.push(undefined);
      }
      if (node.lifted) for (const layer of liftedFrom(node, key === undefined ? `position:${at}` : `key:${key}`)) { placed.push(layer); slots.push(undefined); }
    };
    for (let position = 0; position < authored.length; position++) place(authored[position], position);
    result.children = placed;
    if (style.children && placed.some(child => child.fields?.display === 'contents'))
      throw Error(spacedContents);
    // A pressable control around nothing but another control adds a second target for one action.
    if ((tag === 'button' || tag === 'checkbox') && result.children.length === 1 && interactiveTags.has(result.children[0].tag))
      throw Error(`VIEW_BUTTON: <${tag}> holds only a <${result.children[0].tag}>; put the action on that control`);
    // Native names an unkeyed child by its rendered position; where a hole moved it, send the slot.
    for (let ordinal = 0; ordinal < placed.length; ordinal++) {
      const at = slots[ordinal];
      if (at !== undefined && at !== String(ordinal)) placed[ordinal] = { ...placed[ordinal], slot: at };
    }
  }
  if (style.descendants && result.children.some(holdsDisabled)) result.fields = { ...result.fields, ...style.descendants };
  return result;
}

/**
 * A `<view>` with only `className` (and `key`) and no children, whose classes read neither its
 * position among siblings nor data-* props: it resolves from its class string and parent alone.
 */
function plainBox(child) {
  if (!isNode(child)) return false;
  const record = readNode(child), props = record[1];
  if (record[0] !== 'view' || record[2].length !== 0 || Object.getOwnPropertySymbols(props).length) return false;
  for (const name in props) if (name !== 'className' && name !== 'key') return false;
  const className = props.className;
  if (className === undefined) return true;
  return typeof className === 'string' && (classInfo(className).reads & 3) === 0;
}

/** The top-layer parts a paragraph lifted out, keyed by where each sits so it keeps its place as others open and close. */
export function liftedFrom(node, part) {
  return (node.lifted ?? []).map(layer => ({ ...layer, props: { ...layer.props, key: `lx-lifted:${part}${layer.identity.slice(node.identity.length)}` } }));
}

// Whether a resolved node or one below it is disabled.
const holdsDisabled = node => (node.props !== undefined && disabledStyle(node.props)) || (node.children ?? []).some(holdsDisabled);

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
const propRuleOrder = new Map(Object.keys(authoringRules.prop).map((name, index) => [name, index]));
function authoredRules(tag, props, parent) {
  if (typeof tag !== 'string' || !has(elements, tag)) return;
  const kind = tag;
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
  // A node sets a few props and the table names dozens: check the ones it sets, in table order.
  let named = null;
  for (const name in props) if (props[name] !== undefined && propRuleOrder.has(name)) (named ??= []).push(name);
  if (named === null) return;
  if (named.length > 1) named.sort((a, b) => propRuleOrder.get(a) - propRuleOrder.get(b));
  for (const name of named) {
    const value = props[name];
    for (const rule of authoringRules.prop[name])
      if ((!rule.on || rule.on.includes(kind)) && (!('value' in rule) || rule.value === value) && breaks(rule, kind, role, props)) throw Error(`${rule.code ?? 'VIEW_PROP'}: ${rule.error}`);
  }
}

// A UTF-16 unit is at most 3 UTF-8 bytes, so only a long string is measured.
const overText = text => text.length * 3 > limits.textBytes && utf8Bytes(text, Infinity) > limits.textBytes;
const textTooLong = tag => Error(`VIEW_TEXT: <${tag}> holds more than ${limits.textBytes / 1024} KiB of text; split it across several <text> elements, or show a long transcript as a <List> of rows`);

function semantics(tag, props, wire, parent) {
  const { role, ariaLevel, ariaHidden, ariaLive } = props;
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
    if (current !== true && (current === 'true' || !fieldOptions.ariaCurrent.includes(current))) throw Error('VIEW_PROP: aria-current is "page", "step", "location", "date" or a boolean');
    wire('ariaCurrent', String(current));
  }
  const sort = props['aria-sort'];
  if (sort !== undefined) {
    if (!fieldOptions.ariaSort.includes(sort)) throw Error('VIEW_PROP: aria-sort is "ascending" or "descending"; leave it out while unsorted');
    wire('ariaSort', sort);
  }
  if (props.ariaDisabled !== undefined) {
    if (typeof props.ariaDisabled !== 'boolean') throw Error('VIEW_PROP: aria-disabled is a boolean');
    if (props.ariaDisabled) wire('ariaDisabled', 1);
  }
  // One authored name; a heading's level and a tree item's or row's depth stay two fields on the wire.
  if (ariaLevel !== undefined && role === 'heading') {
    if (!Number.isInteger(ariaLevel) || ariaLevel < 1 || ariaLevel > 6) throw Error('VIEW_PROP: a heading\'s aria-level is an integer 1..6');
    wire('headingLevel', ariaLevel);
  } else if (ariaLevel !== undefined) {
    if ((role !== 'treeitem' && role !== 'row') || (role === 'row' && !parent.inGrid)) throw Error(`VIEW_PROP: ${authoringRules.prop['aria-level'][0].error}`);
    if (!Number.isInteger(ariaLevel) || ariaLevel < 1 || ariaLevel > 32) throw Error('VIEW_PROP: a tree item\'s or row\'s aria-level is an integer 1..32');
    wire('ariaLevel', ariaLevel);
  }
  if (props.tabIndex !== undefined) {
    if (props.tabIndex !== -1) throw Error('VIEW_PROP: tabIndex must be -1');
    wire('tabIndex', -1);
  }
  if (ariaHidden !== undefined) {
    if (typeof ariaHidden !== 'boolean') throw Error('VIEW_PROP: aria-hidden must be boolean');
    if (ariaHidden) wire('ariaHidden', 1);
  }
  if (ariaLive !== undefined) {
    if (!fieldOptions.ariaLive.includes(ariaLive)) throw Error('VIEW_PROP: aria-live must be off, polite or assertive');
    wire('ariaLive', ariaLive);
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
  if (['view', 'page', 'text', 'dialog', 'popover', 'list'].includes(tag) && props.ariaLabel !== undefined) {
    check.label(props.ariaLabel, 'VIEW_PROP');
    wire('ariaLabel', props.ariaLabel);
  }
}

// `drag="x|y"`: the host moves the element with the finger between its snap points (offsets
// from where layout put it, px or % of its own size) and springs it to one on release.
const dragPoint = /^-?\d+(\.\d+)?%$/;
function dragElement(tag, props, wire, on, release, key) {
  const { drag: axis, dragSnapPoints: points = [0], snapBind: cell, snapIndex, onSnapIndexChange, onDragStart, onDragEnd } = props;
  if (axis !== 'x' && axis !== 'y') throw Error('VIEW_PROP: drag is "x" or "y"');
  if (!Array.isArray(points) || !points.length || points.length > limits.dragSnapPoints ||
      points.some(point => typeof point === 'number' ? !Number.isFinite(point) || Math.abs(point) > limits.styleNumber
        : typeof point !== 'string' || !dragPoint.test(point) || Math.abs(parseFloat(point)) > 1000))
    throw Error(`VIEW_PROP: dragSnapPoints are 1..${limits.dragSnapPoints} offsets in px or %`);
  if (tag !== 'dialog' && tag !== 'button' && !props.ariaLabel)
    throw Error('VIEW_A11Y: an element with drag needs aria-label, so assistive tech can move it');
  for (const [name, value] of [['onDragStart', onDragStart], ['onDragEnd', onDragEnd], ['onSnapIndexChange', onSnapIndexChange]])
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
  on('onDragEvent', (payload, timeStamp) => {
    const event = JSON.parse(payload);
    if (event.phase === 'start') onDragStart?.(Object.freeze({ timeStamp }));
    else if (event.phase === 'end') onDragEnd?.(Object.freeze({ index: event.index, velocity: event.velocity, timeStamp }));
    else if (event.phase === 'settle' && Number.isInteger(event.index) && event.index >= 0 && event.index < points.length) {
      if (cell !== undefined && cell.value !== event.index) cell.set(event.index);
      else if (snapIndex !== undefined) {
        snapSettled(key, event.index, index, onSnapIndexChange && event.index !== index ? () => onSnapIndexChange(event.index) : undefined);
      } else if (onSnapIndexChange && event.index !== index) onSnapIndexChange(event.index);
      // A dialog that came to rest wholly off screen is dismissed.
      if (event.hidden === true) close?.('drag');
    }
  }, 'text');
}

// A select's options, validated and sent whole.
function selectOptions(props) {
  if (!Array.isArray(props.options) || !props.options.length || props.options.length > limits.selectOptions) throw Error(`VIEW_SELECT: expected 1..${limits.selectOptions} options`);
  const values = new Set(), ended = new Set();
  let current;
  return props.options.map(option => {
    if (!option || typeof option !== 'object' || Object.keys(option).some(k => !['value', 'label', 'disabled', 'data-testid', 'group'].includes(k)) ||
        typeof option.value !== 'string' || !option.value.length || option.value.length > 256 || values.has(option.value) ||
        typeof option.label !== 'string' || !validInputText(option.label) || (option.disabled !== undefined && typeof option.disabled !== 'boolean') ||
        // The picker names the group by it, as an `aria-label`.
        (option.group !== undefined && (typeof option.group !== 'string' || !option.group.trim() || utf8Bytes(option.group, 1025) > 1024 || option.group.includes('\0'))))
      throw Error('VIEW_SELECT: invalid or duplicate option');
    if (option.group !== current) {
      if (current !== undefined) ended.add(current);
      if (ended.has(option.group)) throw Error(`VIEW_SELECT: the options of group "${option.group}" sit next to each other`);
      current = option.group;
    }
    values.add(option.value);
    const out = { value: option.value, label: option.label };
    if (option.disabled) out.disabled = true;
    if (option.group !== undefined) out.group = option.group;
    return out;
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
function listState(props, identity, direction, contexts, refCell) {
  const old = page.committed?.lists.get(identity);
  const rowSource = props.row?.__lxRows, rowEnv = rowSource ? JSON.stringify(envOf(render.view) ?? null) : undefined;
  // Rows render later, against the whole environment.
  if (rowSource) {
    noteViewportRead();
    noteEnv('*');
  }
  // The prop is where the list rests and always goes on the wire; a handle's request only moves it,
  // so it goes beside the prop, in the one render that takes it.
  const prop = props.anchor === undefined ? null : JSON.stringify(props.anchor);
  const asked = scrollRequest(refCell, !old);
  let scrollSeq = old?.scrollSeq ?? 0, request;
  if (asked?.seq > scrollSeq) {
    scrollSeq = asked.seq;
    // The index counts this render's rows; an empty list has none to go to and stays.
    if (props.count > 0) request = { seq: asked.seq, ...(asked.end ? { end: true } : { index: Math.min(asked.index, props.count - 1), align: asked.align }),
      ...(asked.durationMs ? { durationMs: asked.durationMs } : {}) };
  }
  // What this render moves the list to: a request, else a new prop value (a request wins a tie).
  const move = request ?? (old && prop !== old.prop ? props.anchor : undefined);
  const anchor = move === undefined ? null : JSON.stringify(move);
  // Row state is remapped by key only when there is some; a fresh list needs no positions.
  const positions = props.itemKeys && old?.states?.size ? keyPositions(props.itemKeys) : null;
  const states = positions
    ? new Map([...(old?.states ?? [])].flatMap(([, state]) => positions.has(state.key) ? [[positions.get(state.key), state]] : []))
    : new Map([...(old?.states ?? [])].filter(([i]) => i < props.count));
  const anchorChanged = Boolean(old && old.count === props.count && anchor !== null);
  if (anchorChanged && !move.durationMs) render.candidate?.movedAnchors?.set(identity, anchor);
  return { count: props.count, previousCount: old?.count ?? props.count, prop, scrollSeq, request, move, anchorChanged,
    // After a hot swap no row built by the old module stands in for one.
    anchorCache: page.swap === null ? old?.cache ?? null : null,
    states, cache: new Map(), pure: new Set(), reusable: page.swap === null ? reusableRows(old, props, rowEnv, direction) : null, rowSource, rowEnv, direction, contexts, owners: owners.slice(-3),
    window: old?.window ? { ...old.window, start: Math.min(old.window.start, props.count), end: Math.min(old.window.end, props.count) } : null };
}

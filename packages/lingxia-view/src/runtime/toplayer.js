// HTML's top layer: an open <dialog> or popover lays out against the whole page and paints above
// it in open order, wherever it sits in the tree. Native routes `topLayer` boxes to the root.
import { h } from './nodes.js';
import { render, page } from './state.js';
import { envOf, cellOf, noteViewportRead, scopedSizeClass } from './hooks.js';
import { noteEnv } from './memo.js';
import { resolveClasses } from '../style/classes.js';
import { limits } from '../generated/contract.js';
import { report } from './actions.js';
import { foldInsets, clearOfFold } from './fold.js';
import { dropSlice } from './encode.js';
import { cancelable, refuseBoolean } from './cancelable.js';

/** Marks the panel a <dialog> or popover expands to, so resolution does not expand it again. */
export const panelMark = Symbol('top-layer panel');
/** A dialog's close, for its panel to call when dragged off screen. */
export const dragClose = Symbol('drag close');
/** Marks a backdrop that fades with how much of its dragged dialog is on screen. */
export const scrimMark = Symbol('drag scrim');
/** The padding of a backdrop's hole around its popover's anchor. */
export const spotlightMark = Symbol('spotlight');
/** The `{ starting, exit }` paint a dialog's backdrop enters from and leaves toward. */
export const presenceStyle = Symbol('backdrop presence');
/** Marks a panel whose `backdrop:` classes style its backdrop: a dialog's, or a light-dismiss popover's. */
export const backdropOwner = Symbol('backdrop owner');
/** The popover ids a node sits inside, innermost last. */
export const popoverScope = Symbol('popover scope');

const popoverTags = new Set(['view']);
const closers = new Set(['any', 'closerequest', 'none']);
// Below Logic's feedback and the pickers, which the View draws over everything.
const layerZ = 9000;

let uncontrolled = new Set(), anchors = new Map(), opened = new Map(), refused = new Set();
// An open dialog's bound drag cell and the detent it opened at, put back however it closes.
let resting = new Map();
let invoker = null, sequence = 0;
// A submenu and the menu whose item opened it.
let submenus = new Map();

export function resetTopLayer() {
  uncontrolled = new Set(); anchors = new Map(); opened = new Map(); refused = new Set(); resting = new Map();
  invoker = null; sequence = 0; submenus = new Map();
}

function collected() {
  return render.candidate.topLayer ??= { entries: [], popovers: new Map(), invokers: [], interests: [] };
}

/** Where the layer stands as a component starts, for `layerSince`. */
export function layerMark() {
  const top = render.candidate.topLayer;
  return top ? [top.entries.length, top.popovers.size, top.invokers.length, top.interests.length] : [0, 0, 0, 0];
}

/**
 * What a component's subtree added to the layer since `mark`: its closed popovers, invokers and
 * interest triggers, which a recall of the subtree adds again. `null` when it holds an open overlay,
 * which is never recalled.
 */
export function layerSince(mark) {
  const top = render.candidate.topLayer;
  if (!top) return undefined;
  if (top.entries.length !== mark[0]) return null;
  if (top.popovers.size === mark[1] && top.invokers.length === mark[2] && top.interests.length === mark[3]) return undefined;
  // Copied: a toggle opens the committed entry in place.
  const popovers = [...top.popovers].slice(mark[1]).map(([id, entry]) => [id, { ...entry, open: false }]);
  return { popovers, invokers: top.invokers.slice(mark[2]), interests: top.interests.slice(mark[3]) };
}

/** A layer a window pass adds rows to without touching the one it starts from. */
export function copyLayer(top) {
  return top && { entries: [...top.entries], popovers: new Map(top.popovers), invokers: [...top.invokers], interests: [...top.interests] };
}

/** What one list row added to the layer since `mark`, as the same entries; `undefined` for nothing. */
export function rowLayer(mark) {
  const top = render.candidate.topLayer;
  if (!top || (top.entries.length === mark[0] && top.popovers.size === mark[1] && top.invokers.length === mark[2] && top.interests.length === mark[3])) return undefined;
  return { entries: top.entries.slice(mark[0]), popovers: [...top.popovers].slice(mark[1]), invokers: top.invokers.slice(mark[2]), interests: top.interests.slice(mark[3]) };
}

/** Takes a row that is no longer built out of the layer: it renders and adds itself again when it comes back. */
export function dropRowLayer(layer) {
  const top = render.candidate.topLayer;
  if (!top) return;
  const without = (list, gone) => { for (const entry of gone) { const at = list.indexOf(entry); if (at >= 0) list.splice(at, 1); } };
  without(top.entries, layer.entries);
  for (const [id, entry] of layer.popovers) if (top.popovers.get(id) === entry) top.popovers.delete(id);
  without(top.invokers, layer.invokers);
  without(top.interests, layer.interests);
}

/**
 * Puts a kept row's part in a layer that lacks it: a full render starts its layer empty and reuses the row unrendered.
 * A `stale` row stands in only until native picks the window a jump goes to: what this render drew under the same id wins.
 */
export function keepRowLayer(layer, stale = false) {
  const top = collected();
  const add = (list, kept) => { for (const entry of kept) if (!list.includes(entry)) list.push(entry); };
  add(top.entries, layer.entries);
  for (const [id, entry] of layer.popovers) {
    const held = top.popovers.get(id);
    if (held === entry || (held && stale)) continue;
    if (held) throw Error(`VIEW_ID: two popovers have the id "${id}"`);
    top.popovers.set(id, entry);
  }
  add(top.invokers, layer.invokers);
  add(top.interests, layer.interests);
}

/** Whether a recalled subtree's popovers are all still closed: one a press opened re-runs its component. */
export function layerStill(layer) {
  for (const [id, entry] of layer.popovers) if (!entry.controlled && uncontrolled.has(id)) return false;
  return true;
}

/** A recalled subtree's part of the layer, as its popovers and triggers would have added it. */
export function replayLayer(layer) {
  const top = collected();
  for (const [id, entry] of layer.popovers) {
    if (top.popovers.has(id)) throw Error(`VIEW_ID: two popovers have the id "${id}"`);
    top.popovers.set(id, { ...entry });
    anchors.delete(id); submenus.delete(id);
  }
  for (const entry of layer.invokers) top.invokers.push(entry);
  for (const entry of layer.interests) top.interests.push(entry);
}

// An open overlay takes a place in the layer, or is refused past the budget and stays closed.
function admitted(identity) {
  const top = collected();
  if (top.entries.length >= limits.topLayer) {
    if (!refused.has(identity)) { refused.add(identity); report(Error(`VIEW_BUDGET: more than ${limits.topLayer} dialogs and popovers open; ${identity} stays closed`)); }
    return false;
  }
  refused.delete(identity);
  if (!opened.has(identity)) opened.set(identity, ++sequence);
  return true;
}

// HTML's default dialog and popover box: centered by auto margins the author's classes override.
function placement(props, env) {
  const set = { ...resolveClasses(props.className, env)?.base, ...props.style };
  const margins = {};
  for (const side of ['Top', 'Bottom', 'Left', 'Right']) {
    const inline = side === 'Left' || side === 'Right';
    if (set[`margin${side}`] === undefined && !(inline && (set.marginInlineStart !== undefined || set.marginInlineEnd !== undefined)))
      margins[`margin${side}`] = 'auto';
  }
  return margins;
}

const rtlOf = (parent, env) => (parent.direction ?? env?.direction) === 'rtl';

function layerWith(style, identity, env, ...children) {
  return h('view', { style: { position: 'absolute', top: 0, left: 0, right: 0, bottom: env?.keyboard?.height ?? 0, zIndex: layerZ + opened.get(identity) % 1000, ...style } }, ...children);
}

const sides = ['Top', 'Right', 'Bottom', 'Left'];

// The safe inset on each side of the layer; over an open keyboard the bottom is the keyboard's. A
// dialog is raised above the host's bars, so it keeps clear of the device's safe area only, and of
// the fold: it sits on one screen.
function barInsets(env, modal, rtl) {
  const fold = modal ? foldInsets(env, rtl) : null;
  const insets = fold ? clearOfFold((modal && env?.safeArea) || env?.insets, fold, rtl) : (modal && env?.safeArea) || env?.insets;
  if (!insets) return null;
  return { Top: insets.top ?? 0, Right: insets.right ?? 0, Left: insets.left ?? 0,
    Bottom: Math.max(0, (insets.bottom ?? 0) - (env.keyboard?.height ?? 0)) };
}

const zero = value => value === 0 || (Array.isArray(value) && value[1] === 0 && value[2] === 0);

// The physical field an inline side reads: the logical one when the panel sets it, as layout does.
function inlineField(set, prefix, side, rtl) {
  const logical = `${prefix}InlineStart`, other = `${prefix}InlineEnd`;
  const mapped = (side === 'Left') !== rtl ? logical : other;
  return set[mapped] !== undefined ? mapped : `${prefix}${side}`;
}

// The edges a classes-placed panel is docked to: one it meets with a zero margin (or a zero inset,
// placed absolutely) while it spans the screen along it, as a sheet or drawer does; or one its
// uncapped full size reaches. A small box set in a corner is not docked.
function docked(set, env, rtl) {
  const viewport = env?.viewport;
  const full = (size, max, extent) => set[size] === '100%'
    && (set[max] === undefined || (typeof set[max] === 'number' && extent !== undefined && set[max] >= extent));
  const reaches = { Top: full('height', 'maxHeight', viewport?.height), Bottom: full('height', 'maxHeight', viewport?.height),
    Left: full('width', 'maxWidth', viewport?.width), Right: full('width', 'maxWidth', viewport?.width) };
  const inline = side => side === 'Left' || side === 'Right';
  const inset = side => set[side.toLowerCase()] ?? (inline(side) ? set[(side === 'Left') !== rtl ? 'start' : 'end'] : undefined);
  const meets = side => zero(set[inline(side) ? inlineField(set, 'margin', side, rtl) : `margin${side}`])
    || (set.position === 'absolute' && zero(inset(side)));
  const spans = side => inline(side)
    ? set.height === '100%' || (set.position === 'absolute' && zero(inset('Top')) && zero(inset('Bottom')))
    : set.width === '100%' || (set.position === 'absolute' && zero(inset('Left')) && zero(inset('Right')));
  return new Set(sides.filter(side => reaches[side] || (meets(side) && spans(side))));
}

// A panel placed by its classes lays out in the part of the surface the bars leave clear, except
// on the edges it is docked to: there its surface runs to the screen's edge and its content is
// padded by the inset, as a native sheet's is. Its backdrop, absolutely placed, covers the whole layer.
function dock(props, env, rtl, modal) {
  const insets = barInsets(env, modal, rtl);
  if (!insets) return { layer: {}, panel: {} };
  const fold = modal ? foldInsets(env, rtl) : null;
  const set = { ...resolveClasses(props.className, { ...env, direction: rtl ? 'rtl' : 'ltr' })?.base, ...props.style };
  const edges = docked(set, env, rtl);
  const layer = {}, panel = {};
  for (const side of sides) {
    // A panel never runs across the fold to the far screen, even one that spans the layer.
    if (!edges.has(side) || fold?.[side.toLowerCase()]) { layer[`padding${side}`] = insets[side]; continue; }
    if (!insets[side]) continue;
    const field = side === 'Left' || side === 'Right' ? inlineField(set, 'padding', side, rtl) : `padding${side}`;
    const own = set[field] ?? set.padding ?? 0;
    if (typeof own === 'number') panel[field] = own + insets[side];
    else if (Array.isArray(own)) panel[field] = [own[0], own[1], own[2] + insets[side]];
  }
  return { layer, panel };
}

const backdropTiming = { durationMs: 200, delayMs: 0, easing: [0, 0, 0.58, 1] };

// The backdrop fades in and out with the dialog, on its transition timing: only when the dialog
// itself has `starting:`/`exit:` paint, so a dialog that appears or leaves at once takes its
// backdrop with it. `backdrop:` classes override its look, timing and presence.
function backdropOf(classes) {
  const own = classes?.base?.transition;
  const timing = { ...(own && typeof own === 'object' ? { durationMs: own.durationMs, delayMs: own.delayMs, easing: own.easing } : backdropTiming), ...classes?.backdrop?.timing };
  const fades = name => classes?.[name] && Object.keys(classes[name]).length ? { opacity: 0 } : {};
  return {
    style: { opacity: 1, backgroundColor: 'scrim', transition: { properties: ['opacity'], ...timing }, ...classes?.backdrop?.base },
    presence: { starting: { ...fades('starting'), ...classes?.backdrop?.starting }, exit: { ...fades('exit'), ...classes?.backdrop?.exit } },
  };
}

/**
 * `<dialog>` and popovers expand to a top-layer box holding a backdrop and the panel; `null`
 * when closed, `undefined` for any other node. `finish` decorates the resolved layer.
 */
export function expand(tag, props, children, identity, parent, location) {
  if (props[panelMark]) return undefined;
  if (tag === 'dialog') return dialog(props, children, identity, parent, location);
  if (tag === 'popover') return popover(props, children, identity, parent, location);
  return undefined;
}

function common(props, parent, what) {
  if (props.open !== undefined && typeof props.open !== 'boolean') throw Error('VIEW_PROP: open must be boolean');
  if (props.onOpenChange !== undefined && typeof props.onOpenChange !== 'function') throw Error('VIEW_PROP: onOpenChange takes a function');
  if (props.onCloseRequest !== undefined && typeof props.onCloseRequest !== 'function') throw Error('VIEW_PROP: onCloseRequest takes a function');
  if (props.bind === undefined) return undefined;
  const cell = cellOf(props.bind);
  if (!cell || render.candidate.locals.get(cell.key) !== cell.cell || typeof props.bind.value !== 'boolean' || props.open !== undefined)
    throw Error(`VIEW_PROP: bind on a ${what} takes a mounted boolean useLocal cell, without open`);
  return props.bind;
}

function dialog(props, children, identity, parent, location) {
  const binding = common(props, parent, '<dialog>');
  // Its panel holds controls and takes focus, so it never joins a control's press, name or state.
  if (parent.inControl) throw Error('VIEW_BUTTON: a <dialog> cannot sit inside a pressable control; put it beside the control');
  const { open, bind, onOpenChange, onCloseRequest, closedBy = 'closerequest', ...rest } = props;
  if (open === undefined && binding === undefined) throw Error('VIEW_PROP: a <dialog> takes open or bind; nothing else opens it');
  if (!closers.has(closedBy)) throw Error('VIEW_PROP: closedBy must be "any", "closerequest" or "none"');
  if (closedBy === 'none' && onCloseRequest !== undefined) throw Error('VIEW_PROP: a <dialog closedBy="none"> takes no close request, so it has no onCloseRequest');
  const opening = !opened.has(identity);
  if (!(binding ? binding.value : open) || !admitted(identity)) return null;
  const bound = rest.drag !== undefined && rest.snapBind !== undefined ? cellOf(rest.snapBind) : undefined;
  if (opening && bound && typeof bound.cell.value === 'number') resting.set(identity, { ...bound, index: bound.cell.value });
  const close = reason => {
    if (keptOpen(onCloseRequest, reason)) {
      // A sheet kept open after a drag off screen goes back to where it opened.
      const kept = reason === 'drag' && resting.get(identity);
      if (kept && rest.snapBind) rest.snapBind.set(kept.index);
      return;
    }
    binding?.set(false);
    onOpenChange?.(false);
  };
  collected().entries.push({ identity, kind: 'dialog', sequence: opened.get(identity), close: closedBy === 'none' ? null : close });
  // Placement and docking read the bars, insets and viewport.
  noteViewportRead();
  noteEnv('*');
  const env = envOf(render.view);
  const backdrop = backdropOf(resolveClasses(props.className, env));
  const testId = props['data-testid'];
  const docking = dock(rest, env, rtlOf(parent, env), true);
  return {
    node: layerWith(docking.layer, identity, env,
      h('button', { key: 'backdrop', 'aria-hidden': true, 'data-testid': testId && `${testId}-backdrop`, onClick: closedBy === 'any' ? () => close('backdrop') : () => {},
        ...(rest.drag !== undefined ? { [scrimMark]: true } : {}), [presenceStyle]: backdrop.presence,
        style: { position: 'absolute', top: 0, left: 0, right: 0, bottom: 0, ...backdrop.style } }),
      h('dialog', { ...rest, key: 'panel', __loc: location, [panelMark]: true, [backdropOwner]: true, [popoverScope]: parent.popovers ?? [], ...(closedBy === 'none' ? {} : { [dragClose]: close }), style: { ...placement(rest, env), ...rest.style, ...docking.panel } }, ...children)),
    finish: result => { result.wire.push(['topLayer', 1]); },
  };
}

function popover(props, children, identity, parent, location) {
  const binding = common(props, parent, '<popover>');
  const { mode = 'auto', id, open, bind, onOpenChange, onCloseRequest, closedBy, closeAfterMs, openDelayMs, closeDelayMs, autoFocus, anchor: anchorProp, spotlight, ...rest } = props;
  const kind = mode === 'auto' || mode === 'manual' || mode === 'hint' ? mode : null;
  if (!kind) throw Error('VIEW_PROP: popover mode is "auto", "manual" or "hint"');
  // A hint takes no focus and holds nothing to press, so it may sit inside the control it explains.
  if (parent.inControl && kind !== 'hint')
    throw Error(`VIEW_BUTTON: a <popover mode="${kind}"> cannot sit inside a pressable control; put it beside the control (a mode="hint" may stay)`);
  // A manual popover takes close requests only when it opts in; a toast never does.
  if (closedBy !== undefined && (kind !== 'manual' || (closedBy !== 'closerequest' && closedBy !== 'none')))
    throw Error('VIEW_PROP: closedBy on a popover is "closerequest" or "none", on mode="manual"; an auto popover always takes close requests');
  if (closedBy === 'closerequest' && closeAfterMs !== undefined)
    throw Error('VIEW_PROP: a toast (closeAfterMs) never takes Escape or back; drop closedBy="closerequest"');
  const requests = kind !== 'manual' || closedBy === 'closerequest';
  if (!requests && onCloseRequest !== undefined)
    throw Error('VIEW_PROP: onCloseRequest belongs on a popover that takes close requests; a manual one opts in with closedBy="closerequest"');
  if (typeof id !== 'string' || !id.length || id.length > 256) throw Error('VIEW_ID: a popover needs an id of 1..256 characters');
  if (anchorProp !== undefined && (typeof anchorProp !== 'string' || !anchorProp.length || anchorProp.length > 256 || /\s/.test(anchorProp)))
    throw Error('VIEW_ID: anchor names an element id');
  // `editor:caret` or `editor:selection`: the core places it against that part of the editor, each frame.
  const [, anchorId, anchorPart] = anchorProp === undefined ? [] : /^(.+?)(?::(caret|selection))?$/.exec(anchorProp);
  if (closeAfterMs !== undefined && (kind !== 'manual' || !Number.isInteger(closeAfterMs) || closeAfterMs < 1 || closeAfterMs > 60000))
    throw Error('VIEW_PROP: closeAfterMs takes 1..60000 ms on a <popover mode="manual">');
  for (const [name, value] of [['openDelayMs', openDelayMs], ['closeDelayMs', closeDelayMs]])
    if (value !== undefined && (kind !== 'hint' || !Number.isInteger(value) || value < 0 || value > 10000))
      throw Error(`VIEW_PROP: ${name} takes 0..10000 ms on a <popover mode="hint">`);
  if (autoFocus !== undefined && typeof autoFocus !== 'boolean') throw Error('VIEW_PROP: a popover\'s autoFocus is a boolean');
  if (autoFocus === false && rest['aria-modal']) throw Error('VIEW_PROP: a modal popover keeps focus inside it, so it takes focus on opening; autoFocus={false} belongs on a non-modal one');
  if (autoFocus === false && rest.role === 'menu') throw Error('VIEW_PROP: a menu takes focus on opening, so its arrow keys reach the items; autoFocus={false} belongs on a dialog popover');
  if (autoFocus !== undefined && kind === 'hint') throw Error('VIEW_PROP: a hint never takes focus; autoFocus belongs on a popover of mode "auto" or "manual"');
  if (spotlight !== undefined && (typeof spotlight !== 'number' || !(spotlight >= 0 && spotlight <= 64)))
    throw Error('VIEW_PROP: spotlight is the hole\'s padding around the anchor, 0..64 points');
  if (spotlight !== undefined && kind === 'hint') throw Error('VIEW_PROP: a hint never dims the page; spotlight belongs on a popover of mode "auto" or "manual"');
  if (rest.drag !== undefined && kind === 'hint') throw Error('VIEW_PROP: a hint closes as the pointer leaves; drag belongs on a popover of mode "auto" or "manual"');
  const top = collected();
  if (top.popovers.has(id)) throw Error(`VIEW_ID: two popovers have the id "${id}"`);
  const controlled = open !== undefined || binding !== undefined;
  const shown = binding ? binding.value : controlled ? open : uncontrolled.has(id);
  const scope = parent.popovers ?? [];
  // A closed hint has no node, so its triggers carry its delays to the core.
  const delay = openDelayMs !== undefined || closeDelayMs !== undefined
    ? { ...(openDelayMs !== undefined ? { open: openDelayMs } : {}), ...(closeDelayMs !== undefined ? { close: closeDelayMs } : {}) } : undefined;
  const entry = { kind, controlled, binding, onOpenChange, open: false, ancestors: scope, anchorId, ...(delay ? { delay } : {}), ...(rest.role === 'menu' ? { menu: true } : {}) };
  top.popovers.set(id, entry);
  if (!shown || !admitted(identity)) { anchors.delete(id); submenus.delete(id); return null; }
  entry.open = true;
  // The invoker that opened it anchors it; one opened from code is placed by its classes,
  // unless it names the element it sits against.
  if (!anchors.has(id)) anchors.set(id, invoker?.id === id ? invoker.identity : null);
  const anchor = anchorId ?? anchors.get(id);
  if (spotlight !== undefined && !anchor) throw Error('VIEW_PROP: spotlight cuts its hole around the popover\'s anchor; give it anchor="<id>" or open it from a popoverTarget');
  const closeRequest = !requests ? null : reason => { if (!keptOpen(onCloseRequest, reason)) toggle(id, false); };
  top.entries.push({ identity, kind, sequence: opened.get(identity), close: closeRequest });
  noteViewportRead();
  noteEnv('*');
  // A popover stays in its opener's SizeClassScope, so its docking and backdrop read the size class its panel's classes do.
  const pageEnv = envOf(render.view);
  const scoped = scopedSizeClass(parent.contexts);
  const env = scoped && pageEnv && pageEnv.sizeClass !== scoped ? { ...pageEnv, sizeClass: scoped } : pageEnv;
  const docking = anchor ? { layer: {}, panel: {} } : dock(rest, env, rtlOf(parent, env));
  // A light-dismiss popover's backdrop is clear unless its `backdrop:` classes paint it, as a sheet's scrim.
  const lit = kind === 'auto' && !submenus.has(id);
  // A spotlight's backdrop dims, as a dialog's does, and takes the presses outside its hole.
  const caught = lit || spotlight !== undefined;
  const classes = caught ? resolveClasses(rest.className, env) : undefined;
  const backdrop = classes?.backdrop || spotlight !== undefined ? backdropOf(classes) : null;
  const dim = spotlight !== undefined ? backdrop.style : { ...backdrop?.style, backgroundColor: 'transparent', ...classes?.backdrop?.base };
  const style = anchor ? { ...rest.style, position: 'absolute', top: 0, left: 0 } : { ...placement(rest, env), ...rest.style, ...docking.panel };
  const testId = props['data-testid'];
  const node = layerWith(docking.layer, identity, env,
    caught && h('button', { key: 'backdrop', 'aria-hidden': true, 'data-testid': testId && `${testId}-backdrop`, onClick: lit ? () => closeRequest('outside') : () => {},
      ...(backdrop ? { [presenceStyle]: backdrop.presence } : {}),
      ...(spotlight !== undefined ? { [spotlightMark]: spotlight } : {}),
      ...(rest.drag !== undefined ? { [scrimMark]: true } : {}),
      style: { position: 'absolute', top: 0, left: 0, right: 0, bottom: 0, ...(backdrop ? dim : { backgroundColor: 'transparent' }) } }),
    h('popover', { ...rest, id, key: 'panel', __loc: location, [panelMark]: true, ...(caught ? { [backdropOwner]: true } : {}), ...(closeRequest && rest.drag !== undefined ? { [dragClose]: closeRequest } : {}), [popoverScope]: [...scope, id], style }, ...children));
  return {
    node,
    finish: result => {
      // A manual popover is in the top layer but takes no close request; a hint takes Escape.
      result.wire.push(['topLayer', requests ? 1 : 2]);
      // The core closes a hint on a press elsewhere; it has no backdrop to take that press.
      if (kind === 'hint') result.wire.push(['hint', 1]);
      // The host counts it down.
      if (closeAfterMs !== undefined) result.wire.push(['closeAfterMs', closeAfterMs]);
      const panel = result.children.find(child => child.props?.key === 'panel');
      if (anchor && panel) panel.wire.push(['anchorTo', anchorName(id) + (anchorPart ? `:${anchorPart}` : '')]);
      if (autoFocus === false && panel) panel.wire.push(['noAutoFocus', 1]);
    },
  };
}

const anchorName = id => `--lx-popover-${id}`;

/** Asks `onCloseRequest` about a close request; true when it called `preventDefault()`. */
function keptOpen(onCloseRequest, reason) {
  if (!onCloseRequest) return false;
  const request = cancelable({ reason, timeStamp: Date.now() }, 'onCloseRequest');
  const result = onCloseRequest(request.event);
  request.state.open = false;
  refuseBoolean(result, 'onCloseRequest', 'keep it open');
  return request.state.prevented;
}

/** Open or close popover `id` as its invoker or a light dismiss asks; outside render. */
export function toggle(id, next, from) {
  const top = page.committed?.topLayer;
  const entry = top?.popovers.get(id);
  if (!entry || entry.open === next) return false;
  if (next && entry.kind !== 'manual') {
    // Opening an auto popover closes the other autos and hints; a hint closes only other hints.
    // Those it sits in or opens from stay, and so do the menus above the one it opens from.
    const kept = new Set([...entry.ancestors, ...(from?.scope ?? []), ...menuChain(from?.menu)]);
    for (const [other, state] of top.popovers)
      if (other !== id && state.open && (state.kind === 'hint' || (entry.kind === 'auto' && state.kind === 'auto')) && !kept.has(other))
        toggle(other, false);
  }
  if (next) {
    invoker = from ? { id, identity: from.identity } : null;
    if (from?.menu !== undefined) submenus.set(id, from.menu); else submenus.delete(id);
  } else {
    // A menu takes its submenus with it, innermost first.
    for (const [child, parent] of [...submenus]) if (parent === id) toggle(child, false);
    submenus.delete(id);
  }
  settle(id, entry, next);
  return true;
}

// Popover `id` opened or closed on its own: its local or its own state takes it, then `onOpenChange` hears it.
function settle(id, entry, next) {
  entry.open = next;
  if (entry.binding) entry.binding.set(next);
  else {
    if (!entry.controlled) { if (next) uncontrolled.add(id); else uncontrolled.delete(id); }
    // A page that keeps its `open` as it was has the entry render back to it.
    page.invalidated = true;
  }
  entry.onOpenChange?.(next);
}

// Menu `id` and the menus it was opened from, innermost first.
function menuChain(id) {
  const chain = [];
  for (let at = id; at !== undefined && !chain.includes(at); at = submenus.get(at)) chain.push(at);
  return chain;
}

/** The host's `closeAfterMs` count for popover `id` ran out: it closes as a light dismiss does. */
export function closeAfterExpired(id) {
  const entry = page.committed?.topLayer?.popovers.get(id);
  return entry?.kind === 'manual' && entry.open ? toggle(id, false) : false;
}

/** The page was covered or left inside the app: its open auto popovers and hints close as a tap
 *  outside would. True when one did. */
export function closePassing() {
  const top = page.committed?.topLayer;
  let changed = false;
  // Innermost first, so a nested popover's onOpenChange runs before its parent's.
  for (const [id, state] of [...(top?.popovers ?? [])].reverse())
    if (state.open && state.kind !== 'manual') changed = toggle(id, false) || changed;
  return changed;
}

/** The open popovers an invoker or interest trigger opened; one opened from code has no owner. */
export function ownedPopovers() {
  const top = render.candidate?.topLayer ?? page.committed?.topLayer;
  return top ? [...top.popovers].filter(([id, entry]) => entry.open && (entry.anchorId || anchors.get(id))).map(([id]) => id) : [];
}

/** The controls that opened popovers `ids` left the page: each closes, whatever its kind. */
/** At commit: an uncontrolled popover that left the tree (its row scrolled out, its branch unmounted) is closed, as a removed popover is. */
export function forgetGone(top) {
  for (const id of uncontrolled) {
    if (top?.popovers.has(id)) continue;
    uncontrolled.delete(id); anchors.delete(id); submenus.delete(id);
  }
}

export function closeOrphans(ids) {
  const top = render.candidate?.topLayer ?? page.committed?.topLayer;
  for (const id of Array.isArray(ids) ? ids : []) {
    const entry = top?.popovers.get(id);
    if (!entry?.open) continue;
    submenus.delete(id);
    settle(id, entry, false);
  }
}

/** A press landed away from the hints in `keep`: every other open hint closes, whatever opened it. */
export function dismissHints(keep) {
  const top = page.committed?.topLayer;
  if (!top || !Array.isArray(keep)) return false;
  let changed = false;
  for (const [id, state] of top.popovers) if (state.kind === 'hint' && state.open && !keep.includes(id)) changed = toggle(id, false) || changed;
  return changed;
}

/**
 * A button's `popoverTarget`: its click toggles the popover. A `role="menuitem"` closes its menu
 * and the menus that one opened from; one that opens a submenu or has `keepOpen` keeps them open.
 */
export function invokerHandler(props, identity, scope) {
  const { popoverTarget: target, onClick, role, keepOpen } = props;
  if (keepOpen !== undefined && typeof keepOpen !== 'boolean') throw Error('VIEW_PROP: keepOpen is a boolean');
  if (target !== undefined) {
    if (typeof target !== 'string' || !target.length) throw Error('VIEW_ID: popoverTarget names a popover id');
    collected().invokers.push({ target, identity, scope });
  }
  if (role === 'menuitem' && !scope.length) throw Error('VIEW_PROP: role="menuitem" belongs inside a popover menu');
  if (target === undefined && (role !== 'menuitem' || keepOpen)) return onClick;
  return event => {
    onClick?.(event);
    const menu = role === 'menuitem' ? scope[scope.length - 1] : undefined;
    if (target !== undefined) toggle(target, !page.committed?.topLayer?.popovers.get(target)?.open, { identity, scope, menu });
    else for (const id of menuChain(menu)) toggle(id, false);
  };
}

/** An `interestFor`: hovering the trigger or focusing it from a key shows that hint, as the core times it.
 *  A `hoverOnly` trigger (text, view) is never focused, and its hint stays out of accessibility. */
export function interestTrigger(props, identity, scope, hoverOnly = false) {
  const target = props.interestFor;
  if (target === undefined) return;
  if (typeof target !== 'string' || !target.length || target.length > 256 || /\s/.test(target)) throw Error('VIEW_ID: interestFor names a popover id');
  collected().interests.push({ target, identity, scope, ...(hoverOnly ? { hoverOnly } : {}) });
}

/** The core's interest timer ran out for the `nth` trigger, in tree order, of hint `target`: show or hide it. True when it changed. */
export function interest(target, nth, show) {
  const entry = page.committed?.topLayer?.interests.filter(candidate => candidate.target === target)[nth];
  return entry ? toggle(target, show, { identity: entry.identity, scope: entry.scope }) : false;
}

/** After resolution: invokers name popovers that exist and announce whether they are open. */
export function finishTopLayer(tree) {
  const top = render.candidate.topLayer;
  for (const identity of [...opened.keys()]) {
    if (top?.entries.some(entry => entry.identity === identity)) continue;
    opened.delete(identity);
    // Closed by a request, a drag or the page's own `open={false}`: the next open starts where this one did.
    const rest = resting.get(identity);
    if (rest) { resting.delete(identity); (render.candidate.dragResets ??= []).push(rest); }
  }
  if (top) wireInvokers(top, tree);
}

/** A list row renders while the page encodes, after `finishTopLayer`: its invokers are wired here. */
export function finishTopLayerRow(row) {
  const top = render.candidate?.topLayer;
  if (top) wireInvokers(top, row);
}

// The wire entries `wireInvokers` gave a node, by its wire array: a recalled node keeps them, and a copy
// of a node (new children, same element) shares that array, so only a change is written.
const decorations = new WeakMap();
const sameDecoration = (a, b) => a.length === b.length && a.every((entry, i) => entry[0] === b[i][0] && entry[1] === b[i][1]);

function wireInvokers(top, tree) {
  const path = [];
  // A node another render built may carry what this one gives it already; a change re-encodes it
  // and the subtrees around it, which a recall would otherwise copy from their last encoding.
  const decorate = (node, entries) => {
    const old = decorations.get(node.wire) ?? [];
    if (sameDecoration(old, entries)) return;
    for (const entry of old) { const at = node.wire.indexOf(entry); if (at >= 0) node.wire.splice(at, 1); }
    for (const entry of entries) node.wire.push(entry);
    decorations.set(node.wire, entries);
    for (const at of path) dropSlice(at);
  };
  const invokers = new Map(top.invokers.map(entry => [entry.identity, entry]));
  const interests = new Map(top.interests.map(entry => [entry.identity, entry]));
  // Open popovers that name their anchor element, by that element's id.
  const named = new Map();
  for (const [id, entry] of top.popovers) if (entry.open && entry.anchorId) named.set(entry.anchorId, [...(named.get(entry.anchorId) ?? []), id]);
  // Open hints a hover-only trigger opened: a longer form of text already read, so assistive tech skips them.
  const hoverOnly = new Set(top.interests.filter(entry => entry.hoverOnly).map(entry => entry.identity));
  const silent = new Set([...top.popovers].filter(([id, entry]) => entry.open && entry.kind === 'hint' && hoverOnly.has(anchors.get(id))).map(([id]) => id));
  const walk = node => {
    path.push(node);
    const entries = [];
    // One element may anchor several popovers: it carries every name, a line each.
    const names = [];
    const anchored = named.size && typeof node.props?.id === 'string' ? named.get(node.props.id) : undefined;
    if (anchored !== undefined) for (const id of anchored) names.push(anchorName(id));
    const interest = interests.get(node.identity);
    if (interest) {
      const target = top.popovers.get(interest.target);
      if (!target) throw Error(`VIEW_ID: interestFor "${interest.target}" names no popover on this page`);
      // The core times interest; a half left out keeps its default there.
      if (target.delay) entries.push(['interestDelay', target.delay]);
      // While it shows, the hint describes its trigger; the trigger keeps its own description if it has one.
      if (target.open && !interest.hoverOnly && node.props['aria-describedby'] === undefined) entries.push(['ariaDescribedBy', interest.target]);
      if (!invokers.has(node.identity) && target.open && !target.anchorId && anchors.get(interest.target) === node.identity)
        names.push(anchorName(interest.target));
    }
    const entry = invokers.get(node.identity);
    if (entry && (node.element === 'button' || node.element === 'link')) {
      const target = top.popovers.get(entry.target);
      if (!target) throw Error(`VIEW_ID: popoverTarget "${entry.target}" names no popover on this page`);
      if (node.props.accessibilityState?.expanded === undefined) entries.push(['ariaExpanded', +target.open]);
      // A press that opens a menu may slide onto an item and release there; a submenu's item opens on its own.
      if (target.menu && !String(node.props.role ?? '').startsWith('menuitem')) entries.push(['menuTrigger', 1]);
      // The invoker that opened the popover carries the CSS anchor name it sits against.
      if (target.open && !target.anchorId && anchors.get(entry.target) === node.identity) names.push(anchorName(entry.target));
    }
    if (names.length) entries.push(['anchorName', [...new Set(names)].join('\n')]);
    if (node.element === 'popover' && silent.has(node.props?.id) && !node.props.ariaHidden) entries.push(['ariaHidden', 1]);
    if (node.wire) decorate(node, entries);
    for (const child of node.children ?? []) walk(child);
    path.pop();
  };
  walk(tree);
}

/** Escape, Android back and the screen reader's dismiss close the topmost closable overlay. */
export function closeTopmost(reason = 'escape') {
  // A manual popover that did not opt in takes no close request; a dialog that refuses one shields those below it.
  const entries = (page.committed?.topLayer?.entries ?? []).filter(entry => entry.kind !== 'manual' || entry.close);
  const top = [...entries].sort((a, b) => b.sequence - a.sequence)[0];
  if (!top?.close) return false;
  top.close(reason);
  return true;
}

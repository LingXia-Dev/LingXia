import { resetPresses, refreshPresses } from './press.js';
import { cancelable, refuseBoolean } from './cancelable.js';
import { render, page, outsideRender } from './state.js';
import { h, resetArena, clearArena } from './nodes.js';
import { resolveNode, listTag, resetStyleWarnings } from './elements.js';
import { encodeTree, copyTree, retainCells, renderRow, wireReset } from './encode.js';
import { validInputText, isFrozen, hostFiles } from './data.js';
import { report, failHandler, loudFailures, resetActions, actionEpochNow, hasActionEpoch, syncPageTitle, reportHandlerFailure, pressEvent, timeEvent } from './actions.js';
import { explainDom, sited } from './errors.js';
import { resetOverlays } from './overlay.js';
import { resetFrameMeasures } from './frames.js';
import { resetReveals } from './reveal.js';
import { hapticTurn, resetHaptic } from './haptic.js';
import { pickerNode, pickerAnchor, hasPicker, resetPicker } from './picker.js';
import { envOf, ensureNormalizedView, hasLocalUpdates, resetEnvReads, authorView, editorLeft } from './hooks.js';
import { keysOf } from './keys.js';
import { finishTopLayer, resetTopLayer, copyLayer, forgetGone } from './toplayer.js';
import { resetSnaps } from './snap.js';
import { fullscreenFallback, fullscreenDrawn, resolveBare } from './fullscreen.js';
import { resetVideos } from './video.js';
import { webFullscreenFallback, webFullscreenDrawn, resolveBareWeb, commitWebViews, resetWebViews } from './webview.js';
import { now, spent } from './profile.js';
import { commitClock, resetClock } from './clock.js';
import { resetCanvas, commitCanvases } from './canvas.js';
import { resetGpuDevices } from './webgpu/device.js';
import { resetAnimationFrames } from './animation-frame.js';
import { resetImageBitmaps } from './image-bitmap.js';
import { commitRefs, resetRefs, inputAnswered } from './element.js';
import { resetTimers } from './timers.js';
import { resetMotion } from './motion.js';
import { resetKeyCommands } from './key-commands.js';
import { resetScrollEdges } from './scroll-edge.js';
import { enterScope } from './hot-swap.js';

// Candidate transactions: prepare renders and encodes without touching the
// committed page; commit adopts the candidate, discard drops it.
export function List({ items, getKey, renderItem, getItemHeight, ...props }) {
  // `seq` and `durationMs` are the internal list's own; a page moves the list with its useList handle.
  const { anchor } = props;
  if (anchor !== undefined && anchor !== 'end' && (!anchor || typeof anchor !== 'object' || Object.keys(anchor).some(key => key !== 'index' && key !== 'align')))
    throw Error('VIEW_LIST: anchor is "end" or { index, align }; move the list from a handler with useList().scrollToIndex or scrollToEnd');
  if (!isFrozen(items) && items.length && !isFrozen(items[0]) && typeof globalThis.__lingxiaWarn === 'function') warnUnfrozen(props, renderItem);
  const itemKeys = keysOf(items, getKey);
  const row = index => renderItem(items[index], index);
  // The same renderItem builds the same row for the same frozen item at the same index, save rows that
  // read state; a row carries its height, so getItemHeight must be the same function too. A filtered
  // or mapped array is new each render, so an unfrozen one is kept as a copy to compare item by item.
  if (typeof renderItem === 'function') row.__lxRows = { items: isFrozen(items) ? items : items.slice(), site: renderItem, height: getItemHeight };
  return h(listTag, { ...props, count: items.length,
    itemKeys, row,
    ...(getItemHeight ? { height: index => getItemHeight(items[index], index) } : {}) });
}
List.__lxid = '@lingxia/view#List';

// Dev sessions only: rows are reused only over frozen items, so say so once per List.
const warnedLists = new Set();
function warnUnfrozen(props, renderItem) {
  const site = props['data-testid'] ?? String(renderItem).slice(0, 120);
  if (warnedLists.has(site)) return;
  warnedLists.add(site);
  const name = props['data-testid'] ? ` "${props['data-testid']}"` : '';
  globalThis.__lingxiaWarn(`VIEW_LIST: <List>${name} got items that are not frozen, so every row renders again on every render; ` +
    'pass the Logic data rows through (filtering or slicing them keeps reuse), or Object.freeze each item the View builds');
}

function runCandidate(view, lookup, build, recall = null) {
  if (render.active) throw Error('VIEW_RENDER: recursive render');
  view = ensureNormalizedView(view);
  render.thrown = '';
  resetArena();
  Object.assign(render, { active: true, view, lookupLocals: lookup, recall: recall?.memo, recallClosures: recall?.closures });
  if (render.candidate) page.pending = render.candidate.locals;
  render.candidate = { locals: new Map(), callbacks: new Map(), lists: new Map(), resources: new Map(), hookSites: new Set(), refs: new Map(), view,
    memo: recall && new Map(), closures: recall && new Map(), closureCounts: new Map(), canvases: new Map(), webViews: new Map(), components: 0 };
  try { render.scope = 'root'; render.hookPath = []; return build(render.candidate); }
  // A render that throws reverts to the committed page: every pending update is dropped,
  // not only the one that threw, so state that makes render fail cannot wedge each retry.
  // Recorded first: an interrupt cannot be caught, so this is the render's own error even if
  // native finds the time limit passed while it unwound.
  catch (error) { explainDom(error); render.thrown = error instanceof Error ? error.message : 'JavaScript threw a value'; discard(); throw error; }
  finally { clearArena(); Object.assign(render, { active: false, scope: null, view: null, lookupLocals: null, collectors: [], recall: null, recallClosures: null, frames: [], site: null, sig: undefined }); }
}

// With `deferAnchors`, a render whose list anchors moved returns no buffer: native picks their
// destination windows first (`takeMovedAnchors`), then encodes once through `prepareWindows`.
let movedAnchors = '';
/** The error the last render threw itself, once. */
export function takeThrown() { const thrown = render.thrown; render.thrown = ''; return thrown; }

export function takeMovedAnchors() { const moved = movedAnchors; movedAnchors = ''; return moved; }

export function prepare(renderPage, view, windows = {}, deferAnchors = false) {
  return runCandidate(view, null, candidate => {
    if (deferAnchors) candidate.movedAnchors = new Map();
    render.clockStep = 0;
    let since = now();
    render.sig = enterScope('root', renderPage);
    const root = renderPage(authorView(view));
    spent('render', since);
    since = now();
    candidate.tree = resolveNode(root, 'root');
    spent('resolve', since);
    render.site = null;
    if (!candidate.tree || candidate.tree.fragment) throw Error('VIEW_ROOT: page must return one layout node');
    if (candidate.tree.lifted) throw Error('VIEW_ROOT: a <text> page root has no place for a popover it holds; wrap it in <view>');
    // The root may be a recalled subtree the committed page shares; layers go into a copy.
    candidate.tree = { ...candidate.tree, children: [...candidate.tree.children] };
    const env = envOf(view);
    // A player shown full screen that the page draws no dialog for: the bare picture, in the top layer.
    const fallback = fullscreenFallback();
    const bare = fallback && resolveBare(() => resolveNode(fallback, `root/${candidate.tree.element}/key:"lx-fullscreen"`, 1,
      { tag: candidate.tree.element, typography: candidate.tree.typography }));
    if (bare) candidate.tree.children.push(bare);
    const webFallback = webFullscreenFallback();
    const bareWeb = webFallback && resolveBareWeb(() => resolveNode(webFallback, `root/${candidate.tree.element}/key:"lx-web-fullscreen"`, 1,
      { tag: candidate.tree.element, typography: candidate.tree.typography }));
    if (bareWeb) candidate.tree.children.push(bareWeb);
    // A date or time editor's picker draws above everything else on the page.
    const picker = pickerNode(env);
    if (picker) {
      const layer = resolveNode(picker, `root/${candidate.tree.element}/key:"lx-picker-layer"`, 1,
        { tag: candidate.tree.element, typography: candidate.tree.typography });
      // A popover sits against its editor: native places it from the editor's laid-out box.
      const anchor = pickerAnchor(env);
      const panel = layer.children.find(child => child.props?.testId === 'lx-picker');
      if (anchor && panel) panel.wire.push(['anchorTo', anchor]);
      candidate.tree.children.push(layer);
    }
    finishTopLayer(candidate.tree);
    candidate.baseLocals = new Map(candidate.locals);
    if (candidate.movedAnchors?.size) {
      movedAnchors = JSON.stringify(Object.fromEntries(candidate.movedAnchors));
      return [];
    }
    const encoding = now();
    try {
      const wire = encodeTree(candidate.tree, windows);
      // List rows render while encoding; one that draws the full screen dialog retires the bare one.
      const retireVideo = bare && fullscreenDrawn();
      const retireWeb = bareWeb && webFullscreenDrawn();
      if (!retireVideo && !retireWeb) return wire;
      candidate.tree.children = candidate.tree.children.filter(child =>
        (!retireVideo || child !== bare) && (!retireWeb || child !== bareWeb));
      return encodeTree(candidate.tree, windows);
    } finally { spent('encode', encoding); }
  // The first render after a hot swap runs all of the new module's code: nothing is recalled.
  }, (page.swap === null && page.committed) || { memo: new Map(), closures: new Map() });
}

// Native may refine an uncommitted first window after measuring it. The page render
// and ordinary components remain untouched; a failed candidate never replaces committed rows.
export function prepareWindows(windows) {
  const base = render.candidate ?? page.committed;
  if (!base) throw Error('VIEW_LIST: no retained description');
  return runCandidate(base.view, base.locals, candidate => {
    candidate.resources = new Map(base.resources);
    candidate.topLayer = copyLayer(base.topLayer);
    candidate.fullscreenHandlers = base.fullscreenHandlers;
    candidate.tree = copyTree(base.tree, base === page.committed);
    candidate.memo = new Map(base.memo);
    candidate.closures = new Map(base.closures);
    candidate.canvases = new Map(base.canvases);
    candidate.refs = new Map(base.refs);
    candidate.webViews = new Map(base.webViews);
    candidate.baseLocals = new Map(base.baseLocals);
    retainCells(candidate.baseLocals);
    const encoding = now();
    try { return encodeTree(candidate.tree, windows); } finally { spent('windows', encoding); }
  }, base);
}

export function commit() {
  const since = now();
  try { commitCandidate(); } finally { spent('commit', since); }
}

// Handles of earlier frames: native learns of a commit only when it presents.
const previousReports = new Map();

function commitCandidate() {
  const { candidate } = render;
  if (!candidate) throw Error('VIEW_COMMIT: no candidate');
  const previous = page.committed;
  for (const cell of candidate.locals.values()) if (page.updates.has(cell)) cell.value = page.updates.get(cell);
  commitClock();
  candidate.reports = new Map();
  for (const entry of candidate.callbacks.values()) {
    if (!entry.report) continue;
    entry.report.latest = entry;
    candidate.reports.set(entry.report.key, entry.report);
  }
  // Two frames can commit before a report through the shown one arrives. Once its element is gone,
  // what has begun keeps the handles it had then until it ends.
  for (const [handle, retired] of previousReports) {
    const { report } = retired, gone = candidate.reports.get(report.key) !== report;
    if (retired.older && !(gone && report.active.size)) previousReports.delete(handle);
    retired.older = true;
  }
  for (const [handle, entry] of page.callbacks) {
    if (entry.report && !candidate.callbacks.has(handle)) previousReports.set(handle, { report: entry.report });
  }
  page.locals = candidate.locals; page.callbacks = candidate.callbacks; page.pending = new Map();
  page.committed = candidate; render.candidate = null; page.updates.clear(); page.invalidated = candidate.invalidateAfterCommit === true;
  page.swap = null;
  forgetGone(candidate.topLayer);
  // A closed dialog's bound drag cell goes back to its opening detent, unless its component went away.
  for (const { key, cell, index } of candidate.dragResets ?? []) {
    if (page.locals.get(key) !== cell || cell.value === index) continue;
    page.updates.set(cell, index);
    page.invalidated = true;
  }
  const retained = new Set(page.locals.values()), next = new Map(), definitions = new Map();
  commitCanvases(candidate.canvases, retained);
  commitRefs(candidate.refs);
  commitWebViews(candidate.webViews);
  for (const [cell, resource] of page.resources) if (!retained.has(cell)) resource.dispose();
  for (const cell of retained) {
    const entry = candidate.resources.get(cell) ?? previous?.resources.get(cell);
    if (!entry) continue;
    definitions.set(cell, entry);
    next.set(cell, entry.resource);
    entry.resource.commit(entry.definition);
  }
  candidate.resources = definitions;
  page.resources = next;
  const pressable = new Map();
  for (const entry of candidate.callbacks.values()) if (entry.press) pressable.set(entry.press.identity, entry.press.callback);
  refreshPresses(pressable);
  // Read from the committed root, which may be a recalled subtree that did not resolve again.
  syncPageTitle(pageTitleOf(candidate));
}

const pageTitleOf = candidate => candidate.tree?.wire?.find(([key]) => key === 'pageTitle')?.[1];

// Native drops the candidate. A frame the target merely declined keeps pending updates
// (the user's taps survive it); any other candidate failure reverts them.
// Automation: which off-screen row of a committed list would hold `testId`. Rows outside the
// window are rendered into a throwaway candidate and searched; nothing is committed. Each call
// renders for one slice and answers `{ more: true }` if rows remain: on an interpreted engine a
// whole search outlasts the page's render limit. The next call resumes while the lists hold the
// same items.
const probeRows = 2000;
const probeSliceMs = 40;
const probes = new Map();
export function probeListRow(testId) {
  const base = page.committed;
  if (!base || render.active || typeof testId !== 'string') return 'null';
  const lists = [];
  const walk = (node, depth) => {
    if (!node || depth > 256) return;
    if (node.list && typeof node.props?.row === 'function') lists.push([node, depth]);
    for (const child of node.children ?? []) walk(child, depth + 1);
  };
  walk(base.tree, 0);
  const items = lists.map(([node]) => node.props.row.__lxRows?.items ?? node.props.row);
  let cursor = probes.get(testId);
  const same = (a, b) => a === b || (Array.isArray(a) && Array.isArray(b) && a.length === b.length && a.every((item, i) => item === b[i]));
  if (!cursor || cursor.items.length !== items.length || cursor.items.some((it, i) => !same(it, items[i]))) cursor = { items, list: 0, row: 0 };
  probes.delete(testId);
  const holds = node => node?.props?.testId === testId || (node?.children ?? []).some(holds);
  const saved = render.candidate;
  const until = Date.now() + probeSliceMs;
  try {
    return JSON.stringify(runCandidate(base.view, base.locals, () => {
      for (; cursor.list < lists.length; cursor.list++, cursor.row = 0) {
        const [node, depth] = lists[cursor.list];
        const { window } = node.list;
        for (; cursor.row < Math.min(node.props.count, probeRows); cursor.row++) {
          const i = cursor.row;
          if (window && i >= window.start && i < window.end) continue;
          if (Date.now() >= until) {
            if (probes.size >= 64) probes.delete(probes.keys().next().value);
            probes.set(testId, cursor);
            return { more: true };
          }
          const cells = new Map(); render.collectors.push(cells);
          try { if (holds(renderRow(node, i, cells, depth).row)) return { list: node.identity, index: i }; }
          catch { /* a row that cannot render here is not the match */ }
          finally { render.collectors.pop(); }
        }
      }
      return null;
    }));
  } catch { return 'null'; }
  finally { render.candidate = saved; }
}

export function discard(keepUpdates = false) {
  // A declined frame renders these updates again; its title goes to the host now, not with paint.
  if (keepUpdates && render.candidate) { syncPageTitle(pageTitleOf(render.candidate)); page.pending = render.candidate.locals; }
  render.candidate = null;
  if (!keepUpdates) { page.updates.clear(); page.pending = new Map(); }
}

export function reset() {
  outsideRender('reset');
  previousReports.clear();
  discard(); page.updates.clear(); page.committed = null; page.locals.clear(); page.callbacks.clear(); resetPresses();
  page.swap = null;
  for (const resource of page.resources.values()) resource.dispose();
  page.resources.clear();
  resetActions();
  resetOverlays(); resetPicker(); resetTopLayer(); resetFrameMeasures(); resetReveals(); resetHaptic(); resetEnvReads(); resetVideos(); resetWebViews(); resetSnaps(); resetStyleWarnings(); resetClock(); resetCanvas(); resetAnimationFrames(); resetImageBitmaps(); resetGpuDevices(); resetRefs(); resetTimers(); resetMotion(); resetScrollEdges(); resetKeyCommands(); probes.clear();
  wireReset();
}

const accepts = (kind, value) => kind === 'number' ? typeof value === 'number' && Number.isFinite(value) && Math.abs(value) <= 1e9
  : kind === 'text' || kind === 'input' ? validInputText(value)
  : kind === 'paste' || kind === 'key' || kind === 'command' ? typeof value === 'string'
  : kind === 'check' || kind === 'focus' ? value === undefined || typeof value === 'boolean' : value === undefined;


// Focus reaching or leaving an element: whether it shows, and when.
const focusEvent = (focusVisible, timeStamp, relatedId) => Object.freeze({ focusVisible: focusVisible === true, timeStamp,
  ...(typeof relatedId === 'string' ? { relatedId } : {}) });

function pasteEvent(payload, timeStamp) {
  const { text, html, selection, plain, files = [], omitted = [] } = JSON.parse(payload);
  return cancelable({
    text, ...(typeof html === 'string' ? { html } : {}), files: hostFiles(files), omitted: Object.freeze([...omitted]),
    selection: Object.freeze({ start: selection[0], end: selection[1] }), plain: plain === true,
    timeStamp,
  }, 'onPaste');
}

// A key an editor's `keys` lists, with the selection it arrived at.
function keyEvent(payload, timeStamp) {
  const { key, selection, edge } = JSON.parse(payload);
  return cancelable({
    key, selection: Object.freeze({ start: selection[0], end: selection[1] }), ...(edge ? { edge } : {}),
    timeStamp,
  }, `keys.${key}`);
}

// A command asked for in an editor; `name` is its handler's.
function commandEvent(payload, timeStamp, name) {
  const { selection } = JSON.parse(payload);
  return cancelable({
    selection: Object.freeze({ start: selection[0], end: selection[1] }),
    timeStamp,
  }, name);
}
const cancelEvent = ({ kind, site }, value, timeStamp) => kind === 'paste' ? pasteEvent(value, timeStamp)
  : kind === 'key' ? keyEvent(value, timeStamp)
  : kind === 'command' ? commandEvent(value, timeStamp, site[0]) : null;
// What `preventDefault()` does for each of them, as a failing handler is told.
const refusals = { key: 'keep the key from the editor', paste: 'take the paste', onUndo: 'take the undo', onRedo: 'take the redo', onCopy: 'take the copy', onCut: 'take the cut', onSelectAll: 'take the select all' };
// What the field does as well when a handler that changed the page prevented nothing.
const repeats = { onUndo: 'undoes', onRedo: 'redoes' };

const where = ({ site }) => site
  ? `${site[0]} of <${site[1]}${typeof site[2] === 'string' ? ` data-testid="${site[2]}"` : ''}>` : 'A handler';
const messageOf = error => error instanceof Error ? `${error.name === 'Error' ? '' : `${error.name}: `}${error.message}` : String(error);

// An element that came back under its key did not hear the begin; the one before it did.
function replacedReport({ key }, value) {
  for (const { report } of previousReports.values()) if (report.key === key && report.takes(value)) return report;
}

export function dispatch(handle, value, timeStamp, detail) {
  outsideRender('dispatch');
  const current = page.callbacks.get(handle);
  const heard = detail?.previous ? (current ?? previousReports.get(handle))?.report : undefined;
  const entry = heard ? (heard.takes(value) ? heard : replacedReport(heard, value))?.latest : current;
  if (!entry || !accepts(entry.kind, value)) return false;
  const previous = entry.isolated ? new Map(page.updates) : undefined;
  // The picker's state is not in cells.
  if (hasPicker()) page.invalidated = true;
  let cancel = null;
  const previousTime = page.eventTime, previousInput = page.input;
  try {
    // A synchronous replaceRange inherits the event that triggered it.
    if (typeof timeStamp !== 'number') timeStamp = Date.now();
    page.eventTime = timeStamp;
    page.input = entry.kind === 'input' ? entry.callback : undefined;
    const epoch = actionEpochNow();
    hapticTurn(true);
    cancel = cancelEvent(entry, value, timeStamp);
    const written = entry.kind === 'command' && repeats[entry.site[0]] && globalThis.__lingxiaWarn ? new Map(page.updates) : null;
    const result = entry.kind === 'press' ? entry.callback(pressEvent(timeStamp, detail))
      : entry.kind === 'void' ? entry.callback(timeEvent(timeStamp))
      : entry.kind === 'focus' ? entry.callback(focusEvent(value, timeStamp, detail))
      : entry.kind === 'input' ? entry.callback(value, Object.freeze({ composing: detail?.composing === true, timeStamp }))
      : cancel ? entry.callback(cancel.event) : entry.callback(value, timeStamp);
    if (cancel) { cancel.state.open = false; refuseBoolean(result, where(entry), refusals[entry.kind] ?? refusals[entry.site[0]]); }
    if (written && !cancel.state.prevented && [...page.updates].some(([cell, next]) => !written.has(cell) || !Object.is(written.get(cell), next)))
      globalThis.__lingxiaWarn(`VIEW_INPUT: ${entry.site[0]} changed the page and the field ${repeats[entry.site[0]]} as well; call event.preventDefault()`);
    hapticTurn(false);
    if (result && typeof result.then === 'function') Promise.resolve(result).catch(thrown => {
      // A cancel is not a failure: a handler that awaits a hook its component no longer has ends here.
      if (!hasActionEpoch(epoch) || thrown?.code === 'E_ABORT') return;
      reportHandlerFailure(entry.site, sited(thrown));
      const message = `VIEW_HANDLER: ${where(entry)} rejected: ${messageOf(sited(thrown))}`;
      if (entry.isolated) report(message); else failHandler(message);
    });
    // The host inserts the pasted text, or edits with the key or command, unless the handler prevented it.
    if (cancel) return cancel.state.prevented ? 'prevented' : true;
    // The text a bound editor is to show instead of the one it reported; marked, since it may be empty.
    const left = entry.kind === 'input' ? editorLeft(entry.callback, value) : undefined;
    if (page.input) inputAnswered(page.input, left ?? value);
    return left === undefined ? true : `=${left}`;
  } catch (thrown) {
    const error = sited(thrown);
    reportHandlerFailure(entry.site, error);
    if (error instanceof Error && entry.site) error.message = `VIEW_HANDLER: ${where(entry)} threw: ${error.message}`;
    // The writes of the turn that threw are discarded; the page keeps its last state.
    page.updates.clear();
    resetHaptic();
    if (!entry.isolated && loudFailures()) throw error;
    // What it prevented before it threw stays prevented, as in a browser. A command that threw is
    // half done, so the editor's own must not follow it; a copy or a selection harms nothing.
    const ran = cancel?.state.prevented || (entry.kind === 'command' && !['onCopy', 'onSelectAll'].includes(entry.site[0])) ? 'prevented' : true;
    if (cancel) cancel.state.open = false;
    if (!entry.isolated) { report(error instanceof Error ? error.message : String(error)); return ran; }
    for (const [cell, kept] of previous) page.updates.set(cell, kept);
    report(error);
    return ran;
  } finally {
    page.eventTime = previousTime;
    page.input = previousInput;
  }
}

export function describe(renderPage, view) {
  const output = prepare(renderPage, view); commit(); return output;
}

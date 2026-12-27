// `useWebView()` and `<webview>` runtime state: shared page-scoped web sessions across
// inline boxes and `<dialog>` / sheet overlays, plus bare `<dialog>` fallback for HTML5 fullscreen.
import { h } from './nodes.js';
import { local, cellOf, hookKey, siteName } from './hooks.js';
import { render, page, outsideRender } from './state.js';
import { report } from './actions.js';
import { sited, hostFailure, bridgeError } from './errors.js';
import { noteField, noteRead, noteWebView } from './memo.js';

const idle = Object.freeze({ status: 'idle', loading: false, host: '', canGoBack: false, url: '', title: '', error: null, fullscreen: false });
const pending = Object.freeze({ ...idle, status: 'pending', loading: true });
const fields = Object.keys(idle);
const sessions = new WeakMap();
const readers = new Map();
const latest = new Map();
// The `src` each handle on the page shows.
const committed = new Map();
const latestSource = new Map();
const latestLabel = new Map();
const bareSessionMark = Symbol('bare fullscreen webview session');

// One `<webview>` session shown full screen at a time (`"name:<n>"` or `"el:<id>"`), or null.
let fullscreenSession = null;

export function resetWebViews() {
  fullscreenSession = null;
  latest.clear();
  committed.clear();
  latestSource.clear();
  latestLabel.clear();
}

const webSessionName = handle => sessions.get(handle)?.name;

const same = (a, b) => Object.is(a, b)
  || (typeof a === 'object' && typeof b === 'object' && a !== null && b !== null && JSON.stringify(a) === JSON.stringify(b));

function publish(name, state) {
  const next = Object.freeze({ ...state, fullscreen: fullscreenSession === `name:${name}` });
  latest.set(name, next);
  const named = readers.get(name);
  for (const reader of named ?? []) {
    const { key, cell } = cellOf(reader.binding);
    if (page.locals.get(key) !== cell) { named.delete(reader); continue; }
    const current = reader.binding.value;
    if (page.updates.has(cell) || [...reader.read].some(field => !same(current[field], next[field]))) reader.binding.set(next);
    else cell.value = next;
  }
}

const webViewError = raw => Object.freeze({ ...hostFailure(raw), recoverable: !!raw.recoverable });

const withoutFragment = src => src.split('#', 1)[0];

/** The `<webview>`s of the page now committed: a handle none of them shows is idle again. */
export function commitWebViews(views) {
  const shown = new Map();
  for (const { session, src } of views.values()) if (session.startsWith('name:')) shown.set(session.slice(5), src);
  for (const name of [...committed.keys()]) {
    if (shown.has(name)) continue;
    committed.delete(name);
    publish(name, idle);
  }
  for (const [name, src] of shown) {
    const before = committed.get(name);
    committed.set(name, src);
    if (before !== undefined && withoutFragment(before) === withoutFragment(src)) continue;
    publish(name, pending);
  }
}

function hearState(name, { src, status, loading, host, canGoBack, url, title, error }) {
  // What the document before had still to say.
  if (committed.get(name) === undefined || withoutFragment(src) !== withoutFragment(committed.get(name))) return;
  publish(name, { status, loading, host, canGoBack, url, title, error: error ? webViewError(error) : null });
}

function command(name, op) {
  outsideRender('webview command');
  const { status, canGoBack } = latest.get(name) ?? idle;
  if (op === 'reload' && (status === 'idle' || status === 'closed')) return Promise.reject(bridgeError('E_INVALID_STATE',
    status === 'idle' ? 'reload(): no <webview> on the page shows this handle' : 'reload(): this document has ended; give its <webview> a new src'));
  if (op === 'reload' || canGoBack) globalThis.__lingxiaWebViewCommand?.(`name:${name}`, op);
  return Promise.resolve();
}

function setWebFullscreen(session) {
  if (fullscreenSession === session) return;
  const touched = [fullscreenSession, session].filter(s => s !== null);
  fullscreenSession = session;
  page.invalidated = true;
  for (const each of touched) {
    if (each.startsWith('name:')) {
      const name = each.slice(5);
      const next = Object.freeze({ ...(latest.get(name) ?? idle), fullscreen: fullscreenSession === each });
      latest.set(name, next);
      for (const reader of readers.get(name) ?? []) {
        const { key, cell } = cellOf(reader.binding);
        if (page.locals.get(key) === cell) reader.binding.set(next);
      }
    }
    for (const { session: shown, onFullscreenChange } of page.committed?.webViews.values() ?? []) {
      if (shown !== each || !onFullscreenChange) continue;
      try { onFullscreenChange(Object.freeze({ fullscreen: fullscreenSession === each, timeStamp: Date.now() })); }
      catch (error) { report(sited(error)); }
    }
  }
}

export function useWebView() {
  if (arguments.length) throw Error('VIEW_WEBVIEW: useWebView takes no arguments');
  const key = hookKey('useWebView'), name = siteName(key);
  const session = `name:${name}`;
  const binding = local(key, latest.get(name) ?? idle, 'webview');
  const { cell } = cellOf(binding);
  let reader = cell.webReader;
  if (!reader) {
    reader = cell.webReader = { binding, read: new Set() };
    if (!readers.has(name)) readers.set(name, new Set());
    readers.get(name).add(reader);
  }
  reader.read.clear();
  // One handle per call site, so a closure or memo prop that holds it stays equal across renders.
  if (cell.webHandle) return cell.webHandle;
  const handle = cell.webHandle = {};
  for (const field of fields) Object.defineProperty(handle, field, { enumerable: true, get() {
    if (render.active) {
      noteField(reader.read, field);
      if (field === 'fullscreen') noteRead(cell);
    }
    return field === 'fullscreen' ? fullscreenSession === session : binding.value[field];
  } });
  Object.assign(handle, {
    reload: () => command(name, 'reload'),
    goBack: () => command(name, 'back'),
    requestFullscreen: () => { outsideRender('webview command'); setWebFullscreen(session); return Promise.resolve(); },
    exitFullscreen: () => {
      outsideRender('webview command');
      if (fullscreenSession === session) setWebFullscreen(null);
      return Promise.resolve();
    },
  });
  Object.freeze(handle);
  sessions.set(handle, { name, cell });
  return handle;
}

export function shownWebInDialog(session) {
  (render.candidate.webFullscreenDrawn ??= new Set()).add(session);
}

export function webFullscreenDrawn() {
  return fullscreenSession !== null && render.candidate.webFullscreenDrawn?.has(fullscreenSession) === true;
}

export function resolveBareWeb(resolve) {
  const kept = render.candidate.webFullscreenDrawn;
  render.candidate.webFullscreenDrawn = new Set(kept);
  try { return resolve(); } finally { render.candidate.webFullscreenDrawn = kept; }
}

const drawn = session => [...render.candidate.webViews.values()].filter(view => view.session === session);
const sourceOf = session => drawn(session).at(-1)?.src ?? latestSource.get(session);

function BareWebFullscreen({ session }) {
  const src = sourceOf(session);
  const label = latestLabel.get(session) ?? 'Full screen web page';
  if (!src) return null;
  return h('dialog', {
    open: true,
    closedBy: 'closerequest',
    onOpenChange: () => { if (fullscreenSession === session) setWebFullscreen(null); },
    'aria-label': label,
    'data-testid': 'lx-fullscreen-webview',
    style: {
      width: '100%', height: '100%', maxWidth: '100%', maxHeight: '100%',
      marginTop: 0, marginBottom: 0, marginLeft: 0, marginRight: 0,
      paddingTop: 0, paddingBottom: 0, paddingLeft: 0, paddingRight: 0,
      borderRadius: 0, backgroundColor: 'surface',
    },
  }, h('webview', {
    [bareSessionMark]: session,
    src,
    'aria-label': label,
    style: { width: '100%', flexGrow: 1 },
  }));
}

/** Bare full-window `<dialog>` when `<webview>` entered full screen and the page drew no dialog for it. */
export function webFullscreenFallback() {
  if (fullscreenSession === null || webFullscreenDrawn()) return null;
  return h(BareWebFullscreen, { session: fullscreenSession, key: `lx-web-fullscreen:${fullscreenSession}` });
}

export function resolveWebView(props, identity, parent, wire, on) {
  const bareSession = props[bareSessionMark];
  const name = props.webView === undefined ? undefined : webSessionName(props.webView);
  if (props.webView !== undefined && name === undefined)
    throw Error('VIEW_WEBVIEW: webView on <webview> takes the handle useWebView() returns');
  const session = bareSession ?? (name === undefined ? `el:${identity}` : `name:${name}`);
  if (props.src !== undefined) latestSource.set(session, props.src);
  const src = props.src ?? sourceOf(session);
  if (src === undefined)
    throw Error('VIEW_WEBVIEW: a <webview> needs src, or a useWebView() handle another <webview> gives one');
  latestLabel.set(session, props.ariaLabel);
  // A list renders a row with a handle in it again rather than keep one that says nothing of it.
  if (name !== undefined) noteRead(sessions.get(props.webView).cell);
  const heard = name !== undefined || props.onError !== undefined
    || bareSession !== undefined && drawn(session).some(view => view.heard);
  noteWebView(identity, { session, src, heard, onFullscreenChange: props.onFullscreenChange });
  wire('webSrc', src);
  wire('webSession', session);
  if (props.handlesDrags) wire('webHandlesDrags', 1);
  if (heard) wire('webHeard', 1);
  if (parent.inDialog && bareSession === undefined) shownWebInDialog(session);
  if (bareSession !== undefined) return;
  on('onWebEvent', (payload, timeStamp) => {
    const { events } = JSON.parse(payload);
    if (!Array.isArray(events)) return;
    for (const event of events) {
      try {
        switch (event.type) {
          case 'state':
            if (name !== undefined) hearState(name, event);
            break;
          case 'load':
            props.onLoad?.(Object.freeze({ url: event.url, title: event.title, timeStamp }));
            break;
          case 'message':
            props.onMessage?.(Object.freeze({ data: JSON.parse(event.json), origin: event.origin, timeStamp }));
            break;
          case 'blocked':
            props.onBlocked?.(Object.freeze({ url: event.url, timeStamp }));
            break;
          case 'error':
            props.onError?.(Object.freeze({ error: webViewError(event), timeStamp }));
            break;
          case 'fullscreenchange': {
            const next = Boolean(event.fullscreen);
            if (next) setWebFullscreen(session);
            else if (fullscreenSession === session) setWebFullscreen(null);
            break;
          }
        }
      } catch (error) {
        report(sited(error));
      }
    }
  }, 'text', true);
}

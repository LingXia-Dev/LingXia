import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, describe, dispatch, reset, useLocal, useWebView, hasLocalUpdates } from '../src/internal.js';
import { audit } from '../compiler/index.mjs';
import { decode } from './support/wire.mjs';
import { escapeOverlay } from '../src/runtime/overlay.js';

const by = (list, testId) => list.find(node => node.testId === testId);

test('compiler requires aria-label on <webview>, rejects nesting inside controls, and hints on <iframe>', () => {
  assert.deepEqual(
    audit('export function render() { return <page><webview src="https://example.com"/></page>; }', 'page.tsx'),
    ['page.tsx:1:41: VIEW_A11Y: <webview> needs an accessible name; add aria-label="…"'],
  );
  assert.deepEqual(
    audit('export function render() { return <page><button aria-label="Open" onClick={go}><webview src="https://example.com" aria-label="Map"/></button></page>; }', 'page.tsx'),
    ['page.tsx:1:41: VIEW_BUTTON: <button> holds only a <webview>; put the action on that control'],
  );
  assert.deepEqual(
    audit('export function render() { return <page><iframe/></page>; }', 'page.tsx'),
    ['page.tsx:1:41: VIEW_TAG: unsupported tag <iframe>; use <webview>'],
  );
  assert.deepEqual(
    audit('export function render() { return <page><webview src="https://example.com" aria-label="Map" style={{ width: "100%", height: 240 }}/></page>; }', 'page.tsx'),
    [],
  );
});

test('handlesDrags reaches the wire only when set, and takes a boolean', () => {
  reset();
  const web = props => by(decode(describe(() => h('webview', { src: 'https://example.com', 'aria-label': 'Map', 'data-testid': 'w', ...props }), {})), 'w').props;
  assert.equal(web({ handlesDrags: true }).webHandlesDrags, 1);
  assert.equal(web({ handlesDrags: false }).webHandlesDrags, undefined);
  assert.equal(web({}).webHandlesDrags, undefined);
  assert.throws(() => web({ handlesDrags: 'yes' }), /VIEW_WEBVIEW: handlesDrags takes a boolean/);
});

test('runtime validates <webview> and useWebView props and refuses children or pressable ancestors', () => {
  reset();
  assert.throws(() => describe(() => h('webview', { 'aria-label': 'Map' }), {}), /VIEW_WEBVIEW: a <webview> needs src, or a useWebView\(\) handle/);
  assert.throws(() => describe(() => h('webview', { src: '', 'aria-label': 'Map' }), {}), /VIEW_WEBVIEW: invalid source/);
  assert.throws(() => describe(() => h('webview', { src: 'a\0b', 'aria-label': 'Map' }), {}), /VIEW_WEBVIEW: invalid source/);
  assert.throws(() => describe(() => h('webview', { src: 'https://example.com' }), {}), /VIEW_WEBVIEW: aria-label is required/);
  assert.throws(() => describe(() => h('webview', { src: 'https://example.com', 'aria-label': '   ' }), {}), /VIEW_WEBVIEW: aria-label is required/);
  assert.throws(() => describe(() => h('webview', { src: 'https://example.com', 'aria-label': 'Map', webView: {} }), {}), /VIEW_WEBVIEW: webView on <webview> takes the handle useWebView/);
  assert.throws(() => describe(() => { useWebView('map'); return h('page', {}); }, {}), /VIEW_WEBVIEW: useWebView takes no arguments/);
  assert.throws(() => describe(() => h('webview', { src: 'https://example.com', 'aria-label': 'Map', onMessage: 42 }), {}), /VIEW_WEBVIEW: onMessage takes a function/);
  assert.throws(() => describe(() => h('webview', { src: 'https://example.com', 'aria-label': 'Map' }, 'child'), {}), /VIEW_CHILD: <webview> takes no children/);
  assert.throws(
    () => describe(() => h('button', { onClick() {} }, h('text', {}, 'Open'), h('webview', { src: 'https://example.com', 'aria-label': 'Map' })), {}),
    /VIEW_BUTTON: a <webview> cannot sit inside a pressable control; put it beside the control/,
  );
});

test('a <webview> nobody listens to says so on the wire', () => {
  reset();
  const page = props => () => {
    const web = useWebView();
    return h('page', {}, h('webview', { src: 'https://example.com', 'aria-label': 'Map', 'data-testid': 'w', ...props(web) }));
  };
  const heard = props => by(decode(describe(page(props), {})), 'w').props.webHeard;
  assert.equal(heard(() => ({})), undefined);
  assert.equal(heard(() => ({ onLoad() {} })), undefined);
  assert.equal(heard(() => ({ onError() {} })), 1);
  assert.equal(heard(web => ({ webView: web })), 1);
});

// What the host tells of a document, as `state` events carry it.
const shown = (src, patch) => ({ type: 'state', src, status: 'done', loading: false, host: '', canGoBack: false, url: '', title: '', error: null, ...patch });
const tell = (node, event) => dispatch(node.props.onWebEvent, JSON.stringify({ events: [event] }));
const network = { code: 'E_NETWORK', message: 'no connection', recoverable: true };

// Each event is frozen and stamped; the rest is what the test compares.
const withoutTime = event => { assert.ok(Object.isFrozen(event)); const { timeStamp, ...rest } = event; assert.equal(typeof timeStamp, 'number'); return rest; };

test('<webview> fans out load, message, blocked and error events, each to its own prop', () => {
  reset();
  const seen = [];
  let handle;
  const page = () => {
    handle = useWebView();
    return h('page', {},
      h('text', { 'data-testid': 'title' }, handle.title || '-'),
      h('webview', {
        'data-testid': 'doc',
        webView: handle,
        src: 'docs/terms.html#s2',
        'aria-label': 'Terms of service',
        onLoad: e => seen.push(['load', withoutTime(e)]),
        onMessage: e => {
          seen.push(['message', withoutTime(e)]);
          if (e.data?.boom) throw Error('handler boom');
        },
        onBlocked: e => seen.push(['blocked', withoutTime(e)]),
        onError: e => seen.push(['error', withoutTime(e)]),
      }),
    );
  };
  let list = decode(describe(page, {}));
  const web = by(list, 'doc');
  assert.equal(web.tag, 'webview');
  assert.equal(web.props.webSrc, 'docs/terms.html#s2');
  assert.match(web.props.webSession, /^name:lx-/);
  assert.equal(web.props.ariaLabel, 'Terms of service');

  assert.equal(dispatch(web.props.onWebEvent, JSON.stringify({
    events: [
      { type: 'load', url: 'docs/terms.html#s2', title: 'Terms' },
      { type: 'message', json: JSON.stringify({ boom: true }), origin: 'lxapp' },
      { type: 'message', json: JSON.stringify({ lat: 31.23 }), origin: 'https://maps.example.com' },
      { type: 'blocked', url: 'tel:12345' },
      { type: 'error', code: 'E_QUOTA', reason: 'messageBacklogFull', message: 'dropped oldest', recoverable: false },
    ],
  })), true);

  list = decode(describe(page, {}));
  assert.equal(handle.status, 'pending', 'no event of these says what the box shows');
  assert.equal(handle.error, null, 'lost messages are no failed load');
  assert.deepEqual(seen, [
    ['load', { url: 'docs/terms.html#s2', title: 'Terms' }],
    ['message', { data: { boom: true }, origin: 'lxapp' }],
    ['message', { data: { lat: 31.23 }, origin: 'https://maps.example.com' }],
    ['blocked', { url: 'tel:12345' }],
    ['error', { error: { name: 'LxError', code: 'E_QUOTA', reason: 'messageBacklogFull', message: 'dropped oldest', recoverable: false } }],
  ]);
});

test('useWebView shares one webSession across an inline card and a 70% <dialog> sheet with no runtime close button', () => {
  reset();
  function MapPicker() {
    const map = useWebView();
    const open = useLocal(false);
    return h('page', {},
      h('view', { 'data-testid': 'card' },
        h('webview', {
          'data-testid': 'inline-map',
          webView: map,
          src: 'https://maps.example.com/pick',
          'aria-label': 'Location picker',
        }),
        h('button', { 'data-testid': 'expand', onClick: () => open.set(true) }, 'Expand'),
      ),
      h('dialog', {
        open: open.value,
        closedBy: 'any',
        onOpenChange: () => open.set(false),
        'aria-label': 'Pick address',
        'data-testid': 'sheet',
        style: { width: '100%', height: '70%', marginTop: 'auto', marginBottom: 0 },
      },
        h('webview', {
          'data-testid': 'sheet-map',
          webView: map,
          'aria-label': 'Location picker',
        }),
      ),
    );
  }
  let list = decode(describe(MapPicker, {}));
  assert.equal(by(list, 'sheet'), undefined);
  const session = by(list, 'inline-map').props.webSession;
  assert.match(session, /^name:lx-/);

  dispatch(by(list, 'expand').props.onClick);
  list = decode(describe(MapPicker, {}));
  assert.ok(by(list, 'sheet'));
  assert.equal(by(list, 'sheet-map').props.webSession, session, 'one handle, one session');
  assert.equal(by(list, 'sheet-map').props.webSrc, 'https://maps.example.com/pick');
  assert.equal(by(list, 'lx-webview-close'), undefined);
  assert.equal(by(list, 'lx-fullscreen-webview'), undefined);

  assert.equal(escapeOverlay(), true);
  list = decode(describe(MapPicker, {}));
  assert.equal(by(list, 'sheet'), undefined);
});

test('web-initiated HTML5 fullscreen uses a bare <dialog> fallback with no extra runtime controls unless the page draws its own', () => {
  reset();
  const changes = [];
  const page = () => h('page', {},
    h('webview', {
      'data-testid': 'player',
      src: 'https://video.example.com/embed',
      'aria-label': 'Embedded player',
      onFullscreenChange: ({ fullscreen }) => changes.push(fullscreen),
    }),
  );
  let list = decode(describe(page, {}));
  const web = by(list, 'player');
  assert.equal(by(list, 'lx-fullscreen-webview'), undefined);

  dispatch(web.props.onWebEvent, JSON.stringify({ events: [{ type: 'fullscreenchange', fullscreen: true }] }));
  list = decode(describe(page, {}));
  assert.ok(by(list, 'lx-fullscreen-webview'));
  assert.equal(by(list, 'lx-webview-close'), undefined);
  assert.equal(list.filter(n => n.tag === 'webview').length, 2);
  assert.equal(
    list.filter(n => n.tag === 'webview')[0].props.webSession,
    list.filter(n => n.tag === 'webview')[1].props.webSession,
  );

  assert.equal(escapeOverlay(), true);
  list = decode(describe(page, {}));
  assert.equal(by(list, 'lx-fullscreen-webview'), undefined);
  assert.deepEqual(changes, [true, false]);
});

test('recalled child preserves webView field subscriptions and ignores unread fields', () => {
  reset();
  let tick;
  function TitleBadge({ web }) {
    return h('text', { 'data-testid': 'title' }, web.title || 'empty');
  }
  const page = () => {
    const web = useWebView();
    tick = useLocal(0);
    return h('page', {},
      h('text', {}, String(tick.value)),
      h(TitleBadge, { web }),
      h('webview', { 'data-testid': 'doc', webView: web, src: 'docs/terms.html', 'aria-label': 'Doc' }),
    );
  };
  let list = decode(describe(page, {}));
  assert.equal(by(list, 'title').text, 'empty');

  // Extra parent render recalls TitleBadge; subscription to `title` must survive recall.
  tick.set(1);
  list = decode(describe(page, {}));
  assert.equal(hasLocalUpdates(), false);

  const webNode = by(list, 'doc');
  // Unread field change (`url` only) must not trigger a local update.
  tell(webNode, shown('docs/terms.html', { url: 'docs/v2.html' }));
  assert.equal(hasLocalUpdates(), false, 'changing only an unread field skips rerender');

  // Subscribed field change (`title`) must trigger a local update and update the child.
  tell(webNode, shown('docs/terms.html', { url: 'docs/v2.html', title: 'Terms' }));
  assert.equal(hasLocalUpdates(), true, 'recalled child keeps title subscription');
  list = decode(describe(page, {}));
  assert.equal(by(list, 'title').text, 'Terms');
});

test('child reading webView.fullscreen updates on enter, exit, and switching webviews', () => {
  reset();
  let first, second;
  function FsBadge({ id, web }) {
    return h('text', { 'data-testid': id }, String(web.fullscreen));
  }
  const page = () => {
    first = useWebView();
    second = useWebView();
    return h('page', {},
      h(FsBadge, { id: 'fs-a', web: first }),
      h(FsBadge, { id: 'fs-b', web: second }),
      h('webview', { 'data-testid': 'w-a', webView: first, src: 'a.html', 'aria-label': 'A' }),
      h('webview', { 'data-testid': 'w-b', webView: second, src: 'b.html', 'aria-label': 'B' }),
    );
  };
  let list = decode(describe(page, {}));
  assert.equal(by(list, 'fs-a').text, 'false');
  assert.equal(by(list, 'fs-b').text, 'false');

  first.requestFullscreen();
  list = decode(describe(page, {}));
  assert.equal(by(list, 'fs-a').text, 'true');
  assert.equal(by(list, 'fs-b').text, 'false');

  second.requestFullscreen();
  list = decode(describe(page, {}));
  assert.equal(by(list, 'fs-a').text, 'false');
  assert.equal(by(list, 'fs-b').text, 'true');

  second.exitFullscreen();
  list = decode(describe(page, {}));
  assert.equal(by(list, 'fs-a').text, 'false');
  assert.equal(by(list, 'fs-b').text, 'false');
});

test('useWebView says what the box shows, from no <webview> to the next src and back to none', () => {
  reset();
  let web, src = 'https://id.example/one', there = true;
  const page = () => {
    web = useWebView();
    return h('page', {},
      h('text', { 'data-testid': 'says' }, `${web.status} ${web.loading} ${web.host}`),
      there ? h('webview', { 'data-testid': 'doc', webView: web, src, 'aria-label': 'Sign in' }) : null);
  };
  let list;
  const draw = () => { list = decode(describe(page, {})); };
  const says = () => { draw(); return by(list, 'says').text; };
  const told = event => assert.equal(tell(by(list, 'doc'), event), true);
  there = false;
  draw();
  assert.equal(web.status, 'idle');
  there = true;
  draw();
  assert.equal(says(), 'pending true ');

  const first = { host: 'id.example', url: 'https://id.example/one', title: 'Sign in' };
  told(shown(src, { ...first, loading: true }));
  assert.equal(says(), 'done true id.example', 'drawn, and still loading');
  told(shown(src, { ...first, canGoBack: true }));
  assert.deepEqual([web.status, web.loading, web.canGoBack, web.url, web.title], ['done', false, true, first.url, 'Sign in']);

  told(shown(src, { status: 'failed', error: network, canGoBack: true }));
  assert.deepEqual([web.status, web.error.code, web.host, web.url], ['failed', 'E_NETWORK', '', '']);
  assert.equal(says(), 'failed false ');

  told(shown(src, { status: 'closed' }));
  assert.deepEqual([web.status, web.error], ['closed', null]);

  src = 'https://id.example/two';
  draw();
  assert.equal(says(), 'pending true ');
  told(shown('https://id.example/one', { status: 'failed', error: network }));
  assert.equal(web.status, 'pending', 'a late word of the document before');
  told(shown(src, first));
  src = 'https://id.example/two#terms';
  draw();
  assert.equal(says(), 'done false id.example', 'a fragment alone is no new src');
  told(shown(src, { ...first, title: 'Terms' }));
  assert.equal(web.title, 'Terms');

  there = false;
  draw();
  assert.deepEqual([web.status, web.loading, web.host, web.url, web.title, web.error], ['idle', false, '', '', '', null]);
});

test('reload and goBack reach the host, and reload refuses a document that is not there or has ended', async () => {
  reset();
  const sent = [];
  globalThis.__lingxiaWebViewCommand = (session, op) => { sent.push([session, op]); };
  let web, there = false;
  const src = 'https://id.example/';
  const page = () => {
    web = useWebView();
    return h('page', {}, there ? h('webview', { 'data-testid': 'doc', webView: web, src, 'aria-label': 'Sign in' }) : null);
  };
  const refused = says => assert.rejects(web.reload(), error => error.code === 'E_INVALID_STATE' && says.test(error.message));
  describe(page, {});
  await refused(/no <webview>/);
  there = true;
  const node = by(decode(describe(page, {})), 'doc'), session = node.props.webSession;
  await web.goBack();
  assert.deepEqual(sent, [], 'nothing to go back to');

  tell(node, shown(src, { status: 'failed', error: network, canGoBack: true }));
  await web.reload();
  await web.goBack();
  assert.deepEqual(sent.splice(0), [[session, 'reload'], [session, 'back']]);

  tell(node, shown(src, { status: 'closed' }));
  await refused(/ended/);
  assert.deepEqual(sent, []);
  delete globalThis.__lingxiaWebViewCommand;
});

test('a <webview> inside a part of the page that did not render again is still on the page', () => {
  reset();
  let web, tick, box = 0;
  function Box({ handle }) {
    box++;
    return h('webview', { 'data-testid': 'doc', webView: handle, src: 'docs/terms.html', 'aria-label': 'Terms' });
  }
  const page = () => {
    web = useWebView();
    tick = useLocal(0);
    return h('page', {}, h('text', {}, String(tick.value)), h(Box, { handle: web }));
  };
  const node = by(decode(describe(page, {})), 'doc');
  tell(node, shown('docs/terms.html', { title: 'Terms' }));
  const drawn = box;
  tick.set(1);
  describe(page, {});
  assert.equal(box, drawn, 'the box was recalled');
  assert.deepEqual([web.status, web.title], ['done', 'Terms']);
});

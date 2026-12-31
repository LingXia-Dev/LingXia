import { test, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { h, listTag, List, describe, prepare, commit, discard, dispatch, useLocal, useEnv, useView, createView, envReads, useVideo, hasLocalUpdates, reset } from '../src/internal.js';
import { decode, rendered, byTestId } from './support/wire.mjs';

// Uncompiled locals are keyed by call order, so each probe starts from an empty page.
const throwsOn = (render, pattern) => { reset(); assert.throws(() => describe(render, {}), pattern); };
beforeEach(() => reset());

test('image lifecycle callbacks are committed handles and retry keys are bounded', () => {
  let loads = 0, errors = 0;
  let heard;
  const render = () => h('image', { src: 'photo.png', retryKey: 'attempt-1', onLoad: () => loads++, onError: error => { errors++; heard = error; } });
  const { props } = rendered(render);
  assert.equal(props.imageRetryKey, 'attempt-1');
  prepare(render, {}); discard();
  assert.equal(dispatch(props.onImageLoad), true); assert.equal(loads, 1);
  assert.equal(dispatch(props.onImageError, JSON.stringify({ code: 'E_NOT_SUPPORTED', reason: 'imageFormatUnsupported', message: 'Bmp is not supported' })), true); assert.equal(errors, 1);
  assert.deepEqual(heard.error, { name: 'LxError', code: 'E_NOT_SUPPORTED', reason: 'imageFormatUnsupported', message: 'Bmp is not supported' }); assert.equal(typeof heard.timeStamp, 'number'); assert.ok(Object.isFrozen(heard));
  describe(render, {}); assert.equal(dispatch(props.onImageLoad), false);
  for (const retryKey of [3, 'x'.repeat(257), '\0']) throwsOn(() => h('image', { src: 'photo.png', retryKey }), /VIEW_IMAGE/);
  throwsOn(() => h('image', { src: 'photo.png', onError: true }), /VIEW_IMAGE/);
});

test('a useVideo handle whose component unmounted does nothing and settles with E_ABORT; one still mounted without a <video> rejects videoPlayerMissing', async () => {
  const warnings = [];
  globalThis.__lingxiaWarn = message => warnings.push(message);
  let calls = 0;
  globalThis.__lingxiaVideoCommand = () => { calls++; return ''; };
  try {
    let hero, shown = true;
    const Player = () => { hero = useVideo(); return h('video', { player: hero, src: 'a.mp4' }); };
    const root = () => h('view', {}, shown ? h(Player, {}) : null);
    describe(root, {});
    await hero.play();
    assert.equal(calls, 1, 'a mounted player takes the command');
    shown = false;
    describe(root, {});
    for (const run of [() => hero.play(), () => hero.pause(), () => hero.seek(-1), () => hero.setMuted('x'), () => hero.setVolume(9),
      () => hero.setPlaybackRate(9), () => hero.setQuality(''), () => hero.retry(), () => hero.requestFullscreen(), () => hero.exitFullscreen()]) {
      await assert.rejects(run(), error => error.code === 'E_ABORT' && error.name === 'AbortError');
    }
    assert.equal(calls, 1, 'nothing reaches the player, and bad arguments do not throw');
    assert.equal(hero.fullscreen, false);
    assert.deepEqual(warnings, ['VIEW_VIDEO: play() did nothing: its useVideo is no longer mounted']);
    // Mounted, with no <video> showing it: the player is missing, which is not a cancel.
    delete globalThis.__lingxiaVideoCommand;
    let idle;
    describe(() => { idle = useVideo(); return h('text', {}, 'no video'); }, {});
    await assert.rejects(idle.play(), error => error.code === 'E_NOT_SUPPORTED' && error.reason === 'videoPlayerMissing');
  } finally {
    delete globalThis.__lingxiaWarn;
    delete globalThis.__lingxiaVideoCommand;
  }
});

test('a view or button takes pointer enter and leave callbacks as committed handles', () => {
  let crossed = '';
  const render = () => h('view', { onPointerEnter: () => { crossed += '+'; }, onPointerLeave: () => { crossed += '-'; } }, h('button', { onPointerEnter() {} }, 'Go'));
  const { props } = rendered(render);
  prepare(render, {}); discard();
  assert.equal(dispatch(props.onPointerEnter), true);
  assert.equal(dispatch(props.onPointerLeave), true);
  assert.equal(crossed, '+-');
  throwsOn(() => h('text', { onPointerEnter() {} }, 'Hi'), /VIEW_PROP/);
  throwsOn(() => h('view', { onPointerLeave: 'nope' }), /VIEW_PROP/);
});

test('an empty aria-label is no label, on every element that takes one', () => {
  for (const label of ['', '  ']) {
    for (const [tag, children] of [['view', []], ['text', ['Hi']], ['button', ['Go']], ['input', []], ['video', []]]) {
      const props = tag === 'video' ? { src: 'clip.mp4', 'aria-label': label } : { 'aria-label': label };
      assert.equal(rendered(() => h(tag, props, ...children)).props.ariaLabel, undefined, `${tag} "${label}"`);
    }
    // A name the element needs is still missing.
    throwsOn(() => h('dialog', { open: true, 'aria-label': label }, h('text', {}, 'x')), /VIEW_A11Y/);
  }
  throwsOn(() => h('view', { 'aria-label': 3 }), /VIEW_PROP/);
});

test('image alternative text distinguishes descriptions from decorative images and bounds UTF-8', () => {
  for (const alt of ['', 'A mountain lake', '图片'.repeat(170)]) assert.equal(rendered(() => h('image', { src: 'photo.png', alt })).props.imageAlt, alt);
  for (const alt of [null, 1, true, {}, '   ', '\0', '图片'.repeat(171), '\ud800']) throwsOn(() => h('image', { src: 'photo.png', alt }), /VIEW_IMAGE/);
  throwsOn(() => h('text', { alt: 'Wrong primitive' }, 'Text'), /VIEW_PROP/);
});

test('image sources and fits are validated; objectFit is image and vector style', () => {
  const image = rendered(() => h('image', { src: 'assets/avatar.png', style: { width: 64, height: 64, objectFit: 'contain' } }));
  assert.deepEqual([image.tag, image.props.imageSrc, image.props.imageFit], ['image', 'assets/avatar.png', 'contain']);
  for (const props of [{ src: 42 }, { src: '' }, { src: 'a\0b' }]) throwsOn(() => h('image', props), /VIEW_IMAGE/);
  throwsOn(() => h('image', { src: 'ok', style: { objectFit: 'stretch' } }), /VIEW_STYLE_VALUE: objectFit/);
  throwsOn(() => h('image', { src: 'a' }, h('text', {}, 'x')), /VIEW_CHILD/);
  throwsOn(() => h('view', { src: 'a' }), /VIEW_PROP/);
  throwsOn(() => h('text', { style: { objectFit: 'cover' } }, 'x'), /VIEW_STYLE: objectFit is not supported on <text>; it applies to <image>/);
});

test('video takes one source and the image placement styles', () => {
  const video = rendered(() => h('video', { src: 'public/clip.mp4', 'aria-label': 'Trailer', style: { objectFit: 'contain', objectPosition: 'top' } }));
  assert.deepEqual([video.tag, video.props.videoSrc, video.props.imageFit, video.props.ariaLabel], ['video', 'public/clip.mp4', 'contain', 'Trailer']);
  assert.ok(video.props.imagePosition);
  for (const props of [{ src: 42 }, { src: '' }, { src: 'a\0b' }]) throwsOn(() => h('video', props), /VIEW_VIDEO/);
  throwsOn(() => h('video', { src: 'a' }, h('text', {}, 'x')), /VIEW_CHILD/);
});

test('video start props: paused unless autoPlay, and the mute and loop flags', () => {
  const plain = rendered(() => h('video', { src: 'a.mp4' })).props;
  assert.equal(plain.videoPaused, 1);
  const auto = rendered(() => h('video', { src: 'a.mp4', autoPlay: true, muted: true, loop: true, poster: 'p.png' })).props;
  assert.deepEqual([auto.videoPaused, auto.videoMuted, auto.videoLoop, auto.videoPoster], [0, 1, 1, 'p.png']);
  for (const props of [{ muted: 'yes' }, { autoPlay: 1 }, { onPlay: 1 }])
    throwsOn(() => h('video', { src: 'a.mp4', ...props }), /VIEW_VIDEO/);
});

test('video sources carry labeled files, one of src or sources', () => {
  const sources = [{ src: 'a-360.mp4', label: '360p' }, { src: 'a-720.mp4', label: '720p' }];
  const props = rendered(() => h('video', { sources, autoPlay: true })).props;
  assert.deepEqual(props.videoSources, sources);
  assert.equal(props.videoPaused, 0);
  for (const bad of [[], [{ src: 'a.mp4' }], [{ src: 'a.mp4', label: 'auto' }], [{ src: 'a.mp4', label: 'x' }, { src: 'b.mp4', label: 'x' }]])
    throwsOn(() => h('video', { sources: bad }), /VIEW_VIDEO/);
  throwsOn(() => h('video', { src: 'a.mp4', sources }), /VIEW_PROP: src and sources both name the video/);
  throwsOn(() => h('video', {}), /VIEW_PROP: a <video> needs a source: add src/);
});

test('useVideo names the player, re-renders only for read fields and rejects commands without a player', async () => {
  let renders = 0;
  const render = () => {
    const hero = useVideo();
    renders++;
    return h('view', {}, h('video', { player: hero, src: 'a.mp4', onPlay: () => {} }), h('text', {}, hero.paused ? 'paused' : 'playing'));
  };
  const [, video, label] = decode(describe(render, {}));
  assert.match(video.props.videoPlayer, /^name:lx-/);
  assert.equal(label.text, 'paused');
  const status = { loadState: 'ready', currentTime: 1, duration: 4, paused: false, ended: false, buffering: false, seeking: false,
    bufferedAhead: 2, videoWidth: 640, videoHeight: 360, playbackRate: 1, volume: 1, muted: true, quality: 'auto', qualities: [], error: null };
  assert.equal(dispatch(video.props.onVideoEvent, JSON.stringify({ status, events: [{ type: 'play' }] })), true);
  assert.equal(hasLocalUpdates(), true);
  const [, current, playing] = decode(describe(render, {}));
  assert.equal(playing.text, 'playing');
  const before = renders;
  // Only currentTime moved: the render read `paused` alone, so nothing re-renders.
  assert.equal(dispatch(current.props.onVideoEvent, JSON.stringify({ status: { ...status, currentTime: 2 }, events: [] })), true);
  assert.equal(hasLocalUpdates(), false);
  assert.equal(renders, before);
  let hero;
  describe(() => { hero = useVideo(); return h('video', { player: hero }); }, {});
  assert.equal(hero.currentTime, 2);
  await assert.rejects(hero.play(), error => error.code === 'E_NOT_SUPPORTED' && error.reason === 'videoPlayerMissing' && error.recoverable === false);
  assert.equal(hero.quality, 'auto');
  assert.deepEqual(hero.qualities, []);
  await assert.rejects(hero.setQuality('720p'), error => error.code === 'E_NOT_SUPPORTED');
  assert.throws(() => hero.setQuality(''), /VIEW_VIDEO/);
  assert.throws(() => hero.setVolume(3), /VIEW_VIDEO/);
  throwsOn(() => { useVideo('hero'); return h('text'); }, /VIEW_VIDEO: useVideo takes no arguments/);
  throwsOn(() => h('video', { player: {} }), /VIEW_VIDEO: player on <video>/);
});

test('objectPosition lowers CSS keywords and percentages to box fractions on images only', () => {
  const at = position => rendered(() => h('image', { src: 'a', style: { objectPosition: position } })).props.imagePosition;
  assert.deepEqual(at('center'), [0.5, 0.5]);
  assert.deepEqual(at('top'), [0.5, 0]);
  assert.deepEqual(at('right'), [1, 0.5]);
  assert.deepEqual(at('bottom left'), [0, 1]);
  assert.deepEqual(at('center top'), [0.5, 0]);
  assert.deepEqual(at('25% 75%'), [0.25, 0.75]);
  for (const bad of ['10px 0', 'left right', 'top top', 'a b c', 42]) throwsOn(() => h('image', { src: 'a', style: { objectPosition: bad } }), /VIEW_STYLE_VALUE: objectPosition/);
  throwsOn(() => h('vector', { paths: [{ d: 'M0 0H1', stroke: '#000000' }], style: { objectPosition: 'top' } }), /VIEW_STYLE: objectPosition is not supported on <vector>/);
});

test('vector paths carry SVG transforms, caps, joins, dash offsets and named gradients', () => {
  const gradients = { sweep: { type: 'conic', from: 45, stops: [{ offset: 0, color: '#000000' }, { offset: 1, color: '#ffffff' }] }, glow: { type: 'radial', r: 0.5, stops: [{ offset: 0, color: '#ffffff' }, { offset: 1, color: '#ff0000', opacity: 0.5 }] } };
  const paths = [{ d: 'M2 12h20', fill: 'url(#glow)', stroke: 'url(#glow)', strokeLinecap: 'round', strokeLinejoin: 'bevel', strokeDashoffset: 2, strokeDasharray: [4, 2], transform: 'rotate(45 12 12) translate(1,2)' }];
  const source = rendered(() => h('vector', { paths, gradients })).props.vectorSource;
  assert.deepEqual(source, { viewBox: [0, 0, 24, 24], paths, gradients });
  for (const [path, extra] of [
    [{ d: 'M0 0', fill: 'url(#missing)' }, {}], [{ d: 'M0 0', strokeLinecap: 'arrow' }, {}], [{ d: 'M0 0', strokeLinejoin: 'arcs' }, {}],
    [{ d: 'M0 0', transform: 'perspective(1)' }, {}], [{ d: 'M0 0', strokeDashoffset: Infinity }, {}],
    [{ d: 'M0 0' }, { gradients: { 'bad id': gradients.glow } }], [{ d: 'M0 0' }, { gradients: { g: { type: 'conic', stops: [] } } }],
    [{ d: 'M0 0' }, { gradients: { g: { type: 'linear', r: 1, stops: [{ offset: 0, color: '#000000' }] } } }],
    [{ d: 'M0 0' }, { gradients: Object.fromEntries(Array.from({ length: 9 }, (_, i) => [`g${i}`, gradients.glow])) }],
  ]) throwsOn(() => h('vector', { paths: [path], ...extra }), /VIEW_VECTOR/);
});

test('a path over the segment limit names its count, the limit and the fix; arcs count at least one', async () => {
  const { pathSegments } = await import('../src/runtime/vector-path.js');
  assert.equal(pathSegments('M0 0L1 1 2 2h3V4c1 1 1 1 1 1 2 2 2 2 2 2zA1 1 0 0 1 3 3'), 9);
  const long = n => 'M0 0' + 'h1'.repeat(n - 1);
  rendered(() => h('vector', { paths: [{ d: long(8192) }] }));
  throwsOn(() => h('vector', { paths: [{ d: long(8193) }] }), /VIEW_VECTOR: a path has 8193 segments; the limit is 8192 per path: split it into several paths/);
});

test('vectors encode bounded path data, fit and dash patterns, and decorate composed buttons', () => {
  const paths = [{ d: 'M2 2h20v20H2z', fill: 'none', stroke: 'currentColor', strokeWidth: 1.5 }];
  const vector = rendered(() => h('vector', { paths }));
  assert.equal(vector.tag, 'vector');
  assert.deepEqual(vector.props.vectorSource, { viewBox: [0, 0, 24, 24], paths });
  assert.doesNotThrow(() => describe(() => h('button', { 'aria-label': 'Open' }, h('vector', { paths })), {}));
  for (const props of [{ paths: [] }, { paths: [{ d: '' }] }, { paths: [{ d: 'M0 0', href: 'remote' }] }, { paths, viewBox: [0, 0, 0, 24] },
    { paths: [{ d: 'M0 0', strokeWidth: Infinity }] }, { paths: [{ d: 'M0 0', fill: 'url(remote)' }] }])
    throwsOn(() => h('vector', props), /VIEW_VECTOR/);
  throwsOn(() => h('vector', { paths }, h('text', {}, 'child')), /VIEW_CHILD/);
  throwsOn(() => h('vector', { paths, onClick() {} }), /VIEW_PROP/);
  const stroke = { d: 'M0 .5H1', fill: 'none', stroke: '#000000', vectorEffect: 'non-scaling-stroke', strokeDasharray: [4, 2, 1] };
  const fitted = rendered(() => h('vector', { paths: [stroke], style: { objectFit: 'fill' } })).props.vectorSource;
  assert.equal(fitted.fit, 'fill'); assert.deepEqual(fitted.paths[0].strokeDasharray, [4, 2, 1]);
  throwsOn(() => h('vector', { paths, style: { objectFit: 'cover' } }), /VIEW_STYLE_VALUE/);
  for (const strokeDasharray of [[0, 2], [-1], [1 / 128], [1025], [Infinity], [NaN], '4 2', Array(17).fill(1)])
    throwsOn(() => h('vector', { paths: [{ ...stroke, strokeDasharray }] }), /VIEW_VECTOR: strokeDasharray takes up to 16 numbers from 1\/64 to 1024; got /);
  throwsOn(() => h('vector', { paths, viewBox: [0, 0, 0, 24] }), /VIEW_VECTOR: viewBox takes \[x, y, width, height\] with finite numbers within ±16384 and width\/height >= 1\/64; got \[0,0,0,24\]/);
  throwsOn(() => h('vector', { paths: [] }), /VIEW_VECTOR: paths takes 1\.\.32 path objects; got \[\]/);
  throwsOn(() => h('vector', { paths: [{ d: 'M0 0', fill: 'url(remote)' }] }), /VIEW_VECTOR: fill takes 'none', a color or url\(#id\) of one of its gradients; got "url\(remote\)"/);
  throwsOn(() => h('vector', { paths: [{ d: 'M0 0', transform: 'perspective(1)' }] }), /VIEW_VECTOR: transform takes SVG transform functions .*?; got "perspective\(1\)"/);
  throwsOn(() => h('vector', { paths: [{ d: 'M0 0', strokeWidth: Infinity }] }), /VIEW_VECTOR: strokeWidth takes a number from 0 to 1024; got Infinity/);
});

test('property admission stays local to each element and rejects prototype names', () => {
  for (const [tag, property] of [
    ['text', 'onClick'], ['button', 'onInput'], ['view', 'disabled'], ['view', 'row'], ['scroll', 'count'],
    ['image', 'columns'], ['view', 'src'], ['input', 'onClick'], ['textarea', 'onInput'], ['input', 'options'],
    ['checkbox', 'min'], ['switch', 'placeholder'], ['slider', 'type'], ['view', 'lines'], ['scroll', 'onReachStart'], ['select', 'endInset'],
    ['text', 'lines'], ['view', 'columns'], ['image', 'fit'], ['button', 'enabled'],
  ]) {
    throwsOn(() => h(tag, { [property]: 1 }), new RegExp(`VIEW_PROP: ${property} is not a property of <${tag}>`));
    for (const key of ['constructor', 'toString', '__proto__']) throwsOn(() => h(tag, { [key]: 1 }), /VIEW_PROP:/);
  }
});

test('children flatten; booleans, nullish values and empty strings render nothing', () => {
  const root = rendered(() => h('view', {}, false, null, '', [h('text', { 'data-testid': 'hello' }, 'Hello ', 42)], '' && h('text', {}, 'never')));
  assert.equal(root.children.length, 1);
  assert.deepEqual([root.children[0].testId, root.children[0].text], ['hello', 'Hello 42']);
});

test('view is the one layout container; its style picks the layout', () => {
  assert.deepEqual(rendered(() => h('view', {}, h('view', {}))).children[0].props, {});
  assert.equal(rendered(() => h('view', { style: { flexDirection: 'row' } })).props.flexDirection, 'row');
  assert.equal(rendered(() => h('view', { style: { display: 'grid' } })).props.display, 'grid');
  for (const tag of ['column', 'row', 'grid', 'stack', 'spacer'])
    throwsOn(() => h(tag, {}), new RegExp(`VIEW_TAG: ${tag}; use <view`));
});

test('components receive props only and read the View through useView', () => {
  const view = createView({ greeting: 'Hello' }, {});
  let args;
  function Greeting(...received) { args = received.length; return h('text', {}, received[0].prefix, useView().data.greeting); }
  assert.equal(rendered(() => h(Greeting, { prefix: '> ' }), view).text, '> Hello');
  assert.equal(args, 1);
});
test('unsupported tags, callbacks and child shapes fail with their JSX site', () => {
  for (const render of [() => h('div'), () => h('toString'), () => h('button', { onClick: 42 }), () => h('text', {}, {}), () => h('image', {}, 'x'), () => [h('text')]])
    assert.throws(() => describe(render, {}), /VIEW_/);
  const Card = () => h('view', { __loc: 'pages/home.tsx:4:10' }, h('text', { __loc: 'pages/home.tsx:5:12', onClick() {} }, 'x'));
  assert.throws(() => describe(() => h('view', {}, h(Card, { __loc: 'pages/home.tsx:9:3' })), {}),
    /VIEW_PROP: onClick is not a property of <text>\n  at <text> \(pages\/home.tsx:5:12\)\n  at <view> \(pages\/home.tsx:4:10\)\n  at Card \(pages\/home.tsx:9:3\)/);
});

test('a dev build sends where each judged element and each text was written, with its components outward', () => {
  const Row = () => h('button', { __loc: 'kit/src/row.tsx:3:5', onClick() {} }, h('text', { __loc: 'kit/src/row.tsx:3:30' }, 'Open'));
  const Card = () => h('view', { __loc: 'pages/home.tsx:4:10' }, h(Row, { __loc: 'pages/home.tsx:5:12' }), h('image', { __loc: 'pages/home.tsx:6:7', src: 'a.png', alt: '' }));
  const page = rendered(() => h('view', { __loc: 'pages/home.tsx:9:1' }, h(Card, { __loc: 'pages/home.tsx:9:3' })));
  const [button, image] = page.children[0].children;
  assert.equal(button.props.sourceLocation, 'kit/src/row.tsx:3:5 in Row (pages/home.tsx:5:12) in Card (pages/home.tsx:9:3)');
  assert.equal(image.props.sourceLocation, 'pages/home.tsx:6:7 in Card (pages/home.tsx:9:3)');
  // A plain container has nothing the accessibility rules judge; a text is named by its overflow warning.
  assert.equal(page.props.sourceLocation, undefined);
  assert.equal(button.children[0].props.sourceLocation, 'kit/src/row.tsx:3:30 in Row (pages/home.tsx:5:12) in Card (pages/home.tsx:9:3)');
  // A release build carries no locations, so it sends none.
  assert.equal(rendered(() => h('button', { onClick() {} }, 'Open')).props.sourceLocation, undefined);
});
test('a dev build places what the runtime makes from an element where that element was written', () => {
  const page = rendered(() => h('page', {},
    h('dialog', { __loc: 'pages/a.tsx:3:5', open: true, 'aria-label': 'Delete', 'data-testid': 'ask' }, h('text', {}, 'Delete it?')),
    h('popover', { __loc: 'pages/a.tsx:4:5', id: 'more', mode: 'manual', open: true, role: 'menu', 'aria-label': 'More', 'data-testid': 'more' },
      h('button', { __loc: 'pages/a.tsx:4:30', role: 'menuitem', onClick() {} }, 'Rename')),
    h('slider', { __loc: 'pages/a.tsx:5:5', 'aria-label': 'Price', thumbLabels: ['From', 'To'], values: [2, 8], onChange() {}, 'data-testid': 'price' })));
  // A dialog's own role is wired by default, so it is judged as one written with role="dialog".
  assert.equal(byTestId(page, 'ask').props.sourceLocation, 'pages/a.tsx:3:5');
  assert.equal(byTestId(page, 'more').props.sourceLocation, 'pages/a.tsx:4:5');
  assert.equal(byTestId(page, 'price').props.sourceLocation, 'pages/a.tsx:5:5');
  assert.equal(byTestId(page, 'price-lower').props.sourceLocation, 'pages/a.tsx:5:5');
  assert.equal(byTestId(page, 'price-upper').props.sourceLocation, 'pages/a.tsx:5:5');
});


test('scroll retains child button callbacks and rejects unsupported scroll props', () => {
  const scroll = rendered(() => h('scroll', { 'data-testid': 'feed', style: { height: 100 } }, h('button', { key: 'item', onClick() {} }, 'Item')));
  assert.deepEqual([scroll.tag, scroll.testId, scroll.children[0].tag], ['scroll', 'feed', 'button']);
  assert.equal(typeof scroll.children[0].props.onClick, 'number');
  throwsOn(() => h('scroll', { onClick() {} }), /VIEW_PROP/);
});

const buttons = buffer => decode(buffer).filter(node => node.tag === 'button').map(node => ({ text: node.text, handle: node.props.onClick }));

test('keyed components retain local state across reorder and release it on removal', () => {
  function Counter({ name }) {
    const count = useLocal(0);
    return h('button', { onClick: () => count.set(count.value + 1) }, `${name}:${count.value}`);
  }
  let names = ['a', 'b'];
  const render = () => h('view', {}, names.map(name => h(Counter, { key: name, name })));
  const nodes = buttons(describe(render, {}));
  assert.equal(dispatch(nodes[0].handle), true);
  names = ['b', 'a'];
  assert.deepEqual(buttons(describe(render, {})).map(n => n.text), ['b:0', 'a:1']);
  assert.equal(dispatch(nodes[0].handle), false);
  names = ['b']; describe(render, {});
  names = ['a', 'b'];
  assert.equal(buttons(describe(render, {}))[0].text, 'a:0');
});

test('discarded candidates preserve committed callbacks and local state', () => {
  const render = () => { const count = useLocal(0); return h('button', { onClick: () => count.set(count.value + 1) }, count.value); };
  const first = buttons(describe(render, {}))[0];
  dispatch(first.handle);
  assert.equal(buttons(prepare(render, {}))[0].text, '1');
  discard();
  assert.equal(dispatch(first.handle), true);
  assert.equal(buttons(prepare(render, {}))[0].text, '1');
  commit();
  assert.equal(dispatch(first.handle), false);
});

test('a set on a prepared candidate cell applies when that candidate commits', () => {
  let cell;
  const render = () => { cell = useLocal('initial'); return h('text', {}, cell.value); };
  prepare(render, {});
  cell.set('before commit');
  commit();
  assert.equal(rendered(render).text, 'before commit');
});

test('disabled controls and render-time mutations cannot dispatch', () => {
  const button = rendered(() => h('button', { disabled: true, onClick() { throw Error('called'); } }, 'Disabled'));
  assert.equal(button.props.onClick, undefined); assert.equal(button.props.enabled, 0);
  throwsOn(() => { useLocal(0).set(1); return h('text'); }, /VIEW_RENDER/);
  throwsOn(() => h('button', { disabled: 'yes' }), /VIEW_PROP: disabled/);
});

test('replicated data and environment are deeply immutable without prototype mutation', () => {
  const data = JSON.parse('{"nested":{"value":1},"rows":[{"text":"first"}],"__proto__":{"injected":true}}');
  const view = createView(data, { viewport: { width: 300, height: 500 } });
  assert.throws(() => { view.data.nested.value = 2; }, TypeError);
  assert.throws(() => { view.data.rows[0].text = 'changed'; }, TypeError);
  assert.throws(() => { view.data.rows.push({ text: 'new' }); }, TypeError);
  assert.throws(() => { view.env.viewport.width = 1; }, TypeError);
  assert.equal(Object.getPrototypeOf(view.data), Object.prototype);
  assert.equal(view.data.injected, undefined);
  assert.equal(Object.hasOwn(view.data, '__proto__'), true);
});

test('a retained candidate cannot alias a new render arena', () => {
  let old;
  describe(() => old = h('text', {}, 'old'), {});
  throwsOn(() => { h('text', {}, 'new'); return old; }, /VIEW_STALE/);
  assert.equal(rendered(() => h('text', {}, 'recovered')).text, 'recovered');
});

test('boolean controls dispatch the inverse controlled value and expire old handles', () => {
  for (const tag of ['checkbox', 'switch']) {
    let received;
    const render = () => h(tag, { value: true, onChange: value => { received = value; } }, 'Preference');
    const first = rendered(render);
    assert.equal(first.text, 'Preference'); assert.equal(first.props.checked, 1);
    assert.equal(dispatch(first.props.onCheckedChange), true); assert.equal(received, false);
    assert.equal(rendered(render).props.checked, 1);
    assert.equal(dispatch(first.props.onCheckedChange), false);
    assert.equal(rendered(() => h(tag, { value: true, disabled: true, onChange() { throw Error('disabled'); } })).props.onCheckedChange, undefined);
  }
});

test('an unbound checkbox or switch leaves its state to the core and reports the value the core sends', () => {
  for (const tag of ['checkbox', 'switch']) {
    const seen = [];
    const free = rendered(() => h(tag, { onChange: value => seen.push(value), 'aria-label': 'Free' }));
    // No `checked` on the wire marks it unbound; the core fills it in.
    assert.equal(free.props.checked, undefined);
    assert.equal(dispatch(free.props.onCheckedChange, true), true);
    assert.equal(dispatch(free.props.onCheckedChange, false), true);
    assert.deepEqual(seen, [true, false]);
    assert.equal(dispatch(free.props.onCheckedChange, 1), false);
    // Without onChange it still works, so it keeps a handler and is not drawn disabled.
    const silent = rendered(() => h(tag, { 'aria-label': 'Silent' }));
    assert.equal(silent.props.checked, undefined); assert.equal(silent.props.enabled, undefined);
    assert.equal(dispatch(silent.props.onCheckedChange, true), true);
    // A controlled control is unchanged: `checked` wired, no handler without onChange.
    const fixed = rendered(() => h(tag, { value: false, 'aria-label': 'Fixed' }));
    assert.equal(fixed.props.checked, 0); assert.equal(fixed.props.onCheckedChange, undefined);
    assert.equal(rendered(() => h(tag, { disabled: true, 'aria-label': 'Off' })).props.onCheckedChange, undefined);
  }
});

test('an unbound select leaves its choice to the core and reports each choice the core sends', () => {
  const options = [{ value: 'a', label: 'Apple' }, { value: 'b', label: 'Banana' }];
  const seen = [];
  const free = rendered(() => h('select', { options, placeholder: 'Fruit', onChange: value => seen.push(value), 'aria-label': 'Fruit' }));
  // No `inputValue` on the wire marks it unbound; it shows the placeholder until the core picks.
  assert.equal(free.props.inputValue, undefined); assert.equal(free.text, 'Fruit');
  assert.equal(dispatch(free.props.onSelect, 'b'), true);
  assert.equal(dispatch(free.props.onSelect, 'a'), true);
  assert.deepEqual(seen, ['b', 'a']);
  const silent = rendered(() => h('select', { options, 'aria-label': 'Silent' }));
  assert.equal(silent.props.inputValue, undefined); assert.equal(silent.props.enabled, undefined);
  assert.equal(dispatch(silent.props.onSelect, 'a'), true);
  // A controlled select is unchanged: its value wired, no handler without onChange.
  const fixed = rendered(() => h('select', { options, value: 'a', 'aria-label': 'Fixed' }));
  assert.equal(fixed.props.inputValue, 'a'); assert.equal(fixed.text, 'Apple'); assert.equal(fixed.props.onSelect, undefined);
  assert.equal(rendered(() => h('select', { options, disabled: true, 'aria-label': 'Off' })).props.onSelect, undefined);
});

test('boolean control bindings persist and reject invalid values or children', () => {
  const render = () => h('switch', { bind: useLocal(false), 'aria-label': 'Sync' }, 'Preference');
  const first = rendered(render);
  assert.equal(first.props.checked, 0); assert.equal(first.props.ariaLabel, 'Sync');
  assert.equal(dispatch(first.props.onCheckedChange), true);
  assert.equal(rendered(render).props.checked, 1);
  for (const tag of ['checkbox', 'switch']) {
    for (const props of [{ value: 1 }, { value: 'true' }, { onChange: 2 }, { bind: { value: false, set() {} } }])
      throwsOn(() => h(tag, props), /VIEW_/);
    for (const value of [undefined, null, 0, 'false']) throwsOn(() => h(tag, { bind: useLocal(value) }), /VIEW_/);
    throwsOn(() => h(tag, { bind: useLocal(false), value: false }), /VIEW_/);
  }
  // A switch composes element children, as a checkbox does.
  assert.equal(rendered(() => h('switch', { bind: useLocal(false) }, h('text', {}, 'Task'))).children.length, 1);
});

test('the radio element and its options are gone: a radio group is buttons with role="radio"', () => {
  throwsOn(() => h('radio', { options: [{ value: 'a', label: 'A' }] }), /VIEW_TAG/);
  throwsOn(() => h('radio-option', {}, 'forged'), /VIEW_TAG/);
});

test('composed buttons take their accessible name from descendant text unless labeled', () => {
  let clicks = 0;
  const render = label => () => h('button', { 'aria-label': label, onClick: () => clicks++ },
    h('view', { style: { flexDirection: 'row' } }, h('text', {}, 'Inbox'), '3 unread'));
  const button = rendered(render(undefined));
  assert.equal(button.text, ''); assert.equal(button.props.ariaLabel, undefined);
  assert.deepEqual(button.children[0].children.map(child => child.text), ['Inbox', '3 unread']);
  assert.equal(dispatch(button.props.onClick), true); assert.equal(clicks, 1);
  assert.equal(rendered(render('Open inbox')).props.ariaLabel, 'Open inbox');
  for (const label of [1, 'x\0y']) throwsOn(render(label), /VIEW_BUTTON/);
  for (const label of ['', ' ']) assert.equal(rendered(render(label)).props.ariaLabel, undefined);
  const mixed = rendered(() => h('button', {}, 'plain', h('text', {}, 'child')));
  assert.deepEqual(mixed.children.map(child => [child.tag, child.text]), [['text', 'plain'], ['text', 'child']]);
});

test('composed controls hold controls of their own, never a scroll or list, and never just one control', () => {
  for (const tag of ['scroll', listTag]) {
    function Nested() { return h('view', {}, h(tag, tag === listTag ? { count: 0, row: () => null } : {})); }
    throwsOn(() => h('button', {}, h(Nested, {})), new RegExp(`VIEW_BUTTON: a <${tag === listTag ? 'List' : 'scroll'}> cannot sit inside a pressable control; put it beside the control`));
    throwsOn(() => h('checkbox', {}, h(Nested, {})), /VIEW_BUTTON/);
  }
  const row = rendered(() => h('button', { onClick() {} }, h('view', { style: { flexDirection: 'row' } }, h('text', {}, 'Wi-Fi'),
    h('switch', { value: true, onChange() {}, 'aria-label': 'Wi-Fi' }), h('button', { onClick() {} }, 'Delete'))));
  assert.deepEqual(row.children[0].children.map(child => child.tag), ['text', 'switch', 'button']);
  function Only() { return h('switch', { value: true, onChange() {}, 'aria-label': 'x' }); }
  throwsOn(() => h('button', { onClick() {} }, h(Only, {})), /VIEW_BUTTON: <button> holds only a <switch>; put the action on that control/);
  let checked;
  const box = rendered(() => h('checkbox', { value: false, onChange: value => checked = value }, h('view', { style: { flexDirection: 'row' } }, h('text', {}, 'Task'))));
  assert.equal(box.tag, 'checkbox'); assert.equal(box.text, '');
  assert.equal(dispatch(box.props.onCheckedChange), true); assert.equal(checked, true);
});

test('grid templates are a style; counts expand to equal tracks and any container may be a grid', () => {
  for (const gridTemplateColumns of [null, 0, -1, 1.5, 65, Infinity, '[a] 1fr', '1fr; x'])
    throwsOn(() => h('view', { style: { display: 'grid', gridTemplateColumns } }), /VIEW_(GRID|STYLE_VALUE)/);
  assert.doesNotThrow(() => describe(() => h('view', { style: { display: 'grid' } }, h('text', {}, 'one column')), {}));
  for (const columns of [1, 3, 64]) {
    const grid = rendered(() => h('view', { style: { display: 'grid', gridTemplateColumns: columns } }, h('text', { key: 'a' }, 'A'), h('text', { key: 'b' }, 'B')));
    assert.equal(grid.props.gridTemplateColumns, `repeat(${columns}, minmax(0, 1fr))`);
    assert.deepEqual(grid.children.map(child => child.key), ['a', 'b']);
  }
  const view = rendered(() => h('view', { style: { display: 'grid', gridTemplateColumns: '100px  1fr', gridAutoFlow: 'row dense', alignContent: 'space-between' } },
    h('text', { style: { gridColumn: 'span 2', gridColumnEnd: -1, gridRowStart: 2, justifySelf: 'end', order: -1 } }, 'A')));
  assert.deepEqual([view.props.gridTemplateColumns, view.props.gridAutoFlow, view.props.alignContent], ['100px 1fr', 'row-dense', 'between']);
  assert.deepEqual(view.children[0].props, { ...view.children[0].props, gridColumn: 'span 2 / -1', gridRow: '2', justifySelf: 'end', order: -1 });
  for (const style of [{ gridColumn: 'span 0' }, { gridRow: '1 / 2 / 3' }, { order: 1.5 }, { order: 20000 }])
    throwsOn(() => h('text', { style }, 'x'), /VIEW_STYLE_VALUE/);
  throwsOn(() => h('view', { style: { gridAutoFlow: 'dense' } }), /VIEW_STYLE_VALUE/);
  throwsOn(() => h('text', { style: { gridAutoFlow: 'row' } }, 'x'), /gridAutoFlow is not supported on <text>/);
});

test('text flattens nested spans and links into styled runs under one paragraph', () => {
  let pressed = 0;
  const tree = rendered(() => h('text', { style: { fontSize: 16 } }, 'Hello ',
    h('span', { style: { fontWeight: 700, color: 'danger' } }, 'bold ', h('span', { style: { fontStyle: 'italic' } }, 'both'), ' tail'),
    ' and ', h('link', { onClick: () => pressed++, 'aria-label': 'Terms' }, 'terms')));
  assert.equal(tree.text, '');
  assert.deepEqual(tree.children.map(child => [child.tag, child.text]),
    [['span', 'Hello '], ['span', 'bold '], ['span', 'both'], ['span', ' tail'], ['span', ' and '], ['link', 'terms']]);
  assert.deepEqual(tree.children[2].props, { fontWeight: 700, color: 'danger', fontStyle: 'italic' });
  assert.equal(tree.children[5].props.ariaLabel, 'Terms');
  assert.equal(typeof tree.children[5].props.onClick, 'number');
  assert.equal(rendered(() => h('text', {}, 'plain ', 'text')).text, 'plain text');
  throwsOn(() => h('view', {}, h('span', {}, 'loose')), /VIEW_TEXT: <span> belongs inside <text>/);
  assert.equal(rendered(() => h('button', {}, h('text', {}, 'Read ', h('link', { onClick() {} }, 'terms')))).tag, 'button');
  throwsOn(() => h('text', {}, h('link', { onClick() {} }, h('link', { onClick() {} }, 'x'))), /VIEW_TEXT: links do not nest/);
  const pieces = rendered(() => h('text', {}, h('link', { onClick() {}, 'aria-label': 'Terms' }, 'the ', h('span', { style: { fontWeight: 700 } }, 'terms')))).children;
  assert.deepEqual(pieces.map(piece => [piece.tag, piece.text, piece.props.fontWeight, piece.props.ariaLabel]), [['link', 'the ', undefined, 'Terms'], ['link', 'terms', 700, undefined]]);
  assert.equal(pieces[0].props.onClick, pieces[1].props.onClick);
  throwsOn(() => h('text', {}, h('span', { style: { padding: 4 } }, 'x')), /VIEW_STYLE: padding is not supported on <span>/);
  assert.equal(rendered(() => h('text', {}, Array.from({ length: 1024 }, (_, i) => h('span', { key: String(i) }, 'x')))).children.length, 1024);
});

test('a <link> is a run of <text>; a block that navigates is a <button to>', () => {
  throwsOn(() => h('view', {}, h('link', { onClick() {} }, h('text', {}, 'x'))), /VIEW_PROP: a <link> is a run inside <text>; a block that navigates is <button to>/);
  const card = rendered(() => h('view', {}, h('button', { to: { page: 'post' }, style: { padding: 12, gap: 4 }, 'aria-label': 'Open' },
    h('text', {}, 'Title'), h('button', { onClick() {} }, 'Like')))).children[0];
  assert.equal(card.tag, 'button');
  assert.equal(card.props.link, 1);
  assert.deepEqual(card.children.map(child => child.tag), ['text', 'button']);
  assert.equal(typeof card.props.onClick, 'number');
  // A run link inside a link button's text is its own action.
  assert.equal(rendered(() => h('button', { to: { page: 'a' } }, h('text', {}, 'See ', h('link', { onClick() {} }, 'terms')))).tag, 'button');
  throwsOn(() => h('text', {}, h('link', {}, 'x')), /VIEW_LINK: a <link> needs to, onClick, popoverTarget or interestFor, disabled or not; disabled only stops the press/);
  throwsOn(() => h('text', {}, h('link', { onClick() {}, style: { padding: 4 } }, 'x')), /VIEW_STYLE: padding is not supported on <link>/);
});

test('accessibility roles, heading levels, hidden subtrees and live regions are bounded props', () => {
  const tree = rendered(() => h('view', { role: 'list', 'aria-label': 'Bills' },
    h('text', { role: 'heading', 'aria-level': 2 }, 'Title'), h('view', { style: { flexDirection: 'row' }, role: 'listitem', 'aria-hidden': true }),
    h('text', { role: 'status', 'aria-live': 'assertive' }, 'Saved')));
  assert.deepEqual([tree.props.role, tree.props.ariaLabel], ['list', 'Bills']);
  assert.deepEqual([tree.children[0].props.role, tree.children[0].props.headingLevel], ['heading', 2]);
  assert.equal(tree.children[1].props.ariaHidden, 1);
  assert.equal(tree.children[2].props.ariaLive, 'assertive');
  for (const props of [{ role: 'banner' }, { 'aria-level': 2 }, { role: 'heading', 'aria-level': 7 }, { 'aria-hidden': 'yes' },
    { 'aria-live': 'rude' }])
    throwsOn(() => h('view', props), /VIEW_PROP/);
});

test('overlapping grid children position with insets', () => {
  const Child = () => h('button', { style: { position: 'absolute', left: -5, top: 12 } }, 'Top');
  const stack = rendered(() => h('view', { style: { display: 'grid' } }, h('text', {}, 'Back'), h(Child, {})));
  assert.equal(stack.props.display, 'grid');
  assert.deepEqual([stack.children[1].props.position, stack.children[1].props.insetLeft, stack.children[1].props.insetTop], ['absolute', -5, 12]);
  throwsOn(() => h('view', { style: { display: 'grid' } }, h('text', { style: { offset: { x: 1 } } }, 'x')), /VIEW_STYLE: unknown style property offset/);
});

test('line clamps are text styles and preserve the source string', () => {
  const text = rendered(() => h('text', { style: { lineClamp: 2 } }, 'First\nSecond\nThird'));
  assert.equal(text.props.textLines, 2); assert.equal(text.text, 'First\nSecond\nThird');
  for (const lineClamp of [null, 0, -1, 1.5, 1025, Infinity, '2', true]) throwsOn(() => h('text', { style: { lineClamp } }, 'x'), /VIEW_STYLE_VALUE/);
  for (const tag of ['button', 'input', 'view']) throwsOn(() => h(tag, { style: { lineClamp: 2 } }), /VIEW_STYLE: lineClamp is not supported/);
});

test('on the native engine a refused style value is left off its node, ringed in red and logged once', () => {
  const current = globalThis.__lingxiaViewHost, error = console.error, logged = [];
  globalThis.__lingxiaViewHost = { ...current, version: '0.0.0' };
  console.error = line => logged.push(line);
  try {
    const card = () => h('view', { style: { width: 'wide', opacity: 0.5, backgroundColor: 'not-a-color' } }, h('text', { style: { lineClamp: 0 } }, 'x'));
    for (let i = 0; i < 2; i++) {
      const root = rendered(card);
      assert.equal(root.props.width, undefined);
      assert.equal(root.props.background, undefined);
      assert.equal(root.props.opacity, 0.5);
      assert.deepEqual(root.props.ring, { inner: { width: 2, color: '#ff3b30' } });
      assert.equal(root.children[0].props.textLines, undefined);
    }
    assert.equal(logged.length, 3);
    assert.match(logged[0], /^VIEW_STYLE_VALUE: width takes .*; got "wide"; width was left off its node$/);
    // A property the element does not take is still an authoring error.
    throwsOn(() => h('view', { style: { lineClamp: 2 } }), /VIEW_STYLE: lineClamp is not supported/);
  } finally { globalThis.__lingxiaViewHost = current; console.error = error; }
});


test('aria states wire each declared state; wire names and non-booleans are refused', () => {
  const { props } = rendered(() => h('button', { onClick() {}, 'aria-pressed': true, 'aria-expanded': false }, 'Bold'));
  assert.deepEqual([props.ariaPressed, props.ariaExpanded, props.ariaSelected], [1, 0, undefined]);
  assert.throws(() => describe(() => h('view', { 'aria-busy': 'yes' }), {}), /VIEW_PROP: aria-busy must be boolean/);
  for (const name of ['accessibilityState', 'accessibilityLabel', 'ariaLabel', 'ariaHidden'])
    assert.throws(() => describe(() => h('view', { [name]: true }), {}), new RegExp(`VIEW_PROP: ${name} is not a property`));
});

test('composite roles: items on buttons, containers on views, aria-checked and aria-level where they belong', () => {
  const tab = rendered(() => h('button', { role: 'tab', 'aria-selected': true, onClick() {} }, 'A'));
  assert.deepEqual([tab.props.role, tab.props.ariaSelected], ['tab', 1]);
  const radio = rendered(() => h('button', { role: 'radio', 'aria-checked': false, onClick() {} }, 'S'));
  assert.deepEqual([radio.props.role, radio.props.ariaChecked], ['radio', 0]);
  const leaf = rendered(() => h('button', { role: 'treeitem', 'aria-level': 3, onClick() {} }, 'a.rs'));
  assert.deepEqual([leaf.props.ariaLevel, leaf.props.headingLevel], [3, undefined]);
  assert.equal(rendered(() => h('view', { role: 'toolbar', 'aria-label': 'Format' })).props.role, 'toolbar');
  for (const [render, pattern] of [
    [() => h('view', { role: 'tab' }), /role="tab" belongs on a <button>/],
    [() => h('button', { role: 'tablist', onClick() {} }, 'x'), /role="tablist" belongs on a <view>/],
    [() => h('button', { 'aria-checked': true, onClick() {} }, 'x'), /aria-checked goes on role="radio"/],
    [() => h('button', { role: 'tab', 'aria-level': 2, onClick() {} }, 'x'), /aria-level belongs on role="heading", "treeitem", or a "row" inside role="grid"/],
    [() => h('button', { role: 'treeitem', 'aria-level': 40, onClick() {} }, 'x'), /a tree item's or row's aria-level is an integer 1..32/],
  ]) assert.throws(() => describe(render, {}), pattern);
});

test('a grid row takes aria-level as its depth; a row outside a grid does not', () => {
  const row = level => h('view', { role: 'row', 'aria-level': level, 'data-testid': 'row' }, h('text', { role: 'gridcell' }, 'src'));
  // The grid may be any ancestor: a wrapper or a component between it and the row changes nothing.
  const Wrapped = () => h('view', {}, row(2));
  const nested = rendered(() => h('view', { role: 'grid', 'aria-label': 'Files' }, h(Wrapped)));
  assert.deepEqual([byTestId(nested, 'row').props.ariaLevel, byTestId(nested, 'row').props.headingLevel], [2, undefined]);
  // A <List role="grid"> passes its grid to the rows it renders later.
  const list = rendered(() => h(listTag, { role: 'grid', 'aria-label': 'Files', count: 1, row: () => row(3) }));
  assert.equal(byTestId(list, 'row').props.ariaLevel, 3);
  throwsOn(() => h('view', { role: 'list' }, row(1)), /aria-level belongs on role="heading", "treeitem", or a "row" inside role="grid"/);
  throwsOn(() => h('view', { role: 'grid', 'aria-label': 'Files' }, row(33)), /aria-level is an integer 1..32/);
  // Widened to a number on <view>, the level is still bounded per role.
  assert.equal(rendered(() => h('view', { role: 'heading', 'aria-level': 6 }, h('text', {}, 'T'))).props.headingLevel, 6);
  for (const level of [0, 7, 2.5]) throwsOn(() => h('view', { role: 'heading', 'aria-level': level }, h('text', {}, 'T')), /a heading's aria-level is an integer 1..6/);
  for (const level of [0, 33]) throwsOn(() => h('button', { role: 'treeitem', 'aria-level': level, onClick() {} }, 'a'), /aria-level is an integer 1..32/);
});

test('aria-current marks the current item of a set on a button, link, text or view', () => {
  assert.equal(rendered(() => h('button', { 'aria-current': 'page', onClick() {} }, 'Home')).props.ariaCurrent, 'page');
  assert.equal(rendered(() => h('button', { 'aria-current': true, to: { page: 'b' } }, h('text', {}, 'B'))).props.ariaCurrent, 'true');
  assert.equal(rendered(() => h('button', { 'aria-current': false, onClick() {} }, 'Other')).props.ariaCurrent, undefined);
  assert.equal(rendered(() => h('text', { 'aria-current': 'location' }, 'Invoices')).props.ariaCurrent, 'location');
  assert.equal(rendered(() => h('view', { 'aria-current': 'date' }, h('text', {}, '5'))).props.ariaCurrent, 'date');
  for (const value of ['true', 'time', 1]) throwsOn(() => h('button', { 'aria-current': value, onClick() {} }, 'x'), /aria-current is "page", "step", "location", "date" or a boolean/);
  throwsOn(() => h('image', { src: 'a.png', 'aria-current': 'page' }), /aria-current is not a property of <image>/);
});

test('aria-sort marks a sorted column or row header on a text or button', () => {
  assert.equal(rendered(() => h('text', { role: 'columnheader', 'aria-sort': 'ascending' }, 'Name')).props.ariaSort, 'ascending');
  assert.equal(rendered(() => h('button', { role: 'rowheader', 'aria-sort': 'descending', onClick() {} }, 'Q3')).props.ariaSort, 'descending');
  assert.equal(rendered(() => h('text', { role: 'columnheader' }, 'Size')).props.ariaSort, undefined);
  throwsOn(() => h('text', { role: 'columnheader', 'aria-sort': 'none' }, 'Size'), /aria-sort is "ascending" or "descending"; leave it out while unsorted/);
  throwsOn(() => h('button', { 'aria-sort': 'ascending', onClick() {} }, 'Sort'), /aria-sort belongs on role="columnheader" or "rowheader"/);
});

test('aria-disabled keeps the Tab stop, focus events and hint, and drops every press', () => {
  const heard = [];
  const button = rendered(() => h('page', {},
    h('button', { 'aria-disabled': true, 'data-testid': 'save', interestFor: 'why', onClick: () => heard.push('click'), onContextMenu: () => heard.push('menu'),
      onFocus: () => heard.push('focus'), onBlur() {} }, 'Save'),
    h('popover', { id: 'why', mode: 'hint' }, h('text', {}, 'Fill in the name first'))));
  const save = byTestId(button, 'save').props;
  assert.deepEqual([save.ariaDisabled, save.enabled, save.onClick, save.onContextMenu, save.interestFor], [1, undefined, undefined, undefined, 'why']);
  assert.ok(save.onFocus > 0 && save.onBlur > 0, 'it still hears focus');
  const link = rendered(() => h('button', { 'aria-disabled': true, to: { page: 'b' } }, h('text', {}, 'Next'))).props;
  assert.deepEqual([link.ariaDisabled, link.onClick], [1, undefined]);
  const inline = rendered(() => h('text', {}, 'See ', h('link', { 'aria-disabled': true, onClick() {} }, 'terms')));
  assert.deepEqual([inline.children[1].props.ariaDisabled, inline.children[1].props.onClick], [1, undefined]);
  assert.equal(rendered(() => h('button', { 'aria-disabled': false, onClick() {} }, 'Go')).props.ariaDisabled, undefined);
  assert.ok(rendered(() => h('button', { 'aria-disabled': false, disabled: false, onClick() {} }, 'Go')).props.onClick > 0);
  throwsOn(() => h('button', { 'aria-disabled': true, disabled: true }, 'Save'), /disabled and aria-disabled both disable it/);
  throwsOn(() => h('button', { 'aria-disabled': 'true' }, 'Save'), /aria-disabled is a boolean/);
  throwsOn(() => h('input', { 'aria-label': 'Name', 'aria-disabled': true }), /aria-disabled is not a property of <input>/);
});

test('a read-only checkbox or switch shows its state, focuses and never calls onChange', () => {
  let changes = 0;
  for (const tag of ['checkbox', 'switch']) {
    const props = rendered(() => h(tag, { 'aria-label': 'Synced', value: true, readOnly: true, onChange: () => changes++ })).props;
    assert.deepEqual([props.readOnly, props.checked, props.enabled, props.onCheckedChange], [1, 1, undefined, undefined]);
    // Unbound, it keeps its default and still needs no handler.
    const unbound = rendered(() => h(tag, { 'aria-label': 'Synced', defaultValue: true, readOnly: true })).props;
    assert.deepEqual([unbound.readOnly, unbound.onCheckedChange], [1, undefined]);
  }
  assert.equal(changes, 0);
  assert.ok(rendered(() => h('checkbox', { 'aria-label': 'Synced', value: true, readOnly: false, onChange() {} })).props.onCheckedChange > 0);
  throwsOn(() => h('switch', { 'aria-label': 'Synced', value: true, readOnly: 'yes' }), /VIEW_CHECK: readOnly is a boolean/);
});

test('interestFor on a text or view is a labeled, hover-only trigger', () => {
  const page = rendered(() => h('page', {},
    h('text', { interestFor: 'full', 'aria-label': '5 December 2026, 09:30', 'data-testid': 'when' }, '2h ago'),
    h('view', { interestFor: 'names', 'aria-label': 'Ada, Grace and 3 others', 'data-testid': 'faces' }, h('text', {}, '+3')),
    h('popover', { id: 'full', mode: 'hint' }, h('text', {}, '5 December 2026, 09:30')),
    h('popover', { id: 'names', mode: 'hint' }, h('text', {}, 'Ada, Grace, Alan, Edsger, Barbara'))));
  assert.equal(byTestId(page, 'when').props.interestFor, 'full');
  assert.equal(byTestId(page, 'faces').props.interestFor, 'names');
  for (const tag of ['text', 'view']) throwsOn(() => h('page', {}, h(tag, { interestFor: 'full' }, 'x'), h('popover', { id: 'full', mode: 'hint' })),
    /interestFor on a <text> or <view> needs aria-label/);
});

test('a press and a media event carry the host\'s timeStamp', () => {
  const seen = [];
  const status = { loadState: 'ready', currentTime: 3, duration: 4, paused: true, ended: false, buffering: false, seeking: false,
    bufferedAhead: 2, videoWidth: 640, videoHeight: 360, playbackRate: 1, volume: 1, muted: true, quality: 'auto', qualities: [], error: null };
  const [, button, video] = decode(describe(() => h('view', {},
    h('button', { onClick: event => seen.push(['click', event.timeStamp]) }, 'Go'),
    h('video', { src: 'a.mp4', onPause: event => seen.push(['pause', event.reason, event.timeStamp]) })), {}));
  assert.equal(dispatch(button.props.onClick, undefined, 1767225600000), true);
  assert.equal(dispatch(video.props.onVideoEvent, JSON.stringify({ status, events: [{ type: 'pause', reason: 'user' }], timeStamp: 1767225601000 })), true);
  assert.deepEqual(seen, [['click', 1767225600000], ['pause', 'user', 1767225601000]]);
});

test('a press hears how it was pressed: source, modifier keys and clicks in a row', () => {
  const seen = [];
  const [button] = decode(describe(() => h('button', { onClick: event => seen.push(event) }, 'Go'), {}));
  dispatch(button.props.onClick, undefined, 1, { source: 'mouse', shiftKey: true, metaKey: true, altKey: false, ctrlKey: false, detail: 2, text: { id: 'body', offset: 3 } });
  dispatch(button.props.onClick, undefined, 2, { source: 'keyboard', shiftKey: false, altKey: false, metaKey: false, ctrlKey: false, detail: 1 });
  dispatch(button.props.onClick, undefined, 3);
  assert.deepEqual(seen.map(event => ({ ...event })), [
    { timeStamp: 1, source: 'mouse', shiftKey: true, altKey: false, metaKey: true, ctrlKey: false, detail: 2, text: { id: 'body', offset: 3 } },
    { timeStamp: 2, source: 'keyboard', shiftKey: false, altKey: false, metaKey: false, ctrlKey: false, detail: 1 },
    { timeStamp: 3, source: 'touch', shiftKey: false, altKey: false, metaKey: false, ctrlKey: false, detail: 1 },
  ]);
  assert.ok(seen.every(event => Object.isFrozen(event)));
});

test('a player\'s failure reaches the page as a framework code with its reason', () => {
  const seen = [];
  let hero;
  const status = { loadState: 'empty', currentTime: 0, duration: null, paused: true, ended: false, buffering: false, seeking: false,
    bufferedAhead: 0, videoWidth: 0, videoHeight: 0, playbackRate: 1, volume: 1, muted: false, quality: 'auto', qualities: [],
    error: { code: 'VIDEO_BUSY', message: 'VIDEO_BUSY: the stream allows one session', recoverable: true } };
  const [video] = decode(describe(() => { hero = useVideo(); return h('video', { player: hero, src: 'lx-stream://cam', onError: event => seen.push(event) }); }, {}));
  assert.equal(dispatch(video.props.onVideoEvent, JSON.stringify({ status, events: [{ type: 'error' }], timeStamp: 5 })), true);
  const expected = { name: 'LxError', code: 'E_QUOTA', reason: 'videoSessionLimit', message: 'the stream allows one session', recoverable: true };
  assert.deepEqual({ ...hero.error }, expected);
  assert.deepEqual({ ...seen[0], error: { ...seen[0].error } }, { error: expected, timeStamp: 5 });
  const network = { ...status, error: { code: 'VIDEO_NETWORK', message: 'VIDEO_NETWORK: no picture', recoverable: true } };
  dispatch(video.props.onVideoEvent, JSON.stringify({ status: network, events: [] }));
  assert.deepEqual({ ...hero.error }, { name: 'LxError', code: 'E_NETWORK', message: 'no picture', recoverable: true }, 'a code that says it all has no reason');
});

test('keepFocus marks a button whose press leaves the focused editor editing', () => {
  assert.equal(rendered(() => h('button', { keepFocus: true, onClick() {} }, 'B')).props.keepFocus, 1);
  assert.equal(rendered(() => h('button', { keepFocus: false, onClick() {} }, 'B')).props.keepFocus, undefined);
  assert.throws(() => describe(() => h('button', { keepFocus: 'yes', onClick() {} }, 'B'), {}), /keepFocus is a boolean/);
});

test('role="img" takes a <view> or <text> with an aria-label', () => {
  assert.equal(rendered(() => h('view', { role: 'img', 'aria-label': 'Ada Lovelace' }, h('text', {}, 'AL'))).props.role, 'img');
  assert.equal(rendered(() => h('text', { role: 'img', 'aria-label': '4 of 5 stars' }, '★★★★☆')).props.role, 'img');
  for (const render of [() => h('view', { role: 'img' }), () => h('view', { role: 'img', 'aria-label': ' ' }), () => h('button', { role: 'img', 'aria-label': 'x', onClick() {} }, 'x')])
    assert.throws(() => describe(render, {}), /role="img" goes on a <view> or <text> with an aria-label/);
});

test('select sends its options and shows the chosen label or its placeholder', () => {
  const options = [{ value: 'm', label: 'Monthly' }, { value: 'y', label: 'Yearly', disabled: true }];
  const chosen = rendered(() => h('select', { options, value: 'm', 'aria-label': 'Plan', onChange() {} }));
  assert.equal(chosen.tag, 'select');
  assert.equal(chosen.text, 'Monthly');
  assert.equal(chosen.props.inputValue, 'm');
  assert.deepEqual(chosen.props.selectOptions, options);
  assert.ok(chosen.props.onSelect > 0);
  const empty = rendered(() => h('select', { options, placeholder: 'Choose a plan', 'aria-label': 'Plan' }));
  assert.equal(empty.text, 'Choose a plan');
  assert.equal(empty.props.inputValue, undefined, 'unbound: the core keeps the choice');
  for (const bad of [[], [{ value: 'a', label: 'A' }, { value: 'a', label: 'B' }], [{ value: '', label: 'x' }]])
    assert.throws(() => describe(() => h('select', { options: bad, 'aria-label': 'Plan' }), {}), /VIEW_SELECT/);
  const loose = { value: 'm', set() {} };
  assert.throws(() => describe(() => h('select', { options, bind: loose, 'aria-label': 'Plan' }), {}), /^Error: VIEW_SELECT: bind requires a mounted string useLocal cell/);
  assert.throws(() => describe(() => h('select', { options, placeholder: 123, 'aria-label': 'Plan' }), {}), /VIEW_SELECT: placeholder takes a UTF-8 string up to 65536 bytes; got 123/);
  const cyclic = {}; cyclic.self = cyclic;
  assert.throws(() => describe(() => h('select', { options, placeholder: 10n, 'aria-label': 'Plan' }), {}), /VIEW_SELECT: placeholder takes a UTF-8 string up to 65536 bytes; got bigint/);
  assert.throws(() => describe(() => h('select', { options, placeholder: cyclic, 'aria-label': 'Plan' }), {}), /VIEW_SELECT: placeholder takes a UTF-8 string up to 65536 bytes; got object/);
});

test('select options carry their group; each group is one run, an ungrouped option ending it', () => {
  const options = [{ value: 'any', label: 'Anywhere' }, { value: 'de', label: 'Germany', group: 'Europe' },
    { value: 'fr', label: 'France', group: 'Europe' }, { value: 'jp', label: 'Japan', group: 'Asia' }, { value: 'x', label: 'Other' }];
  assert.deepEqual(rendered(() => h('select', { options, 'aria-label': 'Region' })).props.selectOptions, options);
  const heard = rendered(() => h('select', { options, 'aria-label': 'Region', onFocus() {}, onBlur() {} })).props;
  assert.ok(heard.onFocus > 0 && heard.onBlur > 0);
  assert.equal(rendered(() => h('select', { options, 'aria-label': 'Region', disabled: true, onFocus() {} })).props.onFocus, undefined);
  for (const [bad, error] of [
    [[{ value: 'a', label: 'A', group: 'G' }, { value: 'b', label: 'B', group: 'H' }, { value: 'c', label: 'C', group: 'G' }], /group "G" sit next to each other/],
    [[{ value: 'a', label: 'A', group: 'G' }, { value: 'b', label: 'B' }, { value: 'c', label: 'C', group: 'G' }], /group "G" sit next to each other/],
    [[{ value: 'a', label: 'A', group: '' }], /invalid or duplicate option/],
    [[{ value: 'a', label: 'A', group: 3 }], /invalid or duplicate option/],
    [[{ value: 'a', label: 'A', group: ' ' }], /invalid or duplicate option/],
    [[{ value: 'a', label: 'A', group: 'x'.repeat(1025) }], /invalid or duplicate option/],
    [[{ value: 'a', label: 'A', group: 'a\0b' }], /invalid or duplicate option/],
  ]) assert.throws(() => describe(() => h('select', { options: bad, 'aria-label': 'Plan' }), {}), error);
});

test('a date input sends the days its picker will not choose', () => {
  const field = props => rendered(() => h('input', { 'aria-label': 'Day', type: 'date', ...props })).props;
  assert.deepEqual(field({ disabledDays: { weekdays: [7, 6, 7], dates: ['2026-12-25'] } }).disabledDays, { weekdays: [6, 7], dates: ['2026-12-25'] });
  for (const bad of [{ type: 'time', disabledDays: {} }, { disabledDays: { weekdays: [0] } }, { disabledDays: { weekdays: [8] } }, { disabledDays: { dates: ['25.12.2026'] } }, { disabledDays: { holidays: [] } }, { disabledDays: [] }])
    assert.throws(() => describe(() => h('input', { 'aria-label': 'Day', type: 'date', ...bad }), {}), /VIEW_INPUT: disabledDays/);
});

test('a textarea takes rows and maxRows as an autosizing range', () => {
  const { props } = rendered(() => h('textarea', { 'aria-label': 'Note', rows: 2, maxRows: 6 }));
  assert.deepEqual([props.rows, props.maxRows], [2, 6]);
  for (const bad of [{ rows: 0 }, { rows: 2.5 }, { maxRows: 3 }, { rows: 4, maxRows: 2 }])
    assert.throws(() => describe(() => h('textarea', { 'aria-label': 'Note', ...bad }), {}), /VIEW_INPUT: rows/);
});

test('a View reading env.sizeClass or env.canDock is marked as reading the host context; runtime lowering is not', () => {
  const env = { appearance: 'light', viewport: { width: 400, height: 800 }, sizeClass: 'compact', canDock: false };
  const quiet = () => h('view', { style: { padding: 4 } }, h('text', {}, 'A'));
  prepare(quiet, createView({}, env));
  assert.equal(envReads() & 1, 0);
  discard();
  prepare(() => h('text', {}, useEnv().sizeClass), createView({}, env));
  assert.equal(envReads() & 1, 1);
  discard();
  prepare(quiet, createView({}, env));
  assert.equal(envReads() & 1, 1, 'kept: a component recalled from memo does not read again');
  discard();
  reset();
  prepare(quiet, createView({}, env));
  assert.equal(envReads() & 1, 0, 'a reset page starts unread');
  discard();
});

test('data-testid names a node for automation; the old testId prop is refused', () => {
  const root = rendered(() => h('view', { 'data-testid': 'box' }, h('text', { 'data-testid': 'label' }, 'Hi')));
  assert.deepEqual([root.testId, root.children[0].testId], ['box', 'label']);
  assert.equal(root.props.data, undefined, 'it is not one of the data-* variant attributes');
  assert.throws(() => rendered(() => h('view', { testId: 'box' })), /VIEW_PROP: testId is not a property of <view>/);
});

test('page code reaches the list element only through <List>', () => {
  throwsOn(() => h('list', { count: 0, row: () => null }), /VIEW_TAG: <list> is not an element; use <List> from @lingxia\/view/);
});

test('a list takes an accessible name', () => {
  const nodes = decode(prepare(() => h('page', {}, h(listTag, { count: 2, height: () => 40, 'aria-label': 'Messages', 'data-testid': 'thread', row: i => h('text', {}, `row ${i}`) })), { env: {} }));
  commit();
  assert.equal(nodes.find(node => node.testId === 'thread').props.ariaLabel, 'Messages');
  throwsOn(() => h('page', {}, h(listTag, { count: 0, row: () => null, 'aria-label': 3 })), /VIEW_PROP/);
});

test('vector paints take the color grammar: short hex widens before native sees it, a gradient stop too', () => {
  const source = rendered(() => h('vector', {
    paths: [{ d: 'M0 0h4v4z', fill: '#f00', stroke: 'rgb(0 0 255 / 50%)' }, { d: 'M0 0h4v4z', fill: 'url(#g)' }],
    gradients: { g: { type: 'linear', stops: [{ offset: 0, color: '#0f08' }, { offset: 1, color: 'accent/40' }] } },
  })).props.vectorSource;
  assert.deepEqual([source.paths[0].fill, source.paths[0].stroke], ['#ff0000', '#0000ff80']);
  assert.deepEqual(source.gradients.g.stops.map(stop => stop.color), ['#00ff0088', 'accent/40']);
  assert.throws(() => describe(() => h('vector', { paths: [{ d: 'M0 0', fill: 'url(#g)' }], gradients: { g: { type: 'linear', stops: [{ offset: 0, color: 'currentColor' }] } } }), {}), /VIEW_COLOR: a vector gradient stop: currentColor/);
});

test('a <text> over the text limit is refused where it is written, with the limit and what to do instead', () => {
  const long = 'é'.repeat(40000);
  throwsOn(() => h('text', {}, long), /VIEW_TEXT: <text> holds more than 64 KiB of text; split it across several <text> elements, or show a long transcript as a <List> of rows/);
  throwsOn(() => h('text', {}, h('span', {}, 'a'.repeat(40000)), h('span', {}, 'b'.repeat(30000))), /VIEW_TEXT: <text> holds more than 64 KiB/);
  assert.equal(rendered(() => h('text', {}, 'a'.repeat(60000))).tag, 'text');
});

test('a dev build says where a <List> with a role was written, and names the components around a List in its rows', () => {
  const items = Object.freeze(['a']);
  const key = item => item;
  const grid = rendered(() => h('page', {}, h(List, { __loc: 'pages/table.tsx:8:5', role: 'grid', 'aria-label': 'Rows', items: Object.freeze([]), getKey: key, renderItem: () => null })));
  assert.equal(grid.children[0].props.sourceLocation, 'pages/table.tsx:8:5');
  const Pane = () => h(List, { __loc: 'pages/chat.tsx:4:3', items, getKey: key, renderItem: () => h('button', { __loc: 'pages/chat.tsx:5:9', onClick() {}, 'aria-label': 'Go' }) });
  const page = decode(describe(() => h('page', {}, h(Pane, { __loc: 'pages/chat.tsx:9:2' })), createView({}, {}, 0)));
  assert.equal(page.find(node => node.tag === 'button').props.sourceLocation, 'pages/chat.tsx:5:9 in Pane (pages/chat.tsx:9:2)');
});

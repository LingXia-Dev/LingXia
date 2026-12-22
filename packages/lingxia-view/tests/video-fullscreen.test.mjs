import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, List, describe, dispatch, useVideo, reset } from '../src/internal.js';
import { decode } from './support/wire.mjs';
import { escapeOverlay } from '../src/runtime/overlay.js';

const status = { loadState: 'ready', currentTime: 12, duration: 90, paused: false, ended: false, buffering: false, seeking: false,
  bufferedAhead: 4, videoWidth: 640, videoHeight: 360, playbackRate: 1, volume: 1, muted: false, quality: 'auto', qualities: [], error: null };
const by = (list, testId) => list.find(node => node.testId === testId);

function setup(draw) {
  reset();
  globalThis.__lingxiaVideoCommand = () => '';
  const turns = [];
  globalThis.__lingxiaVideoOrientation = orientation => { turns.push(orientation); return ''; };
  const changes = [];
  let hero, read;
  const page = () => {
    hero = useVideo();
    read = hero.fullscreen;
    return h('view', {},
      h('video', { player: hero, src: 'a.mp4', poster: 'a.jpg', onFullscreenChange: ({ fullscreen }) => changes.push(fullscreen) }),
      h('button', { 'data-testid': 'enter', onClick: () => hero.requestFullscreen() }),
      draw && read && draw(hero));
  };
  const nodes = () => decode(describe(page, {}));
  const report = next => {
    const video = nodes().find(node => node.tag === 'video');
    assert.equal(dispatch(video.props.onVideoEvent, JSON.stringify({ status: { ...status, ...next }, events: [] })), true);
  };
  const done = () => { delete globalThis.__lingxiaVideoCommand; delete globalThis.__lingxiaVideoOrientation; };
  return { nodes, report, turns, changes, read: () => read, hero: () => hero, done };
}

test('a page that draws no full screen view gets the bare picture on black, which back leaves', () => {
  const { nodes, report, turns, changes, read, done } = setup();
  report({ videoWidth: 0, videoHeight: 0 });
  assert.equal(by(nodes(), 'lx-fullscreen-video'), undefined);
  dispatch(by(nodes(), 'enter').props.onClick);
  const list = nodes();
  assert.equal(read(), true);
  assert.ok(by(list, 'lx-fullscreen-video'));
  // The same player again, with no controls of the runtime's own.
  const [own, bare] = list.filter(node => node.tag === 'video').map(node => node.props.videoPlayer);
  assert.match(own, /^name:lx-/); assert.equal(bare, own, 'the bare view shows the same player');
  assert.equal(list.filter(node => node.tag === 'button').length, 2, 'the page button and the dialog backdrop only');
  assert.deepEqual(turns, ['free'], 'a picture of no known shape leaves the window free');
  assert.equal(escapeOverlay(), true);
  assert.equal(by(nodes(), 'lx-fullscreen-video'), undefined);
  assert.equal(read(), false);
  assert.deepEqual(changes, [true, false]);
  assert.deepEqual(turns, ['free', '']);
  done();
});

test('the window turns to the full screen picture: tall turns portrait, wide landscape, square stays free but full screen', () => {
  const { nodes, report, turns, done } = setup();
  report({ videoWidth: 0, videoHeight: 0 });
  dispatch(by(nodes(), 'enter').props.onClick);
  report({ videoWidth: 360, videoHeight: 640 });
  report({ videoWidth: 640, videoHeight: 360 });
  report({ videoWidth: 500, videoHeight: 500 });
  assert.equal(escapeOverlay(), true);
  nodes();
  assert.deepEqual(turns, ['free', 'portrait', 'landscape', 'free', '']);
  done();
});

test('a page that draws its own full screen dialog with the player gets no second one', () => {
  const draw = hero => h('dialog', { open: true, closedBy: 'closerequest', onOpenChange: () => hero.exitFullscreen(), 'data-testid': 'mine', 'aria-label': 'Hero' },
    h('video', { player: hero }),
    h('button', { 'data-testid': 'leave', onClick: () => hero.exitFullscreen() }));
  const { nodes, read, changes, done } = setup(draw);
  dispatch(by(nodes(), 'enter').props.onClick);
  let list = nodes();
  assert.equal(read(), true);
  assert.ok(by(list, 'mine'));
  assert.equal(by(list, 'lx-fullscreen-video'), undefined);
  assert.equal(list.filter(node => node.tag === 'video').length, 2);
  dispatch(by(list, 'leave').props.onClick);
  list = nodes();
  assert.equal(read(), false);
  assert.equal(by(list, 'mine'), undefined);
  assert.deepEqual(changes, [true, false]);
  done();
});

test('a dialog that shows another player does not stand in for this one', () => {
  const draw = () => h('dialog', { open: true, 'data-testid': 'other', 'aria-label': 'Side' }, h('video', { player: useVideo(), src: 'b.mp4' }));
  const { nodes, done } = setup(draw);
  dispatch(by(nodes(), 'enter').props.onClick);
  const list = nodes();
  assert.ok(by(list, 'other'));
  assert.ok(by(list, 'lx-fullscreen-video'));
  done();
});

test('a list row that draws the full screen dialog gets no second one', () => {
  reset();
  globalThis.__lingxiaVideoCommand = () => '';
  globalThis.__lingxiaVideoOrientation = () => '';
  const Row = () => {
    const clip = useVideo();
    return h('view', {},
      h('video', { player: clip, src: 'a.mp4' }),
      h('button', { 'data-testid': 'enter', onClick: () => clip.requestFullscreen() }),
      clip.fullscreen && h('dialog', { open: true, closedBy: 'closerequest', onOpenChange: () => clip.exitFullscreen(), 'aria-label': 'Clip', 'data-testid': 'row-full' },
        h('video', { player: clip })));
  };
  const page = () => h(List, { items: [{ id: 'a' }], getKey: item => item.id, renderItem: () => h(Row, {}) });
  const nodes = () => decode(describe(page, {}));
  dispatch(by(nodes(), 'enter').props.onClick);
  const list = nodes();
  assert.ok(by(list, 'row-full'));
  assert.equal(by(list, 'lx-fullscreen-video'), undefined);
  assert.equal(list.filter(node => node.tag === 'video').length, 2);
  delete globalThis.__lingxiaVideoCommand;
  delete globalThis.__lingxiaVideoOrientation;
});

test('child reading player.fullscreen updates on enter, exit, and switching players', () => {
  reset();
  globalThis.__lingxiaVideoCommand = () => '';
  globalThis.__lingxiaVideoOrientation = () => '';
  let first, second;
  function FsBadge({ id, player }) {
    return h('text', { 'data-testid': id }, String(player.fullscreen));
  }
  const page = () => {
    first = useVideo();
    second = useVideo();
    return h('view', {},
      h(FsBadge, { id: 'fs-a', player: first }),
      h(FsBadge, { id: 'fs-b', player: second }),
      h('video', { player: first, src: 'a.mp4' }),
      h('video', { player: second, src: 'b.mp4' }),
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

  delete globalThis.__lingxiaVideoCommand;
  delete globalThis.__lingxiaVideoOrientation;
});

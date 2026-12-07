import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderExample } from '../testing/harness.mjs';
// Wire props arrive decoded, built in the page's realm; this copies them into the test's.
const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));

const shown = (screen, id) => screen.queryAll(node => node.testId === id).length;
const dialogs = screen => screen.queryAll(node => node.tag === 'dialog');

test('FromGrid: closed renders nothing; a thumbnail opens it at its picture, named and counted', async () => {
  const screen = await renderExample('Lightbox/Lightbox', 'FromGrid');
  assert.equal(shown(screen, 'viewer'), 0);
  screen.press(screen.getByTestId('open-2'));
  const viewer = screen.getByTestId('viewer');
  assert.deepEqual([viewer.props.ariaLabel, viewer.props.widthPercent, viewer.props.heightPercent, viewer.props.background], ['Photos of the house', 100, 100, 'media-canvas']);
  screen.getByText('3 of 4');
  screen.getByText('Dusk over the ridge');
  const pictures = screen.queryAll(node => node.tag === 'image' && node.props.imageFit === 'contain');
  assert.equal(pictures.length, 4, 'every picture is shown whole');
});

test('FromGrid: a dot moves to its picture and its caption; the close button closes', async () => {
  const screen = await renderExample('Lightbox/Lightbox', 'FromGrid');
  screen.press(screen.getByTestId('open-0'));
  screen.press(screen.getByTestId('viewer-dots-1'));
  screen.getByText('2 of 4');
  screen.getByText('Fields behind the house');
  const close = screen.getByTestId('viewer-close');
  assert.deepEqual([close.props.ariaLabel, close.props.width], ['Close', 44]);
  screen.press(close);
  assert.equal(shown(screen, 'viewer'), 0);
});

test('Single: one picture has no count and no dots', async () => {
  const screen = await renderExample('Lightbox/Lightbox', 'Single');
  screen.press(screen.getByTestId('one-open'));
  assert.equal(screen.queryAll(node => node.props.role === 'tablist').length, 0);
});

test('FromGrid: opens at the thumbnail pressed through `index`, and the scroll snaps there', async () => {
  const screen = await renderExample('Lightbox/Lightbox', 'FromGrid');
  screen.press(screen.getByTestId('open-2'));
  const scroller = screen.queryAll(node => node.tag === 'scroll')[0];
  assert.equal(scroller.props.snapIndex, 2);
  assert.equal(scroller.props.bind, undefined);
});

const box = { width: 300, height: 400 };
const stage = screen => screen.getByTestId('viewer-stage');
const picture = screen => stage(screen).children[0];
const transform = screen => wire(picture(screen).props.transform ?? '{}');

test('FromGrid: the button zooms the picture in view to 2x in place; paging and the dots wait until it is whole', async () => {
  const screen = await renderExample('Lightbox/Lightbox', 'FromGrid');
  screen.press(screen.getByTestId('open-1'));
  assert.equal(stage(screen).props.ariaLabel, 'Fields behind the house');
  assert.equal(stage(screen).props.pointerAxis, 'y', 'whole, horizontal drags stay with the pager');
  screen.press(screen.getByTestId('viewer-zoom'));
  assert.deepEqual(transform(screen).scale, [2, 2]);
  assert.equal(stage(screen).props.pointerAxis, undefined, 'zoomed, the picture keeps both axes from the pager');
  assert.equal(screen.queryAll(node => node.testId === 'viewer-dots').length, 0, 'no dots');
  assert.equal(screen.getByTestId('viewer-zoom').props.ariaLabel, 'Zoom out');
  screen.getByText('2 of 4');
  screen.press(screen.getByTestId('viewer-zoom'));
  assert.deepEqual(transform(screen).scale ?? [1, 1], [1, 1]);
  assert.equal(screen.getByTestId('viewer-zoom').props.ariaLabel, 'Zoom in');
  assert.equal(screen.queryAll(node => node.tag === 'scroll')[0].props.snapIndex, 1, 'still on the same picture');
});

test('FromGrid: a pinch zooms about the fingers up to 4x, and a drag moves it no further than its edges', async () => {
  const screen = await renderExample('Lightbox/Lightbox', 'FromGrid');
  screen.press(screen.getByTestId('open-0'));
  screen.pinch(stage(screen), { phase: 'start', x: 150, y: 200, ...box });
  screen.pinch(stage(screen), { phase: 'move', x: 150, y: 200, scale: 6, ...box });
  screen.pinch(stage(screen), { phase: 'end', x: 150, y: 200, ...box });
  assert.deepEqual(transform(screen).scale, [4, 4]);
  screen.pointer(stage(screen), { phase: 'down', x: 150, y: 200, ...box });
  screen.pointer(stage(screen), { phase: 'move', x: 110, y: 230, ...box });
  assert.deepEqual(transform(screen).translate, [-40, 30]);
  screen.pointer(stage(screen), { phase: 'move', x: -2000, y: 3000, ...box });
  screen.pointer(stage(screen), { phase: 'up', x: -2000, y: 3000, ...box });
  // At 4x the picture reaches one and a half boxes past each edge.
  assert.deepEqual(transform(screen).translate, [-450, 600]);
  assert.ok(picture(screen).props.transition, 'it springs back');
});

test('FromGrid: a double tap zooms at the point and back; closing and reopening shows it whole', async () => {
  const screen = await renderExample('Lightbox/Lightbox', 'FromGrid');
  screen.press(screen.getByTestId('open-0'));
  const tap = taps => {
    screen.pointer(stage(screen), { phase: 'down', x: 250, y: 200, ...box });
    screen.pointer(stage(screen), { phase: 'up', x: 250, y: 200, taps, ...box });
  };
  tap(1);
  tap(2);
  assert.deepEqual([transform(screen).scale, transform(screen).translate], [[2, 2], [-100, 0]]);
  screen.press(screen.getByTestId('viewer-close'));
  screen.press(screen.getByTestId('open-0'));
  assert.equal(screen.getByTestId('viewer-zoom').props.ariaLabel, 'Zoom in', 'it opens whole again');
  tap(1);
  tap(2);
  tap(1);
  tap(2);
  assert.equal(screen.getByTestId('viewer-zoom').props.ariaLabel, 'Zoom in');
});

test('FromGrid: a swipe down closes it while whole, the close button doing the same; zoomed, the drag pans', async () => {
  const screen = await renderExample('Lightbox/Lightbox', 'FromGrid');
  screen.press(screen.getByTestId('open-2'));
  screen.press(screen.getByTestId('viewer-zoom'));
  screen.pointer(stage(screen), { phase: 'down', x: 150, y: 100, ...box });
  screen.pointer(stage(screen), { phase: 'move', x: 150, y: 200, ...box });
  screen.pointer(stage(screen), { phase: 'up', x: 150, y: 200, velocityX: 0, velocityY: 0, ...box });
  assert.equal(shown(screen, 'viewer'), 1, 'zoomed, a drag down moves the picture');
  screen.press(screen.getByTestId('viewer-zoom'));
  screen.pointer(stage(screen), { phase: 'down', x: 150, y: 100, ...box });
  screen.pointer(stage(screen), { phase: 'up', x: 150, y: 160, velocityX: 0, velocityY: 900, ...box });
  assert.equal(shown(screen, 'viewer'), 0);
});

test('Single: without zoom, a swipe down still closes it and a swipe up does not', async () => {
  const screen = await renderExample('Lightbox/Lightbox', 'Single');
  screen.press(screen.getByTestId('one-open'));
  const one = () => screen.getByTestId('one-stage');
  assert.equal(one().props.onPinch, undefined);
  screen.pointer(one(), { phase: 'down', x: 150, y: 300, ...box });
  screen.pointer(one(), { phase: 'up', x: 150, y: 200, velocityX: 0, velocityY: -900, ...box });
  assert.equal(shown(screen, 'one'), 1, 'a swipe up');
  screen.pointer(one(), { phase: 'down', x: 150, y: 100, ...box });
  screen.pointer(one(), { phase: 'up', x: 150, y: 200, velocityX: 0, velocityY: 900, ...box });
  assert.equal(shown(screen, 'one'), 0);
});

test('FromGrid: when the page moves to another picture while zoomed, that picture shows whole', async () => {
  const screen = await renderExample('Lightbox/Lightbox', 'FromGrid');
  screen.press(screen.getByTestId('open-0'));
  screen.press(screen.getByTestId('viewer-zoom'));
  // The app (or an assistive scroll) moves the pager on.
  screen.snap(screen.queryAll(node => node.tag === 'scroll')[0], 1);
  assert.equal(stage(screen).props.ariaLabel, 'Fields behind the house');
  assert.deepEqual(transform(screen).scale ?? [1, 1], [1, 1]);
  assert.equal(screen.getByTestId('viewer-zoom').props.ariaLabel, 'Zoom in');
  assert.equal(stage(screen).props.pointerAxis, 'y');
});

test('WithVideo: a video item plays in its controls, has no zoom, and pauses when a dot moves on or the lightbox closes', async () => {
  const screen = await renderExample('Lightbox/Lightbox', 'WithVideo');
  const sent = [];
  screen.host.__lingxiaVideoCommand = (player, op) => { sent.push([player, op]); return ''; };
  screen.press(screen.getByTestId('trip-open'));
  assert.equal(screen.queryAll(node => node.tag === 'video').length, 0, 'a video page shows its poster until it is in view');
  assert.ok(screen.getByTestId('trip-zoom'), 'a picture can be enlarged');
  screen.press(screen.getByTestId('trip-dots-1'));
  screen.getByText('A walk on the shore');
  assert.equal(screen.queryAll(node => node.tag === 'video').length, 1);
  assert.equal(screen.queryAll(node => node.testId === 'trip-zoom').length, 0, 'a video cannot');
  assert.deepEqual(sent, [], 'nothing plays by itself');
  screen.press(screen.getByTestId('trip-dots-2'));
  assert.deepEqual(sent.map(([, op]) => op), ['pause']);
  screen.press(screen.getByTestId('trip-dots-1'));
  screen.press(screen.getByTestId('trip-close'));
  assert.deepEqual(sent.map(([, op]) => op), ['pause', 'pause']);
  assert.equal(new Set(sent.map(([player]) => player)).size, 1, 'the one video\'s player');
  assert.equal(dialogs(screen).length, 0);
});

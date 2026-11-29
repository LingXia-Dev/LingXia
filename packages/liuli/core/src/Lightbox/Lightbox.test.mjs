import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderExample } from '../testing/harness.mjs';
// Wire props arrive decoded since ABI 2, built in the page's realm; this copies them into the test's.
const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));

const dialogs = screen => screen.queryAll(node => node.tag === 'dialog');

test('FromGrid: closed renders nothing; a thumbnail opens it at its picture, named and counted', async () => {
  const screen = await renderExample('Lightbox/Lightbox', 'FromGrid');
  assert.equal(dialogs(screen).length, 0);
  screen.press(screen.getByTestId('open-2'));
  const viewer = screen.getByTestId('viewer');
  assert.deepEqual([viewer.props.accessibilityLabel, viewer.props.widthPercent, viewer.props.heightPercent, viewer.props.background], ['Photos of the house', 100, 100, 'media-canvas']);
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
  assert.deepEqual([close.props.accessibilityLabel, close.props.width], ['Close', 44]);
  screen.press(close);
  assert.equal(dialogs(screen).length, 0);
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

test('FromGrid: zoom enlarges the picture in view and sets paging aside until it is whole again', async () => {
  const screen = await renderExample('Lightbox/Lightbox', 'FromGrid');
  screen.press(screen.getByTestId('open-1'));
  const zoom = screen.getByTestId('viewer-zoom');
  assert.equal(zoom.props.accessibilityLabel, 'Zoom in');
  screen.press(zoom);
  const picture = screen.getByTestId('viewer-stage').children[0];
  assert.deepEqual([picture.props.imageAlt, wire(picture.props.transform).scale], ['Fields behind the house', [2, 2]]);
  assert.equal(screen.queryAll(node => node.tag === 'scroll').length, 0, 'no swiping to the next picture');
  assert.equal(screen.queryAll(node => node.testId === 'viewer-dots').length, 0, 'no dots');
  screen.getByText('2 of 4');
  screen.press(screen.getByTestId('viewer-zoom'));
  assert.equal(screen.getByTestId('viewer-zoom').props.accessibilityLabel, 'Zoom in');
  assert.equal(screen.queryAll(node => node.tag === 'scroll')[0].props.snapIndex, 1, 'back on the same picture');
});

test('FromGrid: a drag moves the enlarged picture, never past the edge of its box', async () => {
  const screen = await renderExample('Lightbox/Lightbox', 'FromGrid');
  screen.press(screen.getByTestId('open-0'));
  screen.press(screen.getByTestId('viewer-zoom'));
  const stage = () => screen.getByTestId('viewer-stage');
  const box = { width: 300, height: 400 };
  screen.pointer(stage(), { phase: 'down', x: 150, y: 200, ...box });
  screen.pointer(stage(), { phase: 'move', x: 110, y: 230, ...box });
  assert.deepEqual(wire(stage().children[0].props.transform).translate, [-40, 30]);
  screen.pointer(stage(), { phase: 'move', x: -400, y: 900, ...box });
  assert.deepEqual(wire(stage().children[0].props.transform).translate, [-150, 200], 'half the box each way');
  screen.pointer(stage(), { phase: 'up', x: -400, y: 900, ...box });
  screen.press(screen.getByTestId('viewer-close'));
  screen.press(screen.getByTestId('open-0'));
  assert.equal(screen.getByTestId('viewer-zoom').props.accessibilityLabel, 'Zoom in', 'it opens whole again');
});

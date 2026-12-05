import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderExample } from '../testing/harness.mjs';

const play = (screen, prefix) => screen.getByTestId(`${prefix}-play`);

test('Overlay: a large play before the first play, every control named, the bar in the tree', async () => {
  const screen = await renderExample('VideoControls/VideoControls', 'Overlay');
  assert.ok(screen.getByTestId('overlay-controls-start'));
  assert.equal(play(screen, 'overlay-controls').props.ariaLabel, 'Play');
  assert.equal(screen.getByTestId('overlay-controls-mute').props.ariaLabel, 'Mute');
  assert.equal(screen.getByTestId('overlay-controls-fullscreen').props.ariaLabel, 'Full screen');
  assert.equal(screen.getByTestId('overlay-controls-settings').props.ariaLabel, 'Playback settings');
});

test('Overlay: the scrubber reads its time, runs left to right, and its touch box ends where the buttons start', async () => {
  const screen = await renderExample('VideoControls/VideoControls', 'Overlay');
  const scrub = screen.getByTestId('overlay-controls-scrub');
  assert.equal(scrub.tag, 'slider');
  assert.equal(scrub.props.ariaLabel, 'Seek');
  assert.equal(scrub.props.ariaValueText, '0:00 / --:--');
  assert.equal(scrub.props.direction, 'ltr');
  const bar = screen.getByTestId('overlay-controls-bar');
  assert.equal(scrub.props.insetTop + scrub.props.height, bar.props.paddingTop);
  assert.ok(scrub.props.height >= 44);
  // Before metadata it is disabled; keyboard focus still shows the thumb.
  assert.equal(scrub.props.enabled, 0);
  assert.ok(scrub.props.stateStyles?.focusVisible.thumbStyle);
});

test('Bar: a row with the time beside the slider', async () => {
  const screen = await renderExample('VideoControls/VideoControls', 'Bar');
  assert.equal(screen.getByTestId('bar-controls-time').props.text ?? null, null);
  assert.equal(screen.getByTestId('bar-controls-scrub').props.ariaLabel, 'Seek');
  assert.equal(play(screen, 'bar-controls').props.ariaLabel, 'Play');
  assert.equal(screen.getByTestId('bar-controls-settings').props.ariaLabel, 'Playback settings');
});

test('Bar: the slider under the picture keeps Slider\'s md look, the buffered part aside', async () => {
  const { sliderRecipe } = await import('../Slider/Slider.recipe.ts');
  const { videoControlsRecipe } = await import('./VideoControls.recipe.ts');
  // Part and state classes: thumb, range, track, pressed, hovered, focused, disabled.
  const look = classes => new Set(classes.split(' ').filter(c => /^(thumb|range|track|active|hover|focus-visible|disabled):/.test(c)));
  const slider = look(`${sliderRecipe.control.base} ${sliderRecipe.control.size.md}`);
  assert.deepEqual([...look(videoControlsRecipe.barRow.slider)].sort(), [...slider].sort());
});


const status = { readyState: 'ready', currentTime: 1, duration: 10, paused: true, ended: false, buffering: false, seeking: false,
  buffered: 2, videoWidth: 1280, videoHeight: 720, playbackRate: 1, volume: 1, muted: false, quality: 'auto', qualities: [], error: null };
const report = (screen, next) => screen.video(screen.queryAll(node => node.tag === 'video')[0], { ...status, ...next });
const shown = screen => screen.getByTestId('overlay-controls-scrub').props.ariaValueText;

test('Overlay scrubber: a finger still down keeps the dragged place after a paused seek lands, and lets go on release', async () => {
  const screen = await renderExample('VideoControls/VideoControls', 'Overlay');
  report(screen, {});
  // The slider's press (the wire's onSliderPress); the host ends it with its release call.
  screen.fire(screen.getByTestId('overlay-controls-scrub'), 'onSliderPress');
  screen.slide(screen.getByTestId('overlay-controls-scrub'), 5);
  report(screen, { currentTime: 5, seeking: true });
  report(screen, { currentTime: 5 });
  // The player wanders while the finger rests: the thumb stays where it was put.
  report(screen, { currentTime: 4 });
  assert.equal(shown(screen), '0:05 / 0:10');
  assert.equal(screen.host.__lingxiaReleasePress(), true);
  screen.rerender({});
  assert.equal(shown(screen), '0:04 / 0:10');
});

test('Overlay scrubber: without the press signal the landed seek alone ends the hold', async () => {
  const screen = await renderExample('VideoControls/VideoControls', 'Overlay');
  report(screen, {});
  screen.slide(screen.getByTestId('overlay-controls-scrub'), 5);
  assert.equal(shown(screen), '0:05 / 0:10', 'held until the player reaches it');
  report(screen, { currentTime: 5, seeking: true });
  report(screen, { currentTime: 5 });
  report(screen, { currentTime: 4 });
  assert.equal(shown(screen), '0:04 / 0:10');
});

// Plays from the bar: the host answers each command at once, as a device player does.
const tapPlay = screen => {
  screen.host.__lingxiaVideoCommand ??= (_, op) => { (screen.ops ??= []).push(op); return ''; };
  screen.press(play(screen, 'overlay-controls'));
};
const ring = screen => { try { return screen.getByTestId('overlay-controls-loading') ? 1 : 0; } catch { return 0; } };

test('Overlay ring: a tap on play shows the ring and Pause at once, and the first playing status takes it down', async () => {
  const screen = await renderExample('VideoControls/VideoControls', 'Overlay');
  report(screen, {});
  tapPlay(screen);
  assert.equal(ring(screen), 1, 'the ring from the tap, before any status');
  assert.equal(play(screen, 'overlay-controls').props.ariaLabel, 'Pause');
  report(screen, { paused: false });
  assert.equal(ring(screen), 0);
  assert.equal(play(screen, 'overlay-controls').props.ariaLabel, 'Pause');
});

test('Overlay ring: a host pause, an error or a second tap leaves no ring behind; a paused seek keeps it', async () => {
  const screen = await renderExample('VideoControls/VideoControls', 'Overlay');
  report(screen, {});
  // The player starts, then the host pauses it (another app took the sound).
  tapPlay(screen);
  report(screen, { paused: false, currentTime: 1.2 });
  report(screen, { paused: true, currentTime: 1.2 });
  assert.equal(ring(screen), 0, 'paused by the host after playing');
  assert.equal(play(screen, 'overlay-controls').props.ariaLabel, 'Play');
  // A resume seek lands before the first frame: the clock jumps while paused, and the play still waits.
  tapPlay(screen);
  report(screen, { paused: true, currentTime: 1.5, seeking: true });
  report(screen, { paused: true, currentTime: 1.5 });
  assert.equal(ring(screen), 1, 'a paused seek is not the answer');
  // The open fails while the play waits.
  report(screen, { paused: true, currentTime: 1.5, error: { code: 'VIDEO_NETWORK', message: 'VIDEO_NETWORK: no picture 15 s after play', recoverable: true } });
  assert.equal(ring(screen), 0, 'an error replaces the ring');
  assert.ok(screen.getByTestId('overlay-controls-error'));
  // A second tap while the play is unanswered takes it back.
  report(screen, { paused: true, currentTime: 1.5 });
  tapPlay(screen);
  assert.equal(ring(screen), 1);
  report(screen, { paused: true, currentTime: 12, readyState: 'metadata' });
  assert.equal(ring(screen), 1, 'a startAt jump before the first frame keeps the ring');
  tapPlay(screen);
  assert.equal(ring(screen), 0);
  assert.equal(play(screen, 'overlay-controls').props.ariaLabel, 'Play');
  assert.deepEqual(screen.ops.slice(-2), ['play', 'pause']);
});

const box = { width: 300, height: 168 };
// A finger on the picture: down, then up as a tap (with its click, as a device sends both) or after a hold.
const touch = (screen, x, { taps = 1, hold = false } = {}) => {
  const surface = () => screen.getByTestId('overlay-controls-surface');
  screen.pointer(surface(), { phase: 'down', x, y: 80, ...box });
  if (hold) screen.pointer(surface(), { phase: 'hold', x, y: 80, ...box });
  screen.pointer(surface(), { phase: 'up', x, y: 80, ...(hold ? {} : { taps }), ...box });
  if (!hold) screen.press(surface());
};
const playing = async (env = {}) => {
  const screen = await renderExample('VideoControls/VideoControls', 'Overlay', { env });
  report(screen, {});
  tapPlay(screen);
  report(screen, { paused: false, currentTime: 5 });
  return screen;
};

test('Overlay on touch: a tap keeps the bar up for three seconds of play, a tap on the picture hides it, and a pause keeps it', async () => {
  const screen = await renderExample('VideoControls/VideoControls', 'Overlay');
  const opacity = () => screen.getByTestId('overlay-controls-chrome').props.opacity;
  report(screen, {});
  tapPlay(screen);
  report(screen, { paused: false, currentTime: 1.2 });
  assert.equal(opacity(), 1);
  screen.advance(2999);
  assert.equal(opacity(), 1);
  screen.advance(1);
  assert.equal(opacity(), 0, 'hidden three seconds after the last use');
  touch(screen, 150);
  screen.advance(300);
  assert.equal(opacity(), 1, 'a tap on the picture brings it back, once no second tap came');
  touch(screen, 150);
  screen.advance(300);
  assert.equal(opacity(), 0, 'and a second one hides it');
  report(screen, { paused: true, currentTime: 2 });
  screen.advance(10_000);
  assert.equal(opacity(), 1, 'a paused player keeps it up');
});

test('Bar at large text: the scrubber on its own row, the controls under it, every icon and target grown', async () => {
  const screen = await renderExample('VideoControls/VideoControls', 'Bar', { env: { textScale: 2 } });
  const scrub = screen.getByTestId('bar-controls-scrub');
  const settings = screen.getByTestId('bar-controls-settings');
  const rowOf = node => screen.queryAll(row => (row.children ?? []).includes(node))[0];
  assert.notEqual(rowOf(scrub), rowOf(settings), 'the scrubber is not in the controls row');
  assert.equal(rowOf(screen.getByTestId('bar-controls-time')), rowOf(settings));
  // 20 pt glyphs grow to 30, their 44 pt targets by as much.
  assert.deepEqual([settings.props.width, settings.props.height, settings.children[0].props.width], [54, 54, 30]);
});

test('Overlay on touch: a double tap skips 10 s back on the left half and on on the right, never a tap', async () => {
  const screen = await playing();
  const opacity = () => screen.getByTestId('overlay-controls-chrome').props.opacity;
  screen.advance(3000);
  touch(screen, 40);
  touch(screen, 40, { taps: 2 });
  assert.equal(shown(screen), '0:00 / 0:10', 'from 0:05, back to the start');
  assert.equal(opacity(), 1, 'the bar shows where it landed');
  report(screen, { paused: false, currentTime: 6 });
  touch(screen, 260);
  touch(screen, 260, { taps: 2 });
  screen.advance(300);
  assert.equal(shown(screen), '0:10 / 0:10', 'from 0:06, on to the end');
  assert.equal(opacity(), 1, 'the double tap toggled nothing');
});

test('Overlay on touch: a hold plays at 2x with a badge, and the release brings back the rate it had', async () => {
  const screen = await playing();
  report(screen, { paused: false, currentTime: 5, playbackRate: 1.25 });
  screen.host.__lingxiaVideoCommand = (_, op, number) => { screen.ops.push(op === 'rate' ? `rate ${number}` : op); return ''; };
  const surface = () => screen.getByTestId('overlay-controls-surface');
  assert.equal(surface().props.pointerHold, 1);
  assert.equal(surface().props.pointerAxis, 'none', 'a scroll around the player still scrolls');
  screen.pointer(surface(), { phase: 'down', x: 150, y: 80, ...box });
  screen.pointer(surface(), { phase: 'hold', x: 150, y: 80, ...box });
  screen.getByText('2×');
  screen.pointer(surface(), { phase: 'cancel', x: 150, y: 80, ...box });
  assert.equal(screen.queryAll(node => node.testId === 'overlay-controls-boost').length, 0);
  assert.deepEqual(screen.ops.slice(-2), ['rate 2', 'rate 1.25']);
  // Paused, a hold changes nothing.
  report(screen, { paused: true, currentTime: 5 });
  touch(screen, 150, { hold: true });
  assert.equal(screen.queryAll(node => node.testId === 'overlay-controls-boost').length, 0);
  assert.deepEqual(screen.ops.slice(-1), ['rate 1.25']);
});

test('Overlay on touch: the picture is a keyboard\'s Show controls button, and a lone click toggles at once', async () => {
  const screen = await playing();
  const surface = () => screen.getByTestId('overlay-controls-surface');
  screen.advance(3000);
  assert.deepEqual([surface().props.ariaHidden, surface().props.ariaLabel], [undefined, 'Show controls']);
  screen.press(surface());
  assert.equal(screen.getByTestId('overlay-controls-chrome').props.opacity, 1);
  assert.equal(surface().props.ariaLabel, 'Hide controls');
});

test('Overlay with a mouse: the picture plays and pauses on a click, out of the reading order, with no gestures', async () => {
  const screen = await playing({ pointer: 'fine' });
  const surface = screen.getByTestId('overlay-controls-surface');
  assert.equal(surface.props.ariaHidden, 1);
  assert.equal(surface.props.onPointer, undefined);
  screen.press(surface);
  assert.deepEqual(screen.ops.slice(-1), ['pause']);
});

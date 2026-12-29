import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample, renderPage } from '../testing/harness.mjs';

test('Standard: the video is named, its controls follow it, and a large play waits for the first play', async () => {
  const screen = await renderExample('VideoPlayer/VideoPlayer', 'Standard');
  const video = screen.getByTestId('standard');
  assert.equal(video.tag, 'video');
  assert.equal(video.props.ariaLabel, 'Big Buck Bunny');
  assert.ok(screen.getByTestId('standard-controls-start'));
  assert.equal(screen.getByTestId('standard-controls-scrub').props.ariaLabel, 'Seek');
});

test('UnderThePicture: the controls sit in a row under the picture', async () => {
  const screen = await renderExample('VideoPlayer/VideoPlayer', 'UnderThePicture');
  assert.equal(screen.getByTestId('under').tag, 'video');
  assert.equal(screen.queryAll(node => node.props.testId === 'under-controls-start').length, 0);
  assert.equal(screen.getByTestId('under-controls-play').props.ariaLabel, 'Play');
});

test('UnderThePicture: the poster reaches the picture and the full-screen picture', async () => {
  const screen = await renderExample('VideoPlayer/VideoPlayer', 'UnderThePicture');
  const poster = screen.getByTestId('under').props.videoPoster;
  assert.match(poster, /\.jpg$/);
  screen.press(screen.getByTestId('under-controls-fullscreen'));
  const pictures = screen.queryAll(node => node.tag === 'video' && node.props.videoPoster === poster);
  assert.equal(pictures.length, 2);
});

test('Captions: the current cue shows over the picture and again full screen, from one track', async () => {
  const screen = await renderExample('VideoPlayer/VideoPlayer', 'Captions');
  const at = currentTime => screen.video(screen.queryAll(node => node.tag === 'video')[0], { ...status, currentTime });
  at(5);
  assert.equal(textOf(screen.getByTestId('captioned-captions')), 'Three rodents watch him.');
  screen.press(screen.getByTestId('captioned-controls-fullscreen'));
  screen.video(screen.queryAll(node => node.tag === 'video')[0], { ...status, currentTime: 1, fullscreen: true });
  assert.ok(screen.getByTestId('captioned-controls-fullscreen-view'));
  assert.equal(textOf(screen.getByTestId('captioned-full-captions')), 'A big rabbit wakes up.');
});

const play = (screen, prefix) => screen.getByTestId(`${prefix}-play`);

test('Standard: a large play before the first play, every control named, the bar in the tree', async () => {
  const screen = await renderExample('VideoPlayer/VideoPlayer', 'Standard');
  assert.ok(screen.getByTestId('standard-controls-start'));
  assert.equal(play(screen, 'standard-controls').props.ariaLabel, 'Play');
  assert.equal(screen.getByTestId('standard-controls-mute').props.ariaLabel, 'Mute');
  assert.equal(screen.getByTestId('standard-controls-fullscreen').props.ariaLabel, 'Full screen');
  assert.equal(screen.getByTestId('standard-controls-settings').props.ariaLabel, 'Playback settings');
});

test('Standard: the scrubber reads its time, runs left to right, and its touch box ends where the buttons start', async () => {
  const screen = await renderExample('VideoPlayer/VideoPlayer', 'Standard');
  const scrub = screen.getByTestId('standard-controls-scrub');
  assert.equal(scrub.tag, 'slider');
  assert.equal(scrub.props.ariaLabel, 'Seek');
  assert.equal(scrub.props.ariaValueText, '0:00 / --:--');
  assert.equal(scrub.props.direction, 'ltr');
  const bar = screen.getByTestId('standard-controls-bar');
  assert.equal(scrub.props.insetTop + scrub.props.height, bar.props.paddingTop);
  assert.ok(scrub.props.height >= 44);
  // Before metadata it is disabled; keyboard focus still shows the thumb.
  assert.equal(scrub.props.enabled, 0);
  assert.ok(scrub.props.stateStyles?.focusVisible.thumbStyle);
});

test('UnderThePicture: a row with the time beside the slider', async () => {
  const screen = await renderExample('VideoPlayer/VideoPlayer', 'UnderThePicture');
  assert.equal(screen.getByTestId('under-controls-time').props.text ?? null, null);
  assert.equal(screen.getByTestId('under-controls-scrub').props.ariaLabel, 'Seek');
  assert.equal(play(screen, 'under-controls').props.ariaLabel, 'Play');
  assert.equal(screen.getByTestId('under-controls-settings').props.ariaLabel, 'Playback settings');
});

test('UnderThePicture: the slider under the picture keeps Slider\'s md look, the buffered part aside', async () => {
  const { sliderRecipe } = await import('../Slider/Slider.recipe.ts');
  const { videoControlsRecipe } = await import('./controls.recipe.ts');
  // Part and state classes: thumb, range, track, pressed, hovered, focused, disabled.
  const look = classes => new Set(classes.split(' ').filter(c => /^(thumb|range|track|active|hover|focus-visible|disabled):/.test(c)));
  const slider = look(`${sliderRecipe.control.base} ${sliderRecipe.control.motion} ${sliderRecipe.control.size.md}`);
  assert.deepEqual([...look(videoControlsRecipe.barRow.slider)].sort(), [...slider].sort());
});


const status = { loadState: 'ready', currentTime: 1, duration: 10, live: false, canSeek: true, paused: true, ended: false, buffering: false, seeking: false,
  bufferedAhead: 2, videoWidth: 1280, videoHeight: 720, playbackRate: 1, volume: 1, muted: false, quality: 'auto', qualities: [], error: null };
const report = (screen, next) => screen.video(screen.queryAll(node => node.tag === 'video')[0], { ...status, ...next });
const shown = screen => screen.getByTestId('standard-controls-scrub').props.ariaValueText;

test('a first picture waits for live metadata and the final length brings back the scrubber', async () => {
  const screen = await renderExample('VideoPlayer/VideoPlayer', 'Standard');
  const unknown = { ...status, duration: null };
  report(screen, unknown);
  assert.equal(screen.getByTestId('standard-controls-scrub').props.enabled, 0);
  report(screen, { duration: null, live: true });
  assert.ok(screen.getByTestId('standard-controls-live'));
  assert.equal(screen.queryAll(node => node.props.testId === 'standard-controls-scrub').length, 0);
  screen.press(screen.getByTestId('standard-controls-fullscreen'));
  assert.ok(screen.getByTestId('standard-controls-full-live'));
  report(screen, {});
  assert.equal(shown(screen), '0:01 / 0:10');
});

test('controls shown again on a live player need no second metadata event', async () => {
  const screen = await renderPage(`
    import { useLocal, useVideo } from '@lingxia/view';
    import { VideoPlayer } from '@liulidesign/core/VideoPlayer';
    export function render() {
      const player = useVideo(), controls = useLocal(true), heard = useLocal(0);
      return <page>
        <button data-testid="toggle" onClick={() => controls.set(!controls.value)}>Toggle</button>
        <text data-testid="heard">{String(heard.value)}</text>
        {controls.value
          ? <VideoPlayer player={player} label="Stream" src="stream.m3u8" data-testid="clip"
              onLoadedMetadata={() => heard.set(n => n + 1)} />
          : <video player={player} src="stream.m3u8" data-testid="bare" />}
      </page>;
    }`);
  screen.video(screen.getByTestId('clip'), { ...status, duration: null, live: true },
    [{ type: 'loadedmetadata', live: true, duration: null }]);
  assert.ok(screen.getByTestId('clip-controls-live'));
  screen.press(screen.getByTestId('toggle'));
  assert.ok(screen.getByTestId('bare'));
  screen.press(screen.getByTestId('toggle'));
  assert.ok(screen.getByTestId('clip-controls-live'));
  assert.equal(textOf(screen.getByTestId('heard')), '1');
});

test('Standard scrubber: a finger still down keeps the dragged place after a paused seek lands, and lets go on release', async () => {
  const screen = await renderExample('VideoPlayer/VideoPlayer', 'Standard');
  screen.host.__lingxiaVideoCommand = () => '';
  report(screen, {});
  // The slider's press (the wire's onSliderPress); the host ends it with its release call.
  screen.fire(screen.getByTestId('standard-controls-scrub'), 'onSliderPress');
  screen.slide(screen.getByTestId('standard-controls-scrub'), 5);
  report(screen, { currentTime: 5, seeking: true });
  report(screen, { currentTime: 5 });
  // The player wanders while the finger rests: the thumb stays where it was put.
  report(screen, { currentTime: 4 });
  assert.equal(shown(screen), '0:05 / 0:10');
  assert.equal(screen.host.__lingxiaReleasePress(), true);
  screen.rerender({});
  assert.equal(shown(screen), '0:04 / 0:10');
});

test('Standard scrubber: let go before the seek lands, the thumb stays where it goes and follows the player from there', async () => {
  const screen = await renderExample('VideoPlayer/VideoPlayer', 'Standard');
  screen.host.__lingxiaVideoCommand = () => '';
  report(screen, {});
  screen.slide(screen.getByTestId('standard-controls-scrub'), 5);
  assert.equal(shown(screen), '0:05 / 0:10');
  report(screen, { currentTime: 5, seeking: true });
  assert.equal(shown(screen), '0:05 / 0:10');
  // It landed on a picture before the place asked for.
  report(screen, { currentTime: 3 });
  assert.equal(shown(screen), '0:03 / 0:10');
});

// Plays from the bar: the host answers each command at once, as a device player does.
const tapPlay = screen => {
  screen.host.__lingxiaVideoCommand ??= (_, op) => { (screen.ops ??= []).push(op); return ''; };
  screen.press(play(screen, 'standard-controls'));
};
const ring = screen => { try { return screen.getByTestId('standard-controls-loading') ? 1 : 0; } catch { return 0; } };

test('Standard ring: a tap on play shows the ring and Pause at once, and the first playing status takes it down', async () => {
  const screen = await renderExample('VideoPlayer/VideoPlayer', 'Standard');
  report(screen, {});
  tapPlay(screen);
  assert.equal(ring(screen), 1, 'the ring from the tap, before any status');
  assert.equal(play(screen, 'standard-controls').props.ariaLabel, 'Pause');
  report(screen, { paused: false });
  assert.equal(ring(screen), 0);
  assert.equal(play(screen, 'standard-controls').props.ariaLabel, 'Pause');
});

test('Standard ring: a host pause, an error or a second tap leaves no ring behind; a paused seek keeps it', async () => {
  const screen = await renderExample('VideoPlayer/VideoPlayer', 'Standard');
  report(screen, {});
  // The player starts, then the host pauses it (another app took the sound).
  tapPlay(screen);
  report(screen, { paused: false, currentTime: 1.2 });
  report(screen, { paused: true, currentTime: 1.2 });
  assert.equal(ring(screen), 0, 'paused by the host after playing');
  assert.equal(play(screen, 'standard-controls').props.ariaLabel, 'Play');
  // A resume seek lands before the first frame: the clock jumps while paused, and the play still waits.
  tapPlay(screen);
  report(screen, { paused: true, currentTime: 1.5, seeking: true });
  report(screen, { paused: true, currentTime: 1.5 });
  assert.equal(ring(screen), 1, 'a paused seek is not the answer');
  // The open fails while the play waits.
  report(screen, { paused: true, currentTime: 1.5, error: { code: 'VIDEO_NETWORK', message: 'VIDEO_NETWORK: no picture 15 s after play', recoverable: true } });
  assert.equal(ring(screen), 0, 'an error replaces the ring');
  assert.ok(screen.getByTestId('standard-controls-failure'));
  // A second tap while the play is unanswered takes it back.
  report(screen, { paused: true, currentTime: 1.5 });
  tapPlay(screen);
  assert.equal(ring(screen), 1);
  report(screen, { paused: true, currentTime: 12, loadState: 'metadata' });
  assert.equal(ring(screen), 1, 'a startAt jump before the first frame keeps the ring');
  tapPlay(screen);
  assert.equal(ring(screen), 0);
  assert.equal(play(screen, 'standard-controls').props.ariaLabel, 'Play');
  assert.deepEqual(screen.ops.slice(-2), ['play', 'pause']);
});

test('UnderThePicture: a failed load offers Retry, a styled button that reloads and plays, as the overlay\'s does', async () => {
  const screen = await renderExample('VideoPlayer/VideoPlayer', 'UnderThePicture');
  screen.host.__lingxiaVideoCommand = (_, op) => { (screen.ops ??= []).push(op); return ''; };
  report(screen, { error: { code: 'VIDEO_NETWORK', message: 'VIDEO_NETWORK: no picture 15 s after play', recoverable: true } });
  const retry = screen.getByTestId('under-controls-retry');
  assert.equal(retry.props.borderRadius !== undefined || retry.props.background !== undefined, true, 'drawn as a button, not bare text');
  assert.equal(retry.props.minHeight ?? retry.props.height, 44);
  await screen.press(retry);
  await new Promise(resolve => setTimeout(resolve, 0));
  assert.deepEqual(screen.ops, ['retry', 'play']);
});

const box = { width: 300, height: 168 };
// A finger on the picture: down, then up as a tap (with its click, as a device sends both) or after a hold.
const touch = (screen, x, { taps = 1, hold = false } = {}) => {
  const surface = () => screen.getByTestId('standard-controls-surface');
  screen.pointer(surface(), { phase: 'down', x, y: 80, ...box });
  if (hold) screen.pointer(surface(), { phase: 'hold', x, y: 80, ...box });
  screen.pointer(surface(), { phase: 'up', x, y: 80, ...(hold ? {} : { taps }), ...box });
  if (!hold) screen.press(surface());
};
const playing = async (env = {}) => {
  const screen = await renderExample('VideoPlayer/VideoPlayer', 'Standard', { env });
  report(screen, {});
  tapPlay(screen);
  report(screen, { paused: false, currentTime: 5 });
  return screen;
};

test('Standard on touch: a tap keeps the bar up for three seconds of play, a tap on the picture hides it, and a pause keeps it', async () => {
  const screen = await renderExample('VideoPlayer/VideoPlayer', 'Standard');
  const opacity = () => screen.getByTestId('standard-controls-chrome').props.opacity;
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

test('a file can refuse seeks and a live picture can skip back without a scrubber', async () => {
  const screen = await playing();
  const commands = [];
  screen.host.__lingxiaVideoCommand = (_, op, value) => { commands.push([op, value]); return ''; };
  const back = () => { touch(screen, 40); touch(screen, 40, { taps: 2 }); };
  report(screen, { paused: false, canSeek: false });
  assert.equal(screen.getByTestId('standard-controls-scrub').props.enabled, 0);
  back();
  const live = { paused: false, duration: null, currentTime: 45, live: true };
  report(screen, { ...live, canSeek: false });
  back();
  assert.deepEqual(commands, []);
  report(screen, { ...live, canSeek: true });
  assert.equal(screen.queryAll(node => node.props.testId === 'standard-controls-scrub').length, 0);
  back();
  assert.deepEqual(commands, [['seek', 35]]);
});

test('replay leaves the rewind to play', async () => {
  const screen = await renderExample('VideoPlayer/VideoPlayer', 'Standard');
  report(screen, { currentTime: 10, ended: true });
  tapPlay(screen);
  assert.deepEqual(screen.ops, ['play']);
});

test('Standard on touch: a double tap skips 10 s back on the left half and on on the right, never a tap', async () => {
  const screen = await playing();
  const opacity = () => screen.getByTestId('standard-controls-chrome').props.opacity;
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

test('Standard on touch: a hold plays at 2x with a badge, and the release brings back the rate it had', async () => {
  const screen = await playing();
  report(screen, { paused: false, currentTime: 5, playbackRate: 1.25 });
  screen.host.__lingxiaVideoCommand = (_, op, number) => { screen.ops.push(op === 'rate' ? `rate ${number}` : op); return ''; };
  const surface = () => screen.getByTestId('standard-controls-surface');
  assert.equal(surface().props.pointerHold, 1);
  assert.equal(surface().props.pointerAxis, 'none', 'a scroll around the player still scrolls');
  screen.pointer(surface(), { phase: 'down', x: 150, y: 80, ...box });
  screen.pointer(surface(), { phase: 'hold', x: 150, y: 80, ...box });
  screen.getByText('2×');
  screen.pointer(surface(), { phase: 'cancel', x: 150, y: 80, ...box });
  assert.equal(screen.queryAll(node => node.testId === 'standard-controls-boost').length, 0);
  assert.deepEqual(screen.ops.slice(-2), ['rate 2', 'rate 1.25']);
  // Paused, a hold changes nothing.
  report(screen, { paused: true, currentTime: 5 });
  touch(screen, 150, { hold: true });
  assert.equal(screen.queryAll(node => node.testId === 'standard-controls-boost').length, 0);
  assert.deepEqual(screen.ops.slice(-1), ['rate 1.25']);
});

test('Standard on touch: the picture is a keyboard\'s Show controls button; a touch\'s own click is left to its tap', async () => {
  const screen = await playing();
  const surface = () => screen.getByTestId('standard-controls-surface');
  screen.advance(3000);
  assert.deepEqual([surface().props.ariaHidden, surface().props.ariaLabel], [undefined, 'Show controls']);
  screen.press(surface(), { source: 'touch' });
  assert.equal(surface().props.ariaLabel, 'Show controls', 'the gesture answers a touch');
  screen.press(surface(), { source: 'keyboard' });
  assert.equal(screen.getByTestId('standard-controls-chrome').props.opacity, 1);
  assert.equal(surface().props.ariaLabel, 'Hide controls');
});

test('Standard with a mouse: the picture plays and pauses on a click, out of the reading order, with no gestures', async () => {
  const screen = await playing({ pointer: 'fine' });
  const surface = screen.getByTestId('standard-controls-surface');
  assert.equal(surface.props.ariaHidden, 1);
  assert.equal(surface.props.onPointer, undefined);
  screen.press(surface);
  assert.deepEqual(screen.ops.slice(-1), ['pause']);
});

test('UnderThePicture at large text: the scrubber on its own row, the controls under it, every icon and target grown', async () => {
  const screen = await renderExample('VideoPlayer/VideoPlayer', 'UnderThePicture', { env: { textScale: 2 } });
  const scrub = screen.getByTestId('under-controls-scrub');
  const settings = screen.getByTestId('under-controls-settings');
  const rowOf = node => screen.queryAll(row => (row.children ?? []).includes(node))[0];
  assert.notEqual(rowOf(scrub), rowOf(settings), 'the scrubber is not in the controls row');
  assert.equal(rowOf(screen.getByTestId('under-controls-time')), rowOf(settings));
  // 20 pt glyphs grow to 30, their 44 pt targets by as much.
  assert.deepEqual([settings.props.width, settings.props.height, settings.children[0].props.width], [54, 54, 30]);
});

test('a label prop names its control in the app\'s words and goes no further than the controls', async () => {
  const screen = await renderPage(`
    import { useVideo } from '@lingxia/view';
    import { VideoPlayer } from '@liulidesign/core/VideoPlayer';
    export function render() {
      const player = useVideo();
      return <page><VideoPlayer player={player} label="Clip" src="https://example.com/clip.mp4" variant="bar" seekLabel="Position" playLabel="Start" data-testid="clip" /></page>;
    }`);
  assert.equal(screen.getByTestId('clip-controls-play').props.ariaLabel, 'Start');
  assert.equal(screen.getByTestId('clip-controls-scrub').props.ariaLabel, 'Position');
  assert.equal(screen.getByTestId('clip').props.playLabel, undefined, 'the video does not get them');
});

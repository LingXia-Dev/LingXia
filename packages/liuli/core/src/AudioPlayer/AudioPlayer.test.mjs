import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample } from '../testing/harness.mjs';

test('Podcast: names the track, the chapter playing and the time left; play and pause call back', async () => {
  const screen = await renderExample('AudioPlayer/AudioPlayer', 'Podcast');
  const card = screen.getByTestId('podcast');
  for (const words of ['Designing for small screens', 'The Interface Hour · Episode 12', 'Thumbs and reach', '20:04', '-25:08']) assert.ok(textOf(card).includes(words), words);
  assert.equal(screen.getByTestId('podcast-scrub').props.ariaValueText ?? screen.getByTestId('podcast-scrub').props['aria-valuetext'], '20:04 / 45:12');
  const play = () => screen.getByTestId('podcast-play');
  assert.equal(play().props.ariaLabel, 'Play');
  screen.press(play());
  assert.equal(play().props.ariaLabel, 'Pause');
  screen.press(play());
  assert.equal(play().props.ariaLabel, 'Play');
});

test('Podcast: a chapter seeks to its start and becomes current; a track in the list plays from its start', async () => {
  const screen = await renderExample('AudioPlayer/AudioPlayer', 'Podcast');
  screen.press(screen.getByTestId('podcast-chapter-3'));
  assert.ok(textOf(screen.getByTestId('podcast')).includes('35:40'));
  assert.equal(screen.getByTestId('podcast-chapter-3').props.ariaCurrent, 'true');
  assert.notEqual(screen.getByTestId('podcast-chapter-1').props.ariaCurrent, 'true');
  screen.press(screen.getByTestId('podcast-track-2'));
  assert.ok(textOf(screen.getByTestId('podcast')).includes('Reading on the move'));
  assert.ok(textOf(screen.getByTestId('podcast')).includes('0:00'));
  assert.equal(screen.getByTestId('podcast-next').props.enabled, 0, 'the last track, with repeat off');
});

test('Podcast: speed steps through its rates and Repeat through off, all and one', async () => {
  const screen = await renderExample('AudioPlayer/AudioPlayer', 'Podcast');
  const rate = () => screen.getByTestId('podcast-rate');
  assert.ok(textOf(rate()).includes('1×'));
  screen.press(rate());
  screen.press(rate());
  assert.ok(textOf(rate()).includes('1.5×'));
  const repeat = () => screen.getByTestId('podcast-repeat');
  assert.deepEqual([repeat().props.ariaLabel], ['Repeat']);
  screen.press(repeat());
  assert.equal(repeat().props.ariaLabel, 'Repeat all');
  screen.press(repeat());
  assert.equal(repeat().props.ariaLabel, 'Repeat one');
  screen.press(repeat());
  assert.equal(repeat().props.ariaLabel, 'Repeat');
});

test('VoiceMessage: one line named by its label, with the time and no scrubber', async () => {
  const screen = await renderExample('AudioPlayer/AudioPlayer', 'VoiceMessage');
  const voice = screen.getByTestId('voice');
  assert.equal(voice.props.ariaLabel, 'Voice message from Alex');
  assert.ok(textOf(voice).includes('0:00 / 0:42'));
  assert.equal(screen.queryAll(node => node.tag === 'slider').length, 0);
});

test('Failed: says so, with Retry', async () => {
  const screen = await renderExample('AudioPlayer/AudioPlayer', 'Failed');
  assert.ok(textOf(screen.getByTestId('failed-failure')).includes('This audio cannot play right now'));
  assert.ok(screen.getByTestId('failed-retry'));
});

test('Playing: before anything loads, the player names itself and its scrubber waits for a duration', async () => {
  const screen = await renderExample('AudioPlayer/AudioPlayer', 'Playing');
  assert.ok(textOf(screen.getByTestId('playing')).includes('Three piano pieces'));
  assert.equal(screen.getByTestId('playing-scrub').props.enabled, 0);
});

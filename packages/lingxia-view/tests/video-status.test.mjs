import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, describe, dispatch, useVideo, useLocal, reset } from '../src/internal.js';
import { decode } from './support/wire.mjs';

const status = { loadState: 'ready', currentTime: 0, duration: 6, paused: true, ended: false, buffering: false, seeking: false,
  bufferedAhead: 0, videoWidth: 640, videoHeight: 360, playbackRate: 1, volume: 1, muted: false, quality: 'auto', qualities: [], error: null };

test('a recalled reader hears the status after the player\'s owner ran again', () => {
  reset();
  const Bar = ({ player }) => h('text', { 'data-testid': 'time' }, player.duration === null ? '--:--' : `0:0${player.duration}`);
  const page = () => {
    const clip = useVideo();
    // A spinner beside the player: the owner runs every frame, the bar's props stay the same.
    const ticks = useLocal(0);
    return h('view', {},
      h('video', { player: clip, src: 'a.mp4' }),
      h('button', { 'data-testid': 'tick', onClick: () => ticks.set(ticks.value + 1) }, String(ticks.value)),
      h(Bar, { player: clip }));
  };
  const nodes = () => decode(describe(page, {}));
  const by = (list, testId) => list.find(node => node.testId === testId);
  dispatch(by(nodes(), 'tick').props.onClick);
  const video = nodes().find(node => node.tag === 'video');
  dispatch(video.props.onVideoEvent, JSON.stringify({ status, events: [] }));
  assert.equal(by(nodes(), 'time').text, '0:06');
});

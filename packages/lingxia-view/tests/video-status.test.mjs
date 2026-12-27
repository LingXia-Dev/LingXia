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

test('a player reads as seeking from the call until the report that the seek is over', async () => {
  reset();
  const heard = [], refused = [];
  const page = () => {
    const clip = useVideo();
    return h('view', {},
      h('video', { player: clip, src: 'a.mp4', onTimeUpdate: e => heard.push(['time', e.currentTime]), onSeeked: e => heard.push(['seeked', e.currentTime]) }),
      h('button', { 'data-testid': 'seek', onClick: () => { clip.seek(3).catch(error => refused.push([error.code, error.reason])); } }, clip.seeking ? `seeking ${clip.currentTime}` : 'still'));
  };
  const nodes = () => decode(describe(page, {}));
  const button = () => nodes().find(node => node.testId === 'seek');
  const tap = () => dispatch(button().props.onClick);
  try {
    globalThis.__lingxiaVideoCommand = () => 'VIDEO_NO_PLAYER: gone';
    tap();
    await new Promise(resolve => setImmediate(resolve));
    globalThis.__lingxiaVideoCommand = () => 'VIDEO_NO_SEEK: this video cannot seek';
    tap();
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(button().text, 'still', 'a refused seek never began');
    assert.deepEqual(refused, [['E_NOT_SUPPORTED', 'videoPlayerMissing'], ['E_NOT_SUPPORTED', 'videoSeekUnsupported']]);
    globalThis.__lingxiaVideoCommand = () => '';
    tap();
    assert.equal(button().text, 'seeking 3', 'the clock reads where it goes');
    const over = [{ type: 'timeupdate', currentTime: 3 }, { type: 'seeked', currentTime: 3 }];
    dispatch(nodes().find(node => node.tag === 'video').props.onVideoEvent, JSON.stringify({ status: { ...status, currentTime: 3 }, events: over }));
    assert.equal(button().text, 'still');
    assert.deepEqual(heard, [['time', 3], ['seeked', 3]]);
  } finally {
    delete globalThis.__lingxiaVideoCommand;
  }
});

test('a seek goes no further than the clip on either side, and leaves an end', async () => {
  reset();
  let clip;
  const page = () => { clip = useVideo(); return h('video', { player: clip, src: 'a.mp4' }); };
  const sent = [];
  globalThis.__lingxiaVideoCommand = (_, op, value) => { sent.push([op, value]); return ''; };
  try {
    const video = decode(describe(page, {})).find(node => node.tag === 'video');
    dispatch(video.props.onVideoEvent, JSON.stringify({ status: { ...status, currentTime: 6, ended: true }, events: [] }));
    await clip.seek(-3);
    assert.deepEqual([clip.currentTime, clip.ended], [0, false]);
    await clip.seek(99);
    assert.equal(clip.currentTime, 6);
    assert.deepEqual(sent, [['seek', 0], ['seek', 99]]);
    for (const wrong of [NaN, Infinity, -Infinity, '1']) assert.throws(() => clip.seek(wrong), /VIEW_VIDEO: seek takes a number/);
  } finally {
    delete globalThis.__lingxiaVideoCommand;
  }
});

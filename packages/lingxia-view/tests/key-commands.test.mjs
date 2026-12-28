import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, commit, reset, useLocal, useKeyCommand, useVideo, keyCaps, takeKeyCommands, keyCommand, dispatch, DIGIT_KEYS } from '../src/internal.js';
import { decode } from './support/wire.mjs';

// `os` as the host tells the runtime: no part of the page's environment.
const render = (view, os) => { globalThis.__lingxiaOs = os; const out = decode(prepare(view, { env: {} })); commit(); return out; };
const taken = () => JSON.parse(takeKeyCommands());
const bound = () => taken().map(([key]) => key);

test('useKeyCommand tells the host its chords on change and runs the newest enabled binding', () => {
  reset();
  takeKeyCommands();
  const log = [];
  let showInner = true, enabled = true, n;
  const Inner = ({ enabled }) => { useKeyCommand('Mod+K', () => log.push('inner'), { enabled }); return h('text', {}, 'inner'); };
  const view = () => {
    n = useLocal(0);
    useKeyCommand('Mod+K', () => { log.push('outer'); n.set(n.value + 1); });
    useKeyCommand('Mod+Shift+P', () => log.push('palette'));
    return h('page', {}, showInner ? h(Inner, { enabled }) : null, h('text', { 'data-testid': 'n' }, String(n.value)));
  };
  render(view);
  assert.deepEqual(bound(), ['Mod+K', 'Mod+Shift+P']);
  assert.equal(takeKeyCommands(), 'null', 'unchanged until a commit changes them');
  assert.equal(keyCommand('Mod+K'), true);
  assert.deepEqual(log, ['inner'], 'the newest binding wins');
  enabled = false;
  render(view);
  assert.equal(takeKeyCommands(), 'null', 'the outer binding still binds Mod+K');
  keyCommand('Mod+K');
  assert.deepEqual(log, ['inner', 'outer'], 'a disabled binding passes to the one before');
  const nodes = render(view);
  assert.equal(nodes.find(node => node.testId === 'n').text, '1', 'a command is a handler turn: its writes render');
  showInner = false;
  render(view);
  assert.equal(takeKeyCommands(), 'null', 'unmounting a disabled binding changes nothing bound');
  assert.equal(keyCommand('Mod+B'), false, 'nothing binds it');
  reset();
  assert.deepEqual(bound(), [], 'a reset page binds nothing');
});

test('keyCaps answers a bound chord\'s caps for the platform; useKeyCommand refuses editing chords', () => {
  reset();
  let caps, answered;
  const view = keys => () => { answered = useKeyCommand(keys, () => {}); caps = keyCaps(keys); return h('page', {}); };
  render(view('Mod+K'), 'macos');
  assert.equal(answered, undefined, 'binding answers nothing; caps come from keyCaps');
  assert.deepEqual(caps, { keys: ['⌘', 'K'], label: 'Command K' });
  render(view('Mod+Shift+/'), 'windows');
  assert.deepEqual(caps, { keys: ['Ctrl', 'Shift', '/'], label: 'Control Shift Slash' });
  render(() => { caps = keyCaps('Mod+Shift+P'); return h('page', {}); }, 'ios');
  assert.deepEqual(caps, { keys: ['⌘', '⇧', 'P'], label: 'Command Shift P' });
  assert.throws(() => keyCaps('Mod+K'), /VIEW_SCOPE/);
  render(view('Mod+Shift+ArrowUp'), 'macos');
  assert.deepEqual(caps, { keys: ['⌘', '⇧', '↑'], label: 'Command Shift Up Arrow' });
  render(view('Mod+Shift+ArrowDown'), 'windows');
  assert.deepEqual(caps, { keys: ['Ctrl', 'Shift', '↓'], label: 'Control Shift Down Arrow' });
  render(view('Alt+ArrowUp'), 'ios');
  assert.deepEqual(caps, { keys: ['⌥', '↑'], label: 'Option Up Arrow' });
  render(view('Alt+ArrowDown'), 'android');
  assert.deepEqual(caps, { keys: ['Alt', '↓'], label: 'Alt Down Arrow' });
  render(view('Mod+Shift+V'), 'macos');
  assert.deepEqual(caps, { keys: ['⌘', '⇧', 'V'], label: 'Command Shift V' });
  render(view('Mod+Shift+C'), 'windows');
  assert.deepEqual(caps, { keys: ['Ctrl', 'Shift', 'C'], label: 'Control Shift C' });
  render(view('Mod+Enter'), 'macos');
  assert.deepEqual(caps, { keys: ['⌘', '↩'], label: 'Command Return' });
  render(view('Mod+Shift+Enter'), 'windows');
  assert.deepEqual(caps, { keys: ['Ctrl', 'Shift', 'Enter'], label: 'Control Shift Enter' });
  render(view('ArrowLeft'), 'macos');
  assert.deepEqual(caps, { keys: ['←'], label: 'Left Arrow' });
  render(view('ArrowRight'), 'windows');
  assert.deepEqual(caps, { keys: ['→'], label: 'Right Arrow' });
  for (const keys of ['Mod+C', 'Mod+V', 'Mod+Shift+X', 'Mod+k', 'Ctrl+K', 'Shift+Enter', 'Alt+Enter', 'Mod+ArrowUp', 'Alt+ArrowLeft', 'ArrowUp', 'Shift+ArrowLeft', 'Shift+ArrowUp', 'Mod+Shift+ArrowLeft'])
    assert.throws(() => render(view(keys)), /VIEW_KEY_COMMAND/, keys);
  assert.throws(() => render(view('Mod+Y')), { message: 'VIEW_KEY_COMMAND: Mod+Y is not a page command; bind Mod+Shift+Z, which Ctrl+Y runs too' });
  assert.throws(() => render(() => { useKeyCommand('Mod+K', () => {}, { enable: true }); return h('page', {}); }), /VIEW_KEY_COMMAND/);
});

test('a throwing key command keeps the page and reports', () => {
  reset();
  takeKeyCommands();
  let n;
  const view = () => { n = useLocal(0); useKeyCommand('Mod+B', () => { n.set(5); throw Error('boom'); }); return h('page', {}, h('text', { 'data-testid': 'n' }, String(n.value))); };
  render(view);
  assert.equal(keyCommand('Mod+B'), true);
  assert.equal(render(view).find(node => node.testId === 'n').text, '0', 'its writes are dropped');
});

test('arrow chords and Mod+Shift+V and C reach the host by name and run their command', () => {
  reset();
  takeKeyCommands();
  const log = [];
  render(() => {
    useKeyCommand('Mod+Shift+ArrowUp', () => log.push('up'));
    useKeyCommand('Alt+ArrowDown', () => log.push('alt-down'));
    useKeyCommand('Mod+Shift+V', () => log.push('plain'));
    useKeyCommand('Mod+Shift+C', () => log.push('copy-as'));
    return h('page', {});
  });
  assert.deepEqual(bound(), ['Alt+ArrowDown', 'Mod+Shift+ArrowUp', 'Mod+Shift+C', 'Mod+Shift+V']);
  for (const keys of ['Mod+Shift+ArrowUp', 'Alt+ArrowDown', 'Mod+Shift+V', 'Mod+Shift+C']) assert.equal(keyCommand(keys), true, keys);
  assert.equal(keyCommand('Mod+Shift+ArrowDown'), false, 'nothing binds it');
  assert.deepEqual(log, ['up', 'alt-down', 'plain', 'copy-as']);
});

test('remote keys bind alone, one binding takes a list and hears which key ran, and repeat is the host\'s to honour', () => {
  reset();
  takeKeyCommands();
  const log = [];
  render(() => {
    useKeyCommand(DIGIT_KEYS, digit => log.push(digit));
    useKeyCommand('ChannelUp', (key, { repeat }) => log.push(repeat ? `${key} held` : key), { repeat: true });
    useKeyCommand('ColorF0Red', () => log.push('red'));
    useKeyCommand('ContextMenu', () => log.push('menu'));
    return h('page', {});
  });
  const keys = new Map(taken());
  assert.deepEqual([...keys.keys()].sort(), [...DIGIT_KEYS, 'ChannelUp', 'ColorF0Red', 'ContextMenu'].sort());
  assert.equal(keys.get('ChannelUp'), true, 'a repeating binding tells the host');
  assert.equal(keys.get('7'), false);
  for (const key of ['7', '0', 'ChannelUp', 'ColorF0Red', 'ContextMenu']) assert.equal(keyCommand(key), true, key);
  assert.equal(keyCommand('ChannelUp', 0, true), true);
  assert.equal(keyCommand('ColorF0Red', 0, true), true, 'a held key that does not repeat is still taken');
  assert.deepEqual(log, ['7', '0', 'ChannelUp', 'red', 'menu', 'ChannelUp held']);
  assert.throws(() => render(() => { useKeyCommand([], () => {}); return h('page', {}); }), /VIEW_KEY_COMMAND/);
  assert.throws(() => render(() => { useKeyCommand(['1', 'Red'], () => {}); return h('page', {}); }), /VIEW_KEY_COMMAND/);
  assert.throws(() => render(() => { useKeyCommand('1', () => {}, { repeat: 1 }); return h('page', {}); }), /VIEW_KEY_COMMAND/);
  let caps;
  render(() => { caps = [keyCaps('ChannelDown'), keyCaps('MediaPlayPause'), keyCaps('5'), keyCaps('ContextMenu')]; return h('page', {}); }, 'android');
  assert.deepEqual(caps, [{ keys: ['CH−'], label: 'Channel Down' }, { keys: ['Play/Pause'], label: 'Play/Pause' }, { keys: ['5'], label: '5' }, { keys: ['Menu'], label: 'Menu' }]);
});

const playing = { loadState: 'ready', currentTime: 30, duration: 90, live: false, canSeek: true, paused: false, ended: false, buffering: false, seeking: false,
  bufferedAhead: 4, videoWidth: 640, videoHeight: 360, playbackRate: 1, volume: 1, muted: false, quality: 'auto', qualities: [], error: null };

function player(bindPlayPause) {
  reset();
  takeKeyCommands();
  const keys = [], log = [];
  globalThis.__lingxiaVideoMediaKey = (target, key, repeat) => { keys.push(repeat ? `${key} held` : key); return true; };
  let hero;
  const view = () => {
    hero = useVideo();
    if (bindPlayPause) useKeyCommand('MediaPlayPause', () => log.push('page'));
    return h('page', {}, h('video', { player: hero, src: 'a.mp4' }));
  };
  const nodes = () => render(view);
  const report = status => {
    const video = nodes().find(node => node.tag === 'video');
    dispatch(video.props.onVideoEvent, JSON.stringify({ status: { ...playing, ...status }, events: [] }));
    nodes();
  };
  return { keys, log, report, player: () => hero, done() { delete globalThis.__lingxiaVideoMediaKey; } };
}

test('the full-screen player takes the media keys no binding takes; inline, they are the host\'s to route', () => {
  const { keys, report, player: hero, done } = player(false);
  report({});
  assert.equal(takeKeyCommands(), 'null', 'an inline player leaves media keys to the host, which knows every player');
  hero().requestFullscreen();
  const claimed = new Map(taken());
  assert.deepEqual([...claimed.keys()], ['MediaFastForward', 'MediaPause', 'MediaPlay', 'MediaPlayPause', 'MediaRewind', 'MediaStop']);
  assert.equal(claimed.get('MediaFastForward'), true, 'fast forward repeats while held');
  assert.equal(claimed.get('MediaPlayPause'), false);
  assert.equal(keyCommand('MediaPlayPause'), true);
  assert.equal(keyCommand('MediaFastForward', 0, true), true);
  assert.equal(keyCommand('MediaTrackNext'), false, 'next is the page\'s playlist, not the player\'s');
  assert.deepEqual(keys, ['MediaPlayPause', 'MediaFastForward held']);
  report({ duration: null, live: true });
  assert.deepEqual(bound(), ['MediaPause', 'MediaPlay', 'MediaPlayPause', 'MediaStop'], 'a live stream does not take seeking');
  assert.equal(keyCommand('MediaFastForward', 0, true), false, 'a held key stops seeking');
  report({ duration: null, live: false });
  assert.equal(takeKeyCommands(), 'null', 'a file still needs a length to seek by key');
  assert.equal(keyCommand('MediaRewind'), false);
  report({ duration: 42, canSeek: false });
  assert.equal(keyCommand('MediaRewind'), false, 'a file with a length can refuse seeks');
  report({ duration: 42 });
  assert.ok(bound().includes('MediaRewind'));
  assert.equal(keyCommand('MediaRewind'), true);
  assert.deepEqual(keys, ['MediaPlayPause', 'MediaFastForward held', 'MediaRewind']);
  hero().exitFullscreen();
  assert.deepEqual(bound(), [], 'leaving full screen gives them back');
  done();
});

test('a page binding of a media key wins over the full-screen player', () => {
  const { keys, log, report, player: hero, done } = player(true);
  report({});
  hero().requestFullscreen();
  assert.equal(keyCommand('MediaPlayPause'), true);
  assert.equal(keyCommand('MediaPause'), true);
  assert.deepEqual(log, ['page']);
  assert.deepEqual(keys, ['MediaPause'], 'only the unbound key reached the player');
  done();
});

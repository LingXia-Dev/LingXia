import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, commit, reset, useLocal, useKeyCommand, useVideo, keyCaps, takeKeyCommands, keyCommand, dispatch, DIGIT_KEYS } from '../src/internal.js';
import { decode } from './support/wire.mjs';

const render = (view, env = {}) => { const out = decode(prepare(view, { env })); commit(); return out; };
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
  render(view('Mod+K'), { os: 'macos' });
  assert.equal(answered, undefined, 'binding answers nothing; caps come from keyCaps');
  assert.deepEqual(caps, { keys: ['⌘', 'K'], label: 'Command K' });
  render(view('Mod+Shift+/'), { os: 'windows' });
  assert.deepEqual(caps, { keys: ['Ctrl', 'Shift', '/'], label: 'Control Shift Slash' });
  render(() => { caps = keyCaps('Mod+Shift+P'); return h('page', {}); }, { os: 'ios' });
  assert.deepEqual(caps, { keys: ['⌘', '⇧', 'P'], label: 'Command Shift P' });
  assert.throws(() => keyCaps('Mod+K'), /VIEW_SCOPE/);
  render(view('Mod+Shift+ArrowUp'), { os: 'macos' });
  assert.deepEqual(caps, { keys: ['⌘', '⇧', '↑'], label: 'Command Shift Up Arrow' });
  render(view('Mod+Shift+ArrowDown'), { os: 'windows' });
  assert.deepEqual(caps, { keys: ['Ctrl', 'Shift', '↓'], label: 'Control Shift Down Arrow' });
  render(view('Alt+ArrowUp'), { os: 'ios' });
  assert.deepEqual(caps, { keys: ['⌥', '↑'], label: 'Option Up Arrow' });
  render(view('Alt+ArrowDown'), { os: 'android' });
  assert.deepEqual(caps, { keys: ['Alt', '↓'], label: 'Alt Down Arrow' });
  render(view('Mod+Shift+V'), { os: 'macos' });
  assert.deepEqual(caps, { keys: ['⌘', '⇧', 'V'], label: 'Command Shift V' });
  render(view('Mod+Shift+C'), { os: 'windows' });
  assert.deepEqual(caps, { keys: ['Ctrl', 'Shift', 'C'], label: 'Control Shift C' });
  render(view('Mod+Enter'), { os: 'macos' });
  assert.deepEqual(caps, { keys: ['⌘', '↩'], label: 'Command Return' });
  render(view('Mod+Shift+Enter'), { os: 'windows' });
  assert.deepEqual(caps, { keys: ['Ctrl', 'Shift', 'Enter'], label: 'Control Shift Enter' });
  render(view('ArrowLeft'), { os: 'macos' });
  assert.deepEqual(caps, { keys: ['←'], label: 'Left Arrow' });
  render(view('ArrowRight'), { os: 'windows' });
  assert.deepEqual(caps, { keys: ['→'], label: 'Right Arrow' });
  for (const keys of ['Mod+C', 'Mod+V', 'Mod+Shift+Z', 'Mod+Shift+X', 'Mod+k', 'Ctrl+K', 'Shift+Enter', 'Alt+Enter', 'Mod+ArrowUp', 'Alt+ArrowLeft', 'ArrowUp', 'Shift+ArrowLeft', 'Shift+ArrowUp', 'Mod+Shift+ArrowLeft'])
    assert.throws(() => render(view(keys)), /VIEW_KEY_COMMAND/, keys);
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
    useKeyCommand('ChannelUp', key => log.push(key), { repeat: true });
    useKeyCommand('ColorF0Red', () => log.push('red'));
    useKeyCommand('ContextMenu', () => log.push('menu'));
    return h('page', {});
  });
  const keys = new Map(taken());
  assert.deepEqual([...keys.keys()].sort(), [...DIGIT_KEYS, 'ChannelUp', 'ColorF0Red', 'ContextMenu'].sort());
  assert.equal(keys.get('ChannelUp'), true, 'a repeating binding tells the host');
  assert.equal(keys.get('7'), false);
  for (const key of ['7', '0', 'ChannelUp', 'ColorF0Red', 'ContextMenu']) assert.equal(keyCommand(key), true, key);
  assert.deepEqual(log, ['7', '0', 'ChannelUp', 'red', 'menu']);
  assert.throws(() => render(() => { useKeyCommand([], () => {}); return h('page', {}); }), /VIEW_KEY_COMMAND/);
  assert.throws(() => render(() => { useKeyCommand(['1', 'Red'], () => {}); return h('page', {}); }), /VIEW_KEY_COMMAND/);
  assert.throws(() => render(() => { useKeyCommand('1', () => {}, { repeat: 1 }); return h('page', {}); }), /VIEW_KEY_COMMAND/);
  let caps;
  render(() => { caps = [keyCaps('ChannelDown'), keyCaps('MediaPlayPause'), keyCaps('5'), keyCaps('ContextMenu')]; return h('page', {}); }, { os: 'android' });
  assert.deepEqual(caps, [{ keys: ['CH−'], label: 'Channel Down' }, { keys: ['⏯'], label: 'Play/Pause' }, { keys: ['5'], label: '5' }, { keys: ['Menu'], label: 'Menu' }]);
});

const playing = { loadState: 'ready', currentTime: 30, duration: 90, paused: false, ended: false, buffering: false, seeking: false,
  bufferedAhead: 4, videoWidth: 640, videoHeight: 360, playbackRate: 1, volume: 1, muted: false, quality: 'auto', qualities: [], error: null };

function player(bindPlayPause) {
  reset();
  takeKeyCommands();
  const commands = [], log = [];
  globalThis.__lingxiaVideoCommand = (target, op, value) => { commands.push(op === 'seek' ? `seek ${value}` : op); return ''; };
  let shown = true;
  const view = () => {
    const hero = useVideo();
    if (bindPlayPause) useKeyCommand('MediaPlayPause', () => log.push('page'));
    return h('page', {}, shown ? h('video', { player: hero, src: 'a.mp4' }) : null);
  };
  const Page = () => h(Hero, {});
  const Hero = () => view();
  const nodes = () => render(() => (shown ? h(Page, {}) : h('page', {})));
  const report = status => {
    const video = nodes().find(node => node.tag === 'video');
    dispatch(video.props.onVideoEvent, JSON.stringify({ status: { ...playing, ...status }, events: [] }));
    nodes();
  };
  return { commands, log, nodes, report, hide() { shown = false; nodes(); }, done() { delete globalThis.__lingxiaVideoCommand; } };
}

test('a page\'s player takes the media keys once it plays with sound, and leaves them when it goes', () => {
  const { commands, nodes, report, hide, done } = player(false);
  nodes();
  assert.equal(takeKeyCommands(), 'null', 'a player that never played leaves media keys to the system');
  report({ muted: true });
  assert.equal(takeKeyCommands(), 'null', 'a muted autoplay does not take them');
  report({});
  const keys = new Map(taken());
  assert.deepEqual([...keys.keys()], ['MediaFastForward', 'MediaPause', 'MediaPlay', 'MediaPlayPause', 'MediaRewind', 'MediaStop']);
  assert.equal(keys.get('MediaFastForward'), true, 'fast forward repeats while held');
  assert.equal(keys.get('MediaPlayPause'), false);
  assert.equal(keyCommand('MediaPlayPause'), true);
  assert.equal(keyCommand('MediaFastForward'), true);
  assert.equal(keyCommand('MediaTrackNext'), false, 'next is the page\'s playlist, not the player\'s');
  report({ paused: true, currentTime: 85 });
  assert.equal(takeKeyCommands(), 'null', 'paused, it still was the last to play');
  keyCommand('MediaPlayPause');
  keyCommand('MediaFastForward');
  keyCommand('MediaStop');
  report({ paused: true, ended: true, currentTime: 90 });
  keyCommand('MediaPlayPause');
  report({ paused: false, duration: null });
  keyCommand('MediaRewind');
  assert.deepEqual(commands, ['pause', 'seek 40', 'play', 'seek 90', 'pause', 'seek 0', 'play'], 'a live stream does not seek');
  hide();
  assert.deepEqual(bound(), [], 'an unmounted player gives them back');
  done();
});

test('a page binding of a media key wins over its player', () => {
  const { commands, log, report, done } = player(true);
  report({});
  assert.equal(keyCommand('MediaPlayPause'), true);
  assert.equal(keyCommand('MediaPause'), true);
  assert.deepEqual(log, ['page']);
  assert.deepEqual(commands, ['pause'], 'only the unbound key reached the player');
  done();
});

// `useVideo()`: the page's player, read during render and driven from handlers.
import { local, cellOf, hookKey, siteName } from './hooks.js';
import { render, page, outsideRender } from './state.js';
import { report } from './actions.js';
import { abortReason } from './abort.js';
import { marksDropped } from './dropped.js';
import { noteField, noteRead } from './memo.js';
import { mark, KEYS } from './host-words.js';

const fields = ['paused', 'ended', 'buffering', 'seeking', 'loadState', 'currentTime', 'duration', 'bufferedAhead',
  'videoWidth', 'videoHeight', 'playbackRate', 'volume', 'muted', 'quality', 'qualities', 'error', 'fullscreen'];
const empty = Object.freeze({ paused: true, ended: false, buffering: false, seeking: false, loadState: 'empty', currentTime: 0,
  duration: null, bufferedAhead: 0, videoWidth: 0, videoHeight: 0, playbackRate: 1, volume: 1, muted: false, quality: 'auto', qualities: Object.freeze([]), error: null, fullscreen: false });
const players = new WeakMap();
// Each mounted reader of a name, with the fields it read on its last render.
const readers = new Map();
// The player the page shows full screen, by name: one at a time, as a window has one.
let fullscreenName = null;
// Each player's last reported state.
const latest = new Map();

// Players report their own codes; a page sees the framework's, with a reason where the code alone
// does not say what to do.
const failures = {
  VIDEO_SOURCE: ['E_INVALID_ARG', 'sourceInvalid'],
  VIDEO_NOT_GRANTED: ['E_PERMISSION_DENIED', 'sourceNotGranted'],
  VIDEO_NETWORK: ['E_NETWORK'],
  VIDEO_NOT_FOUND: ['E_NOT_FOUND'],
  VIDEO_FORMAT: ['E_NOT_SUPPORTED', 'videoFormatUnsupported'],
  VIDEO_DECODE: ['E_INVALID_DATA', 'videoDecodeFailed'],
  VIDEO_DECODERS: ['E_NOT_SUPPORTED', 'videoDecoderMissing'],
  VIDEO_NO_PLAYER: ['E_NOT_SUPPORTED', 'videoPlayerMissing'],
  VIDEO_UNSUPPORTED: ['E_NOT_SUPPORTED'],
  VIDEO_BUSY: ['E_QUOTA', 'videoSessionLimit'],
};

/** A player's `{ code, message, recoverable }` as the `VideoError` a page reads. */
export function videoError(raw) {
  if (!raw) return null;
  const [code, reason] = failures[raw.code] ?? failures.VIDEO_SOURCE;
  const message = String(raw.message ?? '').replace(/^VIDEO_[A-Z_]+:\s*/, '') || code;
  // A player's codes are never E_ABORT or E_TIMEOUT, so the name is always LxError.
  return Object.freeze(reason ? { name: 'LxError', code, reason, message, recoverable: !!raw.recoverable } : { name: 'LxError', code, message, recoverable: !!raw.recoverable });
}

/** The name of the player shown full screen, or null. */
export const fullscreenPlayer = () => fullscreenName;

export function resetVideos() { fullscreenName = null; latest.clear(); claims.clear(); lastPlayed = null; claiming = false; syncOrientation(); }

// Media keys: each mounted `useVideo` call site's player name, and the player that last played
// with sound. Only one full screen or one that played with sound takes them: a muted hero leaves
// them to the system.
const claims = new Map();
let lastPlayed = null;
let claiming = false;
const claimed = name => [...claims.values()].includes(name);
const audible = name => { const state = latest.get(name); return !!state && !state.paused && !state.muted; };

/** The player media keys drive: the one full screen, else one playing with sound, else the last that did. */
export function mediaPlayer() {
  if (fullscreenName !== null && claimed(fullscreenName)) return fullscreenName;
  for (const name of claims.values()) if (audible(name)) return name;
  return lastPlayed !== null && claimed(lastPlayed) ? lastPlayed : null;
}

// The host learns the bound keys at a commit: a change in whether a player takes media keys asks for one.
function reclaim() {
  const next = mediaPlayer() !== null;
  if (next === claiming) return;
  claiming = next;
  mark(KEYS);
  page.invalidated = true;
}

function claim(name) {
  const entry = { commit() { if (!claims.has(entry)) { claims.set(entry, name); reclaim(); } }, dispose() { claims.delete(entry); reclaim(); } };
  return entry;
}

const SEEK_STEP = 10;
/** Media key `key` on player `name`, where the page binds none; failures are the player's to show. */
export function mediaKey(name, key) {
  const state = latest.get(name) ?? empty;
  const run = (op, value = 0) => globalThis.__lingxiaVideoCommand?.(`name:${name}`, op, value, '');
  if (key === 'MediaPlayPause' && state.ended) { run('seek', 0); run('play'); }
  else if (key === 'MediaPlayPause') run(state.paused ? 'play' : 'pause');
  else if (key === 'MediaPlay') run('play');
  else if (key === 'MediaPause' || key === 'MediaStop') run('pause');
  else if (state.duration !== null) {
    const step = key === 'MediaFastForward' ? SEEK_STEP : -SEEK_STEP;
    run('seek', Math.min(Math.max(state.currentTime + step, 0), state.duration));
  }
}

// The window turns to the full-screen picture's shape once the picture has one, and stays free
// for a square picture or one not yet known: guessing turns a tall clip sideways first.
let orientation = '';
function syncOrientation() {
  const { videoWidth: w = 0, videoHeight: h = 0 } = (fullscreenName !== null && latest.get(fullscreenName)) || {};
  const next = fullscreenName === null ? '' : w === h || w === 0 || h === 0 ? 'free' : h > w ? 'portrait' : 'landscape';
  if (next === orientation) return;
  orientation = next;
  globalThis.__lingxiaVideoOrientation?.(next);
}

/** A <video> view's onFullscreenChange for player `name`, collected as the page renders. */
export function fullscreenHandler(name, handler) {
  const handlers = render.candidate.fullscreenHandlers ??= new Map();
  if (!handlers.has(name)) handlers.set(name, []);
  handlers.get(name).push(handler);
}

// Readers of both players re-render: one leaves full screen, the other enters it.
function setFullscreen(name) {
  if (fullscreenName === name) return;
  const touched = [fullscreenName, name].filter(n => n !== null);
  fullscreenName = name;
  page.invalidated = true;
  syncOrientation();
  reclaim();
  for (const each of touched) for (const reader of readers.get(each) ?? []) {
    const { key, cell } = cellOf(reader.binding);
    if (page.locals.get(key) === cell) reader.binding.set({ ...reader.binding.value, fullscreen: fullscreenName === each });
  }
  for (const each of touched) for (const handler of page.committed?.fullscreenHandlers?.get(each) ?? []) {
    try { handler(Object.freeze({ fullscreen: fullscreenName === each, timeStamp: Date.now() })); } catch (error) { report(error); }
  }
}

/** The player name a `ref` on a `<video>` carries, or undefined when it is not a `useVideo` handle. */
export const playerName = handle => players.get(handle);

export function useVideo() {
  if (arguments.length) throw Error('VIEW_VIDEO: useVideo takes no arguments');
  const key = hookKey('useVideo');
  return player(key, siteName(key), true);
}

/** A handle on the player `name` another view already shows: the runtime's own full screen view. */
export const usePlayer = name => player(hookKey('usePlayer'), name);

function player(key, name, owner = false) {
  // A view mounted later (the full screen one) starts from the player's last state, not blank.
  const binding = local(key, latest.get(name) ?? empty, 'video');
  const { cell } = cellOf(binding);
  if (owner) {
    cell.videoClaim ??= claim(name);
    render.candidate.resources.set(cell, { resource: cell.videoClaim, definition: null });
  }
  let reader = cell.videoReader;
  if (!reader) {
    reader = cell.videoReader = { binding, read: new Set() };
    if (!readers.has(name)) readers.set(name, new Set());
    readers.get(name).add(reader);
  }
  reader.read.clear();
  // One handle per call site, so a closure or memo prop that holds it stays equal across renders.
  if (cell.videoHandle && players.get(cell.videoHandle) === name) return cell.videoHandle;
  const handle = cell.videoHandle = {};
  for (const field of fields) Object.defineProperty(handle, field, { enumerable: true, get() {
    if (render.active) {
      noteField(reader.read, field);
      if (field === 'fullscreen') noteRead(cell);
    }
    return field === 'fullscreen' ? fullscreenName === name : binding.value[field];
  } });
  const { key: id } = cellOf(binding);
  // After its component unmounts a command does nothing and settles as a cancel, as every hook's does;
  // dev builds say so once. A mounted player that no <video> shows still rejects `videoPlayerMissing`.
  const gone = what => {
    outsideRender('video command');
    if (page.locals.get(id) === cell || render.candidate?.locals.get(id) === cell) return null;
    if (!cell.warned && marksDropped()) {
      cell.warned = true;
      globalThis.__lingxiaWarn?.(`VIEW_VIDEO: ${what}() did nothing: its useVideo is no longer mounted`);
    }
    return Promise.reject(abortReason('The component is no longer mounted'));
  };
  const command = (op, value) => {
    const failure = globalThis.__lingxiaVideoCommand?.(`name:${name}`, op, typeof value === 'number' ? value : 0, typeof value === 'string' ? value : '')
      ?? 'VIDEO_NO_PLAYER: this host plays no video';
    if (!failure) return Promise.resolve();
    const [code] = failure.split(':', 1);
    const { message, ...fields } = videoError({ code, message: failure, recoverable: code === 'VIDEO_NETWORK' || code === 'VIDEO_BUSY' });
    return Promise.reject(Object.assign(Error(message), fields));
  };
  const number = (what, value, min, max) => {
    if (typeof value !== 'number' || !Number.isFinite(value) || value < min || value > max) throw Error(`VIEW_VIDEO: ${what} takes a number in ${min}..${max}`);
    return value;
  };
  Object.assign(handle, {
    play: () => gone('play') ?? command('play'),
    pause: () => gone('pause') ?? command('pause'),
    seek: seconds => gone('seek') ?? command('seek', number('seek', seconds, 0, 1e7)),
    setMuted: muted => {
      const left = gone('setMuted');
      if (left) return left;
      if (typeof muted !== 'boolean') throw Error('VIEW_VIDEO: setMuted takes a boolean');
      return command('muted', +muted);
    },
    setVolume: volume => gone('setVolume') ?? command('volume', number('setVolume', volume, 0, 1)),
    setPlaybackRate: rate => gone('setPlaybackRate') ?? command('rate', number('setPlaybackRate', rate, 0.25, 4)),
    setQuality: quality => {
      const left = gone('setQuality');
      if (left) return left;
      if (typeof quality !== 'string' || !quality) throw Error('VIEW_VIDEO: setQuality takes "auto" or a label of sources');
      return command('quality', quality);
    },
    retry: () => gone('retry') ?? command('retry'),
    requestFullscreen: () => gone('requestFullscreen') ?? (setFullscreen(name), Promise.resolve()),
    exitFullscreen: () => {
      const left = gone('exitFullscreen');
      if (left) return left;
      if (fullscreenName === name) setFullscreen(null);
      return Promise.resolve();
    },
  });
  Object.freeze(handle);
  players.set(handle, name);
  return handle;
}

// Lists and errors arrive as new objects each tick; equal content is no change.
const same = (a, b) => Object.is(a, b) || (typeof a === 'object' && typeof b === 'object' && a !== null && b !== null && JSON.stringify(a) === JSON.stringify(b));

/** A status from the player `name`: readers re-render only for fields they read. */
export function videoStatus(name, status) {
  const next = Object.freeze({ ...status, fullscreen: fullscreenName === name, qualities: Object.freeze([...(status.qualities ?? [])]), error: videoError(status.error) });
  latest.set(name, next);
  if (audible(name)) lastPlayed = name;
  reclaim();
  if (name === fullscreenName) syncOrientation();
  const named = readers.get(name);
  for (const reader of named ?? []) {
    const { key, cell } = cellOf(reader.binding);
    if (page.locals.get(key) !== cell) { named.delete(reader); continue; }
    const current = reader.binding.value;
    if ([...reader.read].some(field => !same(current[field], next[field]))) reader.binding.set(next);
    else cell.value = next;
  }
}

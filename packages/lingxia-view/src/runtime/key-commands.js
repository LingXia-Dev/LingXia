// `useKeyCommand`: a key or chord the page binds, from a keyboard, a remote or a media key. The host
// learns the bound set after each commit and sends a bound key back by name, unless a focused
// editor's `keys` take it.
import { render, page, outsideRender } from './state.js';
import { local, cellOf, hookKey, hasLocalUpdates } from './hooks.js';
import { failHandler, reportHandlerFailure, actionEpochNow, hasActionEpoch } from './actions.js';
import { hapticTurn, resetHaptic } from './haptic.js';
import { sited } from './errors.js';
import { mark, unmark, KEYS } from './host-words.js';
import { mediaClaim, mediaKey } from './video.js';
import { authoringRules } from '../generated/contract.js';

// A, C, V, X and Y stay with editing (select all, copy, paste, cut, redo); with Shift, C and V are
// free (copy-as, paste as plain text). Mod+Z and Mod+Shift+Z are the page's while no field edits.
const commandKeys = 'BDEFGHIJKLMNOPQRSTUW0123456789/,.';
const shiftCommandKeys = `${commandKeys}CV`;
const name = /^(?:Mod\+(Shift\+)?(Enter|.)|(Mod\+Shift|Alt)\+Arrow(Up|Down)|Arrow(Left|Right))$/;

/** The digit keys, for one binding of all ten. */
export const DIGIT_KEYS = Object.freeze(['0', '1', '2', '3', '4', '5', '6', '7', '8', '9']);
// Keys bound alone, by `KeyboardEvent.key`, with their caps and spoken names.
const remoteKeys = {
  ContextMenu: ['Menu', 'Menu'], ColorF0Red: ['Red', 'Red button'], ColorF1Green: ['Green', 'Green button'],
  ColorF2Yellow: ['Yellow', 'Yellow button'], ColorF3Blue: ['Blue', 'Blue button'], ChannelUp: ['CH+', 'Channel Up'],
  ChannelDown: ['CH−', 'Channel Down'], Info: ['Info', 'Info'], Guide: ['Guide', 'Guide'], Subtitle: ['CC', 'Subtitles'],
};
const mediaKeys = {
  MediaPlayPause: ['Play/Pause', 'Play/Pause'], MediaPlay: ['Play', 'Play'], MediaPause: ['Pause', 'Pause'], MediaStop: ['Stop', 'Stop'],
  MediaTrackNext: ['Next', 'Next Track'], MediaTrackPrevious: ['Previous', 'Previous Track'], MediaFastForward: ['Fast Forward', 'Fast Forward'],
  MediaRewind: ['Rewind', 'Rewind'], MediaRecord: ['Record', 'Record'],
};
// What the full-screen player takes of the media keys no binding does; fast forward and rewind repeat while held.
const playKeys = ['MediaPlayPause', 'MediaPlay', 'MediaPause', 'MediaStop'];
const seekKeys = ['MediaFastForward', 'MediaRewind'];
const bare = key => Object.hasOwn(remoteKeys, key) || Object.hasOwn(mediaKeys, key) || DIGIT_KEYS.includes(key);

// Mounted holders, oldest first: the newest enabled one for a chord runs.
let holders = [];
// The set the host last took; `null` before the first take, so a reloaded page drops the old one.
let sent = null;

const apple = os => os === 'macos' || os === 'ios';
const spokenKey = { '/': 'Slash', ',': 'Comma', '.': 'Period' };
const arrows = { Up: '↑', Down: '↓', Left: '←', Right: '→' };

/** The key caps and spoken name of `chord` on `os`: ⌘K and "Command K" on Apple, Ctrl+K elsewhere. */
function capsOn(chord, os) {
  const named = remoteKeys[chord] ?? mediaKeys[chord];
  if (named) return Object.freeze({ keys: Object.freeze([named[0]]), label: named[1] });
  if (DIGIT_KEYS.includes(chord)) return Object.freeze({ keys: Object.freeze([chord]), label: chord });
  const [, shift, key, held, arrow, plain] = chord.match(name);
  const mac = apple(os);
  if (plain) return Object.freeze({ keys: Object.freeze([arrows[plain]]), label: `${plain} Arrow` });
  if (key === 'Enter') return Object.freeze({
    keys: Object.freeze(mac ? ['⌘', ...(shift ? ['⇧'] : []), '↩'] : ['Ctrl', ...(shift ? ['Shift'] : []), 'Enter']),
    label: [mac ? 'Command' : 'Control', ...(shift ? ['Shift'] : []), mac ? 'Return' : 'Enter'].join(' '),
  });
  if (held === 'Alt')
    return Object.freeze({ keys: Object.freeze([mac ? '⌥' : 'Alt', arrows[arrow]]), label: `${mac ? 'Option' : 'Alt'} ${arrow} Arrow` });
  const shifted = shift || held;
  return Object.freeze({
    keys: Object.freeze(mac ? ['⌘', ...(shifted ? ['⇧'] : []), arrows[arrow] ?? key] : ['Ctrl', ...(shifted ? ['Shift'] : []), arrows[arrow] ?? key]),
    label: [mac ? 'Command' : 'Control', ...(shifted ? ['Shift'] : []), arrow ? `${arrow} Arrow` : spokenKey[key] ?? key].join(' '),
  });
}

/** True when `chord` is a `KeyCommandName`. */
export function isCommandChord(chord) {
  if (typeof chord === 'string' && bare(chord)) return true;
  const match = typeof chord === 'string' ? chord.match(name) : null;
  return !!match && (match[2] === undefined || match[2] === 'Enter' || match[2] === 'Z' || (match[1] ? shiftCommandKeys : commandKeys).includes(match[2]));
}

/** True when an editor's `keys` may list `chord`: every command but undo and redo, which a field hears as `onUndo` and `onRedo`, and the keys bound alone (the plain arrows move its caret). */
export function isEditorChord(chord) {
  return isCommandChord(chord) && !bare(chord) && !/^(?:Arrow(?:Left|Right)|Mod\+(?:Shift\+)?Z)$/.test(chord);
}

function check(chord) {
  if (Object.hasOwn(authoringRules.key.useKeyCommand, chord)) throw Error(`VIEW_KEY_COMMAND: ${authoringRules.key.useKeyCommand[chord]}`);
  if (!isCommandChord(chord))
    throw Error(`VIEW_KEY_COMMAND: a key is "Mod+<key>" or "Mod+Shift+<key>", <key> Enter or one of ${commandKeys.split('').join(' ')} (and C or V with Shift), Mod+Z or Mod+Shift+Z, Mod+Shift+ or Alt+ with ArrowUp or ArrowDown, a plain ArrowLeft or ArrowRight, ContextMenu, a digit, a RemoteKeyName or a MediaKeyName; got ${JSON.stringify(chord)}`);
}

/** In render: the key caps and spoken name of `key` on this platform, for a key shown away from its `useKeyCommand`. */
export function keyCaps(key) {
  if (!render.active) throw Error('VIEW_SCOPE: keyCaps outside render');
  check(key);
  // Pages have no `env.os`; the host tells the runtime alone.
  return capsOn(key, globalThis.__lingxiaOs);
}

function holder() {
  const entry = { definition: null,
    commit(next) {
      const was = entry.definition;
      entry.definition = next;
      if (!holders.includes(entry)) holders.push(entry);
      if (String(was?.keys) !== String(next.keys) || was?.enabled !== next.enabled || was?.repeat !== next.repeat) mark(KEYS);
    },
    dispose() {
      const at = holders.indexOf(entry);
      if (at >= 0) { holders.splice(at, 1); mark(KEYS); }
    },
  };
  return entry;
}

/**
 * Runs `run(key)` when `key`, or one of the keys listed, is pressed, while mounted and `enabled`.
 */
export function useKeyCommand(keys, run, settings) {
  const key = hookKey('useKeyCommand');
  if (arguments.length < 2 || arguments.length > 3 || typeof run !== 'function') throw Error('VIEW_KEY_COMMAND: useKeyCommand takes (key or keys, run, { enabled?, repeat? })');
  const list = Array.isArray(keys) ? keys : [keys];
  if (!list.length) throw Error('VIEW_KEY_COMMAND: useKeyCommand takes at least one key');
  list.forEach(check);
  if (settings !== undefined && (!settings || typeof settings !== 'object' || Array.isArray(settings) || Object.keys(settings).some(name => name !== 'enabled' && name !== 'repeat')))
    throw Error('VIEW_KEY_COMMAND: useKeyCommand takes options { enabled?, repeat? }');
  const enabled = settings?.enabled === undefined ? true : settings.enabled;
  const repeat = settings?.repeat === undefined ? false : settings.repeat;
  if (typeof enabled !== 'boolean' || typeof repeat !== 'boolean') throw Error('VIEW_KEY_COMMAND: enabled and repeat are booleans');
  const { cell } = cellOf(local(key, null, 'keyCommand'));
  cell.keyCommand ??= holder();
  render.candidate.resources.set(cell, { resource: cell.keyCommand, definition: { keys: Object.freeze([...list]), run, enabled, repeat } });
}

/** The newest enabled binding of `key`, or undefined. */
function newestBinding(key) {
  for (let at = holders.length - 1; at >= 0; at--) {
    const { definition } = holders[at];
    if (definition.enabled && definition.keys.includes(key)) return holders[at];
  }
}

/** Native: the bound keys as JSON `[[key, repeats], …]` when they changed since the last call, else `null`. */
export function takeKeyCommands() {
  const bound = new Map();
  for (const { definition } of holders) if (definition.enabled) for (const key of definition.keys) bound.set(key, definition.repeat);
  const claim = mediaClaim();
  const player = claim === 'none' ? [] : claim === 'seek' ? [...playKeys, ...seekKeys] : playKeys;
  for (const key of player) if (!bound.has(key)) bound.set(key, seekKeys.includes(key));
  const encoded = JSON.stringify([...bound].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)));
  unmark(KEYS);
  if (encoded === sent) return 'null';
  sent = encoded;
  return encoded;
}

const messageOf = error => error instanceof Error ? `${error.name === 'Error' ? '' : `${error.name}: `}${error.message}` : String(error);

/** Native: `keys` was pressed (`repeat` for a held key's repeat). Runs its newest enabled command as
 * a handler turn, else the full-screen player takes a media key; true when either did. */
export function keyCommand(keys, timeStamp, repeat = false) {
  outsideRender('a key command');
  const entry = newestBinding(keys);
  if (!entry || repeat && !entry.definition.repeat) {
    if (entry) return true;
    const claim = mediaClaim();
    if (claim === 'none' || !(playKeys.includes(keys) || claim === 'seek' && seekKeys.includes(keys))) return false;
    mediaKey(keys, repeat);
    return true;
  }
  const before = new Map(page.updates);
  const fail = thrown => {
    const error = sited(thrown);
    reportHandlerFailure(['useKeyCommand', 'key', null], error);
    failHandler(`VIEW_HANDLER: the useKeyCommand for ${keys} threw: ${messageOf(error)}`);
  };
  try {
    const epoch = actionEpochNow();
    hapticTurn(true);
    const result = entry.definition.run(keys, Object.freeze({ repeat }));
    hapticTurn(false);
    if (result && typeof result.then === 'function') Promise.resolve(result).catch(thrown => { if (hasActionEpoch(epoch)) fail(thrown); });
  } catch (thrown) {
    hapticTurn(false);
    resetHaptic();
    page.updates.clear();
    for (const [cell, value] of before) page.updates.set(cell, value);
    fail(thrown);
  }
  return true;
}

export function resetKeyCommands() { holders = []; sent = null; mark(KEYS); }

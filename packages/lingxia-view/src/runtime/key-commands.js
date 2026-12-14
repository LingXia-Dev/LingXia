// `useKeyCommand`: a hardware-keyboard chord the page binds. The host learns the bound set after
// each commit and sends a bound chord back by name, unless a focused editor's `keys` take it.
import { render, page, outsideRender } from './state.js';
import { local, cellOf, hookKey, hasLocalUpdates, useEnv } from './hooks.js';
import { failHandler, reportHandlerFailure, actionEpochNow, hasActionEpoch } from './actions.js';
import { hapticTurn, resetHaptic } from './haptic.js';
import { sited } from './errors.js';
import { mark, unmark, KEYS } from './host-words.js';

// A, C, V, X, Y and Z stay with editing (select all, copy, paste, cut, redo, undo); with Shift,
// C and V are free (copy-as, paste as plain text).
const commandKeys = 'BDEFGHIJKLMNOPQRSTUW0123456789/,.';
const shiftCommandKeys = `${commandKeys}CV`;
const name = /^(?:Mod\+(Shift\+)?(Enter|.)|(Mod\+Shift|Alt)\+Arrow(Up|Down)|Arrow(Left|Right))$/;

// Mounted holders, oldest first: the newest enabled one for a chord runs.
let holders = [];
// The set the host last took; `null` before the first take, so a reloaded page drops the old one.
let sent = null;

const apple = os => os === 'macos' || os === 'ios';
const spokenKey = { '/': 'Slash', ',': 'Comma', '.': 'Period' };
const arrows = { Up: '↑', Down: '↓', Left: '←', Right: '→' };

/** The key caps and spoken name of `chord` on `os`: ⌘K and "Command K" on Apple, Ctrl+K elsewhere. */
function capsOn(chord, os) {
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
  const match = typeof chord === 'string' ? chord.match(name) : null;
  return !!match && (match[2] === undefined || match[2] === 'Enter' || (match[1] ? shiftCommandKeys : commandKeys).includes(match[2]));
}

/** True when an editor's `keys` may list `chord`: every command but the plain arrows, which move its caret. */
export function isEditorChord(chord) {
  return isCommandChord(chord) && !/^Arrow(Left|Right)$/.test(chord);
}

function check(chord) {
  if (!isCommandChord(chord))
    throw Error(`VIEW_KEY_COMMAND: chord is "Mod+<key>" or "Mod+Shift+<key>", <key> Enter or one of ${commandKeys.split('').join(' ')} (and C or V with Shift), Mod+Shift+ or Alt+ with ArrowUp or ArrowDown, or a plain ArrowLeft or ArrowRight; got ${JSON.stringify(chord)}`);
}

/** In render: the key caps and spoken name of `chord` on this platform, for a chord shown away from its `useKeyCommand`. */
export function keyCaps(chord) {
  if (!render.active) throw Error('VIEW_SCOPE: keyCaps outside render');
  check(chord);
  return capsOn(chord, useEnv()?.os);
}

function holder() {
  const entry = { definition: null,
    commit(next) {
      const was = entry.definition;
      entry.definition = next;
      if (!holders.includes(entry)) holders.push(entry);
      if (was?.keys !== next.keys || was?.enabled !== next.enabled) mark(KEYS);
    },
    dispose() {
      const at = holders.indexOf(entry);
      if (at >= 0) { holders.splice(at, 1); mark(KEYS); }
    },
  };
  return entry;
}

/**
 * Runs `run` when `chord` is pressed on a hardware keyboard, while mounted and `enabled`.
 */
export function useKeyCommand(chord, run, settings) {
  const key = hookKey('useKeyCommand');
  if (arguments.length < 2 || arguments.length > 3 || typeof run !== 'function') throw Error('VIEW_KEY_COMMAND: useKeyCommand takes (chord, run, { enabled? })');
  check(chord);
  if (settings !== undefined && (!settings || typeof settings !== 'object' || Array.isArray(settings) || Object.keys(settings).some(name => name !== 'enabled')))
    throw Error('VIEW_KEY_COMMAND: useKeyCommand takes options { enabled? }');
  const enabled = settings?.enabled === undefined ? true : settings.enabled;
  if (typeof enabled !== 'boolean') throw Error('VIEW_KEY_COMMAND: enabled is a boolean');
  const { cell } = cellOf(local(key, null, 'keyCommand'));
  cell.keyCommand ??= holder();
  render.candidate.resources.set(cell, { resource: cell.keyCommand, definition: { keys: chord, run, enabled } });
}

/** Native: the bound chords as JSON when they changed since the last call, else `null`. */
export function takeKeyCommands() {
  const bound = JSON.stringify([...new Set(holders.filter(entry => entry.definition.enabled).map(entry => entry.definition.keys))].sort());
  unmark(KEYS);
  if (bound === sent) return 'null';
  sent = bound;
  return bound;
}

const messageOf = error => error instanceof Error ? `${error.name === 'Error' ? '' : `${error.name}: `}${error.message}` : String(error);

/** Native: `keys` was pressed. Runs its newest enabled command as a handler turn; true when one ran. */
export function keyCommand(keys) {
  outsideRender('a key command');
  let entry;
  for (let at = holders.length - 1; at >= 0 && !entry; at--) {
    const { definition } = holders[at];
    if (definition.enabled && definition.keys === keys) entry = holders[at];
  }
  if (!entry) return false;
  const before = new Map(page.updates);
  const fail = thrown => {
    const error = sited(thrown);
    reportHandlerFailure(['useKeyCommand', 'key', null], error);
    failHandler(`VIEW_HANDLER: the useKeyCommand for ${keys} threw: ${messageOf(error)}`);
  };
  try {
    const epoch = actionEpochNow();
    hapticTurn(true);
    const result = entry.definition.run();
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

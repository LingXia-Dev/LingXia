// `haptics(kind)`: a handler asks for a haptic pulse. The host plays it with the frame the
// handler's change causes, or right after the handler when it changed nothing.
import { outsideRender } from './state.js';
import { loudFailures } from './actions.js';

const KINDS = ['selection', 'short', 'long'];
let due = '', turn = false, warned = false;

export function haptics(kind = 'selection') {
  outsideRender('haptics');
  if (!KINDS.includes(kind)) throw TypeError(`VIEW_HAPTIC: haptics() takes 'selection', 'short' or 'long'; got ${String(kind).slice(0, 40)}`);
  // Only a handler's own turn has a moment to carry it: a pulse after an await or from a timer
  // would land on some later frame.
  if (turn) due = kind;
  else if (loudFailures() && !warned) {
    warned = true;
    console.warn("VIEW_HAPTIC: haptics() played nothing: call it in the handler before any await; a pulse after a result is Logic's lx.device.haptics(), through an action");
  }
}

/** A handler's turn starts (`true`) or ends (`false`). */
export function hapticTurn(on) { turn = on; }

/** The pulse a handler asked for since the last take, or `''`. */
export function takeHaptic() { const out = due; due = ''; return out; }

export function resetHaptic() { due = ''; turn = false; }

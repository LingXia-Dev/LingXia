// `haptic()`: a handler asks for the device's short selection tick. The host plays it with the
// frame the handler's change causes, or right after the handler when it changed nothing.
import { outsideRender } from './state.js';
import { loudFailures } from './actions.js';

let due = false, turn = false, warned = false;

export function haptic() {
  outsideRender('haptic');
  // Only a handler's own turn has a moment to carry it: a tick after an await or from a timer
  // would land on some later frame.
  if (turn) due = true;
  else if (loudFailures() && !warned) {
    warned = true;
    console.warn("VIEW_HAPTIC: haptic() played nothing: call it in the handler before any await; a vibration pulse after a result is Logic's lx.device.haptics(), through an action");
  }
}

/** A handler's turn starts (`true`) or ends (`false`). */
export function hapticTurn(on) { turn = on; }

export function takeHaptic() { const out = due; due = false; return out; }

export function resetHaptic() { due = false; turn = false; }

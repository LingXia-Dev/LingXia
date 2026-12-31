import { pageEvery } from './timers.js';
import { pressEvent } from './actions.js';
import { page } from './state.js';

// The slider a finger holds, with its latest `onPressChange`: a page has one slider gesture at a
// time, and each true gets exactly one false, even when the slider left the View meanwhile.
let held = null;

export function pressChange(identity, callback) {
  if (held?.identity === identity) return;
  held = { identity, callback };
  return callback(true);
}

/** The host saw the press end; false when no slider was held. */
export function releasePress() {
  if (!held) return false;
  const { callback } = held;
  held = null;
  const result = callback(false);
  if (result && typeof result.then === 'function') Promise.resolve(result).catch(() => {});
  return true;
}

// A held `repeat` button presses again this often, as a held key repeats.
const repeatMs = 100;
// Each pressable's current callback by identity, and the held repeat button with its stop.
let current = new Map(), repeating = null;

/** The `repeat` button whose `onClick` is `handle` was held past the long-press time: press it again every repeatMs, as `click` pressed it. */
export function repeatPress(handle, click) {
  endRepeat();
  const identity = page.callbacks.get(handle)?.press?.identity;
  if (identity === undefined || !current.has(identity)) return false;
  const stop = pageEvery(repeatMs, 'a held repeat button', () => {
    // A commit that took the button or its onClick away already ended the repetition.
    return current.get(identity)?.(pressEvent(undefined, click));
  });
  repeating = { identity, stop };
  return true;
}

/** The host saw the repeat button's press end. */
export function endRepeat() {
  repeating?.stop();
  repeating = null;
}

/** After a commit: a held slider still in the View answers with its current callback. */
export function refreshPresses(live) {
  current = live;
  if (held && live.has(held.identity)) held.callback = live.get(held.identity);
  if (repeating && !live.has(repeating.identity)) endRepeat();
}

// Sliders under a press, each with the last value it changed to: `onChangeEnd` waits for the release.
let waiting = new Map();

// A controlled value may still be the one from before the drag.
export const sliderValue = (identity, value) => waiting.get(identity)?.value ?? value;

/** A slider changed to `value`: its change ends now, or at the release of the press that holds it. */
export function changeEnd(identity, value, end) {
  if (waiting.has(identity)) waiting.set(identity, { value });
  else end(value);
}

/** A slider's press began or ended; a release ends the change made under it. */
export function pressEnd(identity, pressed, end) {
  if (pressed) { waiting.set(identity, null); return; }
  const last = waiting.get(identity);
  waiting.delete(identity);
  if (last) end(last.value);
}

export const resetPresses = () => { held = null; waiting = new Map(); endRepeat(); current = new Map(); };

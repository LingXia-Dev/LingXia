import { failHandler } from './actions.js';

/**
 * An event whose default its handler may prevent. As in the DOM, `preventDefault()` counts only
 * while the handler runs; a later call (after an `await`) is too late, and dev builds say so.
 */
export function cancelable(fields, what) {
  const state = { prevented: false, open: true };
  const event = Object.freeze({
    ...fields,
    get defaultPrevented() { return state.prevented; },
    preventDefault() {
      if (state.open) state.prevented = true;
      else globalThis.__lingxiaWarn?.(`VIEW_HANDLER: preventDefault() in ${what} came after it returned, so the default went ahead; call it before any await`);
    },
  });
  return { event, state };
}

/** A boolean from a handler that returns nothing was meant as "false refuses": say how to refuse. */
export function refuseBoolean(result, what, refusal) {
  if (typeof result === 'boolean')
    failHandler(`VIEW_HANDLER: ${what} returned ${result}; it returns nothing: call event.preventDefault() to ${refusal}`);
}

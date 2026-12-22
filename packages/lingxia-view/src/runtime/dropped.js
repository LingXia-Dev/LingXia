// A value the page computed that the View cannot take is dropped, as the web drops it.
// Only the native engine announces a version: Node tests and the @lingxia/test host keep a dropped
// value a throw, so a test fails on it instead of reading a node without the property.
export const isolatesRefusals = () => typeof globalThis.__lingxiaViewHost?.version === 'string';

let release = false;
/** Release builds log a dropped value without marking its node. */
export function configureRelease(value = true) { release = value === true; }
export const marksDropped = () => !release;

// Each dropped value is logged once, as an error so a device test fails unless it expects it; a
// value that changes every frame must not grow this without bound.
const logged = new Set();
const LOGGED = 256;

/** Throws `message` off a device; on one, logs it once and lets the caller leave the value off. */
export function dropValue(message) {
  if (!isolatesRefusals()) throw Error(message);
  if (logged.size >= LOGGED || logged.has(message)) return;
  logged.add(message);
  globalThis.console?.error(message);
}

export function resetDropped() { logged.clear(); }

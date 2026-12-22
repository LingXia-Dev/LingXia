// The standard timers and `queueMicrotask` as `@lingxia/view` exports. The host installs them as
// globals before any page code runs; these forward to them at the call.
export const setTimeout = (...args) => globalThis.setTimeout(...args);
export const clearTimeout = id => globalThis.clearTimeout(id);
export const setInterval = (...args) => globalThis.setInterval(...args);
export const clearInterval = id => globalThis.clearInterval(id);
export const queueMicrotask = callback => globalThis.queueMicrotask(callback);

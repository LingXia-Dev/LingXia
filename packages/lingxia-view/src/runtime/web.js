// The capability-free web global plain-JS libraries assume that rong does not provide:
// `performance.now()`. Nothing here reaches the host.

const origin = Date.now();
let last = 0;
let host = null;

function read() {
  const clock = globalThis.__lingxiaNow;
  if (typeof clock !== 'function') return Date.now() - origin;
  // Anchored where Date stood at its first use, so readings continue from earlier ones.
  host ??= { clock, base: clock() - (Date.now() - origin) };
  return host.clock() - host.base;
}

// Milliseconds since the isolate started; never runs backwards when the wall clock is set back.
// The host's monotonic clock where there is one, else whole milliseconds from Date.
export const performance = Object.freeze({
  timeOrigin: origin,
  now() {
    const now = read();
    if (now > last) last = now;
    return last;
  },
});

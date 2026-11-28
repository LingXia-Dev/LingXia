// Logic `format` bound to the current app language, device time zone, and hour cycle.
import { formatter } from "@lingxia/types/format";

const cache = new Map();

function bound() {
  const lx = globalThis.lx;
  const language = lx?.app?.language || "en-US";
  const timeZone = lx?.device?.timeZone?.get?.() || Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
  const hourCycle = "h23";
  const key = `${language}\u0000${timeZone}\u0000${hourCycle}`;
  let f = cache.get(key);
  if (!f) {
    if (cache.size >= 16) cache.clear();
    f = formatter({ language, timeZone, hourCycle });
    cache.set(key, f);
  }
  return f;
}

export const format = Object.freeze({
  number: (value, options) => bound().number(value, options),
  date: (at, shape, options) => bound().date(at, shape, options),
  list: (items, options) => bound().list(items, options),
  relativeTime: (value, unit, options) => bound().relativeTime(value, unit, options),
  duration: (valueOrParts, unitOrOptions, options) => bound().duration(valueOrParts, unitOrOptions, options),
  bytes: (value, options) => bound().bytes(value, options),
  bitRate: (bitsPerSecond, options) => bound().bitRate(bitsPerSecond, options),
  in: (language) => bound().in(language),
});

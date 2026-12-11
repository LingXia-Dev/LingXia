// Logic `format` bound to the current app language, device time zone, and hour cycle.
import { formatter } from "@lingxia/logic/format";

const cache = new Map();

// Until the host reports the user's clock, follow the language's convention, as the View does.
function languageHourCycle(language) {
  try {
    const cycle = new Intl.DateTimeFormat(language, { hour: "numeric" }).resolvedOptions().hourCycle;
    return cycle === "h11" || cycle === "h12" ? "h12" : "h23";
  } catch {
    return "h23";
  }
}

function readLive(live) {
  try {
    return live?.get?.();
  } catch (error) {
    if (error && typeof error === "object" && error.code === "E_NOT_SUPPORTED") return undefined;
    throw error;
  }
}

function bound() {
  const lx = typeof __lx_scope__ !== "undefined" ? __lx_scope__ : globalThis.lx;
  const language = readLive(lx?.app?.language) || "en-US";
  const timeZone = readLive(lx?.device?.timeZone) || Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
  const reported = readLive(lx?.device?.hourCycle);
  const hourCycle = reported === "h12" || reported === "h23" ? reported : languageHourCycle(language);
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

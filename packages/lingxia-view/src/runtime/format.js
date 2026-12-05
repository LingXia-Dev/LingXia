// Render-only `format` bound to the page's environment (`language`, `timeZone`, `hourCycle`).
import { formatter } from '@lingxia/logic/format';
import { render } from './state.js';
import { envOf } from './hooks.js';
import { noteEnv } from './memo.js';

const cache = new Map();

function bound() {
  if (!render.active) throw Error('VIEW_SCOPE: format outside render; call it while rendering');
  noteEnv('language');
  noteEnv('timeZone');
  noteEnv('hourCycle');
  const env = envOf(render.view);
  const language = env?.language || 'en-US';
  const timeZone = env?.timeZone || 'UTC';
  const hourCycle = env?.hourCycle === 'h12' ? 'h12' : 'h23';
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

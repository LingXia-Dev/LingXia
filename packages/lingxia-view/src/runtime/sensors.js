import { immutable } from './data.js';
import { pageEvery } from './timers.js';
import { render, outsideRender } from './state.js';
import { requestAnimationFrame, cancelAnimationFrame } from './animation-frame.js';

const wanted = {
  enabled: [v => typeof v === 'boolean', 'a boolean'],
  axes: [v => v === 'screen' || v === 'device', "'screen' or 'device'"],
  mode: [v => v === 'frame', "'frame', or left out"],
  intervalMs: [v => Number.isInteger(v) && v >= 10 && v <= 1000, 'a whole number from 10 to 1000'],
  smoothingMs: [v => Number.isInteger(v) && v >= 0 && v <= 2000, 'a whole number from 0 to 2000'],
};

export function sensorDefinition(kind, name, options) {
  if (options === null || typeof options !== 'object' || Array.isArray(options)) throw Error(`VIEW_SENSOR: ${name} takes an options object`);
  for (const key of Object.keys(options)) {
    if (!Object.hasOwn(wanted, key)) throw Error(`VIEW_SENSOR: ${name} has no option '${key}'; it takes ${Object.keys(wanted).join(', ')}`);
    const [valid, what] = wanted[key];
    if (options[key] !== undefined && !valid(options[key])) throw Error(`VIEW_SENSOR: ${name} ${key} must be ${what}`);
  }
  const { enabled = true, axes = 'screen', mode = 'ui', smoothingMs = 0, intervalMs = mode === 'frame' ? 16 : 100 } = options;
  const request = JSON.stringify({ kind, axes, intervalMs, smoothingMs });
  return { mode, intervalMs, request, key: enabled ? mode + request : 'idle' };
}

const empty = key => ({ status: key === 'idle' ? 'idle' : 'pending', error: null, value: null });
const failed = code => ({ status: 'failed', error: { code, message: 'Sensor operation failed: ' + code }, value: null });

export function sensorResource(state) {
  let definition, rendered, lease = 0, task, stop, sample = null;
  function call(op) {
    if (!globalThis.__lingxiaSensor) return { error: 'E_NOT_SUPPORTED' };
    try { return JSON.parse(globalThis.__lingxiaSensor(op, lease, definition.request)); }
    catch { return { error: 'E_IO' }; }
  }
  function release() {
    if (lease) call('close');
    lease = 0;
    sample = null;
    stop?.(); stop = undefined;
    if (task !== undefined) cancelAnimationFrame(task);
    task = undefined;
  }
  function refresh() {
    task = undefined;
    const result = call(lease ? 'poll' : 'open');
    if (result.error) {
      release();
      if (result.error !== 'E_ABORT') { state.set(failed(result.error)); return; }
      if (state.value.status !== 'paused') state.set({ status: 'paused', value: null, error: null });
    } else {
      if (result.key) lease = result.key;
      const news = result.samples?.at(-1);
      if (news) sample = immutable(news, 0, true);
      else if (result.pending) sample = null;
      const status = sample ? 'active' : 'pending';
      const ui = definition.mode === 'ui';
      if (state.value.status !== status || (ui && news)) state.set({ status, error: null, value: ui ? sample : null });
    }
    if (definition.mode === 'frame' || !lease) task = requestAnimationFrame(refresh);
    else if (!stop) {
      // A badge should not keep the display running at the refresh rate.
      try { stop = pageEvery(Math.min(definition.intervalMs, 100), 'sensor', refresh); }
      catch { release(); state.set(failed('E_QUOTA')); }
    }
  }
  return {
    render(next) {
      rendered = next;
      return definition?.key !== next.key;
    },
    get state() {
      if (render.active && rendered?.key !== definition?.key) return empty(rendered.key);
      return state.value ?? empty('idle');
    },
    get current() {
      outsideRender('sensor.current read (leave out mode to render a sensor value)');
      return definition?.mode === 'frame' ? sample : null;
    },
    commit(next) {
      if (definition?.key === next.key) return;
      release();
      definition = next;
      state.set(empty(next.key));
      if (next.key !== 'idle') task = requestAnimationFrame(refresh);
    },
    dispose() { release(); definition = undefined; },
  };
}

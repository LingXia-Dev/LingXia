// Time, chance, a device and a store that go wrong when a test says so.
import { after, before } from 'node:test';

const real = { timeout: AbortSignal.timeout, now: Date.now, random: Math.random, error: console.error };
/** Time that passes when the test says so. */
export let now = 1_000_000;
let timers = [];
export const at = (ms, run) => timers.push({ when: now + ms, run });
export const settle = () => new Promise(resolve => setImmediate(resolve));
export async function pass(ms) {
  const end = now + ms;
  await settle();
  for (;;) {
    const next = timers.filter(({ when }) => when <= end).sort((a, b) => a.when - b.when)[0];
    if (!next) break;
    timers.splice(timers.indexOf(next), 1);
    now = Math.max(now, next.when);
    next.run();
    await settle();
  }
  now = end;
}
/** Numbers in a fixed order for a seed. */
export const dice = seed => () => {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};
/** Begins anew, with everything that is up to chance as `seed` has it. */
export function begin(seed) {
  timers = [];
  return (Math.random = dice(seed));
}
/** For the tests of this file, sources wait by this clock and are quiet. */
export function takeOverTime() {
  before(() => {
    AbortSignal.timeout = ms => {
      const controller = new AbortController();
      at(ms, () => controller.abort());
      return controller.signal;
    };
    Date.now = () => now;
    console.error = () => {};
  });
  after(() => {
    AbortSignal.timeout = real.timeout;
    Date.now = real.now;
    Math.random = real.random;
    console.error = real.error;
  });
}

/** Calls of a Logic that may crash: from then on none of them does or answers anything. */
export const throughWhile = (isAlive, call) => async (...args) => {
  const check = () => { if (!isAlive()) throw new Error('crashed'); };
  check();
  const answer = await call(...args);
  check();
  return answer;
};

/** Storage whose calls a test can make fail, wait, stay without an answer or run out of room. */
export function device(map = new Map()) {
  /** `odd` names what comes of a change: `lost` is an error, `false` an error though it was made; `mute` and `unheard` have no answer until `answer`, and only the second is made before that. */
  const mode = { fails: () => false, slow: 0, odd: () => undefined };
  /** Changes without an answer: by which window, and how each is made, if it is not made yet. */
  const open = new Set();
  const call = async (window, what, key, value) => {
    if (what === 'get') {
      if (mode.slow) await new Promise(resolve => at(mode.slow, resolve));
      if (mode.fails(what, key)) throw new Error('get failed');
      return structuredClone(map.get(key));
    }
    const given = structuredClone(value);
    const change = { window, make: () => (what === 'set' ? map.set(key, given) : map.delete(key)) };
    const answered = new Promise((resolve, reject) => Object.assign(change, { resolve, reject }));
    answered.catch(() => {});
    open.add(change);
    if (mode.slow) await Promise.race([answered, new Promise(resolve => at(mode.slow, resolve))]);
    if (!open.has(change)) return answered;
    const odd = mode.odd(what, key);
    const fails = mode.fails(what, key, value) || odd === 'lost';
    if (!fails && odd !== 'mute') {
      change.make();
      change.make = null;
    }
    if (odd === 'mute' || odd === 'unheard') return answered;
    open.delete(change);
    if (fails || odd === false) throw new Error(`${what} failed`);
  };
  // Each window has a handle of its own to the one store.
  const handle = (isAlive = () => true) => {
    const through = throughWhile(isAlive, (...args) => call(isAlive, ...args));
    return { get: key => through('get', key), set: (key, value) => through('set', key, value), delete: key => through('delete', key) };
  };
  return {
    map, mode, handle,
    /** What had no answer has one, and was made by then. */
    answer() {
      for (const change of open) {
        change.make?.();
        change.resolve();
      }
      open.clear();
    },
    /** The window goes: of what it has under way, each change is made or is not, as `isMade` says. */
    restart(window, isMade) {
      for (const change of [...open]) if (change.window === window) {
        open.delete(change);
        if (change.make && isMade()) change.make();
        change.reject(new Error('The app is gone.'));
      }
    },
    /** What a restart at this moment could find. */
    found(isMade) {
      const was = new Map(map);
      for (const { make } of open) if (make && isMade()) make();
      const now = structuredClone(map);
      map.clear();
      for (const [key, value] of was) map.set(key, value);
      return now;
    },
  };
}

export function server(text = '', version = '1') {
  const file = { text, version };
  const mode = { fails: false, slow: 0, forgets: false };
  const wait = async () => {
    if (mode.slow) await new Promise(resolve => at(mode.slow, resolve));
    if (mode.fails) throw new Error('offline');
  };
  return {
    file, mode,
    async load() { await wait(); return { ...file }; },
    /** `onWrite` hears what the drawing is written over. */
    async save({ text, baseVersion }, onWrite) {
      await wait();
      if (baseVersion !== file.version) return { status: 'conflict', remoteText: file.text, remoteVersion: file.version };
      onWrite?.(file.text);
      Object.assign(file, { text, version: String(Number(file.version) + 1) });
      if (mode.forgets) throw new Error('the answer was lost');
      return { status: 'saved', version: file.version };
    },
  };
}

/** The way of a board to Logic, on which messages are held back while `isSlow` and lost when it is cut. */
export function slowly(channel, way) {
  let isOver = false;
  let hears = () => {};
  const held = [];
  const release = () => { while (held.length && !isOver) hears(held.shift()); };
  const line = { release, cut: () => channel.close({ code: 'E_NETWORK', message: 'gone' }) };
  way.lines.add(line);
  const closed = channel.closed.then(reason => { isOver = true; way.lines.delete(line); return reason; });
  return {
    closed,
    send: message => { if (!way.drops?.(message)) channel.send(message); },
    close: error => channel.close(error),
    onData: handler => {
      hears = handler;
      return channel.onData(message => { way.heard?.push(message); if (way.isSlow || held.length) held.push(message); else handler(message); });
    },
  };
}

/**
 * The clock a source's pauses run on in a test: while a `wait` is under way, time goes to whatever is due next as soon
 * as nothing else is left to do. A short pause also passes without one, for what is awaited itself, and so does the
 * one a save waits for a silent page. Importing it puts `Date.now` and `AbortSignal.timeout` on it.
 */
const SHORT = 300;
const ASKED = 4_000;
/** Turns of the event loop without a new pause until nothing else is taken to be left. */
const QUIET = 30;
let now = Date.now();
let made = 0;
let waits = 0;
let isRunning = false;
const due = [];

let isResting = false;
const rest = (seen, turns) => {
  const short = due.filter(({ isShort }) => isShort).sort((a, b) => a.time - b.time)[0];
  if (waits > 0 || !short) {
    isResting = false;
    return;
  }
  if (made !== seen || turns < QUIET) {
    setImmediate(rest, made, made === seen ? turns + 1 : 0);
    return;
  }
  const { time } = short;
  for (const next of due.filter(each => each.time <= time).sort((a, b) => a.time - b.time || a.made - b.made)) {
    due.splice(due.indexOf(next), 1);
    now = Math.max(now, next.time);
    next.run();
  }
  setImmediate(rest, made, 0);
};

const settle = () => {
  if (waits > 0 || isResting || !due.some(({ isShort }) => isShort)) return;
  isResting = true;
  setImmediate(rest, made, 0);
};

const at = (ms, run, isWait) => {
  due.push({ time: now + ms, made: made++, run, isWait, isShort: !isWait && (ms <= SHORT || ms === ASKED) });
  if (isWait) waits += 1;
  if (waits > 0 && !isRunning) {
    isRunning = true;
    setImmediate(step);
  }
  settle();
};

function step() {
  if (waits === 0) {
    isRunning = false;
    settle();
    return;
  }
  due.sort((a, b) => a.time - b.time || a.made - b.made);
  const next = due.shift();
  now = Math.max(now, next.time);
  if (next.isWait) waits -= 1;
  next.run();
  setImmediate(step);
}

Date.now = () => now;
AbortSignal.timeout = ms => {
  const controller = new AbortController();
  at(ms, () => controller.abort(), false);
  return controller.signal;
};

export const wait = ms => new Promise(resolve => at(ms, resolve, true));

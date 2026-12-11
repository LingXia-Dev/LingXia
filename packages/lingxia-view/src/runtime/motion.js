// Development: state changed by timer or requestAnimationFrame tasks more than 10 times a second,
// for about a second, is motion done by hand. It is reported once per creating call site with
// the better tools; the timers themselves are never slowed.
import { page } from './state.js';
import { marksDropped } from './dropped.js';

const RATE = 10, SPAN_MS = 900;
let commits = [];
const warned = new Set();

/** Runs `task` (a timer or frame callback made at `site`), noting whether it changed state. */
export function watchMotion(kind, site, task) {
  if (!marksDropped()) return task();
  const before = page.updates.writes;
  try {
    return task();
  } finally {
    if (page.updates.writes !== before) noteCommit(kind, site);
  }
}

function noteCommit(kind, site) {
  const now = performance.now();
  commits.push(now);
  while (commits[0] < now - 1000) commits.shift();
  if (commits.length <= RATE || now - commits[0] < SPAN_MS) return;
  const key = site || kind;
  if (warned.has(key)) return;
  warned.add(key);
  commits = [];
  globalThis.__lingxiaWarn?.(`VIEW_PERF: ${kind} callbacks changed state over ${RATE} times a second for a second: for motion use the animation API (transition, animate-*, a spring), or draw in a canvas from requestAnimationFrame${site ? `\n${site}` : ''}`);
}

/** The call site creating a timer or frame callback: the stack below the runtime's own frame. */
export function creationSite() {
  if (!marksDropped()) return '';
  const lines = String(Error().stack ?? '').split('\n');
  // Past the message line (where the engine writes one) and the runtime's own two frames.
  return lines.filter(line => line.trim() && line.trim() !== 'Error').slice(2, 6).join('\n');
}

export function resetMotion() { commits = []; warned.clear(); }

// Optional SurfaceFlinger evidence during a steady scene. Independent of the
// perf verdict. Interval spacing alone cannot identify a cause such as GC.
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { setTimeout as delay } from 'node:timers/promises';
import { pathToFileURL } from 'node:url';
import { foregroundPackage } from './android-local.mjs';
import { androidTarget } from './android-target.mjs';

function identity(serial, packageId) {
  if (!/^[\w.:_-]+$/.test(serial ?? '') || !/^com\.lingxia\.example\.lxapp(?:\.quality)?\.dev$/.test(packageId)) {
    throw new Error('Expected an explicit Android serial and Showcase dev package');
  }
}

export function surface(list, packageId) {
  const layers = list.split(/\r?\n/).filter(line => line.startsWith('SurfaceView[' + packageId + '/')
    && /^[\w.$/\[\]@-]+\(BLAST\)#\d+$/.test(line));
  if (layers.length !== 1) throw new Error('Expected one Showcase BLAST SurfaceView');
  return layers[0];
}

function parse(raw) {
  const [header, ...rows] = raw.trim().split(/\r?\n/);
  if (!/^\d+$/.test(header) || +header < 1e6 || +header > 1e8) throw new Error('Invalid refresh interval');
  const times = [];
  for (const line of rows) {
    const row = /^\s*\d+\s+(\d+)\s+\d+\s*$/.exec(line);
    if (!row) throw new Error('Invalid SurfaceFlinger latency row');
    // actualPresentTime is the middle column. Empty and pending slots have no timestamp.
    const time = BigInt(row[1]);
    if (!time || time === 9223372036854775807n) continue;
    if (times.length && time <= times.at(-1)) throw new Error('Repeated or unordered present');
    times.push(time);
  }
  if (!times.length) throw new Error('No presented frames');
  return { period: Number(header), times };
}

export function cadence({ serial, packageId, before, after }) {
  identity(serial, packageId);
  const first = parse(before.raw);
  const last = parse(after.raw);
  if (first.period !== last.period || before.layer !== after.layer || surface(before.layer, packageId) !== before.layer) {
    throw new Error('Surface or refresh interval changed');
  }
  // Require overlap so reset, wrapped and stale buffers cannot look fresh.
  // Omit the first new frame's interval, which may start before capture.
  const start = last.times.indexOf(first.times.at(-1));
  const fresh = last.times.slice(start + 1);
  if (start < 0 || fresh.length < 3) throw new Error('Stale, disjoint or insufficient SurfaceFlinger samples');
  const durationMs = Number(fresh.at(-1) - fresh[0]) / 1e6;
  const refreshes = fresh.slice(1).map((t, i) => Math.round(Number(t - fresh[i]) / last.period));
  const slow = refreshes.flatMap((n, i) => n >= 3 ? [i] : []);
  const gaps = slow.slice(1).map((n, i) => n - slow[i]);
  return { diagnosticOnly: true, refreshMs: last.period / 1e6, durationMs,
    fps: refreshes.length * 1000 / durationMs, intervals: refreshes.length, refreshes,
    longIntervals: slow.length, framesBetweenLongIntervals: gaps };
}

async function capture(serial, packageId) {
  identity(serial, packageId);
  const target = androidTarget(serial);
  const shell = command => execFileSync('adb', ['-s', serial, 'shell', command],
    { encoding: 'utf8', timeout: 5000, maxBuffer: 4 << 20 });
  const read = () => {
    if (foregroundPackage(shell('dumpsys activity activities')) !== packageId) throw new Error('Wrong foreground app');
    const layer = surface(shell('dumpsys SurfaceFlinger --list'), packageId);
    return { layer, raw: shell("dumpsys SurfaceFlinger --latency '" + layer + "'") };
  };
  const before = read();
  // Leave room for adb latency before the 128-entry present history wraps.
  await delay(Math.min(1400, 64 * parse(before.raw).period / 1e6));
  return { serial, packageId, target, before, after: read() };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const args = process.argv.slice(2);
  if (args.length !== 2) throw new Error('Usage: android-cadence.mjs SERIAL PACKAGE | --replay trace.json');
  const trace = args[0] === '--replay' ? JSON.parse(readFileSync(args[1], 'utf8')) : await capture(...args);
  console.log(JSON.stringify({ ...trace, result: cadence(trace) }, null, 2));
}

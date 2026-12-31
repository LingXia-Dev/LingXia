// Reuse the page's budgets. A short frame time alone cannot prove that Logic
// and the compositor kept advancing through the five-second workload.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { attachment } from './device-attachment.mjs';
import { dataProgress } from '../../examples/lingxia-showcase/conformance/tests/perf-progress.ts';
import { DROPPED_SHARE, judgeFrames, judgeInput, judgeReveal, REVEAL_P95_MS } from '../../examples/lingxia-showcase/lxapp/components/perf-judge.ts';
import { verifiedOwner, assertionCount } from '../../examples/lingxia-showcase/conformance/tests/scripts/public-surface.mjs';
import { timedCases } from './showcase-plan.mjs';

const scenes = { 'PERF-DATA-001': 'data', 'PERF-STATE-001': 'state', 'PERF-TEXT-001': 'text', 'PERF-IMAGE-001': 'images' };
const positive = n => Number.isFinite(n) && n > 0;
const count = n => Number.isSafeInteger(n) && n >= 0;

function measure(row, read) {
  const { id, problems } = row;
  if (id === 'PERF-BRIDGE-002') {
    const { updateUs, pingMs } = read('bench');
    Object.assign(row, { updateUs, pingMs });
    if (!positive(updateUs) || !positive(pingMs.p95)) problems.push('missing bridge samples');
    return;
  }
  const nav = id === 'PERF-NAV-001';
  const m = read(nav ? 'pop-metrics' : 'metrics');
  if (m.profile !== 'release') problems.push('expected release core');
  if (nav) {
    row.revealP95 = m.revealMs?.p95;
    const pushes = read('push-first-present-ms');
    row.pushMax = Math.max(...pushes);
    if (!Number.isFinite(row.revealP95) || row.revealP95 < 0 || !(m.reveals > 2) || !judgeReveal(m).pass || pushes.length !== 3
        || !pushes.every(positive) || row.pushMax > REVEAL_P95_MS) problems.push('reveal budget');
    return;
  }
  if (!positive(m.refreshMs)) problems.push('missing refresh interval');
  if (id === 'PERF-TOUCH-001') {
    row.inputP95 = m.inputToPresent.ms?.p95;
    if (!(m.inputToPresent.count > 5) || !positive(row.inputP95) || !judgeInput(m).pass) problems.push('input budget');
    return;
  }
  const { samples, dropped, refreshMs, fps, stagesMs } = m;
  Object.assign(row, { samples, dropped, refreshMs, fps, frameP95: m.frameTimeMs?.p95,
    cpuP95: m.cpuMs?.p95, gpuP95: m.gpuMs?.p95, queueP95: m.queueMs?.p95,
    worker: stagesMs?.worker, viewEval: stagesMs?.viewEval, layout: stagesMs?.layout,
    lastComposite: m.composite && { draws: m.composite.draws, drawPixels: m.composite.drawPixels,
      backdropMisses: m.composite.backdropMisses, submits: m.composite.submits },
    gpuEncode: stagesMs?.gpuEncode, wait: stagesMs?.wait });
  if (!count(samples) || samples <= 5 || !count(dropped) || !positive(row.frameP95) || !judgeFrames(m).pass) {
    problems.push('frame budget or invalid samples');
  }
  if (id === 'PERF-FILL-001') {
    // The first three layers blur a moving gradient. A fast but flattened or
    // frozen frame must not hide missing work, nor an animation-long history.
    const layers = 3;
    const c = m.composite;
    const cache = m.backdropCache;
    row.backdropCache = cache;
    row.lookupUs = c?.lookupUs;
    if (c?.flattened !== 0 || !count(c.backdropHits) || !count(c.backdropMisses)
        || c.backdropHits + c.backdropMisses !== layers) problems.push('FILL backdrop layers');
    // A moving background normally refilters all three layers per frame.
    // Allow repeated presents, but require at least one filter per sample on average.
    if (!count(cache?.filtered) || cache.filtered < samples || !count(cache.cached)
        || cache.cached < layers || cache.cached > layers * 2) problems.push('FILL backdrop history');
  }
  if (scenes[id]) {
    const ticks = read('ticks-and-frames');
    row.tick = ticks.tick;
    if (ticks.scene !== scenes[id] || ticks.samples !== samples || ticks.windowMs !== m.windowMs
        || !Number.isFinite(m.windowMs) || m.windowMs < 5000 || !count(row.tick) || !row.tick) problems.push('inconsistent Logic sample');
    if (scenes[id] === 'data') {
      const progress = dataProgress(m, row.tick, 5000, DROPPED_SHARE);
      row.progress = progress.line;
      if (!progress.pass || read('data-progress').pass !== true) problems.push('DATA progress');
    }
  }
}

export function devicePerf(report, dir) {
  return timedCases.map(id => {
    const matches = report.cases.filter(c => c.id === id);
    const [item] = matches;
    const row = { id, status: item?.status ?? 'missing', problems: [] };
    try {
      if (matches.length !== 1 || !verifiedOwner(item) || !assertionCount(item)
          || !item.renderers?.includes('gpu') || item.act_dropped) row.problems.push('missing or unsuccessful case');
      if (matches.length === 1) measure(row, name => attachment(dir, item, name).data);
    } catch {
      row.problems.push('missing or invalid measurements');
    }
    return row;
  });
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const dir = process.argv[2];
  const report = JSON.parse(readFileSync(join(dir, 'report.json'), 'utf8'));
  const rows = devicePerf(report, dir);
  if (report.partial !== false || report.run_errors?.length || report.error || report.total !== report.cases.length
      || !['android', 'harmony'].includes(report.meta?.platform)) {
    console.error('Incomplete or unexpected device report');
    process.exitCode = 1;
  }
  console.log(JSON.stringify(rows, null, 2));
  if (rows.some(row => row.problems.length)) process.exitCode = 1;
}

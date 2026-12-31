import { attachment } from './device-attachment.mjs';
import { verifiedOwner } from '../../examples/lingxia-showcase/conformance/tests/scripts/public-surface.mjs';

const ordered = (...events) => events.every((event, i) =>
  Number.isInteger(event?.sequence) && event.sequence > (i ? events[i - 1].sequence : 0));

function orientation(item) {
  const values = item.assertions.filter(a => a.matcher === 'toBe');
  const go = item.steps.find(s => s.name === 'nav.go' && s.detail === 'wifi');
  const back = item.steps.find(s => s.name === 'gesture.swipe back');
  return values.length === 6 && ['false', '8', 'true', '2', 'false', '8'].every((v, i) =>
    values[i].actual === v && values[i].expected === v)
    && ordered(values[0], values[1], go, values[2], values[3], back, values[4], values[5]);
}

function pull(item, read) {
  const swipes = item.steps.filter(s => s.name === 'gesture.swipe pull');
  const counts = item.assertions.filter(a => a.matcher === 'toBeGreaterThanOrEqual' && a.expected === '3');
  const idle = item.assertions.filter(a => a.matcher === 'toBe' && a.actual === '"idle"');
  if (!ordered(swipes[0], idle[0], swipes[1], idle[1])) return false;
  const changed = (a, b, threshold) => a.some((v, i) => Math.abs(v - b[i]) > threshold);
  return [0, 1].every(i => {
    const entry = read('refresh-strip-' + (i + 1) + '.json');
    const { top, scale, ring, controls, baseline, frames } = entry.data;
    const pixels = frames.at(-1);
    const points = [...ring, ...controls];
    if (!ordered(swipes[i], counts[i], entry, idle[i]) || ![top, scale].every(n => Number.isFinite(n) && n > 0)
        || ring.length !== 24 || controls.length !== 5 || new Set(points.map(String)).size !== 29
        || !points.every(p => p.length === 2 && p.every(n => Number.isInteger(n) && n >= 0))
        || ![baseline, ...frames].every(row =>
          row.length === 29 && row.every(p => p.length === 3 && p.every(v => Number.isInteger(v) && v >= 0 && v <= 255)))) return false;
    // Tie the last successful poll's count to the actual compositor pixels.
    const bg = pixels[24];
    const ink = pixels.slice(0, 24).filter((p, j) => changed(p, bg, 32) && changed(p, baseline[j], 32));
    return ink.length >= 3 && counts[i].actual === String(ink.length) && pixels.slice(24).every(p => !changed(p, bg, 24));
  });
}

function tabs(item, read) {
  const entry = read('native-tab-states');
  const taps = item.steps.filter(s => s.name.startsWith('chrome.tap '));
  const modes = item.assertions.filter(a => a.matcher === 'toBe' && a.actual === '"immersive"');
  if (taps[0]?.name !== 'chrome.tap api' || taps[1]?.name !== 'chrome.tap home'
      || !ordered(modes[0], taps[0], modes[1], taps[1], modes[2], entry)) return false;
  const box = bounds => bounds.length === 4 && bounds.every(Number.isFinite)
    && bounds[0] < bounds[2] && bounds[1] < bounds[3];
  return entry.data.length === 3 && entry.data.every(({ page, selected, tabs, title, surface }, i) => {
    const [, top, , bottom] = surface;
    return box(surface) && selected === i % 2 && page === (selected ? 'api' : 'home')
      && tabs.length === 2 && ['Home', '首页'].includes(tabs[0].text) && ['API', '接口'].includes(tabs[1].text)
      && tabs.every(t => t.type === 'Text' && box(t.bounds) && t.bounds[1] > (top + bottom) / 2 && t.bounds[3] <= bottom)
      && (selected ? title?.text === tabs[1].text && item.assertions.some(a =>
        a.matcher === 'toBe' && a.actual === JSON.stringify(title.text) && ordered(modes[1], a, taps[1])) : !title);
  });
}

function video(item, read) {
  const enter = read('enter-frames');
  const exit = read('exit-frames');
  const ratios = item.assertions.filter(a => a.matcher === 'toBeLessThan' && a.expected === '0.03');
  if (!ordered(enter, exit, ratios[0])) return false;
  // The test records the exact frame as the aspect assertion message. Only
  // partially clipped, tilted exit frames are excluded from that assertion.
  let index = 0;
  for (const entry of [enter, exit]) {
    const frames = entry.data;
    const wide = f => f.width > f.height;
    const turned = frames.filter(f => wide(f) === (entry === enter));
    if (wide(frames[0]) === wide(frames.at(-1)) || turned.length < 3 || turned.at(-1) !== frames.at(-1)) return false;
    if (entry === enter && !turned.some(f => Math.abs(f.rotation) > 1
        || Math.abs(f.pictureWidth / frames.at(-1).pictureWidth - 1) > 0.1)) return false;
    for (const f of frames) {
      if (![f.width, f.height, f.pictureWidth, f.pictureHeight].every(n => Number.isFinite(n) && n > 0)
          || f.width === f.height || !Number.isFinite(f.rotation) || typeof f.touchesEdge !== 'boolean') return false;
      if (entry === exit && !wide(f) && f !== frames.at(-1) && f.touchesEdge && Math.abs(f.rotation) > 1) continue;
      const assertion = ratios[index++];
      if (assertion?.message !== JSON.stringify(f) || !(Number(assertion.actual) >= 0 && Number(assertion.actual) < 0.03)) return false;
    }
  }
  return index === ratios.length;
}

const checks = {
  'HARMONY-PAGE-ORIENTATION-001': orientation,
  'HARMONY-PULL-GESTURE-001': pull,
  'HARMONY-TAB-GESTURE-001': tabs,
  'HARMONY-VIDEO-ROTATION-001': video,
};

export function harmonyEvidenceProblems(report, runDirectory, ids = Object.keys(checks)) {
  return Object.keys(checks).filter(id => ids.includes(id)).filter(id => {
    try {
      const matches = report.cases.filter(c => c.id === id);
      const [item] = matches;
      return report.meta?.platform !== 'harmony' || matches.length !== 1 || !verifiedOwner(item)
        || item.attempt !== 0 || !item.renderers?.includes('gpu') || item.act_dropped > 0
        || !item.assertions.every(a => a.passed === true) || !item.steps.every(s => s.status === 'passed')
        || !checks[id](item, name => attachment(runDirectory, item, name));
    } catch {
      return true;
    }
  });
}

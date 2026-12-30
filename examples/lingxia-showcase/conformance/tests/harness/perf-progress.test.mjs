import assert from 'node:assert/strict';
import test from 'node:test';
import { dataProgress } from '../perf-progress.ts';

const progress = (ticks, samples, changed, repeated, refreshMs = 1000 / 60) => dataProgress({
  samples, refreshMs, stagesMs: changed == null ? null : {
    byRevision: { changed: { frames: changed }, repeated: { frames: repeated } },
  },
}, ticks, 5000, 0.1);

test('DATA rejects smooth redraws of a slow anchor even on a host without revisions', () => {
  // Nova 13 before and after suppressing the redundant image completion.
  assert.equal(progress(156, 298).pass, false);
  assert.equal(progress(293, 298, 294, 3).pass, true);
  assert.equal(progress(293, 298, 147, 150).pass, false);
});

test('DATA needs both delivered frames and Logic work over the entire drive', () => {
  assert.equal(progress(300, 7, 6, 0).pass, false);
  assert.equal(progress(300, 298, 0, 0).pass, false);
  assert.equal(progress(300, 298, 294, 3, null).pass, false);
  assert.equal(progress(590, 600, 510, 1, 1000 / 120).pass, true);
  assert.equal(progress(300, 300, 299, 0, 1000 / 120).pass, false);
});

test('bounded history does not extrapolate a burst or cap the Logic counter', () => {
  assert.equal(progress(590, 600, 456, 55, 1000 / 120).pass, true);
  assert.equal(progress(590, 600, 450, 61, 1000 / 120).pass, false);
  assert.equal(progress(1799, 1200, 510, 1, 1000 / 360).pass, true);
  assert.equal(progress(1200, 1200, 510, 1, 1000 / 360).pass, false);
});

import type { TestMetrics } from '@lingxia/test';

// DATA moves the anchor on every flush. Idle time can hide gaps in frameTimeMs,
// and an image completion can present the previous anchor again.
// FrameStats keeps at most 1200 records. The Logic counter is uncapped.
const FRAME_HISTORY = 1200;

export function dataProgress(metrics: Pick<TestMetrics, 'refreshMs' | 'samples' | 'stagesMs'>,
  ticks: number, durationMs: number, droppedShare: number) {
  const interval = metrics.refreshMs;
  const minimum = interval && interval > 0 ? Math.floor(durationMs / interval * (1 - droppedShare)) : null;
  const revisions = metrics.stagesMs?.byRevision;
  const changed = revisions?.changed.frames ?? 0;
  const repeated = revisions?.repeated.frames ?? 0;
  // The shorter stage history gives a lower bound on repeats. Don't
  // extrapolate a burst in that tail to the entire run.
  const pairs = changed + repeated;
  const advancing = !revisions || (pairs > 0 && repeated <= (metrics.samples - 1) * droppedShare);
  const pass = minimum !== null && ticks >= minimum && metrics.samples >= Math.min(FRAME_HISTORY, minimum) && advancing;
  const line = `DATA ${ticks} ticks · ${metrics.samples} samples · tick minimum ${minimum ?? 'unknown refresh'}`
    + (revisions ? ` · observed repeats ${repeated}/${pairs}` : ' · revisions unavailable');
  return { pass, line };
}

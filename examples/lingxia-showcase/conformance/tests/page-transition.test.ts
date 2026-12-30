import { expect, test } from '@lingxia/test';
import type { PageTransition } from '@lingxia/logic/automation';
import { runtimePlatform } from '@lingxia/test/showcase/helpers/platform.js';

// The host slide lasts 300 ms; host scheduling adds a little on either side.
const SLIDE_MS = [250, 600] as const;
// A 300 ms slide spans 18 display frames at 60 Hz; fewer than half moving is a visible stutter.
const MIN_MOVING_FRAMES = 9;

const slid = (slide: PageTransition, kind: PageTransition['kind']) => {
  expect(slide.kind).toBe(kind);
  expect(slide.durationMs!).toBeGreaterThanOrEqual(SLIDE_MS[0]);
  expect(slide.durationMs!).toBeLessThanOrEqual(SLIDE_MS[1]);
  expect(slide.movingFrames).toBeGreaterThanOrEqual(MIN_MOVING_FRAMES);
  // The page starts moving on the slide's first frames, not after a stall.
  expect(slide.firstMoveMs!).toBeLessThanOrEqual(100);
};

test('a push and a pop slide the GPU page on every display frame', {
  id: 'CHROME-PUSH-POP-001', covers: ['lx.nav.go', 'lx.nav.back'],
  start: { page: 'view' },
}, async (t) => {
  const app = t.app;
  const platform = await runtimePlatform(app);
  if (!['harmony', 'android'].includes(platform)) t.skip(`${platform} does not report page slides`);

  // Push immediately: the outgoing tab's pending presentation callback
  // must not dismiss the push cover when it is paused.
  const target = await app.nav.go({ page: 'motion-target' });
  expect(target.instanceId).toBeTruthy();
  const { view } = await app.page({ instanceId: target.instanceId! });
  const pushed = await t.waitFor(() => view.metrics(), { until: m => m.transition?.durationMs != null });
  await t.attach('push', pushed.transition);
  slid(pushed.transition!, 'push');
  await expect(view.testId('motion-target-body')).toBeVisible();

  const before = (await app.metrics({ page: 'view' })).transition?.atMs ?? -1;
  await app.nav.back();
  const popped = await t.waitFor(() => app.metrics({ page: 'view' }), {
    until: m => m.transition?.kind === 'pop' && m.transition.atMs !== before && m.transition.durationMs != null,
  });
  await t.attach('pop', popped.transition);
  slid(popped.transition!, 'pop');
  await expect(app.view.testId('view-index')).toBeVisible();
});

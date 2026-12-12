import { expect, test } from '@lingxia/test';

type Fixture = Parameters<Parameters<typeof test>[2]>[0];
type Locator = ReturnType<Fixture['app']['view']['testId']>;

/** The WebGPU canvas drew a scene: its middle band, clear of the HUD, is more than one colour. */
export async function drawsContent(t: Fixture, canvas: Locator) {
  const view = t.app.view;
  // Opening the context can precede the compositor's first frame.
  await t.waitFor(async () => (await view.metrics()).webgpu?.canvases.some(c => c.frames >= 2), { timeout: 5000 });
  const [box, viewport, shot] = await Promise.all([canvas.boundingBox(), view.viewport(), view.screenshot()]);
  const scale = shot.width / viewport.width;
  const top = box.y + box.height * 0.3;
  // Whole image pixels: the matcher takes an integer rectangle.
  const x = Math.ceil((box.x - viewport.left) * scale), y = Math.ceil((top - viewport.top) * scale);
  const region = { x, y, width: Math.min(shot.width - x, Math.floor(box.width * scale)), height: Math.floor(box.height * 0.4 * scale) };
  await expect(shot).toShowContent({ scale, region });
}

/** Frame pacing over the last two seconds; the 60 fps bar holds for a release build only. */
export async function holdsFrameRate(t: Fixture, page: string) {
  // Past the first frames, whose pipeline compiles are not the steady rate.
  await new Promise(resolve => setTimeout(resolve, 3000));
  const metrics = await t.app.metrics({ page, windowMs: 2000 });
  await t.attach('frames', { fps: metrics.fps, cpuMs: metrics.cpuMs, dropped: metrics.dropped, profile: metrics.profile });
  expect(metrics.frames).toBeGreaterThan(10);
  if (metrics.profile === 'release') expect(metrics.fps ?? 0).toBeGreaterThanOrEqual(55);
}

/**
 * Loses the canvas's GPU device once: the page's disposer runs, a new context opens it again, and it
 * draws. `opened` is how long the page may take to build its scene again.
 */
export async function survivesDeviceLoss(t: Fixture, canvas: Locator, name: string, opened = 20_000) {
  const lost = await t.app.view.loseDevice(canvas);
  await t.attach('lost', lost);
  expect(lost.canvases).toContain(name);
  await expect(canvas).toHaveAttribute('data-state', 'open', { timeout: opened });
  await drawsContent(t, canvas);
  // the page lost its device once and holds a single replacement
  const { webgpu } = await t.app.view.metrics();
  expect(webgpu?.lostTotal).toBe(1);
  expect(webgpu?.devices).toBe(1);
}

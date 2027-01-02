import { expect, test } from '@lingxia/test';
import { harmonyDevice } from '@lingxia/test/showcase/helpers/harmony-device.js';
import { videoWindow } from './video-window';
import { settledBox, surface } from './harmony-screen';

test('the picture keeps its aspect throughout full-screen rotation in both directions', {
  id: 'HARMONY-VIDEO-ROTATION-001', covers: ['view:video'],
  requires: { args: ['harmonyDevice'] }, reason: 'samples the Harmony compositor through a real tap',
  start: { page: 'video' }, timeout: 90_000,
}, async t => {
  const view = t.app.view;
  const hero = view.testId('video-hero');
  const [width, height] = await t.waitFor(async () => (await hero.getAttribute('data-size') ?? '').split('x').map(Number),
    { until: ([w, h]) => w > 0 && h > 0 });
  const layer = view.testId('video-hero-controls-fullscreen-view');
  const device = harmonyDevice(t);
  const window = await videoWindow(t);
  const initialRequest = await device.requestedOrientation();
  const wide = window.full(true);
  const rotates = wide !== window.inline;
  const entry = view.testId('video-hero-controls-fullscreen');
  await entry.scrollIntoView();
  await settledBox(t, entry);
  // The bar below a wide inline picture can only fit by scrolling its top behind the title.
  const inline = await hero.boundingBox();
  const area = (await t.app.metrics()).contentArea?.area;
  if (!area) throw new Error('no inline content area');
  const visible = Math.min(inline.y + inline.height, area.top + area.height) - Math.max(inline.y, area.top);
  const aspect = width / height;
  expect(Math.abs(inline.width / inline.height / aspect - 1)).toBeLessThan(0.03);
  for (const enter of [true, false]) {
    const { left, top, scale } = await surface(t);
    if (!enter) {
      const chrome = view.testId('video-hero-controls-full-chrome');
      if (await chrome.opacity() < 1) {
        await view.testId('video-hero-controls-full-surface').click();
        await expect.poll(() => chrome.opacity()).toBe(1);
      }
    }
    const button = enter ? entry : view.testId('video-hero-controls-full-fullscreen');
    const box = await button.boundingBox();
    const frames = await device.videoRotation(Math.round(left + (box.x + box.width / 2) * scale),
      Math.round(top + (box.y + box.height / 2) * scale));
    await t.attach(enter ? 'enter-frames' : 'exit-frames', frames);
    expect(frames[0].width > frames[0].height).toBe(enter ? window.inline : wide);
    const expected = enter ? wide : window.inline;
    const settled = frames.filter(f => (f.width > f.height) === expected);
    expect(settled.length).toBeGreaterThan(2);
    const final = frames[frames.length - 1];
    expect(final.width > final.height).toBe(expected);
    await window.check(expected);
    const landscape = 2;
    await expect.poll(device.requestedOrientation).toBe(enter && window.phone ? landscape : initialRequest);
    if (!rotates) {
      expect(settled.length, 'the window keeps its shape throughout').toBe(frames.length);
    } else if (enter) {
      // A portrait screenshot and a settled landscape screenshot alone miss
      // the old buffer that ArkUI briefly presents in the new window.
      expect(settled.some(f => Math.abs(f.rotation) > 1 ||
        Math.abs(f.pictureWidth / final.pictureWidth - 1) > 0.1), 'sampled a transition frame').toBe(true);
    }
    for (const frame of frames) {
      expect(frame.pictureWidth).toBeGreaterThan(0);
      expect(frame.pictureHeight).toBeGreaterThan(0);
      if (!rotates) expect(Math.abs(frame.rotation)).toBeLessThanOrEqual(1);
      // Only a matching crop of the measured inline box can stand in for a whole picture.
      const step = Math.max(1, Math.floor(Math.min(frame.width, frame.height) / 320));
      const inlineFrame = visible < inline.height && Math.abs(frame.rotation) <= 1
        && Math.abs(frame.pictureWidth - inline.width * scale) <= step + 1
        && Math.abs(frame.pictureHeight - visible * scale) <= step + 1;
      if (inlineFrame && !(enter && frame === final)) continue;
      // During the return a tilted inline card can extend past the screen.
      const cropped = rotates && !enter && frame.height > frame.width && frame.touchesEdge && Math.abs(frame.rotation) > 1;
      if (cropped && frame !== final) continue;
      const ratio = frame.pictureWidth / frame.pictureHeight;
      // The title bar comes and goes a moment apart from the page and covers the top
      // meanwhile, never more than its own height.
      const still = [frames[0], final].find(f => Math.abs(frame.pictureWidth - f.pictureWidth) <= step + 1);
      const hidden = still ? still.pictureHeight - frame.pictureHeight : 0;
      if (!rotates && frame !== final && hidden > 0 && hidden <= area.top * scale + step + 1) continue;
      expect(Math.abs(ratio / aspect - 1), JSON.stringify(frame)).toBeLessThan(0.03);
    }
    if (enter) await expect(layer).toBeVisible();
    else await expect(layer).not.toBeAttached();
  }
});

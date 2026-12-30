import { expect, test } from '@lingxia/test';
import { harmonyDevice } from '@lingxia/test/showcase/helpers/harmony-device.js';
import { surface } from './harmony-screen';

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
  const turns = [];
  for (const enter of [true, false]) {
    const { left, top, scale } = await surface(t);
    if (!enter) {
      const chrome = view.testId('video-hero-controls-full-chrome');
      if (await chrome.opacity() < 1) {
        await view.testId('video-hero-controls-full-surface').click();
        await expect.poll(() => chrome.opacity()).toBe(1);
      }
    }
    const button = view.testId(enter ? 'video-hero-controls-fullscreen' : 'video-hero-controls-full-fullscreen');
    const box = await button.boundingBox();
    const frames = await device.videoRotation(Math.round(left + (box.x + box.width / 2) * scale),
      Math.round(top + (box.y + box.height / 2) * scale));
    await t.attach(enter ? 'enter-frames' : 'exit-frames', frames);
    expect(frames[0].height > frames[0].width).toBe(enter);
    const turned = frames.filter(f => (f.width > f.height) === enter);
    expect(turned.length).toBeGreaterThan(2);
    const final = frames[frames.length - 1];
    expect(final.width > final.height).toBe(enter);
    if (enter) {
      // A portrait screenshot and a settled landscape screenshot alone miss
      // the old buffer that ArkUI briefly presents in the new window.
      expect(turned.some(f => Math.abs(f.rotation) > 1 ||
        Math.abs(f.pictureWidth / final.pictureWidth - 1) > 0.1), 'sampled a transition frame').toBe(true);
    }
    for (const frame of frames) {
      expect(frame.pictureWidth).toBeGreaterThan(0);
      expect(frame.pictureHeight).toBeGreaterThan(0);
      // The inline player returns before the exit rotation finishes. Where
      // the screen cuts through a tilted card, only part of its picture is
      // measurable. Keep those samples as evidence, but not as full bounds.
      const cropped = !enter && frame.height > frame.width && frame.touchesEdge && Math.abs(frame.rotation) > 1;
      if (!cropped || frame === final) turns.push(frame);
    }
    if (enter) await expect(layer).toBeVisible();
    else await expect(layer).not.toBeAttached();
  }
  for (const frame of turns) {
    const ratio = frame.pictureWidth / frame.pictureHeight;
    expect(Math.abs(ratio / (width / height) - 1), JSON.stringify(frame)).toBeLessThan(0.03);
  }
});

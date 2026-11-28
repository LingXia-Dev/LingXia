import { expect, test } from '@lingxia/test';
import { decodePng } from './png.js';

type Fixture = Parameters<Parameters<typeof test>[2]>[0];

const upright = async (view: { viewport(): Promise<{ width: number; height: number }> }) => {
  const area = await view.viewport();
  return area.height > area.width;
};

/** The full-screen picture's width over height: the longest lit run across the window's middle row
 * and column. The ground around it (black bars, the media canvas) stays dark; the controls over that
 * ground are short runs of their own. */
const pictureAspect = async (t: Fixture) => {
  const shot = await decodePng((await t.app.view.screenshot()).base64);
  const longest = (length: number, lit: (i: number) => boolean) => {
    let best = 0, run = 0;
    for (let i = 0; i < length; i++) {
      run = lit(i) ? run + 1 : 0;
      best = Math.max(best, run);
    }
    return best;
  };
  const bright = (x: number, y: number) => Math.max(...shot.at(x, y)) > 40;
  const width = longest(shot.width, x => bright(x, shot.height >> 1));
  const height = longest(shot.height, y => bright(shot.width >> 1, y));
  return width / height;
};

/** The ground around the full-screen picture is one near-black, from the letterbox out to every
 * window edge, safe areas included: no page canvas and no second black at the edges. */
const expectGround = async (t: Fixture) => {
  const shot = await decodePng((await t.app.view.screenshot()).base64);
  const lit = (x: number, y: number) => Math.max(...shot.at(x, y)) > 40;
  const [mx, my] = [shot.width >> 1, shot.height >> 1];
  const span = (length: number, at: (i: number) => boolean) => {
    let first = 0;
    while (first < length && !at(first)) first++;
    let last = length - 1;
    while (last > first && !at(last)) last--;
    return [first, last];
  };
  const [x0, x1] = span(shot.width, x => lit(x, my));
  const [y0, y1] = span(shot.height, y => lit(mx, y));
  // Each side the picture leaves open: its window edge, and the ground just outside the picture.
  const samples: [string, number, number][] = [];
  if (x0 > 2) samples.push(['left edge', 1, my], ['left of the picture', x0 - 2, my]);
  if (x1 < shot.width - 3) samples.push(['right edge', shot.width - 2, my], ['right of the picture', x1 + 2, my]);
  if (y0 > 2) samples.push(['top edge', mx, 1], ['above the picture', mx, y0 - 2]);
  if (y1 < shot.height - 3) samples.push(['bottom edge', mx, shot.height - 2], ['below the picture', mx, y1 + 2]);
  expect(samples.length, 'the picture leaves some ground').toBeGreaterThan(0);
  const ground = shot.at(samples[0][1], samples[0][2]);
  for (const [where, x, y] of samples) {
    const pixel = shot.at(x, y);
    expect(Math.max(...pixel), `${where} is dark: ${pixel}`).toBeLessThanOrEqual(24);
    expect(Math.max(...pixel.map((v, i) => Math.abs(v - ground[i]))), `${where} matches the ground: ${pixel} vs ${ground}`).toBeLessThanOrEqual(4);
  }
};

/** The clip's own aspect, once its player has read the size. */
const clipAspect = async (t: Fixture, testId: string) => {
  const size = async () => (await t.app.view.testId(testId).getAttribute('data-size') ?? '').split('x').map(Number);
  const [width, height] = await t.waitFor(size, { until: ([w, h]) => w > 0 && h > 0 });
  return width / height;
};

/** Fitted, never stretched: within 1% of the clip's aspect once the window has settled. A read
 * decodes a whole screenshot, which takes a slow phone half a minute. */
const expectFitted = async (t: Fixture, aspect: number) => {
  await t.waitFor(() => pictureAspect(t), { until: drawn => Math.abs(drawn / aspect - 1) <= 0.01, timeout: 90_000 });
};

// A phone turns for a wide full-screen picture; a tall one keeps it upright, and leaving changes nothing.
test('a portrait full-screen video keeps the window upright', { start: { page: 'video' }, requires: { input: ['touch'] }, timeout: 150_000 }, async (t) => {
  const view = t.app.view;
  expect(await upright(view)).toBe(true);
  await view.testId('video-portrait-controls-play').click();
  await view.testId('video-portrait-controls-fullscreen').click();
  const layer = view.testId('video-portrait-controls-fullscreen-view');
  await expect(layer).toBeVisible();
  // Give a wrong turn the time a right one takes.
  await new Promise<void>(resolve => setTimeout(resolve, 1500));
  expect(await upright(view)).toBe(true);
  const area = await view.viewport();
  const box = await layer.boundingBox();
  expect(box.height).toBeGreaterThanOrEqual(area.height - 1);
  await expectFitted(t, await clipAspect(t, 'video-portrait'));
  await expectGround(t);
  await view.testId('video-portrait-controls-full-fullscreen').click();
  await expect(layer).not.toBeAttached();
  await new Promise<void>(resolve => setTimeout(resolve, 1000));
  expect(await upright(view)).toBe(true);
});

test('a wide full-screen video turns the window and is drawn at its own aspect', { start: { page: 'video' }, requires: { input: ['touch'] }, timeout: 150_000 }, async (t) => {
  const view = t.app.view;
  expect(await upright(view)).toBe(true);
  const aspect = await clipAspect(t, 'video-hero');
  const hero = view.testId('video-hero');
  const { y } = await hero.boundingBox();
  await view.testId('video-hero-controls-fullscreen').click();
  const layer = view.testId('video-hero-controls-fullscreen-view');
  await expect(layer).toBeVisible();
  await t.waitFor(() => upright(view), { until: tall => !tall });
  await expectFitted(t, aspect);
  await expectGround(t);
  await view.testId('video-hero-controls-full-fullscreen').click();
  await expect(layer).not.toBeAttached();
  await t.waitFor(() => upright(view), { until: tall => tall });
  // The page under the full screen comes back where it was.
  await t.waitFor(async () => (await hero.boundingBox()).y, { until: at => Math.abs(at - y) < 1 });
});

// Full screen is the whole window: the host's nav bar and the system bars give way, and come back after.
test('a full-screen video takes the whole window and gives it back on leaving', { start: { page: 'video' }, requires: { input: ['touch'] } }, async (t) => {
  const view = t.app.view;
  const page = view.testId('video-page');
  const nav = () => t.app.chrome.elements({ scope: 'navigationBar' });
  const top = async () => [Number(await page.getAttribute('data-inset-top')), Number(await page.getAttribute('data-safe-top'))];
  const [inset, safe] = await top();
  expect((await nav()).length, 'the nav bar shows inline').toBeGreaterThan(0);
  expect(inset, 'the nav bar and status bar sit over the page top').toBeGreaterThan(safe);
  await view.testId('video-portrait-controls-play').click();
  await view.testId('video-portrait-controls-fullscreen').click();
  const layer = view.testId('video-portrait-controls-fullscreen-view');
  await expect(layer).toBeVisible();
  await t.waitFor(nav, { until: items => items.length === 0 });
  // No bar is left over the top. The status bar hides too, though a notch keeps its safe area.
  await t.waitFor(top, { until: ([i, s]) => i === s && s <= safe });
  const area = await t.app.chrome.viewport();
  const box = await layer.boundingBox();
  expect(box.height).toBeGreaterThanOrEqual(area.height - 1);
  await view.testId('video-portrait-controls-full-fullscreen').click();
  await expect(layer).not.toBeAttached();
  await t.waitFor(nav, { until: items => items.length > 0 });
  await t.waitFor(top, { until: ([i, s]) => i === inset && s === safe });
});

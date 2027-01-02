import { expect, test } from '@lingxia/test';
import { harmonyDevice } from '@lingxia/test/showcase/helpers/harmony-device.js';
import { decodePng } from './png.js';
import { videoWindow } from './video-window';
import { pressBar } from './press.js';

type Fixture = Parameters<Parameters<typeof test>[2]>[0];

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

async function checkPicture(t: Fixture, clip: 'video-portrait' | 'video-hero') {
  const view = t.app.view;
  const window = await videoWindow(t);
  const request = t.arg('harmonyDevice', { required: false }) ? harmonyDevice(t).requestedOrientation : undefined;
  const initial = await request?.();
  const button = view.testId(`${clip}-controls-fullscreen`);
  if (clip === 'video-portrait') await view.testId('video-portrait-controls-play').click();
  const aspect = await clipAspect(t, clip);
  expect(aspect > 1).toBe(clip === 'video-hero');
  // A wide inline picture can put its controls below the fold.
  await button.scrollIntoView();
  const video = view.testId(clip);
  const { y } = await video.boundingBox();
  await button.click();
  const layer = view.testId(`${clip}-controls-fullscreen-view`);
  await expect(layer).toBeVisible();
  const full = window.full(aspect > 1);
  // Give a wrong turn the time a right one takes.
  if (full === window.inline) await new Promise<void>(resolve => setTimeout(resolve, 1500));
  await window.check(full);
  if (request) {
    const portrait = 1, landscape = 2;
    await expect.poll(request).toBe(window.phone ? (aspect > 1 ? landscape : portrait) : initial);
  }
  const area = await view.viewport();
  const box = await layer.boundingBox();
  expect(box.width).toBeGreaterThanOrEqual(area.width - 1);
  expect(box.height).toBeGreaterThanOrEqual(area.height - 1);
  await expectFitted(t, aspect);
  await expectGround(t);
  await window.check(full);
  await pressBar(view, clip, 'fullscreen');
  await expect(layer).not.toBeAttached();
  if (full === window.inline) await new Promise<void>(resolve => setTimeout(resolve, 1000));
  await window.check(window.inline);
  if (request) await expect.poll(request).toBe(initial);
  await t.waitFor(async () => (await video.boundingBox()).y, { until: at => Math.abs(at - y) < 1 });
}

test('a portrait full-screen video fits the window and turns only a phone', { start: { page: 'video' }, requires: { input: ['touch'] }, timeout: 150_000 }, async (t) => {
  await checkPicture(t, 'video-portrait');
});

test('a wide full-screen video fits the window and turns only a phone', { start: { page: 'video' }, requires: { input: ['touch'] }, timeout: 150_000 }, async (t) => {
  await checkPicture(t, 'video-hero');
});

// Full screen is the whole window: the host's nav bar and the system bars give way, and come back after.
test('a full-screen video takes the whole window and gives it back on leaving', { start: { page: 'video' }, requires: { input: ['touch'] } }, async (t) => {
  const view = t.app.view;
  const window = await videoWindow(t);
  const page = view.testId('video-page');
  const nav = () => t.app.chrome.elements({ scope: 'navigationBar' });
  const top = async () => [Number(await page.getAttribute('data-inset-top')), Number(await page.getAttribute('data-safe-top'))];
  const [inset, safe] = await top();
  const before = (await t.app.metrics()).contentArea?.area;
  const viewport = await view.viewport();
  const side = before ? Math.max(before.left, viewport.width - before.left - before.width) : 0;
  const safeLimit = window.inline !== window.full(false) ? Math.max(safe, side) : safe;
  expect((await nav()).length, 'the nav bar shows inline').toBeGreaterThan(0);
  expect(inset, 'the nav bar and status bar sit over the page top').toBeGreaterThan(safe);
  await view.testId('video-portrait-controls-play').click();
  await view.testId('video-portrait-controls-fullscreen').click();
  const layer = view.testId('video-portrait-controls-fullscreen-view');
  await expect(layer).toBeVisible();
  await window.check(window.full(false));
  await t.waitFor(nav, { until: items => items.length === 0 });
  // Only a cutout remains. A turn can bring one from the side to the top.
  await t.waitFor(top, { until: ([i, s]) => i === s && s <= safeLimit });
  await t.waitFor(async () => {
    const area = await t.app.chrome.viewport();
    const box = await layer.boundingBox();
    return box.width >= area.width - 1 && box.height >= area.height - 1;
  }, { until: covers => covers });
  await pressBar(view, 'video-portrait', 'fullscreen');
  await expect(layer).not.toBeAttached();
  await window.check(window.inline);
  await t.waitFor(nav, { until: items => items.length > 0 });
  await t.waitFor(top, { until: ([i, s]) => i === inset && s === safe });
});

/** Cells of the page's content area that look different in the window than in the page's own
 * frame, as a fraction. A picture left over the page (a stale cover) differs nearly everywhere;
 * the clip moving between the two shots differs in a few cells. */
const windowMismatch = async (t: Fixture) => {
  // A rotation hands the page its new viewport a frame before it draws there: wait for that frame.
  const { ownShot, viewport } = await t.waitFor(async () => (
    { viewport: await t.app.view.viewport(), ownShot: await t.app.view.screenshot() }
  ), { until: ({ viewport, ownShot }) => (viewport.height > viewport.width) === (ownShot.height > ownShot.width) });
  // Both shots before either decode, the window's right after: it snapshots at once and packs
  // after, so a playing clip moves as little as possible between them.
  const hostShot = await t.automation.lxapps.screenshot();
  const host = await decodePng(hostShot.base64);
  const own = await decodePng(ownShot.base64);
  const { contentArea: content } = await t.app.metrics();
  const scale = own.width / viewport.width;
  // The page sits at the window's bottom right, below any bar the host keeps out of its frame.
  const [dx, dy] = [host.width - own.width, host.height - own.height];
  if (dx < 0 || dy < 0 || !content) throw new Error(`the window (${host.width}x${host.height}) cannot hold the page (${own.width}x${own.height})`);
  const area = { x: content.area.left * scale, y: content.area.top * scale, w: content.area.width * scale, h: content.area.height * scale };
  const [columns, rows] = [12, 24];
  let differ = 0;
  for (let row = 0; row < rows; row++) {
    for (let column = 0; column < columns; column++) {
      const mean = (shot: typeof own, ox: number, oy: number) => {
        const sum = [0, 0, 0];
        for (let i = 0; i < 4; i++) {
          for (let j = 0; j < 4; j++) {
            const x = Math.floor(area.x + (column + (i + 0.5) / 4) * area.w / columns);
            const y = Math.floor(area.y + (row + (j + 0.5) / 4) * area.h / rows);
            shot.at(x + ox, y + oy).slice(0, 3).forEach((v, k) => { sum[k] += v / 16; });
          }
        }
        return sum;
      };
      const [a, b] = [mean(host, dx, dy), mean(own, 0, 0)];
      if (Math.max(...a.map((v, k) => Math.abs(v - b[k]))) > 48) differ++;
    }
  }
  return differ / (columns * rows);
};

/** What the window shows is the page's own frame: nothing the host lays over it stays behind. */
const expectWindowShowsPage = async (t: Fixture, where: string) => {
  // A few reads, not a deadline: one page screenshot takes a slow phone's debug build 20 s.
  let mismatch = 1;
  for (let read = 0; read < 3 && mismatch > 0.15; read++) mismatch = await windowMismatch(t);
  if (mismatch > 0.15) {
    await t.attach(`window-${where}.png`, { mimeType: 'image/png', base64: (await t.automation.lxapps.screenshot()).base64 });
    await t.attach(`page-${where}.png`, { mimeType: 'image/png', base64: (await t.app.view.screenshot()).base64 });
  }
  expect(mismatch, `${where}: cells where the window differs from the page's frame`).toBeLessThanOrEqual(0.15);
};

// An appearance change lays a picture of the old scheme over the page column until the page
// draws the new one; a page that leaves first must not leave that picture behind.
test('the window shows the page through full screen and back, light and dark', { start: { page: 'video' }, requires: { input: ['touch'] }, timeout: 900_000 }, async (t) => {
  // Ten window-against-page reads; a slow phone's debug build takes a minute for each.
  const preference = await t.app.logic.eval(({ lx }) => lx.control.preferences.appearance.get() ?? null);
  if (preference !== null) t.defer(() => t.app.logic.eval(({ lx }, look) => lx.control.preferences.appearance.set(look), preference));
  const view = t.app.view;
  for (const look of preference === null ? ['as set'] : ['light', 'dark']) {
    // The page goes while the scheme is still changing over it.
    if (preference !== null) await t.app.logic.eval(({ lx }, look) => lx.control.preferences.appearance.set(look as 'light' | 'dark'), look);
    await t.app.nav.reset({ page: 'video' });
    const window = await videoWindow(t);
    // Hold the moving stripe still between the page and window captures.
    const state = view.testId('video-hero-state');
    await expect(state).toHaveAttribute('data-state', 'playing');
    await view.testId('video-hero-controls-play').click();
    await expect(state).toHaveAttribute('data-state', 'paused');
    await expectWindowShowsPage(t, `${look}-page`);
    for (const clip of ['video-portrait', 'video-hero']) {
      await view.testId(`${clip}-controls-fullscreen`).click();
      const layer = view.testId(`${clip}-controls-fullscreen-view`);
      await expect(layer).toBeVisible();
      await window.check(window.full(clip === 'video-hero'));
      await expectWindowShowsPage(t, `${look}-${clip}-full`);
      await pressBar(view, clip, 'fullscreen');
      await expect(layer).not.toBeAttached();
      await window.check(window.inline);
      await expectWindowShowsPage(t, `${look}-${clip}-back`);
    }
  }
});

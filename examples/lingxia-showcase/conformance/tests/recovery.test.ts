import { expect, test, type Fixture } from '@lingxia/test';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { CONFORMANCE_APP_ID } from './conformance.js';
import { openUnderTabs } from './open-demo';
import { decodePng } from './png.js';

// The host draws the recovery panel in the page's display language.
const words = {
  failed: ["This page couldn't be displayed.", '暂时无法显示此页面。'],
  retry: ['Retry', '重试'],
  back: ['Go back', '返回'],
  slow: ['This page is taking longer than usual to load.', '页面加载时间比平时长。'],
  wait: ['Keep waiting', '继续等待'],
  updateFailed: ["This page couldn't update. Your previous view is still available.", '页面更新失败，已保留上次显示的内容。'],
};

async function panel(t: Fixture) {
  return t.waitFor(() => t.app.chrome.elements(), {
    until: (elements) => elements.some((e) => words.failed.includes(e.label)),
    timeout: 8_000,
  });
}

const labelOf = (elements: readonly { label: string }[], choices: string[]) => {
  const found = elements.find((e) => choices.includes(e.label));
  if (!found) throw new Error(`no ${choices.join(' / ')} on the recovery panel: ${elements.map((e) => e.label).join(', ')}`);
  return found.label;
};

async function openFailing(t: Fixture, button = 'lab-recovery-open', page = 'spec-fault') {
  const before = await t.app.nav.stack();
  await t.app.view.testId(button).click();
  await t.waitFor(() => t.app.nav.current(), { until: (current) => current.path.includes(page) });
  return before;
}

/** How many times a `spec-fault` page has failed this run. */
async function faultFailures(t: Fixture) {
  const { events } = await t.automation.pageEvents.read();
  return events.filter((e) => e.kind === 'page_failed' && !!e.page?.includes('spec-fault')).length;
}

/** Pixels across the middle of the window: inside the page on every host, clear of a sidebar. */
async function pageArea(t: Fixture) {
  const png = (await t.automation.lxapps.screenshot()).base64;
  // Only the rows and columns sampled are unfiltered: a full phone screenshot is slow to decode.
  const shot = await decodePng(png, (_, height) => Math.ceil(height * 0.6), (width) => Math.ceil(width * 0.85));
  const pixels: number[][] = [];
  for (let y = Math.round(shot.height * 0.3); y < shot.height * 0.6; y += 8) {
    for (let x = Math.round(shot.width * 0.4); x < shot.width * 0.85; x += 8) pixels.push(shot.at(x, y).slice(0, 3));
  }
  return pixels;
}

/** The page area once two shots in a row agree. */
async function restingArea(t: Fixture) {
  let area = await pageArea(t);
  for (let previous: number[][] = []; !mostly(area, (px, i) => !!previous[i] && near(px, previous[i], 2));) {
    await new Promise<void>((resolve) => setTimeout(resolve, 150));
    [previous, area] = [area, await pageArea(t)];
  }
  return area;
}

const near = (a: number[], b: number[], within: number) => a.every((value, i) => Math.abs(value - b[i]) <= within);
const white = (px: number[]) => near(px, [255, 255, 255], 0);
/** All but 5% of `pixels` match. */
const mostly = (pixels: number[][], match: (px: number[], i: number) => boolean) =>
  pixels.filter((px, i) => !match(px, i)).length <= pixels.length * 0.05;

/** The showcase: as the Control app it alone may set the product's appearance. */
const control = (t: Fixture) => t.automation.lxapp(SHOWCASE_APP_ID);

/** The slow-load notice over a page whose first state is held, with what it offers. */
async function slowPanel(t: Fixture) {
  return t.waitFor(() => t.app.chrome.elements(), {
    until: (elements) => elements.some((e) => words.slow.includes(e.label)),
    timeout: 12_000,
  });
}

test('a pushed page whose View throws shows the recovery panel; Retry fails again and keeps the page', {
  expectPageFailure: { page: /spec-fault/ },
  covers: ['view:recovery'], app: CONFORMANCE_APP_ID, start: { page: 'home' }, requires: { chrome: true },
}, async (t) => {
  const before = await openFailing(t);
  const elements = await panel(t);
  labelOf(elements, words.back);
  const failures = await faultFailures(t);
  await t.app.chrome.tap(labelOf(elements, words.retry));
  // The View throws again: a second failure, with the panel still up; the page stays on the stack.
  // The panel may never leave on a fast retry, so the failure is what shows the retry ran.
  await t.waitFor(() => faultFailures(t), { until: (count) => count > failures, timeout: 8_000 });
  await panel(t);
  const failure = await t.app.view.testId('anything').boundingBox().then(() => '', (error: unknown) => String(error));
  expect(failure).toContain('spec-fault: this page fails on purpose');
  expect((await t.app.nav.stack()).length).toBe(before.length + 1);
});

test('a first page whose View fails to load still opens, on the recovery panel', {
  expectPageFailure: { page: /spec-unloadable/ },
  covers: ['view:recovery'], app: CONFORMANCE_APP_ID, start: { page: 'spec-unloadable' }, requires: { chrome: true },
}, async (t) => {
  // The module throws before any render, as a page whose View chunk is missing does; a retry
  // would run the same module, so the panel offers none. Back on the first page of an lxapp
  // that is not the host's home closes it, so the panel offers that.
  const elements = await panel(t);
  expect(elements.map((e) => e.label).filter((label) => words.retry.includes(label))).toEqual([]);
  labelOf(elements, words.back);
  expect((await t.app.nav.current()).path).toContain('spec-unloadable');
});

test('Go back on the recovery panel leaves only the failed page', {
  expectPageFailure: { page: /spec-fault/ },
  covers: ['view:recovery'], app: CONFORMANCE_APP_ID, start: { page: 'home' }, requires: { chrome: true },
}, async (t) => {
  const before = await openFailing(t);
  const elements = await panel(t);
  await t.app.chrome.tap(labelOf(elements, words.back));
  await t.waitFor(() => t.app.nav.stack(), { until: (stack) => stack.length === before.length });
  const after = await t.app.nav.stack();
  expect(after.map((page) => page.path)).toEqual(before.map((page) => page.path));
  await expect(t.app.view.testId('lab-recovery-open')).toBeVisible();
});

test('the recovery buttons under the View tab open their pages in the conformance lxapp', {
  expectPageFailure: { page: /spec-fault/ },
  covers: ['view:recovery'], app: SHOWCASE_APP_ID, start: openUnderTabs('recovery'), requires: { chrome: true },
}, async (t) => {
  const failures = await faultFailures(t);
  await t.app.view.testId('lab-recovery-open').click();
  await t.waitFor(() => t.automation.lxapps.current(), { until: (current) => current.appId === CONFORMANCE_APP_ID });
  const conformance = t.automation.lxapp(CONFORMANCE_APP_ID);
  await t.waitFor(() => conformance.nav.current(), { until: (current) => current.path.includes('spec-fault') });
  // The page fails after it is current: wait for it, or the test ends before the failure it expects.
  await t.waitFor(() => faultFailures(t), { until: (count) => count > failures, timeout: 8_000 });
});

// `holdFirstState`: the page's Logic never sends its first state.
test('a page whose first state never comes shows the slow-load notice; Keep waiting closes it until it returns, and Go back leaves only that page', {
  expectPageFailure: { page: /spec-stall/ }, holdFirstState: 'spec-stall',
  covers: ['view:recovery'], app: CONFORMANCE_APP_ID, start: { page: 'home' }, requires: { chrome: true },
}, async (t) => {
  const before = await openFailing(t, 'lab-recovery-stall', 'spec-stall');
  let elements = await slowPanel(t);
  labelOf(elements, words.back);
  await t.app.chrome.tap(labelOf(elements, words.wait));
  // The notice closes, then returns while the first state is still held; the page stays on the stack.
  await t.waitFor(() => t.app.chrome.elements(), { until: (now) => !now.some((e) => words.slow.includes(e.label)), timeout: 3_000 });
  elements = await slowPanel(t);
  // Read through the chrome only: a query on the held page answers that it failed to load.
  expect((await t.app.nav.stack()).length).toBe(before.length + 1);
  await t.app.chrome.tap(labelOf(elements, words.back));
  await t.waitFor(() => t.app.nav.stack(), { until: (stack) => stack.length === before.length });
  expect((await t.app.nav.stack()).map((page) => page.path)).toEqual(before.map((page) => page.path));
  await expect(t.app.view.testId('lab-recovery-stall')).toBeVisible();
});

// A page with no first frame (its first state held) keeps the outgoing page on screen, or shows
// its own canvas, until the slow-load notice: never a slab of a colour it did not ask for.
// Two looks, each up to 12 s for the notice plus a resting shot: past 30 s where a screenshot takes a second.
test('a page that has not drawn shows the outgoing page or its own canvas until the slow-load notice, light and dark', {
  id: 'REVEAL-HOLD-001', expectPageFailure: { page: /spec-stall/ }, holdFirstState: 'spec-stall', pageHealth: { blank: false }, timeout: 60_000,
  covers: ['view:recovery'], app: CONFORMANCE_APP_ID, start: { page: 'home' }, requires: { chrome: true },
}, async (t) => {
  try {
    await t.automation.lxapps.screenshot();
  } catch (error) {
    return t.skip(`the host has no window screenshot: ${String(error)}`);
  }
  const middle = () => pageArea(t);
  const preference = await control(t).logic.eval(({ lx }) => lx.control.preferences.appearance.get() ?? null);
  if (preference !== null) t.defer(() => control(t).logic.eval(({ lx }, look) => lx.control.preferences.appearance.set(look), preference));
  for (const look of preference === null ? ['as set'] : ['light', 'dark']) {
    if (preference !== null) await control(t).logic.eval(({ lx }, look) => lx.control.preferences.appearance.set(look as 'light' | 'dark'), look);
    await t.app.view.testId('lab-recovery-stall').scrollIntoView();
    const canvas = (await t.app.metrics()).contentArea?.canvas;
    if (!canvas) return t.skip('the host reports no canvas colour');
    const floor = [1, 3, 5].map((i) => parseInt(canvas.slice(i, i + 2), 16));
    // The outgoing page as it rests, scrolled to the button and drawn in this appearance.
    const outgoing = await restingArea(t);
    const opened = Date.now();
    await openFailing(t, 'lab-recovery-stall', 'spec-stall');
    const notice = () => t.app.chrome.elements().then((elements) => elements.some((e) => words.slow.includes(e.label)));
    for (const end = Date.now() + 12_000; ;) {
      // The notice may cover only part of the page area: look for it before judging the pixels.
      if (await notice()) break;
      const pixels = await middle();
      // Pure white is a slab unless the outgoing page or the canvas is white itself.
      const slab = canvas !== '#ffffff' && !mostly(outgoing, white) && mostly(pixels, white);
      const held = !slab
        && (mostly(pixels, (px, i) => near(px, outgoing[i], 12)) || mostly(pixels, (px) => near(px, floor, 3)));
      if (!held) {
        // The notice may have come between the look and the sample.
        if (await notice()) break;
        await t.attach(`held-${look}.png`, { mimeType: 'image/png', base64: (await t.automation.lxapps.screenshot()).base64 });
        const odd = pixels.find((px, i) => !near(px, outgoing[i], 12) && !near(px, floor, 3));
        throw new Error(`${look}: ${Date.now() - opened} ms after navigating, before the slow-load notice, the page area is ${JSON.stringify(odd)}: neither the outgoing page nor the canvas ${canvas}`);
      }
      // A slow look can pass the deadline while the notice comes.
      if (Date.now() > end && !(await notice())) throw new Error(`${look}: no slow-load notice within 12 s`);
      if (Date.now() > end) break;
      await new Promise<void>((resolve) => setTimeout(resolve, 120));
    }
    await t.app.chrome.tap(labelOf(await slowPanel(t), words.back));
    await t.waitFor(() => t.app.nav.current(), { until: (current) => !current.path.includes('spec-stall') });
  }
});

// Leaving a page while it holds the outgoing page brings that page back whole: no clip or window
// of the page that never drew stays over it.
test('going back from a page that has not drawn shows the page beneath whole', {
  // Left before the slow-load notice, the page was slow, not failed.
  id: 'REVEAL-HOLD-002', holdFirstState: 'spec-stall', pageHealth: { blank: false }, timeout: 60_000,
  covers: ['view:recovery', 'lx.nav.back'], app: CONFORMANCE_APP_ID, start: { page: 'home' }, requires: { chrome: true },
}, async (t) => {
  try {
    await t.automation.lxapps.screenshot();
  } catch (error) {
    return t.skip(`the host has no window screenshot: ${String(error)}`);
  }
  await t.app.view.testId('lab-recovery-stall').scrollIntoView();
  const beneath = await restingArea(t);
  await openFailing(t, 'lab-recovery-stall', 'spec-stall');
  // Past the first-frame watchdog, before the slow-load notice.
  await new Promise<void>((resolve) => setTimeout(resolve, 2_600));
  await t.app.nav.back();
  await t.waitFor(() => t.app.nav.current(), { until: (current) => !current.path.includes('spec-stall') });
  // The host may slide the page beneath in once it has drawn; it ends whole, then stays whole.
  // A window screenshot can take seconds on a phone: leave room for a few.
  await t.waitFor(() => pageArea(t), {
    until: (area) => mostly(area, (px, i) => near(px, beneath[i], 12)),
    timeout: 15_000,
  });
  for (const end = Date.now() + 1_500; Date.now() < end;) {
    const area = await pageArea(t);
    if (!mostly(area, (px, i) => near(px, beneath[i], 12))) {
      await t.attach('beneath.png', { mimeType: 'image/png', base64: (await t.automation.lxapps.screenshot()).base64 });
      throw new Error(`after going back the page area is ${JSON.stringify(area.find((px, i) => !near(px, beneath[i], 12)))}, not the page beneath`);
    }
  }
});

// An update that fails over a shown page keeps the page: a banner, not a panel over it. The host
// draws it in each appearance, so the spec reads it in both.
test('an update that fails after the page has shown keeps the page under a banner with Retry and Go back, light and dark', {
  expectPageFailure: { page: /spec-break/ },
  covers: ['view:recovery'], app: CONFORMANCE_APP_ID, start: { page: 'home' }, requires: { chrome: true },
  timeout: 60_000,
}, async (t) => {
  const preference = await control(t).logic.eval(({ lx }) => lx.control.preferences.appearance.get() ?? null);
  if (preference === null) t.skip('this host does not let an lxapp set its appearance; check the banner by hand in light and dark');
  t.defer(() => control(t).logic.eval(({ lx }, look) => lx.control.preferences.appearance.set(look), preference!));
  const banner = async (timeout = 8_000) => {
    const elements = await t.waitFor(() => t.app.chrome.elements(), {
      // Right after Retry the panel can show its message a moment before it offers anything.
      until: (now) => [words.updateFailed, words.retry, words.back]
        .every((choices) => now.some((e) => choices.includes(e.label))),
      timeout,
    });
    return { elements, notice: elements.find((e) => words.updateFailed.includes(e.label))! };
  };
  for (const look of ['light', 'dark'] as const) {
    await control(t).logic.eval(({ lx }, look) => lx.control.preferences.appearance.set(look), look);
    // A host appearance change rebuilds its presentation; navigating while that is in
    // flight replaces the page under the old host and loses the update failure.
    await t.app.view.testId('lab-recovery-open').waitFor({ state: 'visible', timeout: 15_000 });
    await new Promise<void>(resolve => setTimeout(resolve, 1_200));
    await t.app.view.settled();
    const before = await openFailing(t, 'lab-recovery-break', 'spec-break');
    await expect(t.app.view.testId('spec-break-shown')).toBeVisible({ timeout: 15_000 });
    // In the frame chrome bounds are in: a desktop device frame scales the page's own points.
    const window = await t.app.chrome.viewport();
    // The tap's update is the one that throws, so the frame the click waits for never comes.
    // An appearance change can leave a cover over the first tap on a slow renderer; retry a few times.
    let elements!: Awaited<ReturnType<typeof banner>>['elements'];
    let notice!: Awaited<ReturnType<typeof banner>>['notice'];
    for (let attempt = 0; ; attempt += 1) {
      await t.app.view.settled();
      const tapped = t.app.view.testId('spec-break-go').click().catch(() => undefined);
      try {
        ({ elements, notice } = await banner(6_000));
        await tapped;
        break;
      } catch (error) {
        await tapped;
        if (attempt >= 2) throw error;
      }
    }
    const [, y, width, height] = notice.bounds;
    // On screen, and a strip rather than a cover: most of the kept page shows around it.
    expect(width, `${look}: banner width`).toBeGreaterThan(0);
    expect(y, `${look}: banner top`).toBeGreaterThanOrEqual(0);
    expect(y + height, `${look}: banner bottom`).toBeLessThanOrEqual(window.top + window.height + 1);
    expect(height, `${look}: banner height`).toBeLessThan(window.height / 2);
    labelOf(elements, words.back);
    await t.app.chrome.tap(labelOf(elements, words.retry));
    // The data still breaks the View: the banner returns over the same page.
    ({ elements } = await banner());
    expect((await t.app.nav.stack()).length).toBe(before.length + 1);
    await t.app.chrome.tap(labelOf(elements, words.back));
    await t.waitFor(() => t.app.nav.stack(), { until: (stack) => stack.length === before.length, timeout: 15_000 });
    expect((await t.app.nav.stack()).map((page) => page.path)).toEqual(before.map((page) => page.path));
    await expect(t.app.view.testId('lab-recovery-break')).toBeVisible({ timeout: 15_000 });
  }
});

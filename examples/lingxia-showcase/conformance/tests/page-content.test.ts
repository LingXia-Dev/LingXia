import { expect, test, type Fixture, type PixelRegion } from '@lingxia/test';
import { rawAutomation } from '@lingxia/test/runner';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';

// Every page a user can open shows content in the window, light and dark. The picture is the host
// window's (what the window system composites), not the page's own render target: a GPU layer the
// window never shows reads fine there while the user sees a blank page.

type Shot = Awaited<ReturnType<Fixture['automation']['lxapps']['screenshot']>>;

const FIXTURES: Record<string, string> = {
  'nav-lab': 'a fixture page that prints navigation logs for one spec',
};

// The showcase's pages as it reports them: `pages` from @lingxia/test names this suite's own lxapp's.
const showcasePages = await rawAutomation().lxapp(SHOWCASE_APP_ID).pages();

/**
 * The part of the window shot that shows the page clear of bars and host chrome, wherever the host
 * placed the page: the overlap of all its possible placements, and the shot's pixels per point. The
 * reason instead when that cannot be known.
 */
async function pageRegion(t: Fixture, shot: Shot, name: string): Promise<{ region: PixelRegion; scale: number } | string> {
  const reported = await t.app.chrome.viewport().catch(() => null);
  if (!reported) return 'the host does not report its window size';
  const page = await t.app.view.viewport();
  // Windows reports the window in physical pixels, the page in points: bring the window to the
  // page's points by the page's own pixels per point.
  // Only its size is read: an embedded webview still drawing does not matter.
  const pagePixels = (await t.app.view.screenshot({ allowNotReady: true })).width / page.width;
  const physical = Math.abs(shot.width / reported.width - 1) < 0.01 && pagePixels > 1.05;
  const window = physical
    ? { ...reported, width: reported.width / pagePixels, height: reported.height / pagePixels }
    : reported;
  const scale = shot.width / window.width;
  if (Math.abs(shot.height / scale - window.height) > 2) {
    return `the window shot (${shot.width}x${shot.height}) is not the reported window (${window.width}x${window.height} points)`;
  }
  if (page.width > window.width + 1 || page.height > window.height + 1) {
    return `the page (${page.width}x${page.height}) is larger than the window (${window.width}x${window.height}): a device frame scales it`;
  }
  const content = (await t.app.metrics({ page: name })).contentArea;
  if (!content) return 'the host reports no content area for the page';
  const { area } = content;
  // The page sits anywhere from the window's origin to its far edge: keep what every placement shows.
  const left = Math.ceil((Math.max(0, window.width - page.width) + area.left) * scale);
  const top = Math.ceil((Math.max(0, window.height - page.height) + area.top) * scale);
  const right = Math.floor(Math.min(window.width, area.left + area.width) * scale);
  const bottom = Math.floor(Math.min(window.height, area.top + area.height) * scale);
  if (right - left < area.width * scale / 4 || bottom - top < area.height * scale / 4) {
    return `the page (${page.width}x${page.height}) covers too little of the window (${window.width}x${window.height}) to place it without its frame`;
  }
  return { region: { x: left, y: top, width: right - left, height: bottom - top }, scale };
}

/**
 * A window shot that holds still: the same picture twice in a row, or the last after 5 s (video
 * and spinners never hold). It differs from `previous`, the other appearance, once that reaches
 * the window.
 */
async function settledShot(t: Fixture, previous?: string): Promise<Shot> {
  const deadline = Date.now() + 5_000;
  // A <webview> that has not drawn yet refuses the capture; on a slow host it draws in seconds.
  const drawnBy = Date.now() + 30_000;
  let last = '';
  for (;;) {
    let shot: Shot;
    try {
      shot = await t.automation.lxapps.screenshot();
    } catch (error) {
      if (!/has not drawn its content yet/.test(String(error)) || Date.now() > drawnBy) throw error;
      await new Promise<void>(resolve => setTimeout(resolve, 500));
      continue;
    }
    if ((shot.base64 === last && shot.base64 !== previous) || Date.now() > deadline) return shot;
    last = shot.base64;
    await new Promise<void>(resolve => setTimeout(resolve, 200));
  }
}

for (const { name } of showcasePages) {
  const fixture = FIXTURES[name];
  test(`page ${name} shows content in the window, light and dark`, {
    id: `PAGE-CONTENT-${name}`,
    app: SHOWCASE_APP_ID,
    ...(fixture ? {} : { start: { page: name } }),
    // Synchronous WKWebView creation/snapshot on slow macOS CI VMs can stall the
    // host page just past the 1 s frame_gap threshold.
    ...(name === 'view-web' ? { pageHealth: { frameGap: false }, timeout: 90_000 } : {}),
  }, async (t) => {
    if (fixture) return t.skip(fixture);
    let probe: Shot;
    try {
      probe = await t.automation.lxapps.screenshot();
    } catch (error) {
      return t.skip(`the host has no window screenshot: ${String(error)}`);
    }
    await t.waitFor(() => t.app.metrics({ page: name }), { until: m => m.firstPresentAt !== null, timeout: 20_000 });
    const placed = await pageRegion(t, probe, name);
    if (typeof placed === 'string') return t.skip(placed);

    const preference = await t.app.logic.eval(({ lx }) => lx.control.preferences.appearance.get() ?? null);
    if (preference !== null) t.defer(() => t.app.logic.eval(({ lx }, look) => lx.control.preferences.appearance.set(look), preference));
    let previous: string | undefined;
    for (const look of preference === null ? ['as set'] : ['light', 'dark']) {
      if (preference !== null) await t.app.logic.eval(({ lx }, look) => lx.control.preferences.appearance.set(look as 'light' | 'dark'), look);
      const shot = await settledShot(t, previous);
      const area = await pageRegion(t, shot, name);
      if (typeof area === 'string') throw new Error(`${look}: the page area is unknown: ${area}`);
      previous = shot.base64;
      try {
        await expect(shot, `${name}, ${look}: the page's content area in the window`).toShowContent(area);
      } catch (error) {
        await t.attach(`window-${name}-${look}.png`, { mimeType: 'image/png', base64: shot.base64 });
        throw error;
      }
    }
  });
}

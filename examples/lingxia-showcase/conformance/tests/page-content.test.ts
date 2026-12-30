import { expect, test, type Fixture, type PixelRegion } from '@lingxia/test';
import { rawAutomation } from '@lingxia/test/runner';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { homeAppearance } from './home-window.mjs';
import { pageWindow } from './page-window.mjs';
import { decodePng } from './png.js';

// Every page a user can open shows content in the window, light and dark. The picture is the host
// window's (what the window system composites), not the page's own render target: a GPU layer the
// window never shows reads fine there while the user sees a blank page.

type Shot = Awaited<ReturnType<Fixture['automation']['lxapps']['screenshot']>>;

const FIXTURES: Record<string, string> = {
  'nav-lab': 'a fixture page that prints navigation logs for one spec',
};

// The showcase's pages as it reports them: `pages` from @lingxia/test names this suite's own lxapp's.
const showcasePages = await rawAutomation().lxapp(SHOWCASE_APP_ID).pages();

async function displayScale(): Promise<number> {
  const displays = await rawAutomation().desktop.displays();
  return (displays.find((display) => display.primary) ?? displays[0])?.scale ?? 1;
}

/**
 * The part of the window shot that shows the page clear of bars and host chrome, wherever the host
 * placed the page: the overlap of all its possible placements, and the shot's pixels per point. The
 * reason instead when that cannot be known.
 */
async function pageRegion(t: Fixture, shot: Shot, name: string): Promise<{ region: PixelRegion; scale: number } | string> {
  const reported = await t.app.chrome.viewport();
  if (!reported) return 'the host does not report its window size';
  const page = await t.app.view.viewport();
  // Windows reports the window in physical pixels, the page in points: bring the window to the
  // page's points by the scale of the display the shared setup put it on.
  const pagePixels = Math.abs(shot.width / reported.width - 1) < 0.01 ? await displayScale() : 1;
  const physical = pagePixels > 1.05;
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
async function settledShot(capture: () => Promise<Shot>, previous?: string): Promise<Shot> {
  const deadline = Date.now() + 5_000;
  // A <webview> that has not drawn yet refuses the capture; on a slow host it draws in seconds.
  const drawnBy = Date.now() + 30_000;
  let last = '';
  for (;;) {
    let shot: Shot;
    try {
      shot = await capture();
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

// This page is stable even when its wallpaper is not. Wait for the actual
// mark and title in the requested appearance, not a changed screenshot hash.
async function homeShot(t: Fixture, look: 'light' | 'dark', capture: () => Promise<Shot>): Promise<Shot> {
  const view = t.app.view;
  const logo = view.testId('home-logo');
  const title = view.testId('home-title');
  await expect(title).toHaveText('LingXia');
  await logo.scrollIntoView();
  let shot: Shot | undefined;
  try {
    await expect.poll(async () => {
      shot = await capture();
      const area = await pageRegion(t, shot, 'home');
      if (typeof area === 'string') throw new Error(area);
      const page = await view.viewport();
      const icon = await logo.boundingBox();
      const text = await title.boundingBox();
      const image = await decodePng(shot.base64, (_, height) =>
        Math.ceil(height - (page.height - text.y - text.height - 2) * area.scale));
      return homeAppearance(image, page, area.scale, icon, text);
    }, { timeout: 20_000 }).toBe(look);
  } catch (error) {
    if (shot) await t.attach(`window-home-${look}.png`, { mimeType: 'image/png', base64: shot.base64 });
    throw error;
  }
  if (!shot) throw new Error('the host did not capture home');
  return shot;
}

for (const { name } of showcasePages) {
  const fixture = FIXTURES[name];
  test(`page ${name} shows content in the window, light and dark`, {
    id: `PAGE-CONTENT-${name}`,
    app: SHOWCASE_APP_ID,
    ...(fixture ? {} : { start: { page: name } }),
    // Six web views take long to draw on a slow Mac.
    ...(name === 'view-web' ? { timeout: 90_000 } : {}),
    ...(name === 'home' ? { timeout: 60_000 } : {}),
  }, async (t) => {
    if (fixture) return t.skip(fixture);
    const page = await t.app.page({ name });
    await t.waitFor(() => t.app.metrics({ page: name }), { until: m => m.firstPresentAt !== null, timeout: 20_000 });

    if (name === 'view-web') {
      const view = t.app.view;
      await expect(view.testId('lab-webview-state')).toHaveAttribute('data-state', /^title=Embed Demo /, { timeout: 20_000 });
      for (const card of ['scheme', 'scroll', 'motion']) {
        await expect(view.testId(`lab-web-${card}-state`)).toHaveAttribute('data-state', /^loads=1 /, { timeout: 12_000 });
      }
      await expect(view.testId('lab-web-drags-state')).toHaveAttribute('data-state', /^loaded=2 /, { timeout: 12_000 });
    }
    const preference = await t.app.logic.eval(({ lx }) => lx.control.preferences.appearance.get());
    t.defer(() => t.app.logic.eval(({ lx }, look) => lx.control.preferences.appearance.set(look), preference));
    let previous: string | undefined;
    for (const look of ['light', 'dark'] as const) {
      await t.app.logic.eval(({ lx }, look) => lx.control.preferences.appearance.set(look), look);
      await t.waitFor(() => t.app.logic.eval(({ lx }) => lx.app.appearance.get()), { until: actual => actual === look });
      const capture = () => pageWindow(t, page, look);
      const shot = name === 'home' ? await homeShot(t, look, capture) : await settledShot(capture, previous);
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

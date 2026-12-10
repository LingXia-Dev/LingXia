import { rawAutomation, skipTestFiles } from '@lingxia/test/runner';
import manifest from './shared-specs.json';

// lxdev.json runs this before any test file: the shared specs read the showcase's id and renderer
// at import. The specs live in the conformance lxapp but drive the showcase unless they name `app`.
const appId = 'lingxia-showcase';
(globalThis as { __SHOWCASE_APP_ID__?: string }).__SHOWCASE_APP_ID__ = appId;
(globalThis as { __SHOWCASE_RENDERER__?: string }).__SHOWCASE_RENDERER__ = 'gpu';
(globalThis as { __SHOWCASE_KEYED_IDS__?: string[] }).__SHOWCASE_KEYED_IDS__ = Object.keys(manifest.keyed);

// Matched under the shared specs' own directory wherever it resolved: a linked or installed
// @lingxia/test lives outside this checkout.
skipTestFiles(manifest.skip, { root: ['lingxia-test/showcase', '@lingxia/test/showcase'] });

// Before the first spec the showcase is open, in front and its current page settled, so its Logic
// runs: ready, or failed on purpose by the spec that ran last (each spec relaunches its own start
// page); specs without `app` drive the app in front at the start. A loaded CI runner can take well
// past 30 s to create the first page.
const deadline = Date.now() + 90_000;
let lastError: unknown = null;
let ready = false;
while (Date.now() < deadline) {
  try {
    const root = rawAutomation();
    if ((await root.lxapps.current()).appId !== appId) await root.lxapps.open({ appId });
    const app = root.lxapp(appId);
    ready = (await app.info()).appId === appId && ((await app.nav.current()).ready || (await failed(app)));
    if (ready) break;
  } catch (error) {
    lastError = error;
  }
  await new Promise<void>((resolve) => setTimeout(() => resolve(), 100));
}
if (!ready) throw new Error(`Showcase lxapp and Logic runtime did not become ready: ${String(lastError)}`);

// A desktop host keeps the frame the last run left it in, and specs lay out against it: every run
// starts from the primary display's work area, up to 1280x860 DIPs, in front, since a covered
// window holds its presents and screen-point input lands on whatever covers it.
const platform = (globalThis as { __LINGXIA_AUTOMATION_HOST__?: { control?: { platform?: string } } })
  .__LINGXIA_AUTOMATION_HOST__?.control?.platform?.toLowerCase();
if (platform === 'windows' || platform === 'macos') {
  const root = rawAutomation();
  const own = await root.lxapps.windows();
  const id = (own.find((window) => window.main) ?? own[0])?.id;
  const displays = await root.desktop.displays();
  const display = displays.find((candidate) => candidate.primary) ?? displays[0];
  if (id && display) {
    // Windows' desktop coordinates are physical pixels, macOS's are points.
    const unit = platform === 'windows' ? display.scale : 1;
    const area = display.workArea;
    await root.desktop.window.moveTo({ window: id, to: [area.x, area.y] });
    await root.desktop.window.resize({
      window: id,
      width: Math.min(area.w, Math.round(1280 * unit)),
      height: Math.min(area.h, Math.round(860 * unit)),
    });
    await root.desktop.window.raise({ window: id });
  }
}

/** The current page shows its recovery panel: any query on it answers with the failure. */
async function failed(app: ReturnType<ReturnType<typeof rawAutomation>['lxapp']>): Promise<boolean> {
  return app.page.query({ css: '[data-testid="lx-none"]' }).then(
    () => false,
    (error: { code?: string }) => error?.code === 'E_PAGE_FAILED',
  );
}

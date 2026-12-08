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

/** The current page shows its recovery panel: any query on it answers with the failure. */
async function failed(app: ReturnType<ReturnType<typeof rawAutomation>['lxapp']>): Promise<boolean> {
  return app.page.query({ css: '[data-testid="lx-none"]' }).then(
    () => false,
    (error: { code?: string }) => error?.code === 'E_PAGE_FAILED',
  );
}

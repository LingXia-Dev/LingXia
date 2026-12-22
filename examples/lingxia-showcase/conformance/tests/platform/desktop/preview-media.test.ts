import { expect, test } from '@lingxia/test';
import { notDesktop } from './only.js';
import type { DesktopWindowInfo } from '@lingxia/logic/automation';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { runtimePlatform } from '@lingxia/test/showcase/helpers/platform.js';
import { bindFixture, eventually } from '@lingxia/test/showcase/helpers/poll.js';

test.configure({ skip: notDesktop });

/** What the probes keep on Logic's `globalThis` under their spec's key. */
interface PreviewSession {
  controller?: AbortController;
  completed: unknown;
}
type Sessions = Record<string, PreviewSession | undefined>;

const testArgs = globalThis.__LINGXIA_AUTOMATION_HOST__?.args ?? {} as Record<string, string>;
const httpBase = testArgs.httpBase;
const selectedGate = testArgs.gate?.toLocaleLowerCase();
const previewSkip = httpBase && !selectedGate ? undefined : 'needs --arg httpBase; not in a gate run';
const httpsPreviewSkip = selectedGate ? 'a --arg gate run selects only its gate' : undefined;

/** Public samples the Showcase already loads; scheme is `https://` (not the HTTP fixture). */
const HTTPS_IMAGE =
  'https://cn.bing.com/th?id=OHR.BulgariaRocks_EN-US3184562282_UHD.jpg';
/** Answers 404 with an XML body, so no host can mistake it for an image. */
const HTTPS_MISSING_IMAGE =
  'https://interactive-examples.mdn.mozilla.net/media/cc0-images/lingxia-missing-404.png';

interface HandleState {
  completed: { reason: string; index: number; path?: string } | null;
}

/**
 * `media.preview` presents the host's own preview surface and settles only as it
 * closes. What this case proves: an open preview stays pending, and its signal
 * closes it with the signal's reason.
 *
 * It deliberately does not assert on desktop windows. The native panel is a
 * persistent singleton — it outlives the page that opened it and stays around
 * once created — so "a new window appeared" depends on whatever ran before,
 * and dismissing it needs a gesture no in-process driver can place reliably
 * on a desktop where another app may hold focus. PEND-PREVIEW-DISMISS-001
 * owns the dismissal contract.
 */
test('present a local image and close it with its signal', {
  skip: previewSkip,
  id: 'DESKTOP-PREVIEW-MEDIA-001',
  covers: [
    'lx.media.preview',
  ],
  app: SHOWCASE_APP_ID,
  timeout: 60_000,
  reason: 'needs the HTTP fixture: node tests/harness/http-fixture.mjs, then --arg httpBase=<url>',
}, async (t) => {
  const { app, namespace, defer } = bindFixture(t, 'DESKTOP-PREVIEW-MEDIA-001');
  const platform = await runtimePlatform(app);
  if (!['macos', 'windows'].includes(platform)) {
    throw new Error(`native preview requires macOS or Windows; got ${platform || 'unknown'}`);
  }
  const desktop = t.automation.desktop;
  const stateKey = `__lingxiaPreview_${namespace.replace(/-/g, '_')}`;
  const readState = () => app.logic.eval((_, key): HandleState => {
    const s = (globalThis as unknown as Sessions)[key];
    return { completed: (s?.completed ?? null) as HandleState['completed'] };
  }, stateKey);

  // Teardown ends this session through its own signal and waits for it to
  // settle: the macOS panel is shared, so a close still in flight when the
  // next case opens its preview would complete that one as 'user'. Closing
  // a leftover window is only the fallback.
  const appWindows = await t.automation.lxapps.windows();
  const hostWindowId = (appWindows.find((window) => window.main) ?? appWindows[0])?.id;
  const hostPid = (await desktop.windows()).find((window) => window.id === hostWindowId)?.pid;
  const before = new Set((await desktop.windows())
    .filter((window) => window.visible)
    .map((window) => window.id));
  const strayPanel = async (): Promise<DesktopWindowInfo | undefined> => (await desktop.windows())
    .find((window) => window.pid === hostPid && window.visible && !before.has(window.id));
  defer(async () => {
    await app.logic.eval((_, key) => {
      const s = (globalThis as unknown as Sessions)[key];
      if (s?.controller && !s.controller.signal.aborted) s.controller.abort();
    }, stateKey).catch(() => undefined);
    await eventually(readState, (value) => value.completed !== null, {
      describe: 'the aborted preview to settle',
      timeoutMs: 5_000,
    }).catch(() => undefined);
    const stray = await strayPanel().catch(() => undefined);
    if (stray) await desktop.window.close({ window: stray.id }).catch(() => undefined);
    await app.logic.eval((_, key) => {
      delete (globalThis as unknown as Sessions)[key];
    }, stateKey).catch(() => undefined);
  });

  await app.logic.eval({ timeout: 20_000 }, async ({ lx }, key, base) => {
    const png = await lx.network.download(base + '/media/sample.png').result;
    const controller = new AbortController();
    const state: PreviewSession = { controller, completed: null };
    (globalThis as unknown as Sessions)[key] = state;
    lx.media.preview({ path: png.path, kind: 'image' }, { signal: controller.signal }).then(
      (result) => { state.completed = { reason: result.reason, index: result.index }; },
      (error: { name?: string } | null) => { state.completed = { reason: String(error?.name), index: -1 }; },
    );
    return true;
  }, stateKey, httpBase ?? '');

  await t.step('an open preview stays pending', async () => {
    // A refused or failed preview settles at once; a single image with no advance never
    // closes on its own, so still pending after the host had time to show it means open.
    await new Promise<void>((resolve) => setTimeout(() => resolve(), 3_000));
    expect((await readState()).completed).toBe(null);
  });

  await t.step('its signal closes it with the signal\'s reason', async () => {
    await app.logic.eval((_, key) => {
      (globalThis as unknown as Sessions)[key]?.controller?.abort();
      return true;
    }, stateKey);
    const state = await eventually(readState, (value) => value.completed !== null, {
      describe: 'the aborted preview to settle',
      timeoutMs: 10_000,
    });
    expect(state.completed?.reason).toBe('AbortError');
  });
});

test('skip an unreachable https item and keep request indexes', {
  skip: httpsPreviewSkip,
  id: 'DESKTOP-PREVIEW-HTTPS-SKIP-001',
  covers: [
    'lx.media.preview',
  ],
  app: SHOWCASE_APP_ID,
  timeout: 60_000,
}, async (t) => {
  const { app, namespace, defer } = bindFixture(t, 'DESKTOP-PREVIEW-HTTPS-SKIP-001');
  // Windows previews show no remote sequence that advances on its own.
  if (await runtimePlatform(app) !== 'macos') return;
  const stateKey = `__lingxiaPreviewSkip_${namespace.replace(/-/g, '_')}`;
  defer(async () => {
    await app.logic.eval((_, key) => {
      const sessions = globalThis as unknown as Sessions;
      const s = sessions[key];
      if (s?.controller && !s.controller.signal.aborted) s.controller.abort();
      delete sessions[key];
    }, stateKey).catch(() => undefined);
  });

  await app.logic.eval(({ lx }, key, missing, image) => {
    const controller = new AbortController();
    const state: PreviewSession = { controller, completed: null };
    (globalThis as unknown as Sessions)[key] = state;
    lx.media.preview([
      { path: missing, kind: 'image' },
      { path: image, kind: 'image', durationMs: 3000 },
    ], {
      startIndex: 0,
      advance: 'next',
      signal: controller.signal,
    }).then(
      (result) => { state.completed = { reason: result.reason, index: result.index, path: result.source.path }; },
      (error: { name?: string } | null) => { state.completed = { reason: String(error?.name), index: -1 }; },
    );
    return true;
  }, stateKey, HTTPS_MISSING_IMAGE, HTTPS_IMAGE);

  // The 404 is left out of what the panel shows, yet the item it ended on must still be
  // reported by its index in the request, not the panel's own.
  const state = await eventually(
    () => app.logic.eval((_, key) => ({
      completed: ((globalThis as unknown as Sessions)[key]?.completed ?? null) as HandleState['completed'],
    }), stateKey),
    (value) => value.completed !== null,
    { describe: 'the sequence to complete on the reachable item', timeoutMs: 30_000 },
  );
  expect(state.completed).toEqual({ reason: 'completed', index: 1, path: HTTPS_IMAGE });
});

import { expect, test, type Fixture } from '@lingxia/test';
import { SHOWCASE_APP_ID } from '../helpers/app.js';
import { bindFixture, eventually } from '../helpers/poll.js';

const testArgs = globalThis.__LINGXIA_AUTOMATION_HOST__?.args ?? {} as Record<string, string>;
const selectedGate = testArgs.gate?.toLocaleLowerCase();
const httpBase = testArgs.httpBase;
test.configure({
  skip: selectedGate ? 'a --arg gate run selects only its gate'
    : httpBase ? undefined : 'needs the HTTP fixture: node tests/harness/http-fixture.mjs, then --arg httpBase=<url>',
});

/** The fixture's samples: a spec never depends on a public site. */
const REMOTE_IMAGE = `${httpBase}/media/sample.png`;
const REMOTE_VIDEO = `${httpBase}/media/sample.mp4`;

/** What the probe keeps on Logic's `globalThis` under its spec's key. */
interface HttpsPreviewSession {
  controller: AbortController;
  completed: { reason: string; index: number } | null;
  completedError: { name: string; message: string } | null;
}
type Sessions = Record<string, HttpsPreviewSession | undefined>;

interface HttpsHandleState {
  completed: { reason: string; index: number } | null;
  completedError: { name: string; message: string } | null;
}

/**
 * `media.preview` accepts a remote http(s) source without a download; the fixture serves it.
 * The host overlay is native, so this asserts the call: still pending once the host had
 * time to show the source (a refused or failed one settles at once), then closed by its
 * AbortSignal with the signal's reason. Dismissal gestures and desktop window identity are out of
 * scope (PEND-PREVIEW-DISMISS-001).
 */
async function presentHttpsPreview(
  t: Fixture,
  id: string,
  url: string,
  type: 'image' | 'video',
): Promise<void> {
  const { app, namespace, defer } = bindFixture(t, id);
  const stateKey = `__lingxiaPreviewHttps_${namespace.replace(/-/g, '_')}`;
  const readState = () => app.logic.eval((_, key): HttpsHandleState => {
    const s = (globalThis as unknown as Sessions)[key];
    return {
      completed: s?.completed ?? null,
      completedError: s?.completedError ?? null,
    };
  }, stateKey);

  defer(async () => {
    await app.logic.eval((_, key) => {
      const sessions = globalThis as unknown as Sessions;
      const s = sessions[key];
      if (s?.controller && !s.controller.signal.aborted) s.controller.abort();
      delete sessions[key];
    }, stateKey).catch(() => undefined);
  });

  await app.logic.eval({ timeout: 20_000 }, ({ lx }, key, url, type) => {
    const controller = new AbortController();
    const state: HttpsPreviewSession = { controller, completed: null, completedError: null };
    (globalThis as unknown as Sessions)[key] = state;
    lx.media.preview({ path: url, kind: type }, { signal: controller.signal }).then(
      (result) => { state.completed = { reason: result.reason, index: result.index }; },
      (error: { name?: string; message?: string } | null) => {
        state.completedError = { name: String(error?.name), message: String(error?.message ?? error) };
      },
    );
    return true;
  }, stateKey, url, type);

  // A remote source the host cannot load closes the preview as `failed` at once.
  await new Promise<void>((resolve) => setTimeout(() => resolve(), 5_000));
  const state = await readState();
  expect(state.completed).toBe(null);
  expect(state.completedError).toBe(null);

  await app.logic.eval((_, key) => {
    (globalThis as unknown as Sessions)[key]?.controller.abort();
    return true;
  }, stateKey);
  const closed = await eventually(
    readState,
    (value) => value.completedError != null || value.completed != null,
    {
      describe: 'the AbortSignal to close the remote preview session',
      timeoutMs: 10_000,
    },
  );
  expect(closed.completedError?.name).toBe('AbortError');
}

test('present a remote image without downloading first', {
  id: 'DESKTOP-PREVIEW-HTTPS-IMAGE-001',
  covers: [
    'lx.media.preview',
  ],
  app: SHOWCASE_APP_ID,
  timeout: 60_000,
}, async (t) => {
  await presentHttpsPreview(t, 'DESKTOP-PREVIEW-HTTPS-IMAGE-001', REMOTE_IMAGE, 'image');
});

test('present a remote video without downloading first', {
  id: 'DESKTOP-PREVIEW-HTTPS-VIDEO-001',
  covers: [
    'lx.media.preview',
  ],
  app: SHOWCASE_APP_ID,
  timeout: 60_000,
}, async (t) => {
  await presentHttpsPreview(t, 'DESKTOP-PREVIEW-HTTPS-VIDEO-001', REMOTE_VIDEO, 'video');
});

import { expect, test } from '@lingxia/test';
import type { Fixture } from '@lingxia/test';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { eventually } from '@lingxia/test/showcase/helpers/poll.js';
import { inLanguage } from './language.js';

const platform = globalThis.__LINGXIA_AUTOMATION_HOST__?.control?.platform?.toLowerCase();
const phoneOnly = platform === 'ios' || platform === 'android' ? undefined
  : platform === 'harmony' ? 'the HarmonyOS capture and preview screens report no controls to automation'
  : 'a desktop has no in-app recorder, and its preview is a window of its own';

test.configure({ skip: phoneOnly, app: SHOWCASE_APP_ID, requires: { chrome: true } });

const pause = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
type Kept = Record<string, unknown>;

/** The host controls and texts on screen, over the page. */
const controls = (t: Fixture) => t.app.chrome.elements({ scope: 'window' });

async function control(t: Fixture, label: string, timeoutMs = 10_000) {
  const found = await eventually(async () => (await controls(t)).find((e) => e.label === label), (e) => e !== undefined,
    { describe: `the host control "${label}"`, timeoutMs });
  return found!;
}

/** What the `lx.*` call kept under `key` settled with, once it has. */
async function settled<T>(t: Fixture, key: string): Promise<T> {
  const read = () => t.app.logic.eval((_, name) => JSON.stringify((globalThis as unknown as Kept)[name] ?? null), key);
  const text = await eventually(read, (json) => json !== 'null', { describe: `${key} to settle`, timeoutMs: 15_000 });
  const done = JSON.parse(text) as { value: T; error?: string };
  expect(done.error, `${key} failed`).toBeUndefined();
  return done.value;
}

/** The player's clock text, bringing its controls up when they have faded. */
async function clock(t: Fixture): Promise<string> {
  const read = async () => (await controls(t)).filter((e) => e.role === 'text' && /\d:\d\d/.test(e.label)).map((e) => e.label).join(' ');
  const shown = await read();
  if (shown) return shown;
  const { left, top, width, height } = await t.app.chrome.viewport();
  await t.app.gesture.tap([left + width / 2, top + height / 2]);
  // A tap before the player is up is lost: give up on it soon, so the caller's next one still meets a short clip playing.
  return eventually(read, (text) => text !== '', { describe: 'the player controls', timeoutMs: 1_500 });
}

/** Opens `path` in the full-screen preview and waits until its picture runs. */
async function previewPlays(t: Fixture, path: string) {
  await t.app.logic.eval(({ lx }, source) => {
    const kept = globalThis as unknown as Kept & { previewAbort?: AbortController };
    kept.previewDone = null;
    const abort = kept.previewAbort = new AbortController();
    lx.media.preview({ path: source, kind: 'video' }, { signal: abort.signal }).then(
      (value) => { kept.previewDone = { value }; },
      (error: unknown) => { kept.previewDone = { error: String(error) }; },
    );
  }, path);
  t.defer(() => t.app.logic.eval(() => { (globalThis as unknown as { previewAbort?: AbortController }).previewAbort?.abort(); }));
  const first = await eventually(() => clock(t).catch(() => ''), (text) => text !== '', { describe: 'the preview to show its clock', timeoutMs: 15_000 });
  await eventually(() => clock(t), (text) => text !== first, { describe: `the preview's clock to move on from ${first}`, timeoutMs: 6_000 });
}

async function closePreview(t: Fixture) {
  await clock(t);
  await t.app.chrome.tap({ label: 'Close', scope: 'window' });
  expect((await settled<{ reason: string }>(t, 'previewDone')).reason).toBe('user');
}

test('a video recorded in the host recorder has sound, and plays at once', {
  id: 'NATIVE-RECORD-001', covers: ['lx.pick.capture', 'lx.media.videoInfo'], start: { page: 'home' }, timeout: 90_000,
}, async (t) => {
  const camera = await t.app.logic.eval(async ({ lx }) => (lx.supports('pick.camera') ? lx.device.permission.get('camera') : 'none'));
  if (camera === 'none') t.skip('this host has no camera');
  if (camera !== 'granted') t.skip(`camera permission is "${camera}": record once by hand and allow the camera and the microphone`);
  await inLanguage(t, 'en-US');
  await t.app.logic.eval(({ lx }) => {
    const kept = globalThis as unknown as Kept;
    kept.recordDone = null;
    lx.pick.capture({ kind: 'video', maxDurationMs: 15_000 }).then(
      (value) => { kept.recordDone = { value }; },
      (error: unknown) => { kept.recordDone = { error: String(error) }; },
    );
  });
  const button = await control(t, 'Record video', 15_000);
  // The recorder takes a press once the camera runs.
  await pause(1_000);
  const at: [number, number] = [button.bounds[0] + button.bounds[2] / 2, button.bounds[1] + button.bounds[3] / 2];
  await t.app.gesture.swipe({ from: at, to: at, durationMs: 100, hold: 6_000 });
  await control(t, 'Done');
  await t.app.chrome.tap({ label: 'Done', scope: 'window' });
  const picked = await settled<{ status: string; file?: { path: string } }>(t, 'recordDone');
  expect(picked.status).toBe('ok');
  const info = await t.app.logic.eval(({ lx }, path) => lx.media.videoInfo(path), picked.file!.path);
  expect(info.size).toBeGreaterThan(10_000);
  expect(info.durationMs).toBeGreaterThan(4_000);
  expect(info.durationMs).toBeLessThan(8_000);
  expect(info.hasAudio, 'the recording has an audio track').toBe(true);
  // The recorder has just let the audio session go: playback takes it back.
  await previewPlays(t, picked.file!.path);
  await closePreview(t);
});

test('the page behind keeps presenting once a playing full-screen preview closes', {
  id: 'NATIVE-PREVIEW-001', covers: ['lx.media.preview'], start: { page: 'video' }, timeout: 90_000,
}, async (t) => {
  await inLanguage(t, 'en-US');
  await expect(t.app.view.testId('video-hero')).toBeVisible();
  await previewPlays(t, 'public/video/q720.mp4');
  await closePreview(t);
  // The page's own video runs, so it owes a frame all the time.
  const frames = async () => (await t.app.view.metrics()).framesTotal;
  let last = await frames(), since = Date.now(), longest = 0;
  const first = last;
  for (const until = since + 4_000; Date.now() < until;) {
    await pause(50);
    const now = await frames();
    longest = Math.max(longest, Date.now() - since);
    if (now !== last) { last = now; since = Date.now(); }
  }
  await t.attach('after the close', { longestGapMs: longest, frames: last - first });
  expect(longest, 'the longest the page went without a new frame, in ms').toBeLessThan(1_000);
});

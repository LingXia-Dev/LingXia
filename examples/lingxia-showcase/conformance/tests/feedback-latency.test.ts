import { expect, test } from '@lingxia/test';
import { rawAutomation } from '@lingxia/test/runner';
import { runtimePlatform } from '@lingxia/test/showcase/helpers/platform.js';
import { hostDesktopWindow } from './platform/desktop/only.js';

/** The first feedback of a session is visible within this of the Logic call. */
const FIRST_BUDGET_MS = 200;
/** Every later one, after the layer closed too, is one frame of View work. */
const FRAME_BUDGET_MS = 16.7;
const ROUNDS = 10;

const layer = () => rawAutomation().lxapp().feedback;

async function layerClosed(): Promise<boolean> {
  try {
    await layer().uiFrame();
    return false;
  } catch (error) {
    if ((error as { code?: string }).code === 'E_PAGE_NOT_READY') return true;
    throw error;
  }
}

// Each round waits for the layer to close, so each toast opens it again: the first may be the
// session's first, every later one finds the surface the first one left.
test('a toast after the layer closed shows on the surface it kept, in one frame of work', {
  id: 'PERF-TOAST-001', covers: ['lx.ui.toast'],
  start: { page: 'home' }, timeout: 60_000,
}, async (t) => {
  const app = t.app;
  // Presents are what this measures, and a covered desktop window holds them: a run leaves
  // the window where the person put it, so put it on screen.
  if (['macos', 'windows'].includes(await runtimePlatform(app))) {
    const host = await hostDesktopWindow(t.automation);
    if (!host) throw new Error('the host window is not on the desktop');
    await t.automation.desktop.window.raise({ window: host.id });
  }
  const latency: number[] = [];
  const work: number[] = [];
  const presents: { firstMs: number | null; workerQueueUs: number; frames: number }[] = [];
  const surfaces = new Set<number>();
  let firstPaint: { calledAt: number; presentedAt: number } | null = null;
  let firstSample: unknown;
  let profile: string | undefined;
  for (let round = 0; round < ROUNDS; round++) {
    await t.waitFor(layerClosed, { until: closed => closed, timeout: 15_000 });
    const calledAt = await app.logic.eval(({ lx }, round) => {
      const at = Date.now();
      lx.ui.toast(`Toast ${round}`, { durationMs: 1_200 });
      return at;
    }, round);
    // Read as soon as it shows: the last present then is the toast's first frame or soon after.
    let lastError = '';
    const shown = await t.waitFor(() => layer().uiFrame().catch((error: { code?: string; message?: string }) => {
      lastError = `${error?.code ?? ''} ${error?.message ?? error}`;
      return null;
    }), {
      until: frame => (frame?.lastPresentEpochMs ?? 0) >= calledAt, timeout: 10_000,
    }).catch(async (error: Error) => {
      const front = await rawAutomation().lxapps.current().then((app) => app.appId, () => '?');
      const state = await layer().state().catch(() => null);
      throw new Error(`${error.message}; round ${round}, front ${front}, layer ${JSON.stringify(state)}, uiFrame: ${lastError}`);
    });
    await expect(app.feedback.view.testId('lx-toast')).toContainText(`Toast ${round}`, { timeout: 10_000 });
    const first = shown!.firstPresentEpochMs;
    if (round === 0 && shown) {
      // The latest frame can include animation time after the layer first appeared.
      firstSample = {
        openToFirstMs: shown.firstPresentAt, openToLastMs: shown.lastPresentAt,
        stagesMs: shown.stagesMs, presentUs: 'presentUs' in shown ? shown.presentUs : null,
      };
    }
    if (round === 0 && first !== null && first > 0) firstPaint = { calledAt, presentedAt: first };
    // A prewarmed layer already presented before the call. Keep the observed
    // latency and record when a fresh surface supplies an actual first frame.
    presents.push({ firstMs: first !== null && first >= calledAt ? first - calledAt : null,
      workerQueueUs: shown!.workerQueueUs.last, frames: shown!.frames });
    latency.push(shown!.lastPresentEpochMs! - calledAt);
    work.push(shown!.evalMs.last);
    // One page for the run: its first present stays the same while the surface is kept.
    surfaces.add(shown!.firstPresentAt!);
    profile = shown!.profile;
  }
  const sorted = latency.slice(1).sort((a, b) => a - b);
  const summary = `first ${latency[0]} ms, later p50 ${sorted[Math.floor(sorted.length / 2)]}, max ${Math.max(...latency)} ms · View work max ${Math.max(...work)} ms · ${surfaces.size} surface(s)`;
  await t.attach('toast-latency', { latencyMs: latency, presents, workMs: work, surfaces: surfaces.size, firstPaint, firstSample });
  expect(surfaces.size, summary).toBe(1);
  // The bars hold for a release core; a debug one that misses them reports what it measured.
  const fast = latency[0] <= FIRST_BUDGET_MS && Math.max(...work.slice(1)) <= FRAME_BUDGET_MS;
  if (!fast && profile === 'debug') t.fail(`debug build: ${summary}`);
  expect(latency[0], summary).toBeLessThanOrEqual(FIRST_BUDGET_MS);
  expect(Math.max(...work.slice(1)), summary).toBeLessThanOrEqual(FRAME_BUDGET_MS);
});

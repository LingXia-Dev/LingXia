import { expect, test, type Fixture, type TestMetrics } from '@lingxia/test';
import type perfLab from '../../lxapp/pages/perf-lab/index';
import type { DriveRequest, PerfScene } from '../../lxapp/pages/perf-lab/index';
import { DROPPED_SHARE, FRAME_P95_REFRESHES, judgeFrames, judgeInput, judgeReveal, REVEAL_P95_MS, TICK_SHARE } from '../../lxapp/components/perf-judge';
import { dataProgress } from './perf-progress.js';
import { skipWhenCovered } from './covered.js';

type PerfLab = typeof perfLab;

// Perf lab: one workload per pipeline stage, judged with the bar the page's "Run budget" uses
// (components/perf-judge.ts). A scene that misses it fails here too; each spec attaches what it
// measured before it judges, so a red run still reports its numbers. The ones tagged `perf` judge
// timing; CI leaves them out (`--tag '!perf'`) and runs the rest, which check behavior.

test.configure({ start: { page: 'perf-lab' }, timeout: 90_000 });

// Glass held solid: a scene's numbers measure its own workload, the same on a
// device with glass and one without (dev builds only; the pin lifts with the spec).
async function scene(t: Fixture, name: string, count: number) {
  await t.app.view.environment({ glass: 'solid' });
  await t.app.view.testId(`perf-tab-${name}`).click();
  await t.app.view.testId(`perf-count-${count}`).click();
  await expect(t.app.view.testId('perf-lab')).toHaveAttribute('data-count', String(count));
}

/** Drive the scene for 5 s as "Run budget" does, then read the page's frames over the run.
 *  The page's action, not its button: a click waits for the page to settle, which a running
 *  scene never does. */
async function runBudget(t: Fixture, scene: string, count: number): Promise<TestMetrics> {
  const page = await t.app.page<PerfLab>({ name: 'perf-lab' });
  const request: DriveRequest = { scene: scene as PerfScene, ms: 5000, count };
  // The window opens before the call: a driver that sets state every tick keeps Logic busy,
  // and the action's reply can arrive only once the run is over.
  const started = Date.now();
  await page.invoke('drive', { payload: request });
  await new Promise<void>(resolve => setTimeout(resolve, Math.max(0, request.ms - (Date.now() - started))));
  // A push/pop cycle can run 800 ms past the 5 s: wait for the driver, or the next
  // navigation races the driver's own and pops a page while it is being created.
  const { tick } = await t.waitFor(() => page.data(), { until: data => data.running === '', timeout: 5000 });
  const windowMs = Date.now() - started;
  const metrics = await t.app.metrics({ page: 'perf-lab', windowMs });
  if (['data', 'state', 'text', 'images'].includes(scene)) {
    // A redraw can reuse the same Logic state. Check the View after closing the timing window.
    await t.attach('ticks-and-frames', { scene, tick, samples: metrics.samples, windowMs });
    expect(tick).toBeGreaterThan(0);
    await expect(t.app.view.testId('perf-tick')).toContainText(new RegExp(`(^|\\D)${tick}(\\D|$)`));
  }
  if (scene === 'data') {
    const progress = dataProgress(metrics, tick, request.ms, DROPPED_SHARE);
    await t.attach('data-progress', progress);
    if (!progress.pass) {
      await t.attach('metrics', metrics);
      withinBudget(t, metrics, false, progress.line);
    }
  }
  return metrics;
}

/** The bar holds for a release core; a debug one that misses it reports xfail with what it measured. */
function withinBudget(t: Fixture, metrics: TestMetrics, pass: boolean, line: string) {
  if (!pass && metrics.profile === 'debug') t.fail(`debug build: ${line}`);
  expect(pass, line).toBe(true);
}

async function expectFrames(t: Fixture, metrics: TestMetrics) {
  await t.attach('metrics', metrics);
  const verdict = judgeFrames(metrics);
  const total = metrics.samples + metrics.dropped;
  const share = total ? (100 * metrics.dropped / total).toFixed(2) + '%' : 'n/a';
  const limit = FRAME_P95_REFRESHES * (metrics.refreshMs ?? 16.7);
  const line = `${verdict.line} · p95 limit ${limit.toFixed(2)} ms`
    + ` · dropped ${metrics.dropped} of ${total} refreshes (${share}, limit ${100 * DROPPED_SHARE}%)`
    + ` · ${metrics.samples} samples (minimum 6)`;
  await t.attach('verdict', line);
  withinBudget(t, metrics, verdict.pass && metrics.samples > 5, line);
}

/** Waits until a glide has stopped: frames present only while content changes, so none for
 *  100 ms means the list holds still. A user flings again after watching it settle. */
async function glideSettled(t: Fixture, timeoutMs = 8000) {
  const until = Date.now() + timeoutMs;
  while (Date.now() < until) {
    const recent = await t.app.metrics({ windowMs: 100 });
    if (recent.samples + recent.dropped === 0) return;
    await new Promise<void>(resolve => setTimeout(resolve, 50));
  }
  throw new Error(`the list was still gliding after ${timeoutMs} ms`);
}

test('a 1000-row list keeps pace through flings', { id: 'PERF-LIST-001', tags: ['perf'], covers: ['view:list'] }, async (t) => {
  await scene(t, 'list', 1000);
  const list = t.app.view.testId('perf-list');
  const started = Date.now();
  for (const direction of ['up', 'up', 'down', 'up'] as const) {
    await t.app.view.fling(direction, 4000, { at: list });
    await glideSettled(t);
  }
  await new Promise<void>(resolve => setTimeout(resolve, 1000));
  await expectFrames(t, await t.app.metrics({ windowMs: Date.now() - started }));
});

// Each fling lands while the last one still glides, so the list window keeps shifting under input.
test('a 1000-row list keeps pace through chained flings', { id: 'PERF-LIST-002', tags: ['perf'], covers: ['view:list'] }, async (t) => {
  await scene(t, 'list', 1000);
  const list = t.app.view.testId('perf-list');
  const started = Date.now();
  for (const direction of ['up', 'up', 'up', 'down', 'down', 'up'] as const) {
    await t.app.view.fling(direction, 4000, { at: list });
    await new Promise<void>(resolve => setTimeout(resolve, 250));
  }
  await glideSettled(t);
  await expectFrames(t, await t.app.metrics({ windowMs: Date.now() - started }));
});

test('a 1000-row list keeps pace while Logic moves its anchor every tick', { id: 'PERF-DATA-001', tags: ['perf'], covers: ['view:list'] }, async (t) => {
  await scene(t, 'data', 1000);
  await expectFrames(t, await runBudget(t, 'data', 1000));
});

test('a 1000-record Logic list keeps pace while one record changes every tick', { id: 'PERF-STATE-001', tags: ['perf'], covers: ['view:list'] }, async (t) => {
  await scene(t, 'state', 1000);
  await expectFrames(t, await runBudget(t, 'state', 1000));
});

async function skipWhenReducedMotion(t: Fixture) {
  if ((await t.app.view.testId('perf-lab').getAttribute('data-reduced-motion')) === 'true') {
    t.skip('OS reducedMotion is active (e.g. Remote Desktop disables client-area animations); CSS motion scenes do not animate');
  }
}

test('250 springs at once keep pace', { id: 'PERF-ANIM-001', tags: ['perf'] }, async (t) => {
  await skipWhenCovered(t, 'perf-lab');
  await skipWhenReducedMotion(t);
  await scene(t, 'animation', 250);
  await expectFrames(t, await runBudget(t, 'animation', 250));
});

test('eight translucent, blurred and shadowed layers keep pace', { id: 'PERF-FILL-001', tags: ['perf'] }, async (t) => {
  await skipWhenCovered(t, 'perf-lab');
  await skipWhenReducedMotion(t);
  await scene(t, 'fill', 8);
  await expectFrames(t, await runBudget(t, 'fill', 8));
});

test('a mixed-script paragraph relayouts while it grows', { id: 'PERF-TEXT-001', tags: ['perf'] }, async (t) => {
  await scene(t, 'text', 4);
  await expectFrames(t, await runBudget(t, 'text', 4));
});

test('images decoding while a list scrolls keep pace', { id: 'PERF-IMAGE-001', tags: ['perf'] }, async (t) => {
  await scene(t, 'images', 96);
  await expectFrames(t, await runBudget(t, 'images', 96));
});

test('a dragged box shows the finger within the input budget', { id: 'PERF-TOUCH-001', tags: ['perf'] }, async (t) => {
  await scene(t, 'touch', 48);
  const box = t.app.view.testId('perf-box');
  const started = Date.now();
  await t.app.view.drag(box, { dx: 220, dy: 0, durationMs: 900 });
  await t.app.view.drag(box, { dx: -220, dy: 0, durationMs: 900 });
  const metrics = await t.app.metrics({ windowMs: Date.now() - started });
  await t.attach('metrics', metrics);
  const verdict = judgeInput(metrics);
  await t.attach('verdict', verdict.line);
  expect(metrics.inputToPresent.count).toBeGreaterThan(5);
  withinBudget(t, metrics, verdict.pass, verdict.line);
});

test('pushed and popped pages show their first frame within budget', { id: 'PERF-NAV-001', tags: ['perf'], covers: ['lx.nav.go', 'lx.nav.back'] }, async (t) => {
  await scene(t, 'transition', 100);
  const back = await runBudget(t, 'transition', 100);
  await t.attach('pop-metrics', back);
  const popped = judgeReveal(back);
  await t.attach('pop-verdict', popped.line);
  expect(back.reveals).toBeGreaterThan(2);
  withinBudget(t, back, popped.pass, popped.line);
  const pushes: number[] = [];
  for (let round = 0; round < 3; round++) {
    await t.app.nav.go({ page: 'perf-target', params: { rows: '100' } });
    await t.app.view.testId('perf-target').waitFor({ state: 'visible' });
    // Each push reloads the page's module; its reveal statistics outlive the reload and would
    // report an earlier push, so read the time from this load to its first present.
    const pushed = await t.waitFor(() => t.app.metrics(), { until: m => m.firstPresentAt !== null });
    pushes.push(pushed.firstPresentAt!);
    await t.app.nav.back();
  }
  await t.attach('push-first-present-ms', pushes);
  const slowest = Math.max(...pushes);
  withinBudget(t, back, slowest <= REVEAL_P95_MS, `slowest push first present ${slowest} ms (budget ${REVEAL_P95_MS} ms)`);
});

test('the list at its largest row count stays windowed and the page responsive', { id: 'PERF-LIST-MAX-001', covers: ['view:list'] }, async (t) => {
  await scene(t, 'list', 20000);
  const metrics = await t.app.metrics();
  await t.attach('metrics', metrics);
  // Only rows near the viewport are laid out, however many the list holds.
  expect(metrics.nodes!).toBeLessThan(1000);
  const list = t.app.view.testId('perf-list');
  await expect(list).toHaveAttribute('data-shown', '2000');
  // The list grows by pages as it nears its end; the first render holds one page.
  await t.app.view.fling('up', 4000, { at: list });
  await t.app.view.testId('perf-tab-fill').click();
  await expect(t.app.view.testId('perf-scene-fill')).toBeVisible();
  await t.app.view.testId('perf-tab-list').click();
  await expect(t.app.view.testId('perf-list')).toBeVisible();
  expect((await t.app.info()).appId).toBe('lingxia-showcase');
});

const RELOAD = /^(Reload page|重新载入页面)$/;
const HOME = /^(Home|首页)$/;

test('a page past its View budget shows recovery chrome while the rest of the app works', { id: 'PERF-FAIL-001', requires: { chrome: true }, expectPageFailure: { page: /perf-lab/ } }, async (t) => {
  // The act fails with the page it was acting on; the chrome is what counts.
  await t.app.view.testId('perf-stall').click().catch(() => undefined);
  // The handler spins until the limit interrupts it: 3 s of CPU, 24 s in a debug build.
  const chrome = await t.waitFor(() => t.app.chrome.elements(), { until: elements => elements.some(e => RELOAD.test(e.label)), timeout: 40_000 });
  await t.attach('chrome', chrome);
  // A real tap where the tab is on screen (a collapsed desktop sidebar shows none).
  const home = chrome.find(e => HOME.test(e.label) && (e.scope === 'tabBar' || e.scope === 'sidebar'));
  if (home) await t.app.chrome.tap({ label: home.label, scope: home.scope as 'tabBar' });
  else await t.app.nav.go({ tab: 'home' });
  await expect.poll(async () => (await t.app.nav.current()).name).toBe('home');
  await t.app.nav.go({ tab: 'perf-lab' });
  const again = await t.waitFor(() => t.app.chrome.elements(), { until: elements => elements.some(e => RELOAD.test(e.label)), timeout: 15_000 });
  await t.app.chrome.tap({ label: again.find(e => RELOAD.test(e.label))!.label, scope: 'window' });
  await expect(t.app.view.testId('perf-tab-list')).toBeVisible({ timeout: 15_000 });
});

test('state set from an awaited Logic loop keeps reaching the View', { id: 'PERF-BRIDGE-001' }, async (t) => {
  // The touch scene draws only the tick counter per update, so the View is not the limit.
  await scene(t, 'touch', 48);
  const page = await t.app.page<PerfLab>({ name: 'perf-lab' });
  const before = (await t.app.metrics()).framesTotal;
  const started = Date.now();
  await page.invoke('drive', { payload: { scene: 'text', ms: 3000, count: 1 } });
  // Action replies share the bridge with the loop's writes and must not queue behind them.
  const replies: number[] = [];
  while (Date.now() - started < 2500) {
    const sent = Date.now();
    await page.invoke('ping', {});
    replies.push(Date.now() - sent);
    await new Promise<void>(resolve => setTimeout(resolve, 100));
  }
  await new Promise<void>(resolve => setTimeout(resolve, Math.max(0, 3000 - (Date.now() - started))));
  const { tick } = await t.waitFor(() => page.data(), { until: data => data.running === '', timeout: 5000 });
  const shown = (await t.app.metrics()).framesTotal - before;
  const sorted = [...replies].sort((a, b) => a - b);
  const reply = { count: sorted.length, p50: sorted[Math.floor(sorted.length / 2)], max: sorted[sorted.length - 1] };
  await t.attach('ticks-and-frames', { tick, shown, reply });
  // Ticks come every ~18 ms from an awaited loop. The View keeps the newest state when a
  // frame is still in flight, so about one frame per two ticks shows on macOS (92 for 170)
  // and ~40 on software-rendered Windows CI VMs; the old debounce let through 8. Slower
  // WARP runners can drop to ~13 ticks and one serialized ping inside the same window.
  expect(tick).toBeGreaterThan(8);
  expect(shown).toBeGreaterThan(tick * TICK_SHARE);
  expect(reply.count).toBeGreaterThan(0);
});

test('the bridge micro-benchmark runs its writes, requests and calls', { id: 'PERF-BRIDGE-002', tags: ['perf'] }, async (t) => {
  // Latencies come from the runtime's bridge probes in debug builds: `lxdev logs --grep bridge-probe`.
  await scene(t, 'touch', 48);
  const page = await t.app.page<PerfLab>({ name: 'perf-lab' });
  const result = await page.invoke('bench', { payload: { writes: 200, requests: 100, calls: 1000 }, timeout: 60_000 });
  const pings: number[] = [];
  for (let i = 0; i < 100; i++) {
    const sent = Date.now();
    await page.invoke('ping', {});
    pings.push(Date.now() - sent);
  }
  pings.sort((a, b) => a - b);
  await t.attach('bench', { ...result, pingMs: { p50: pings[50], p95: pings[95] } });
  if (result.requestsSkipped) await t.attach('requests-skipped', result.requestsSkipped);
  expect(result.updateUs).toBeGreaterThan(0);
});

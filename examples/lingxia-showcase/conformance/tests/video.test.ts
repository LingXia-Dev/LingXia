import { expect, test } from '@lingxia/test';
import { decodePng } from './png.js';
import { skipWhenCovered } from './covered.js';
import { CONFORMANCE_APP_ID } from './conformance.js';
import { press } from './press.js';

/** Scrolls the list until a row it renders lazily exists, then brings it on screen: a wide
 * window fits less of the list, so a row may start many screens down. A row placed by estimated
 * heights can leave again once the rows above are measured, so the scroll goes on until it stays. */
async function reveal(view: View, id: string) {
  const { left, top, width, height } = await view.viewport();
  const x = left + width / 2;
  const row = view.testId(id);
  for (let step = 0; step < 60; step++) {
    if ((await row.count()) > 0) {
      try {
        return await row.scrollIntoView({ timeout: 20_000 });
      } catch (error) {
        if ((await row.count()) > 0) throw error;
      }
    }
    await view.swipe({ from: [x, top + height * 0.7], to: [x, top + height * 0.3] });
  }
  await row.scrollIntoView({ timeout: 20_000 });
}

test('a video plays in a 16:9 box and under its overlay', { start: { page: 'video' }, timeout: 90_000 }, async (t) => {
  await skipWhenCovered(t, 'video');
  const view = t.app.view;
  const hero = view.testId('video-hero');
  await expect(hero).toBeVisible();
  const box = await hero.boundingBox();
  expect(Math.abs(box.width / box.height - 16 / 9)).toBeLessThan(0.02);
  // Nothing else on the page moves: a changed screenshot is a new video frame.
  const first = (await view.screenshot()).base64;
  await expect.poll(async () => (await view.screenshot()).base64 !== first, { timeout: 10_000 }).toBe(true);
  // Playing and past its first frames, so a blank box now is a finding, not a race.
  const time = async () => Number(/([\d.]+)s \//.exec(await view.testId('video-hero-state').textContent())?.[1] ?? NaN);
  await expect.poll(time, { timeout: 5_000 }).toBeGreaterThan(0.3);
  await expectPicture(t, hero);
  await reveal(view, 'video-row-1');
  await expect(view.testId('video-row-1')).toContainText(/overlay above video|覆盖在视频上方/);
});

type Fixture = Parameters<Parameters<typeof test>[2]>[0];
type View = Fixture['app']['view'];
type Viewport = Awaited<ReturnType<View['viewport']>>;

/** Frames that only count are not a picture: the box shows colour, not black or the page, soon after
 * the player's clock runs. */
async function expectPicture(t: Fixture, video: ReturnType<View['testId']>) {
  const view = t.app.view;
  let box = await video.boundingBox();
  let viewport = await view.viewport();
  if (box.y < viewport.top || box.y + box.height > viewport.top + viewport.height) {
    const dy = box.y + box.height / 2 - (viewport.top + viewport.height / 2);
    const x = viewport.left + 12;
    const y = viewport.top + viewport.height / 2;
    await view.swipe({ from: [x, y + dy / 2], to: [x, y - dy / 2], durationMs: 600 });
    await new Promise<void>(resolve => setTimeout(resolve, 600));
    box = await video.boundingBox();
    viewport = await view.viewport();
  }
  const points: [number, number][] = [[box.x + box.width / 2, box.y - 6], ...[0.5, 0.3, 0.7].map(fx => [box.x + box.width * fx, box.y + box.height * 0.5] as [number, number])];
  // The clock runs without frames, and without a graphics card one may take seconds to come through.
  await expect.poll(async () => {
    const [page, ...samples] = await sample(t, points, viewport);
    const lit = samples.filter(([r, g, b]) => Math.max(r, g, b) > 40);
    const apart = samples.filter(rgb => rgb.some((value, i) => Math.abs(value - page[i]) > 30));
    return lit.length > 0 && apart.length > 0 ? 'picture' : `blank ${JSON.stringify({ samples, page })}`;
  }, { timeout: 5_000 }).toBe('picture');
}

/** Colours at page points from the page screenshot, decoded only down to the lowest point. */
async function sample(t: Fixture, points: [number, number][], viewport: Viewport) {
  let scale = 1;
  const at = ([x, y]: [number, number]) => [Math.round((x - viewport.left) * scale), Math.round((y - viewport.top) * scale)] as const;
  const shot = await decodePng((await t.app.view.screenshot()).base64, width => {
    scale = width / viewport.width;
    return Math.max(...points.map(point => at(point)[1]));
  });
  return points.map(point => shot.at(...at(point)));
}

test('useVideo reports playback and pauses on command', { start: { page: 'video' }, timeout: 60_000 }, async (t) => {
  await skipWhenCovered(t, 'video');
  const view = t.app.view;
  const state = view.testId('video-hero-state');
  const seconds = async () => Number(/([\d.]+)s \//.exec(await state.textContent())?.[1] ?? NaN);
  await expect(state).toHaveAttribute('data-state', 'playing');
  const start = await seconds();
  await expect.poll(seconds, { timeout: 5_000 }).toBeGreaterThan(start);
  await press(view.testId('video-hero-toggle'), async () => (await state.getAttribute('data-state')) === 'paused', { wait: 10_000 });
  await expect(state).toHaveAttribute('data-state', 'paused');
  const stopped = await seconds();
  await new Promise<void>(resolve => setTimeout(resolve, 600));
  expect(await seconds()).toBe(stopped);
  await press(view.testId('video-hero-toggle'), async () => (await state.getAttribute('data-state')) === 'playing', { wait: 10_000 });
  await expect(state).toHaveAttribute('data-state', 'playing');
});

const seconds = (text: string) => Number(/([\d.]+)s\s*$/.exec(text)?.[1] ?? NaN);

test('a quality switch keeps the position and the frames moving', { id: 'VIDEO-QUALITY-001', covers: ['view:video'], start: { page: 'video' }, timeout: 90_000 }, async (t) => {
  await skipWhenCovered(t, 'video');
  const view = t.app.view;
  const state = view.testId('video-quality-state');
  await reveal(view, 'video-quality-state');
  // Auto plays the shortest file at least as tall as the box in device pixels, else the tallest.
  const box = await view.testId('video-quality').boundingBox();
  const ratio = (await view.screenshot()).width / (await view.viewport()).width;
  await expect(state).toContainText(`auto · ${Math.round(box.height * ratio) <= 360 ? 360 : 720}p`);
  await expect.poll(async () => seconds(await state.textContent()), { timeout: 5_000 }).toBeGreaterThan(1);
  const before = seconds(await state.textContent());
  const asked = Date.now();
  await press(view.testId('video-quality-720p'), async () => (await state.textContent()).includes('720p · 720p'));
  await expect(state).toContainText('720p · 720p', { timeout: 5_000 });
  const after = seconds(await state.textContent());
  // The clip loops every 8 s; the position follows the wall clock across the switch. Each label
  // reading may be a 250 ms status tick old, so the seam itself gets the 0.5 s left over.
  const expected = (before + (Date.now() - asked) / 1000) % 8;
  const off = Math.abs(after - expected);
  const os = await t.app.logic.eval(({ lx }) => String(lx.host.info.os || '').toLowerCase());
  expect(Math.min(off, 8 - off)).toBeLessThan(os === 'windows' ? 3.0 : 0.75);
  await expect.poll(async () => seconds(await state.textContent()), { timeout: 3_000 }).not.toBe(after);
  await press(view.testId('video-quality-360p'), async () => (await state.textContent()).includes('360p · 360p'));
  await expect(state).toContainText('360p · 360p', { timeout: 5_000 });
});

test('a page under another holds its videos still and plays the playing ones again on return', { start: { page: 'video' }, timeout: 90_000 }, async (t) => {
  await skipWhenCovered(t, 'video');
  const view = t.app.view;
  const state = view.testId('video-hero-state');
  const at = async () => Number(/([\d.]+)s \//.exec(await state.textContent())?.[1] ?? NaN);
  const away = async () => {
    await t.app.nav.go({ page: 'todo' });
    await new Promise<void>(resolve => setTimeout(resolve, 2_500));
    await t.app.nav.back();
    await expect(state).toBeVisible();
  };
  await expect(state).toHaveAttribute('data-state', 'playing');
  // Early in the 6 s loop, so 2.5 s of hidden playback could not wrap back near the start.
  await expect.poll(at, { timeout: 8_000 }).toBeLessThan(2.5);
  const before = await at();
  await away();
  const back = await at();
  expect(back - before).toBeGreaterThan(-0.1);
  // The label ticks every 250 ms and a busy software renderer reads it late; a player that
  // played on while hidden would be 2.5 s further.
  expect(back - before).toBeLessThan(2.0);
  await expect(state).toHaveAttribute('data-state', 'playing');
  await expect.poll(at, { timeout: 5_000 }).toBeGreaterThan(back);
  // One the user paused stays paused.
  await press(view.testId('video-hero-toggle'), async () => (await state.getAttribute('data-state')) === 'paused', { wait: 10_000 });
  await expect(state).toHaveAttribute('data-state', 'paused');
  // The player stops within a frame or two of the state flipping; read where it settled.
  await new Promise<void>(resolve => setTimeout(resolve, 600));
  const paused = await at();
  await away();
  await expect(state).toHaveAttribute('data-state', 'paused');
  expect(await at()).toBe(paused);
});

test('a video scrolled out of view parks on its frame and plays on when it comes back', { start: { page: 'video' }, timeout: 120_000 }, async (t) => {
  await skipWhenCovered(t, 'video');
  const view = t.app.view;
  const hero = view.testId('video-hero');
  const state = view.testId('video-hero-state');
  const at = async () => Number(/([\d.]+)s \//.exec(await state.textContent())?.[1] ?? NaN);
  // Swipes, not a jump: the list keeps a row just out of view mounted, so the player parks
  // rather than going with an unmounted row.
  const { left, top, width, height } = await view.viewport();
  const x = left + width / 2;
  // A software renderer applies a swipe's scroll late: judging the next swipe before this one
  // rests would overshoot past the mounted rows.
  const rest = async () => {
    let last = (await hero.boundingBox()).y, still = 0;
    for (let read = 0; read < 12 && still < 2; read++) {
      await new Promise<void>(resolve => setTimeout(resolve, 400));
      const now = (await hero.boundingBox()).y;
      still = now === last ? still + 1 : 0;
      last = now;
    }
  };
  const away = async () => {
    for (let step = 0; step < 8; step++) {
      const box = await hero.boundingBox();
      if (box.y + box.height < top) return;
      await view.swipe({ from: [x, top + height * 0.7], to: [x, top + height * 0.3] });
      await rest();
    }
    throw new Error('the hero video did not leave the view');
  };
  await expect(state).toHaveAttribute('data-state', 'playing');
  // Early in the 6 s loop, so 1.5 s of playing on out of view could not wrap back near the start.
  await expect.poll(at, { timeout: 8_000 }).toBeLessThan(2.5);
  await away();
  await expect(state).toHaveAttribute('data-paused-by', 'parked', { timeout: 8_000 });
  const parked = await at();
  await new Promise<void>(resolve => setTimeout(resolve, 1_500));
  expect(await at()).toBe(parked);
  await hero.scrollIntoView({ timeout: 20_000 });
  await expect(state).toHaveAttribute('data-state', 'playing');
  // Moving, not past `parked`: the loop may wrap once it plays on.
  await expect.poll(at, { timeout: 5_000 }).not.toBe(parked);
  // One the page paused stays paused when it comes back.
  await press(view.testId('video-hero-toggle'), async () => (await state.getAttribute('data-paused-by')) === 'api', { wait: 10_000 });
  await expect(state).toHaveAttribute('data-paused-by', 'api');
  await away();
  await new Promise<void>(resolve => setTimeout(resolve, 600));
  await hero.scrollIntoView({ timeout: 20_000 });
  await expect(state).toHaveAttribute('data-state', 'paused');
  await expect(state).toHaveAttribute('data-paused-by', 'api');
});

// Needs the network: one public row plays Big Buck Bunny as three progressive files, the other
// Apple's HLS test stream with five renditions; an unreachable host skips.
test('public renditions switch quality over the network', { start: { page: 'video' }, tags: ['network'], timeout: 240_000 }, async (t) => {
  await skipWhenCovered(t, 'video');
  const view = t.app.view;
  const offline = () => t.skip('needs the network: the public video hosts are unreachable');
  const settle = async (id: string, done: (text: string) => boolean) => {
    const state = view.testId(id);
    const deadline = Date.now() + 20_000;
    let text = await state.textContent();
    while (!done(text) && !text.includes('E_NETWORK') && Date.now() < deadline) {
      await new Promise<void>(resolve => setTimeout(resolve, 250));
      text = await state.textContent();
    }
    if (text.includes('E_NETWORK')) offline();
    return text;
  };
  // The state reads `chosen · decoded · ...`; only the choice is the click's, the decoded height is the network's.
  const choose = async (row: 'public' | 'stream', quality: string) => {
    const state = `video-${row}-state`;
    const shown = (text: string) => text.startsWith(`${quality} · `);
    await reveal(view, `video-${row}-${quality}`);
    await press(view.testId(`video-${row}-${quality}`), async () => shown(await settle(state, () => true)), { wait: 20_000 });
    await settle(state, shown);
  };
  // Progressive: each label is its own file, so a switch changes the decoded height.
  await reveal(view, 'video-public-state');
  const files = await settle('video-public-state', text => /· [1-9]\d*p ·/.test(text));
  expect(files).toContain('360p/720p/1080p');
  for (const quality of ['1080p', '360p']) {
    await choose('public', quality);
    await expect(view.testId('video-public-state')).toContainText(`${quality} · ${quality}`, { timeout: 30_000 });
  }
  // HLS: the platform lists the stream's renditions and pins the one chosen.
  await reveal(view, 'video-stream-state');
  const renditions = await settle('video-stream-state', text => text.includes('1080p/720p/540p/360p/234p'));
  expect(renditions).toContain('1080p/720p/540p/360p/234p');
  // A pin keeps the position: the decoded height follows and the clock does not go back.
  const seconds = async () => Number((await view.testId('video-stream-state').textContent()).match(/([\d.]+)s/)?.[1]);
  for (const quality of ['540p', '360p', '1080p']) {
    const before = await seconds();
    await choose('stream', quality);
    await expect(view.testId('video-stream-state')).toContainText(`${quality} · ${quality}`, { timeout: 45_000 });
    expect(await seconds()).toBeGreaterThanOrEqual(before - 0.5);
  }
  await choose('stream', 'auto');
  await expect(view.testId('video-stream-state')).toContainText('auto · ', { timeout: 30_000 });
  await expect(view.testId('video-stream-state')).toContainText('1080p/720p/540p/360p/234p');
  // Auto climbs to 1080p on a fast network; on a software renderer the page left decoding it starves
  // the next spec's first frame.
  await choose('stream', '360p');
});

// An app that picks the quality before playback: the stream loads paused, and the first frame
// that plays is the chosen rendition, from the start.
test('an HLS quality chosen before playback starts plays from its first frame', { start: { page: 'video' }, tags: ['network'], timeout: 180_000 }, async (t) => {
  await skipWhenCovered(t, 'video');
  const view = t.app.view;
  const state = view.testId('video-pinned-state');
  await reveal(view, 'video-pinned-state');
  const deadline = Date.now() + 20_000;
  while (!(await state.textContent()).includes('234p') && Date.now() < deadline) {
    if ((await state.textContent()).includes('E_NETWORK')) t.skip('needs the network: the HLS host is unreachable');
    await new Promise<void>(resolve => setTimeout(resolve, 250));
  }
  if ((await state.textContent()).includes('E_NETWORK') || !(await state.textContent()).includes('234p')) {
    t.skip('needs the network: the HLS host is unreachable');
  }
  const seconds = (text: string) => Number(text.match(/([\d.]+)s$/)?.[1]);
  expect(seconds(await state.textContent()), 'nothing plays before the quality is chosen').toBe(0);
  const playing = (text: string) => seconds(text) > 0 && /· [1-9]\d*p ·/.test(text);
  await press(view.testId('video-pinned-play'), async () => playing(await state.textContent()), { wait: 20_000 });
  const first = await t.waitFor(() => state.textContent(), { until: playing, timeout: 10_000 });
  expect(first, 'the first frame that plays is the chosen rendition').toContain('360p · 360p');
  await expect.poll(async () => seconds(await state.textContent()), { timeout: 10_000 }).toBeGreaterThan(seconds(first) + 1);
});

// HarmonyOS's player opens this stream slowly (about 12 s on a nova 13): from the tap until a frame
// or the 15 s error, the box shows the ring, never a blank picture.
test('an HLS start shows the ring from the tap until a frame or the error with Retry', { app: CONFORMANCE_APP_ID, start: { page: 'spec-video' }, tags: ['network'], timeout: 90_000 }, async (t) => {
  await skipWhenCovered(t, 'spec-video');
  const view = t.app.view;
  const c = (part: string) => view.testId(`lab-stream-player-controls-${part}`);
  // The stream sits below the clip: scroll until its large play is on screen (aria-hidden, so the
  // tap is by point, and no locator scrolls to it).
  const area = await view.viewport();
  for (let i = 0; i < 6 && (await c('start').count()) === 0 && (await c('error').count()) === 0; i++) {
    const mid: [number, number] = [area.width / 2, area.height * 0.7];
    await view.swipe({ from: mid, to: [mid[0], mid[1] - 300], durationMs: 300 });
  }
  if ((await c('start').count()) === 0 && (await c('error').count()) > 0) {
    await expect(c('retry')).toBeVisible();
    return;
  }
  let box = await c('start').boundingBox();
  for (let i = 0; i < 6 && box.y + box.height > area.height - 48; i++) {
    const mid: [number, number] = [area.width / 2, area.height * 0.7];
    await view.swipe({ from: mid, to: [mid[0], mid[1] - 300], durationMs: 300 });
    box = await c('start').boundingBox();
  }
  const at: [number, number] = [box.x + box.width / 2, box.y + box.height / 2];
  // The frame that takes the large play away answers the tap: the ring, unless a frame or the error came first.
  await press(() => view.swipe({ from: at, to: at, durationMs: 60, hold: 0 }), async () => (await c('start').count()) === 0, { wait: 5_000 });
  expect(await c('start').count(), 'the tap took the large play away').toBe(0);
  const answer = async () => ((await c('error').count()) ? 'error' : (await c('loading').count()) ? 'ring'
    : (await c('play').getAttribute('aria-label')) === 'Pause' ? 'playing' : 'blank');
  expect(await answer(), 'the tap shows the ring at once').not.toBe('blank');
  const deadline = Date.now() + 20_000;
  let outcome = '';
  while (!outcome && Date.now() < deadline) {
    const now = await answer();
    if (now === 'error' || now === 'playing') outcome = now;
    else expect(now, `the ring while nothing shows (start ${await c('start').count()}, play "${await c('play').getAttribute('aria-label')}", `
      + `busy ${await c('play').getAttribute('aria-busy')}, time "${await c('time').textContent()}", ${Date.now() - deadline + 20_000} ms after the tap)`).toBe('ring');
    await new Promise<void>(resolve => setTimeout(resolve, 250));
  }
  expect(outcome, 'a frame or the error within the start deadline').not.toBe('');
  if (outcome === 'error') await expect(c('retry')).toBeVisible();
});

// The showcase host registers `showcase.camera`, a Rust provider that pushes synthetic H.264 + G.711
// at 720p and 360p, live and as an 8 s recording that allows one session at a time.
test('a stream pushed from Rust plays, switches quality and survives a credential rotation and a pause', { start: { page: 'video' }, timeout: 120_000 }, async (t) => {
  await skipWhenCovered(t, 'video');
  const view = t.app.view;
  await reveal(view, 'video-pushed-live-state');
  const state = view.testId('video-pushed-live-state');
  const time = async () => Number(await state.getAttribute('data-time'));
  await expect(state).toHaveAttribute('data-ready', 'ready', { timeout: 10_000 });
  await expect(state).toHaveAttribute('data-live', 'true');
  await expect(state).toHaveAttribute('data-size', '1280x720');
  await expect(state).toHaveAttribute('data-qualities', '720p,360p');
  await expect(state).toHaveAttribute('data-error', '');
  await expect.poll(time, { timeout: 5_000 }).toBeGreaterThan(0.5);
  await expectPicture(t, view.testId('video-pushed-live'));
  await press(view.testId('video-pushed-quality-360p'), async () => (await state.getAttribute('data-quality')) === '360p');
  await expect(state).toHaveAttribute('data-quality', '360p', { timeout: 5_000 });
  await expect(state).toHaveAttribute('data-size', '640x360', { timeout: 5_000 });
  // A new token keeps the same URL, so the picture never restarts.
  const rotated = await time();
  await press(view.testId('video-pushed-rotate'), async () => (await state.getAttribute('data-rotated')) === 'true');
  await expect(state).toHaveAttribute('data-rotated', 'true', { timeout: 5_000 });
  await expect.poll(time, { timeout: 5_000 }).toBeGreaterThan(rotated + 1);
  await press(view.testId('video-pushed-live-toggle'), async () => (await state.getAttribute('data-paused')) === 'true', { wait: 10_000 });
  await expect(state).toHaveAttribute('data-paused', 'true');
  await new Promise<void>(resolve => setTimeout(resolve, 600));
  const held = await time();
  await new Promise<void>(resolve => setTimeout(resolve, 800));
  expect(await time()).toBe(held);
  // A live stream reconnects at its live edge.
  await press(view.testId('video-pushed-live-toggle'), async () => (await state.getAttribute('data-paused')) === 'false', { wait: 10_000 });
  await expect(state).toHaveAttribute('data-paused', 'false');
  await expect(state).toHaveAttribute('data-ready', 'ready', { timeout: 10_000 });
  // The reconnect starts its own clock, possibly after the first reading: it plays once two
  // readings a moment apart move forward.
  await expect.poll(async () => {
    const at = await time();
    await new Promise<void>(resolve => setTimeout(resolve, 500));
    return (await time()) > at;
  }, { timeout: 10_000 }).toBe(true);
  await expect(state).toHaveAttribute('data-error', '');
});

test('a pushed recording connects on play, resumes where it paused and refuses a second session', { start: { page: 'video' }, timeout: 120_000 }, async (t) => {
  await skipWhenCovered(t, 'video');
  const view = t.app.view;
  await reveal(view, 'video-pushed-rec-play');
  const state = view.testId('video-pushed-rec-state');
  const time = async () => Number(await state.getAttribute('data-rec-time'));
  await expect(state).toHaveAttribute('data-rec-ready', /metadata|ready/, { timeout: 10_000 });
  await expect(state).toHaveAttribute('data-live', 'false');
  await expect(state).toHaveAttribute('data-rec-paused', 'true');
  expect(Math.abs(Number(await state.getAttribute('data-rec-dur')) - 8)).toBeLessThan(0.5);
  await press(view.testId('video-pushed-rec-play'), async () => (await time()) > 1);
  await expect.poll(time, { timeout: 8_000 }).toBeGreaterThan(1);
  // Pause and resume first: the recording does not loop, and on a slow runner each click
  // settles for seconds, so a later resume could find it already at its end.
  await press(view.testId('video-pushed-rec-pause'), async () => (await state.getAttribute('data-rec-paused')) === 'true');
  await expect(state).toHaveAttribute('data-rec-paused', 'true');
  await new Promise<void>(resolve => setTimeout(resolve, 600));
  const paused = await time();
  await press(view.testId('video-pushed-rec-play'), async () => (await time()) > paused + 0.5);
  await expect.poll(time, { timeout: 8_000 }).toBeGreaterThan(paused + 0.5);
  // The contender is refused every time, so it is pressed like any idempotent control.
  await press(view.testId('video-pushed-busy-play'), async () => !!(await state.getAttribute('data-busy-err')));
  await expect(state).toHaveAttribute('data-busy-err', 'videoSessionLimit', { timeout: 5_000 });
  await expect(state).toHaveAttribute('data-busy-recoverable', 'true');
  // The refused contender leaves the recording playing: it moves on, or has played to its end
  // while a slow runner settled the clicks.
  const end = Number(await state.getAttribute('data-rec-dur')) - 0.3;
  const playing = await time();
  await expect.poll(async () => { const now = await time(); return now > playing || now >= end; }, { timeout: 5_000 }).toBe(true);
  expect(await state.getAttribute('data-rec-err')).toBe('');
});

import { expect, type Fixture } from '@lingxia/test';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import type specPull from '../pages/spec-pull/index';
import { delta, refreshStrip, type Point, type RGB, type Screen } from './refresh-strip.js';

interface Phone {
  /** The OS's screen picture, read at screen pixels. */
  screen: Screen;
  /** Screen width in those pixels. */
  width: number;
  /** Most points one picture is read at: the device fixtures take 32. */
  batch?: number;
  spinner?: { center: number; radius: number };
  swipe(): Promise<unknown>;
}

/** Colour noise of a flat area: the HarmonyOS picture is a JPEG. */
const NOISE = 8;
// Clear of the spinner and a centred cutout.
const COLUMNS = [0.06, 0.18, 0.3, 0.42, 0.58, 0.66];

/** Pulls `spec-pull` in light and in dark; all that shows above its content must be its own floor. */
export async function pullShowsFloor(t: Fixture, phone: Phone) {
  // Only the Control app may set the look.
  const control = t.automation.lxapp(SHOWCASE_APP_ID).logic;
  const preference = await control.eval(({ lx }) => lx.control.preferences.appearance.get());
  t.defer(() => control.eval(({ lx }, look) => lx.control.preferences.appearance.set(look), preference));
  for (const look of ['light', 'dark'] as const) {
    await control.eval(({ lx }, look) => lx.control.preferences.appearance.set(look), look);
    await pullOnce(t, phone, look);
  }
}

async function pullOnce(t: Fixture, { screen, width, batch = 32, spinner, swipe }: Phone, look: 'light' | 'dark') {
  const page = await t.app.page<typeof specPull>({ name: 'spec-pull' });
  const view = page.view;
  await expect(view.testId('spec-pull-mark')).toBeVisible();
  const scale = width / (await view.viewport()).width;
  const statusBar = (await view.testId('page-scroll').boundingBox()).y;
  const mark = (await view.testId('spec-pull-mark').boundingBox()).y;
  expect(statusBar, 'the page pads by the status bar').toBeGreaterThan(0);

  const at = (x: number, y: number): Point => [Math.round(width * x), Math.round(y * scale)];
  const read = async (points: Point[]) => {
    const pixels: RGB[] = [];
    for (let i = 0; i < points.length; i += batch) pixels.push(...await screen.pixels(points.slice(i, i + batch)));
    return pixels;
  };
  const edge: Point[0] = width - 2;
  const row = (y: number, columns: number[]) => [...columns.map(x => at(x, y)), [edge, Math.round(y * scale)] as Point];

  const floorAt = at(0.3, mark - 8);
  let floor: RGB = [0, 0, 0];
  await expect.poll(async () => {
    const [now] = await read([floorAt]);
    const still = delta(now!, floor) <= 1;
    floor = now!;
    return still && (look === 'light' ? Math.min(...floor) > 128 : Math.max(...floor) < 96);
  }, { timeout: 10_000, message: `the page rests in ${look}` }).toBe(true);
  expect(Math.max(...floor), 'black is told from the floor').toBeGreaterThan(2 * NOISE);

  // Status bar rows, from the screen's top pixel. Each is compared with itself at rest, so a bar
  // that tints the page passes, and only where no glyph is drawn.
  const statusRows = [0, 0.25, 0.5, 0.75, 0.95].map(y => row(statusBar * y, [...COLUMNS, 0.82, 0.94]));
  const marks = (offset: number) => [0.06, 0.3, 0.66].map(x => at(x, mark + offset + 8));
  const status = statusRows.flat();
  const rest = await read([...status, ...marks(0)]);
  const markColour = rest[status.length]!;
  expect(delta(markColour, floor), 'the mark is told from the floor').toBeGreaterThan(64);
  let first = 0;
  const bands = statusRows.map(points => {
    const from = first;
    first += points.length;
    const colours = rest.slice(from, first);
    const alike = (c: RGB) => colours.flatMap((p, i) => delta(p, c) <= NOISE ? [from + i] : []);
    const kept = colours.map(alike).reduce((a, b) => b.length > a.length ? b : a);
    const colour = rest[kept[0]!]!;
    expect(kept.length, 'samples clear of the status bar glyphs').toBeGreaterThanOrEqual(3);
    expect(colour.every((v, i) => v >= floor[i]! / 2), `the page shows through the status bar: ${colour} over ${floor}`).toBe(true);
    return { kept, colour };
  });
  /** Status bar rows that lost their colour; a clock or icon that changed meanwhile covers few samples. */
  const lostRows = (pixels: RGB[]) => bands.flatMap(({ kept, colour }, i) => {
    const off = kept.filter(at => delta(pixels[at]!, colour) > NOISE);
    return off.length > kept.length / 4 ? [`status bar row ${i}: ${pixels[off[0]!]} instead of ${colour}`] : [];
  });

  const strip = await refreshStrip(t, view, screen, width, { ...spinner, label: `refresh-strip-${look}` });
  const before = (await page.data()).refreshCount;
  await swipe();
  await expect.poll(async () => (await page.data()).refreshCount).toBe(before + 1);
  let offset = 0;
  await expect.poll(async () => {
    const now = await view.refreshIndicator();
    const still = now.phase === 'refreshing' && now.offset > 0 && now.offset === offset;
    offset = now.offset;
    return still;
  }, { message: 'the pulled page comes to rest' }).toBe(true);

  const bottom = mark + offset - 4;
  // A row every 10 points, each at every other column.
  const count = Math.ceil((bottom - statusBar - 3) / 10);
  const below = Array.from({ length: count + 1 }, (_, i) =>
    row(statusBar + 3 + (bottom - statusBar - 3) * i / count, COLUMNS.filter((_, column) => column % 2 === i % 2))).flat();
  const points = [...status, ...below, ...marks(offset)];
  const pulled = await read(points);
  await t.attach(`refresh-floor-${look}.json`, JSON.stringify({ floor, statusBar, mark, offset, scale, points, rest, pulled }));
  const now = await view.refreshIndicator();
  expect(now, 'the page held still while it was read').toEqual({ phase: 'refreshing', offset });
  const wrong = lostRows(pulled);
  below.forEach(([x, y], i) => {
    const pixel = pulled[status.length + i]!;
    if (delta(pixel, floor) > NOISE) wrong.push(`(${x},${y}): ${pixel} instead of ${floor}`);
  });
  expect(wrong, `${look}: the strip above the page is its floor`).toEqual([]);
  for (const pixel of pulled.slice(-3)) expect(delta(pixel, markColour), 'the content begins below the strip').toBeLessThanOrEqual(NOISE);
  await strip.visible();

  await view.testId('spec-pull-finish').click();
  await expect.poll(async () => (await page.data()).isRefreshing).toBe(false);
  await strip.restored();
  const after = await read([...status, ...marks(0), floorAt]);
  expect(lostRows(after), `${look}: the status bar is back`).toEqual([]);
  for (const pixel of after.slice(-4, -1)) expect(delta(pixel, markColour), 'the page is back').toBeLessThanOrEqual(NOISE);
  expect(delta(after[after.length - 1]!, floor), 'the page is back').toBeLessThanOrEqual(NOISE);
  expect((await page.data()).refreshCount).toBe(before + 1);
}

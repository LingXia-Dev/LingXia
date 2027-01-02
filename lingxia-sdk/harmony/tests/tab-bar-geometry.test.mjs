import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import ts from '../../../packages/node_modules/typescript/lib/typescript.js';

const read = name => readFile(new URL(`../lingxia/src/main/ets/lxapp/${name}.ets`, import.meta.url), 'utf8');
const load = source => {
  const { outputText } = ts.transpileModule(source, {
    compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 },
  });
  return import('data:text/javascript;base64,' + Buffer.from(outputText).toString('base64'));
};
const {
  PageCapsule, capsuleBottomGap, capsuleLength, cellOf, cellRect, fitTabBar, isRegularWidth, largeBottomGap, lensPlace,
  BAR_BOTTOM, BAR_TOP, ChromeWait, TabLayout, captureEdges, menuFrame, pageChrome, snapshotEdges,
  standingInset, standingTop, stripClearance, systemInsets, tabBarShape,
} = await load(await read('tabBarGeometry'));
const aside = await read('AsideRegion');
const { fitTongue, Insets } = await load(aside.match(/^const TONGUE_.*$/gm).join('\n') +
  aside.slice(aside.indexOf('export function placeTongue'), aside.indexOf('// fillColor repaints')) +
  'export class Insets {' + aside.slice(aside.indexOf('private static barArea('), aside.indexOf('private static readInsets(')) + '}');

const space = (width, height, items, more = {}) => ({
  width, height, large: true, mainWidth: width, top: 0, bottom: 0, items, fold: -1, immersive: false, textScale: 1,
  rtl: false, ...more,
});
const fit = (...args) => {
  const { floating, edge, cell, fold } = fitTabBar(space(...args));
  return floating ? `${edge} ${cell} ${fold}` : 'strip';
};
const { CapsuleGeometry, measuredCapsuleRectJson } = await load(await read('capsuleGeometry'));
const layout = (room, buttons = 0) => new TabLayout(room, 0, 0, buttons, room.width - room.mainWidth);

test('the window alone chooses the edge, and every tab that fits is shown', () => {
  for (const [args, expected] of [
    [[600, 1000, 6], 'bottom 93 -1'],
    [[600, 600, 10], 'bottom 56 -1'],
    [[1000, 600, 6], 'left 64 -1'],
    [[1000, 600, 6, { rtl: true }], 'right 64 -1'],
    // A side panel narrows the cells, never the edge.
    [[1366, 1024, 10, { mainWidth: 683 }], 'left 64 -1'],
    [[784, 820, 6, { mainWidth: 392 }], 'bottom 58 -1'],
    [[1000, 600, 10], 'left 57 -1'],
    [[1000, 600, 10, { top: 40, bottom: 16 }], 'left 52 -1'],
    [[1000, 600, 10, { top: 40, bottom: 17 }], 'left 57 8'],
    [[1000, 600, 10, { top: 504 }], 'left 64 0'],
    // The runtime's fold is a phone's.
    [[1000, 600, 6, { fold: 4 }], 'left 64 -1'],
    [[600, 1000, 10, { textScale: 1.5 }], 'bottom 93 5'],
    [[600, 1000, 6, { textScale: 2 }], 'bottom 96 4'],
  ]) {
    assert.equal(fit(...args), expected, JSON.stringify(args));
  }
});

test('outside a large window an immersive bar is a capsule at the bottom and a standard one a strip', () => {
  const phone = { large: false, fold: 4 };
  assert.equal(fit(852, 393, 6, phone), 'strip');
  assert.equal(fit(852, 393, 6, { ...phone, immersive: true }), 'bottom 96 4');
  assert.equal(fit(360, 780, 5, { large: false, immersive: true }), 'bottom 64 -1');
  assert.equal(fit(360, 780, 5, { large: false, immersive: true, textScale: 1.6 }), 'bottom 96 2');
  assert.equal(fitTabBar(space(360, 780, 6, phone)).fold, 4);
});

test('a window stays regular a little below the boundary', () => {
  assert.deepEqual([[600, false], [599, false], [576, true], [575, true]].map(args => isRegularWidth(...args)),
    [true, false, true, false]);
});

test('a standing capsule is centred on the window unless a bar at an end is in its way', () => {
  assert.equal(standingTop(600, 392, 76, 0), 104);
  assert.equal(standingTop(600, 500, 68, 0), 76);
  assert.equal(standingTop(100, 60, 68, 0), 76);
  assert.equal(standingTop(600, 500, 0, 60), 32);
});

test('a page reads the capsule where the bar lies, with the cell under the selection', () => {
  const capsule = new PageCapsule();
  Object.assign(capsule, { width: 200, height: 64, gap: 12, lens: cellRect('bottom', 64, 3, 1, false) });
  assert.deepEqual(tabBarShape(capsule, [44, 0, 98, 0], 400, 800), [100, 714, 200, 64, 32, 68, 4, 64, 56]);

  Object.assign(capsule, { edge: 'left', width: 72, height: 200, gap: 8, top: 100, lens: cellRect('left', 64, 3, 2, false) });
  assert.deepEqual(tabBarShape(capsule, [44, 0, 0, 108], 1000, 600), [28, 100, 72, 200, 36, 4, 132, 64, 64]);
  Object.assign(capsule, { edge: 'right', lens: [] });
  assert.deepEqual(tabBarShape(capsule, [44, 108, 0, 0], 1000, 600), [900, 100, 72, 200, 36]);

  assert.deepEqual(tabBarShape(null, [44, 0, 90, 0], 400, 800), [0, 710, 400, 90, 0]);
  assert.equal(tabBarShape(null, [44, 0, 0, 108], 1000, 600), null);
});

test('cells run from the right in RTL', () => {
  const slots = [0, 1, 2].map(slot => cellRect('bottom', 60, 3, slot, true)[0]);
  assert.deepEqual(slots, [124, 64, 4]);
  assert.equal(slots[0] + 60 + 4, capsuleLength(60, 3));
});

test('a docked panel takes the system inset away from the bar beside it', () => {
  assert.equal(standingInset('right', 30, 54, 0), 54);
  assert.equal(standingInset('right', 30, 54, 400), 0);
  assert.equal(standingInset('left', 30, 54, 400), 30);
});

test('a large window clears the gesture handle or the buttons, a phone dips into the gesture zone', () => {
  for (const [inset, buttons, large, phone] of [[0, 0, 16, 12], [24, 0, 22, 18], [10, 0, 16, 12], [48, 48, 56, 56]]) {
    assert.equal(largeBottomGap(inset, buttons), large);
    assert.equal(capsuleBottomGap(inset, buttons), phone);
  }
});

test('the selection starts at its own cell when the cells were laid out anew', () => {
  const standing = 'left 8';
  assert.equal(cellOf(9, -1), 9);
  assert.equal(cellOf(9, 8), 8);
  assert.equal(cellOf(3, 8), 3);
  assert.equal(cellOf(-1, 8), -1);
  assert.equal(lensPlace(9, 'bottom -1', standing, cellOf(9, 8)), 8);
  // Under way between two cells of the same layout.
  assert.equal(lensPlace(4.5, standing, standing, 5), 4.5);
  assert.equal(lensPlace(-1, 'bottom -1', standing, 5), -1);
});

test('the tongue keeps clear of tabs at its edge, and over them leaves each cell room for a touch', () => {
  assert.deepEqual(fitTongue(1000, [], null, 56, 56, 3), [456, 32]);
  // Tabs from 300 to 700: the nearest clear place is below or above them.
  assert.deepEqual(fitTongue(1000, [], [300, 700], 56, 56, 3), [204, 32]);
  // No gap is left: back to the middle, never wide.
  assert.deepEqual(fitTongue(600, [], [100, 500], 56, 56, 3), [256, 28]);
  assert.deepEqual(fitTongue(600, [], [100, 500], 56, 56, 1), [256, 28]);
  // Not even the cutout leaves room.
  assert.deepEqual(fitTongue(600, [[0, 600]], [100, 500], 56, 56, 3), [null, 28]);
});

test('folding and unfolding use the new status, cutout, button and gesture areas, including zero', () => {
  const sample = (large, status, cutout, origin, indicator, keys) => {
    const { top, bottom, buttons } = systemInsets(status, cutout, origin, indicator, keys);
    const tabs = layout(space(large ? 800 : 360, 900, 5, { large, top, bottom, immersive: true }), buttons);
    return [top, tabs.gap, stripClearance(bottom, buttons)];
  };
  assert.deepEqual(sample(true, 32, 20, 0, 24, 0), [32, 22, 18]);
  assert.deepEqual(sample(false, 24, 42, 8, 0, 48), [34, 56, 48]);
  assert.deepEqual(sample(true, 0, 0, 0, 0, 0), [0, 16, 0]);
  assert.deepEqual(sample(false, 20, 0, 20, 24, 0), [0, 18, 18]);
});

test('hidden bars keep their space, falling back to visible areas only on error 801', () => {
  const win = {
    getWindowAvoidAreaIgnoringVisibility: type => type === 'system' ? 32 : 24,
    getWindowAvoidArea: () => 0,
  };
  assert.equal(Insets.barArea(win, 'system'), 32);
  assert.equal(Insets.barArea(win, 'indicator'), 24);
  win.getWindowAvoidAreaIgnoringVisibility = () => { throw { code: 801 }; };
  assert.equal(Insets.barArea(win, 'system'), 0);
  win.getWindowAvoidAreaIgnoringVisibility = () => { throw { code: 1300002 }; };
  assert.throws(() => Insets.barArea(win, 'system'), { code: 1300002 });
});

test('a shifted aside leaves the full status or cutout inset for other roots', () => {
  for (const [status, cutout, origin, raw, strip] of [[32, 20, 32, 32, 0], [24, 42, 8, 42, 34], [0, 0, 12, 0, 0]]) {
    const { rawTop, top } = systemInsets(status, cutout, origin, 0, 0);
    assert.deepEqual([rawTop, top], [raw, strip]);
  }
});

test('a phone WebView reserves only its own standard tab strip', () => {
  for (const immersive of [false, true]) {
    const phone = { large: false, bottom: 48, immersive };
    const tabs = layout(space(360, 780, 5, phone), 48);
    const noTabs = layout(space(780, 360, 0, phone), 48);
    for (const keyboard of [false, true]) {
      assert.equal(tabs.webBottom(true, keyboard, 112), immersive ? 0 : 112);
      assert.equal(tabs.webBottom(false, keyboard, 112), 0);
      assert.equal(noTabs.webBottom(false, keyboard, 112), 0);
    }
  }
});

test('a pushed WebView in a large window keeps button clearance independently of the parked tab', () => {
  for (const immersive of [false, true]) {
    const landscape = layout(space(1000, 600, 6, { bottom: 48, immersive }), 48);
    const portrait = layout(space(600, 1000, 6, { bottom: 48, immersive }), 48);
    assert.equal(landscape.webBottom(true, false, 72), 48);
    assert.equal(landscape.webBottom(false, false, 72), 48);
    assert.equal(portrait.webBottom(true, false, 72), immersive ? 0 : 132);
    assert.equal(portrait.webBottom(false, false, 72), 48);
    assert.equal(portrait.webBottom(true, true, 72), 48);
  }
});

test('the text menu keeps its natural width except on overflow in a large window', () => {
  assert.deepEqual(menuFrame(150, 0, 360, 0, 0, false), [150, 0]);
  assert.deepEqual(menuFrame(20, 200, 360, 0, 0, false), [12, 200]);
  assert.deepEqual(menuFrame(350, 200, 360, 0, 0, false), [148, 200]);
  assert.deepEqual(menuFrame(150, 350, 360, 0, 0, false), [12, 350]);
  assert.deepEqual(menuFrame(500, 200, 1000, 88, 0, true), [400, 200]);
  assert.deepEqual(menuFrame(100, 200, 1000, 88, 0, true), [100, 200]);
  assert.deepEqual(menuFrame(980, 200, 1000, 0, 88, true), [700, 200]);
  assert.deepEqual(menuFrame(150, 248, 360, 88, 0, true), [100, 248]);
  assert.deepEqual(menuFrame(150, 249, 360, 88, 0, true), [100, 248]);
  assert.deepEqual(menuFrame(150, 300, 360, 0, 88, true), [12, 248]);
  assert.deepEqual(menuFrame(150, 300, 320, 88, 0, true), [100, 208]);
  assert.deepEqual(menuFrame(150, 300, 320, 0, 88, true), [12, 208]);
});

test('a sheet returns the capsule to its still-visible opener without another area event', () => {
  const opener = new CapsuleGeometry();
  const sheet = new CapsuleGeometry();
  const seen = [];
  opener.take(() => seen.push(JSON.parse(measuredCapsuleRectJson()).top));
  opener.notePage(0, 0, 1000, 600);
  opener.noteFrame([903.5, 32, 84.5, 36]);
  sheet.take(() => {});
  sheet.notePage(0, 180, 1000, 420);
  sheet.noteFrame([903.5, 192, 84.5, 36]);
  assert.equal(JSON.parse(measuredCapsuleRectJson()).top, 12);
  opener.take(() => seen.push(JSON.parse(measuredCapsuleRectJson()).top));
  sheet.release();
  sheet.noteFrame([903.5, 202, 84.5, 36]);
  assert.equal(JSON.parse(measuredCapsuleRectJson()).top, 32);
  assert.deepEqual(seen, [32, 32]);
  opener.release();
  assert.equal(measuredCapsuleRectJson(), 'null');
});

test('the guest capsule is clipped to the WebView in its own coordinates', () => {
  const geometry = new CapsuleGeometry();
  geometry.take(() => {});
  geometry.noteFrame([903.5, 32, 84.5, 36]);
  assert.equal(measuredCapsuleRectJson(), 'null');
  geometry.notePage(0, 0, 912, 600);
  assert.deepEqual(JSON.parse(measuredCapsuleRectJson()),
    { left: 903.5, top: 32, right: 912, bottom: 68, width: 8.5, height: 36 });
  geometry.notePage(920, 44, 80, 18);
  assert.deepEqual(JSON.parse(measuredCapsuleRectJson()),
    { left: 0, top: 0, right: 68, bottom: 18, width: 68, height: 18 });
  geometry.notePage(0, 0, 903.5, 600);
  assert.equal(measuredCapsuleRectJson(), 'null');
  geometry.notePage(0, 68, 1000, 532);
  assert.equal(measuredCapsuleRectJson(), 'null');
  geometry.release();
});

test('a dialog drops missing edges before recapture and restores tabs after keyboard dismissal', () => {
  const snapshots = new Map();
  const update = (nav, tabs, hidden) => {
    const calls = [];
    captureEdges(snapshots, snapshotEdges(nav, tabs, hidden), () => calls.push('clear'), edge => calls.push(edge));
    return calls;
  };
  assert.deepEqual(update(true, true, false), [BAR_TOP, BAR_BOTTOM]);
  assert.deepEqual(update(true, false, false), ['clear', BAR_TOP]);
  assert.deepEqual([...snapshots.keys()], [BAR_TOP]);
  assert.deepEqual(update(true, true, false), [BAR_TOP, BAR_BOTTOM]);
  assert.deepEqual(update(true, true, true), ['clear', BAR_TOP]);
  assert.deepEqual(update(true, true, false), [BAR_TOP, BAR_BOTTOM]);
  assert.deepEqual(update(false, true, false), ['clear', BAR_BOTTOM]);
  assert.deepEqual(update(false, true, true), ['clear']);
  assert.equal(snapshots.size, 0);
});

test('only the current immersive page reads the animated selection', () => {
  let reads = 0;
  const readLens = () => ++reads;
  const measure = (immersive, lens, keyboard = false) =>
    pageChrome(layout(space(1000, 600, 6, { immersive })), 1, 60, true, keyboard, 72, lens);
  assert.deepEqual(measure(false, readLens).capsule.lens, []);
  assert.deepEqual(measure(true, null).capsule.lens, []);
  const hidden = measure(true, readLens, true);
  assert.equal(hidden.capsule, null);
  assert.deepEqual(hidden.insets, [60, 0, 0, 88]);
  assert.equal(reads, 0);
  assert.deepEqual(measure(true, readLens).capsule.lens, [4, 68, 64, 64]);
  assert.equal(reads, 1);
});

test('a phone or sheet resizes immediately and cancels any pending large-window retry', t => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const wait = new ChromeWait();
  const refit = (w, h, large = false) =>
    pageChrome(layout(space(w, h, 5, { large, immersive: true })), 1, 60, true, false, 72, null);
  assert.equal(wait.measure(refit(1000, 800, true), 360, 780, assert.fail, refit), null);
  assert.deepEqual(wait.measure(refit(780, 360), 360, 780, assert.fail, refit), refit(360, 780));
  assert.deepEqual(wait.measure(refit(800, 420), 800, 500, assert.fail, refit), refit(800, 500));
  t.mock.timers.tick(100);
});

test('a resize timeout refits the capsule to the actual surface until layout catches up', t => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const wait = new ChromeWait();
  const refit = (w, h) => pageChrome(layout(space(w / 2, h / 2, 6)), 2, 60, true, false, 72, null);
  const target = refit(2000, 1200);
  let result = null;
  let width = 1200;
  const measure = () => { result = wait.measure(target, width, 2000, measure, refit); };
  measure();
  t.mock.timers.tick(99);
  width = 1240;
  measure();
  assert.equal(result, null);
  t.mock.timers.tick(1);
  assert.deepEqual([result.width, result.height], [1240, 2000]);
  assert.deepEqual(result.insets, [120, 0, 184, 0]);
  assert.deepEqual(tabBarShape(result.capsule, result.insets, result.width, result.height),
    [36, 1840, 1168, 128, 64]);
  assert.deepEqual(wait.measure(target, 1800, 1000, measure, refit).capsule.top, 108);
  assert.equal(wait.measure(target, 2000, 1200, measure, refit), target);
  assert.deepEqual(target.insets, [120, 0, 0, 176]);
  assert.equal(wait.measure(target, 1999, 1200, measure, refit), null);
  wait.reset();
  result = null;
  t.mock.timers.tick(100);
  assert.equal(result, null);
});

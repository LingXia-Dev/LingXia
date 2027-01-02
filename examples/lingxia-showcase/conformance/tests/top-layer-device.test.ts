import { expect, test } from '@lingxia/test';
import { surface, tabCells } from './harmony-screen';
import { videoWindow } from './video-window';
import { pressBar } from './press';
import { openDemo, openUnderTabs } from './open-demo';
import { harmonyDevice, type HarmonyNode } from '@lingxia/test/showcase/helpers/harmony-device.js';

const centre = ({ bounds: [l, t, r, b] }: HarmonyNode): [number, number] => [Math.round((l + r) / 2), Math.round((t + b) / 2)];
const sum = (rgb: number[]) => rgb[0] + rgb[1] + rgb[2];

test.configure({ requires: { args: ['harmonyDevice'] } });

// A page dialog sits in the page's top layer, and its backdrop covers the host's bars as well as the
// page: under it a bar point dims as much as a page point. Read from the composited screen, since
// the bars are host views, not part of the GPU page.
test('a page dialog dims the nav and tab bars as it dims the page', {
  id: 'TOP-LAYER-BARS-001', covers: ['view:dialog'],
  reason: 'reads the composited screen through the Harmony device fixture',
  start: openUnderTabs('dialog'),
}, async (t) => {
  const view = t.app.view;
  const device = harmonyDevice(t);
  const layout = await device.nodes();
  const one = (labels: string[], pick: (nodes: HarmonyNode[]) => HarmonyNode | undefined) => {
    const node = pick(layout.filter(node => labels.includes(node.text)));
    if (!node) throw new Error(`none of ${labels.join(', ')} on screen`);
    return node;
  };
  // The nav title, the group the View tab shows, is above the tab label of the same page.
  const title = one([(await t.app.info()).navigationBar?.title ?? ''], nodes => nodes.sort((a, b) => a.bounds[1] - b.bounds[1])[0]);
  const tab = one(['View Lab', '实验室'], nodes => nodes.sort((a, b) => b.bounds[1] - a.bounds[1])[0]);
  const width = Math.max(...layout.map(node => node.bounds[2]));
  // Bar backgrounds beside their labels, and an empty page point below the centred dialog.
  const nav: [number, number] = [Math.round(width * 0.1), centre(title)[1]];
  const bar: [number, number] = [Math.round(width * 0.02), centre(tab)[1]];
  const page: [number, number] = [Math.round(width * 0.9), Math.round(centre(title)[1] + (centre(tab)[1] - centre(title)[1]) * 0.8)];
  const points = [nav, bar, page];
  const before = await device.pixels(points);
  for (const rgb of before) expect(sum(rgb), `lit before the dialog: ${rgb}`).toBeGreaterThan(150);

  await view.testId('lab-overlay-confirm').click();
  const dialog = view.getByRole('dialog', { name: 'Delete note?' });
  await expect(dialog).toBeVisible();
  await new Promise<void>(resolve => setTimeout(() => resolve(), 500));
  const after = await device.pixels(points);
  const ratio = (i: number) => sum(after[i]) / sum(before[i]);
  expect(ratio(2), `the backdrop dims the page: ${before} -> ${after}`).toBeLessThan(0.9);
  expect(Math.abs(ratio(0) - ratio(2)), `the nav bar dims as the page does: ${before[0]} -> ${after[0]}`).toBeLessThan(0.1);
  expect(Math.abs(ratio(1) - ratio(2)), `the tab bar dims as the page does: ${before[1]} -> ${after[1]}`).toBeLessThan(0.1);
  await view.testId('lab-dialog-cancel').click();
  await expect(dialog).not.toBeAttached();
});

// The system back gesture is a close request to the topmost dialog, as Escape is; the page stays.
test('the system back gesture closes an open dialog and leaves the page where it was', {
  id: 'TOP-LAYER-BACK-001', covers: ['view:dialog'],
  reason: 'performs the system back gesture through the Harmony device fixture',
  start: openDemo('dialog'),
}, async (t) => {
  const view = t.app.view;
  const device = harmonyDevice(t);
  const last = await view.testId('lab-dialog-last').textContent();
  for (const [open, name] of [['lab-overlay-confirm', 'Delete note?'], ['lab-overlay-sheet', 'Filters']] as const) {
    await view.testId(open).click();
    const dialog = view.getByRole('dialog', { name });
    await expect(dialog).toBeVisible();
    await device.edgeBack();
    await expect(dialog).not.toBeAttached();
    expect((await t.app.nav.current()).name, `back after "${name}" stays on the page`).toBe('view-overlays');
    // Back cancels without choosing an action.
    await expect(view.testId('lab-dialog-last')).toHaveText(last ?? '');
  }
});

// Full screen takes the host's bars away, and a finger on their strip reaches the page, never a tab
// item under it: a leaked tap would switch tabs or open More.
test('a finger on the covered tab bar strip in full screen stays with the video', {
  id: 'TOP-LAYER-BARS-002', covers: ['view:dialog'],
  reason: 'taps through the system input path of the Harmony device fixture',
  start: { page: 'view', params: { spec: 'video', media: 'packaged' } },
}, async (t) => {
  const view = t.app.view;
  const device = harmonyDevice(t);
  const window = await videoWindow(t);
  const inline = await view.viewport();
  const tabs = await t.waitFor(() => tabCells(t), {
    until: cells => cells.some(cell => cell.selected) && cells.some(cell => !cell.selected),
  });
  await view.testId('lab-video-player-controls-fullscreen').click();
  const layer = view.testId('lab-video-player-controls-fullscreen-view');
  await expect(layer).toBeVisible();
  await window.check(window.full(true));
  await expect.poll(() => tabCells(t)).toEqual([]);

  const { layout, left, top, scale } = await surface(t);
  const labels = tabs.map(tab => tab.label).filter(Boolean);
  expect(layout.filter(n => labels.includes(n.text) || labels.includes(n.description)), 'no tab under the video').toEqual([]);
  const full = await view.viewport();
  const controls: Awaited<ReturnType<typeof layer.touchTarget>>[] = [];
  for (const part of ['play', 'scrub', 'settings', 'mute', 'fullscreen', 'close', 'start', 'retry']) {
    const control = view.testId('lab-video-player-controls-full-' + part);
    if ((part === 'start' || part === 'retry') && !(await control.count())) continue;
    controls.push(await control.touchTarget());
  }
  // Only a phone turns, carrying its centred strip to the new bottom edge.
  // Probe every other tab, lower in its cell if the scrubber overlaps the centre.
  let tapped = 0;
  for (const { selected, bounds: [x, y, w, h], label } of tabs) {
    if (selected || w <= 0 || h <= 0) continue;
    const point = [0.5, 0.75].map(fraction => ({
      x: x + w / 2 + (full.width - inline.width) / 2,
      y: y + h * fraction + full.height - inline.height,
    })).find(({ x, y }) => x > 0 && x < full.width && y > 0 && y < full.height && !controls.some(box =>
      x >= box.x - 1 && x <= box.x + box.width + 1 && y >= box.y - 1 && y <= box.y + box.height + 1));
    if (!point) continue;
    await device.click(Math.round(left + point.x * scale), Math.round(top + point.y * scale));
    tapped++;
    await new Promise<void>(resolve => setTimeout(resolve, 400));
    expect((await t.app.nav.current()).name, `tap over ${label}`).toBe('view');
    await expect(layer).toBeVisible();
    await expect(view.testId('lab-video-player-controls-full-menu')).not.toBeAttached();
  }
  expect(tapped, 'unselected tabs clear of the player controls').toBeGreaterThan(0);
  await pressBar(view, 'lab-video-player', 'fullscreen');
  await expect(layer).not.toBeAttached();
  await window.check(window.inline);
  await expect.poll(async () => (await tabCells(t)).length).toBe(tabs.length);
});

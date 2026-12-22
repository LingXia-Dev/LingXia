import { expect, test } from '@lingxia/test';

const pause = (ms: number) => new Promise<void>(resolve => setTimeout(resolve, ms));

// Real HID input through the window server, the path a person's mouse takes. App-mouse events
// reach the window directly and never start a background window move, so only this catches one.
test('slider: a real mouse drag moves the thumb, never the window', { id: 'PHYSICAL-DRAG-001', start: { page: 'slider' }, timeout: 60_000 }, async (t) => {
  const os: string = await t.app.logic.eval(({ lx }) => String(lx.host.info.os || '').toLowerCase());
  if (os !== 'macos') t.skip(`physical input is checked on macos, not ${os}`);
  const desktop = t.automation.desktop;
  const permissions = await desktop.permissions();
  if (!permissions.input) t.skip('this process may not send physical input');
  const view = t.app.view;
  const volume = view.getByRole('slider', { name: 'Volume' });
  await volume.press('End');
  await expect(volume).toHaveValue('100');

  // The page's window is the one whose accessibility tree holds the slider; its frame there is in screen points.
  let found: { id: string; x: number; y: number; w: number; h: number } | undefined;
  for (const w of await desktop.windows()) {
    if (!w.visible) continue;
    const hits = await desktop.ax.query({ window: w.id, match: 'name:Volume', all: true }).catch(() => []);
    const slider = hits.find(node => node.role === 'slider');
    if (slider) { found = { id: w.id, ...slider.rect }; break; }
  }
  if (!found) throw new Error('no window shows the Volume slider');
  await desktop.window.focus({ window: found.id });
  const before = (await desktop.window.status({ window: found.id })).bounds;

  const y = Math.round(found.y + found.h / 2);
  const from: [number, number] = [Math.round(found.x + found.w - 6), y];
  // No `window`: the drag goes through the window server like a physical mouse.
  await desktop.pointer.drag({ from, to: [from[0] - 150, y] });
  await pause(300);

  expect((await desktop.window.status({ window: found.id })).bounds).toEqual(before);
  await expect(volume).not.toHaveValue('100');
});

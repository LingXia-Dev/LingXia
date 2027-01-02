import { expect, test } from '@lingxia/test';
import { openUnderTabs } from './open-demo';
import { rawAutomation } from '@lingxia/test/runner';
import { androidDevice, type AndroidNode } from '@lingxia/test/showcase/helpers/android-device.js';

const centre = (node: AndroidNode): [number, number] =>
  [Math.round((node.bounds[0] + node.bounds[2]) / 2), Math.round((node.bounds[1] + node.bounds[3]) / 2)];
const sum = (rgb: number[]) => rgb[0] + rgb[1] + rgb[2];
const same = (a: number[], b: number[]) => a.every((channel, i) => Math.abs(channel - b[i]) <= 8);

// What the docs promise about a float: it is not part of the page that opened it, so it stays open
// while that page navigates, and it sits above the page's own top layer. Read from the composited
// screen, since each sits on its own surface.
test('a float outlives its opener navigating away and stays above a page dialog', {
  id: 'SURFACE-FLOAT-STACK-001', covers: ['lx.nav.go', 'view:dialog'],
  requires: { args: ['androidDevice'] }, reason: 'reads the composited screen through the Android device fixture',
  start: openUnderTabs('sheet'),
}, async (t) => {
  const app = t.app;
  const device = androidDevice(t);
  const key = `surface-float-stack-${Date.now()}`;
  try {
    await app.logic.eval(async ({ lx }, key) => {
      // Leave the sheet button reachable. The default outside tap dismisses
      // the float and would test dismissal instead of stacking.
      await lx.nav.open({ page: 'surface' }, {
        placement: 'float', key, position: 'end', size: { width: '50%', height: '65%' },
        interaction: { modal: false, dismiss: 'none' },
      }).opened;
    }, key);
    await expect((await app.page({ name: 'surface' })).view.testId('surface-counter')).toBeVisible();

    await app.nav.go({ page: 'motion-target' });
    await app.nav.back();
    expect(await app.logic.eval(({ lx }, key) => lx.nav.surface(key)?.alive === true, key)).toBe(true);
    await expect((await app.page({ name: 'surface' })).view.testId('surface-counter')).toBeVisible();

    // The float's own elements the accessibility tree shows (values a list reads out are not
    // nodes of their own): three points across the area they span.
    const shown = (await device.nodes()).filter(node => /:id\/surface-[a-z-]+$/.test(node.resource) && node.bounds[2] > node.bounds[0]);
    expect(shown.length, 'the float shows its page').toBeGreaterThanOrEqual(1);
    const left = Math.min(...shown.map(node => node.bounds[0]));
    const right = Math.max(...shown.map(node => node.bounds[2]));
    const middle = Math.round(shown.reduce((sum, node) => sum + centre(node)[1], 0) / shown.length);
    const float = [0.25, 0.5, 0.75].map(f => [Math.round(left + (right - left) * f), middle] as [number, number]);
    // Page points beside the float and above the sheet, where its scrim dims the page. Further
    // down a white card under the white sheet would read as no change.
    expect(left).toBeGreaterThan(20);
    const { height } = await device.size();
    const page = [0.14, 0.18, 0.22, 0.26, 0.3].map(f => [Math.round(left / 4), Math.round(height * f)] as [number, number]);
    const before = await device.pixels([...float, ...page]);

    const lab = (await app.page({ name: 'view' })).view;
    await lab.testId('lab-detents-open').click();
    await expect(lab.getByRole('dialog', { name: 'Places' })).toBeVisible();
    let after = before;
    await expect.poll(async () => {
      after = await device.pixels([...float, ...page]);
      return page.filter((_, i) => sum(after[float.length + i]) < 0.9 * sum(before[float.length + i])).length;
    }, { timeout: 10_000, message: 'the page dialog dims most of the page where the float is not' }).toBeGreaterThanOrEqual(3);
    for (let i = 0; i < float.length; i++)
      expect(same(before[i], after[i]), `float pixel ${i} unchanged by the page dialog`).toBe(true);
  } finally {
    await app.logic.eval(async ({ lx }, key) => {
      const surface = lx.nav.surface(key);
      if (surface?.kind === 'page') await surface.close();
    }, key);
  }
});

// A hidden or closed float leaves nothing in front: the next dialog lies over the page, on the
// screen and within reach, also when the app never had the keyboard.
test('a modal float keeps presses from the page, and a dialog shows once it is hidden or closed', {
  id: 'SURFACE-FLOAT-DIALOG-001', covers: ['lx.nav.go', 'lx.ui.confirm'],
  start: { page: 'surface' },
  requires: { input: ['touch', 'mouse'] },
}, async (t) => {
  const app = t.app;
  const home = await app.page({ name: 'surface' });
  const under = home.view.testId('surface-increment');
  const key = `surface-float-dialog-${Date.now()}`;
  const close = () => app.logic.eval(async ({ lx }, key) => {
    const surface = lx.nav.surface(key);
    if (surface?.kind === 'page') await surface.close();
  }, key);
  const asks = async () => {
    await app.logic.eval(({ lx }) => { void lx.ui.confirm('Delete?', { message: 'It cannot come back.' }); });
    await app.feedback.view.testId('lx-modal-cancel').click();
    await expect(app.feedback.view.testId('lx-modal')).toHaveCount(0);
  };
  try {
    await app.logic.eval(async ({ lx }, key) => {
      await lx.nav.open({ page: 'motion-target' }, { placement: 'float', key, interaction: { modal: true } }).opened;
    }, key);
    await t.reject(() => under.click({ timeout: 1_000 }), { message: /covered/ });
    await app.logic.eval(({ lx }, key) => {
      const surface = lx.nav.surface(key);
      if (surface?.kind === 'page') surface.hide();
    }, key);
    await asks();
  } finally {
    await close();
  }
  await asks();
  await under.click();
  await expect(home.view.testId('surface-counter')).toHaveText('1');
});

/** RGBA rows of an 8-bit, non-interlaced RGB or RGBA PNG. */
async function decodePng(base64: string): Promise<{ width: number; height: number; at(x: number, y: number): number[] }> {
  const alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
  const clean = base64.replace(/=+$/, '');
  const bytes = new Uint8Array(Math.floor(clean.length * 3 / 4));
  for (let i = 0, o = 0, bits = 0, acc = 0; i < clean.length; i++) {
    acc = (acc << 6) | alphabet.indexOf(clean[i]);
    bits += 6;
    if (bits >= 8) {
      bits -= 8;
      bytes[o++] = (acc >> bits) & 255;
    }
  }
  const view = new DataView(bytes.buffer);
  let width = 0, height = 0, channels = 4;
  const idat: Uint8Array[] = [];
  for (let at = 8; at < bytes.length;) {
    const length = view.getUint32(at);
    const type = String.fromCharCode(...bytes.subarray(at + 4, at + 8));
    const data = bytes.subarray(at + 8, at + 8 + length);
    if (type === 'IHDR') {
      width = view.getUint32(at + 8);
      height = view.getUint32(at + 12);
      if (data[8] !== 8 || data[12] !== 0 || (data[9] !== 6 && data[9] !== 2)) throw new Error(`unsupported PNG: depth ${data[8]} colour ${data[9]}`);
      channels = data[9] === 6 ? 4 : 3;
    } else if (type === 'IDAT') idat.push(data);
    at += 12 + length;
  }
  const inflate = new DecompressionStream('deflate');
  const writer = inflate.writable.getWriter();
  for (const chunk of idat) void writer.write(chunk);
  void writer.close();
  const raw = new Uint8Array(await new Response(inflate.readable).arrayBuffer());
  const stride = width * channels;
  const pixels = new Uint8Array(stride * height);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (stride + 1)];
    const row = raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1));
    for (let i = 0; i < stride; i++) {
      const a = i >= channels ? pixels[y * stride + i - channels] : 0;
      const b = y > 0 ? pixels[(y - 1) * stride + i] : 0;
      const c = i >= channels && y > 0 ? pixels[(y - 1) * stride + i - channels] : 0;
      const p = a + b - c;
      const pa = Math.abs(p - a), pb = Math.abs(p - b), pc = Math.abs(p - c);
      const predictor = [0, a, b, (a + b) >> 1, pa <= pb && pa <= pc ? a : pb <= pc ? b : c][filter];
      pixels[y * stride + i] = (row[i] + predictor) & 255;
    }
  }
  return { width, height, at: (x, y) => [...pixels.subarray((y * width + x) * channels, (y * width + x) * channels + 3)] };
}

// The host screenshot composites every window: a modal float shows its card, and around it the
// page under a scrim rather than the float window's opaque snapshot.
test('a host screenshot shows the page dimmed around a modal float card', {
  id: 'SURFACE-FLOAT-SHOT-001', covers: ['lx.nav.go'],
  start: { page: 'view' },
}, async (t) => {
  const app = t.app;
  const os = await app.logic.eval(({ lx }) => String(lx.host.info.os || '').toLowerCase());
  if (os !== 'ios') t.skip('the iOS capture composites windows itself');
  const shot = async () => decodePng((await rawAutomation().lxapps.screenshot()).base64);
  const key = `surface-float-shot-${Date.now()}`;
  // Outside a centred 60% x 40% card: near the left edge, at several heights.
  const outside = (s: { width: number; height: number }) =>
    [0.15, 0.25, 0.75, 0.85].flatMap(y => [0.05, 0.1].map(x => [Math.round(s.width * x), Math.round(s.height * y)]));
  const before = await shot();
  const lit = outside(before).filter(([x, y]) => before.at(x, y).some(v => v > 60));
  expect(lit.length, 'the GPU page is in the screenshot, not black').toBeGreaterThan(4);
  try {
    await app.logic.eval(async ({ lx }, key) => {
      await lx.nav.open({ page: 'surface' }, { placement: 'float', key, size: { width: '60%', height: '40%' }, interaction: { modal: true } }).opened;
    }, key);
    await expect((await app.page({ name: 'surface' })).view.testId('surface-counter')).toBeAttached();
    await new Promise<void>(resolve => setTimeout(() => resolve(), 600));
    const after = await shot();
    for (const [x, y] of lit) {
      const dimmed = before.at(x, y).map(v => v * 0.55);
      const got = after.at(x, y);
      expect(got.every((v, i) => Math.abs(v - dimmed[i]) <= 16), `(${x},${y}) ${before.at(x, y)} -> ${got}, a 45% scrim over the page`).toBe(true);
    }
    const card = after.at(Math.round(after.width / 2), Math.round(after.height / 2));
    expect(card.some(v => v > 60), `the card's GPU page is drawn: ${card}`).toBe(true);
  } finally {
    await app.logic.eval(async ({ lx }, key) => {
      const surface = lx.nav.surface(key);
      if (surface?.kind === 'page') await surface.close();
    }, key);
  }
});

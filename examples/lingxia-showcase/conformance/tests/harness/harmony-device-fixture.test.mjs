import { videoFrame } from './harmony-rotation.mjs';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { bmpPixels, createHarmonyDeviceFixture, layoutNodes } from './harmony-device-fixture.mjs';

async function serve(t, deps) {
  const { server, token } = createHarmonyDeviceFixture(deps);
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  t.after(() => new Promise((resolve) => { server.close(resolve); server.closeAllConnections(); }));
  return `http://127.0.0.1:${server.address().port}/${token}`;
}

// A 2x2 BMP, bottom-up, 24-bit: row 0 red then green, row 1 blue then white.
function bmp(signedHeight) {
  const stride = 8, offset = 54, raw = Buffer.alloc(offset + stride * 2);
  raw.write('BM', 0, 'latin1');
  raw.writeUInt32LE(offset, 10);
  raw.writeInt32LE(2, 18);
  raw.writeInt32LE(signedHeight, 22);
  raw.writeUInt16LE(24, 28);
  const rows = [[[255, 0, 0], [0, 255, 0]], [[0, 0, 255], [255, 255, 255]]];
  rows.forEach((row, y) => row.forEach(([r, g, b], x) => {
    const at = offset + (signedHeight > 0 ? 1 - y : y) * stride + x * 3;
    raw[at] = b; raw[at + 1] = g; raw[at + 2] = r;
  }));
  return raw;
}

test('orientation reads the focused window detail and rejects missing evidence', async t => {
  let list = 'Focus window: 2201\r\n';
  let detail = 'Orientation: 8\r\n';
  const base = await serve(t, { hdc: async args => {
    assert.deepEqual(args.slice(0, 5), ['shell', 'hidumper', '-s', 'WindowManagerService', '-a']);
    if (args[5] === '-a') return list;
    assert.equal(args[5], '-w 2201');
    return detail;
  } });
  const read = () => fetch(base + '/orientation');
  assert.deepEqual(await (await read()).json(), { orientation: 8 });
  detail = 'WindowRect: [ 0, 0, 1084, 2412 ]';
  assert.equal((await read()).status, 500);
  list = 'All Focus window: 2201';
  assert.equal((await read()).status, 500);
});

test('pixels read a BMP either way up', () => {
  for (const height of [2, -2]) {
    assert.deepEqual(bmpPixels(bmp(height), [[0, 0], [1, 0], [0, 1], [1, 1]]),
      [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255]]);
  }
  assert.throws(() => bmpPixels(bmp(2), [[2, 0]]), /outside/);
});

test('the layout flattens to text, id, type, description and pixel bounds', () => {
  const json = JSON.stringify({ attributes: { bounds: '[0,0][1080,2400]', type: 'root' }, children: [
    { attributes: { text: 'View lab', id: 'title', type: 'Text', description: 'Lab', bounds: '[400,120][680,180]' }, children: [] },
  ] });
  assert.deepEqual(layoutNodes(json), [
    { text: '', id: '', type: 'root', description: '', bounds: [0, 0, 1080, 2400] },
    { text: 'View lab', id: 'title', type: 'Text', description: 'Lab', bounds: [400, 120, 680, 180] },
  ]);
});

test('device input requires the capability URL and rejects shell-shaped arguments', async (t) => {
  const calls = [];
  const base = await serve(t, { hdc: async (args) => { calls.push(args); return ''; }, screen: async () => bmp(2) });
  const post = (path, body) => fetch(`${base}/${path}`, { method: 'POST', body: JSON.stringify(body) });
  assert.equal((await fetch(`${base.replace(/\/[^/]+$/, '/wrong')}/health`)).status, 404);
  for (const [operation, body] of [
    ['swipe', { x1: '0; reboot', y1: 0, x2: 1, y2: 1, velocity: 600 }],
    ['swipe', { x1: 0, y1: 0, x2: 1, y2: 1, velocity: 50 }],
    ['pixels', { points: [[0, -1]] }],
    ['key', { key: 'Back' }],
    ['longClick', { x: 1.5, y: 2 }],
    ['videoRotation', { x: '1; reboot', y: 2 }],
    ['heldPixels', { x: 1, y: 1, points: [] }],
  ]) assert.equal((await post(operation, body)).status, 400);
  assert.deepEqual(calls, []);
  assert.equal((await post('swipe', { x1: 2, y1: 1200, x2: 540, y2: 1200, velocity: 1500 })).status, 200);
  assert.equal((await post('longClick', { x: 300, y: 900 })).status, 200);
  assert.deepEqual(calls, [['shell', 'uitest', 'uiInput', 'swipe', '2', '1200', '540', '1200', '1500'],
    ['shell', 'uitest', 'uiInput', 'longClick', '300', '900']]);
  assert.deepEqual((await (await post('pixels', { points: [[1, 1]] })).json()).pixels, [[255, 255, 255]]);
  assert.deepEqual((await (await post('heldPixels', { x: 1, y: 1, points: [[1, 1]] })).json()).pixels, [[255, 255, 255]]);
  assert.deepEqual(calls.at(-1), ['shell', 'uitest', 'uiInput', 'longClick', '1', '1']);
});

test('the layout dump is read and then removed from the device', async (t) => {
  const calls = [];
  const base = await serve(t, {
    hdc: async (args) => {
      calls.push(args[1]);
      return args[1] === 'cat' ? JSON.stringify({ attributes: { bounds: '[0,0][10,10]' } }) : '';
    },
    screen: async () => bmp(2),
  });
  const { nodes } = await (await fetch(`${base}/layout`)).json();
  assert.deepEqual(nodes, [{ text: '', id: '', type: '', description: '', bounds: [0, 0, 10, 10] }]);
  assert.deepEqual(calls, ['uitest', 'cat', 'rm']);
});

test('a display turn preserves the measured picture aspect, stretching the same picture does not', () => {
  const frame = (across, down, angle) => {
    const raw = Buffer.alloc(54 + 240 * 240 * 3);
    raw.write('BM');
    raw.writeUInt32LE(54, 10);
    raw.writeInt32LE(240, 18);
    raw.writeInt32LE(240, 22);
    raw.writeUInt16LE(24, 28);
    for (let y = 0; y < 240; y++) for (let x = 0; x < 240; x++) {
      const u = (x - 120) * Math.cos(angle) + (y - 120) * Math.sin(angle);
      const v = (y - 120) * Math.cos(angle) - (x - 120) * Math.sin(angle);
      if ((Math.abs(u) <= across / 2 && Math.abs(v) <= down / 2) || (x < 16 && y < 16)) {
        const offset = 54 + (240 * y + x) * 3;
        if (u < 0) raw[offset + 2] = 255;
        else raw[offset] = raw[offset + 1] = 255;
      }
    }
    const { pictureWidth, pictureHeight } = videoFrame(raw);
    return pictureWidth / pictureHeight;
  };
  for (const angle of [0, Math.PI / 6, Math.PI / 2]) {
    assert.ok(Math.abs(frame(160, 90, angle) - 16 / 9) < 0.03);
  }
  assert.ok(frame(220, 25, 0) > 8);
  assert.ok(frame(90, 160, 0) < 1);
});

test('a grey JPEG seam between yellow and blue does not split the six bars during rotation', () => {
  const frame = (turned, across, down, gap = 1) => {
    const raw = Buffer.alloc(54 + 240 * 240 * 3);
    raw.write('BM');
    raw.writeUInt32LE(54, 10);
    raw.writeInt32LE(240, 18);
    raw.writeInt32LE(240, 22);
    raw.writeUInt16LE(24, 28);
    const bars = [0xff0000, 0x00ff00, 0xffff00, 0x0000ff, 0xff00ff, 0x00ffff];
    for (let u = 0; u < across; u++) for (let v = 0; v < down; v++) {
      const along = (240 - across) / 2 + u;
      const index = turned ? (239 - along) * 240 + v : (v + 20) * 240 + along;
      const grey = u >= across / 2 && u < across / 2 + gap;
      raw.writeUIntLE(grey ? 0x6b666a : bars[Math.floor(6 * u / across)], 54 + index * 3, 3);
    }
    return videoFrame(raw);
  };
  const cropped = frame(true, 222, 82);
  assert.deepEqual([cropped.pictureWidth, cropped.pictureHeight, cropped.rotation, cropped.touchesEdge], [222, 82, -90, true]);
  const stretched = frame(false, 216, 30);
  assert.equal(stretched.pictureWidth / stretched.pictureHeight, 7.2);
  assert.throws(() => frame(true, 222, 82, 2), /both ends/);
});

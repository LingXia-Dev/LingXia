import { execFile } from 'node:child_process';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { basename, join } from 'node:path';
import { promisify } from 'node:util';

const execute = promisify(execFile);

// Only the six colour bars in the wide video have saturated rows and columns
// this long. Ignore the dev mark, the controls and JPEG noise in the letterbox.
export function videoFrame(bmp) {
  const offset = bmp.readUInt32LE(10), width = bmp.readInt32LE(18), height = Math.abs(bmp.readInt32LE(22));
  const depth = bmp.readUInt16LE(28), stride = Math.ceil(depth * width / 32) * 4;
  if (bmp.toString('latin1', 0, 2) !== 'BM' || ![24, 32].includes(depth) || width <= 0 || !height
      || offset + height * stride > bmp.length) throw new Error('invalid rotation frame');
  // Work on a small grid and keep only the largest connected patch. System
  // icons can be as saturated as the video while the old window rotates.
  const step = Math.max(1, Math.floor(Math.min(width, height) / 320));
  const w = Math.ceil(width / step), h = Math.ceil(height / step);
  const mask = new Uint8Array(w * h), bright = new Uint8Array(w * h), stripe = new Int8Array(w * h);
  const seam = new Int8Array(w * h);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const at = offset + y * step * stride + x * step * depth / 8;
      const b = bmp[at], g = bmp[at + 1], r = bmp[at + 2];
      const index = y * w + x;
      // A dark control scrim connects the patch but its JPEG fringe is not a picture edge.
      const saturation = Math.max(r, g, b) - Math.min(r, g, b);
      if (saturation > 28) mask[index] = 1;
      if (saturation > 120) bright[index] = 1;
      if (Math.min(r, g) > b + 120) seam[index] = -1;
      if (b > Math.max(r, g) + 120) seam[index] = 1;
      if (saturation <= 28 && g >= 60 && g <= 190) seam[index] = 2;
      // The red and cyan ends identify the clip's horizontal axis when it turns.
      if (r > Math.max(g, b) + 60) stripe[index] = -1;
      if (Math.min(g, b) > r + 60) stripe[index] = 1;
    }
  }
  // JPEG mixes the complementary yellow and blue bars to grey at their
  // boundary. A single grey sample can split the picture in half. Connect
  // only that seam, without counting the sample as a bright edge.
  for (let i = 0; i < seam.length; i++) {
    if (seam[i] !== 2) continue;
    const across = i % w > 0 && i % w < w - 1 && seam[i - 1] * seam[i + 1] === -1;
    if (across || seam[i - w] * seam[i + w] === -1) mask[i] = 1;
  }
  let largest = [];
  for (let i = 0; i < mask.length; i++) {
    if (!mask[i]) continue;
    const patch = [i];
    mask[i] = 0;
    const add = j => {
      if (mask[j]) { mask[j] = 0; patch.push(j); }
    };
    for (let j = 0; j < patch.length; j++) {
      const at = patch[j];
      if (at % w) add(at - 1);
      if (at % w !== w - 1) add(at + 1);
      add(at - w);
      add(at + w);
    }
    if (patch.length > largest.length) largest = patch;
  }
  // Measure along the picture's edges, not the display axes. At a quarter
  // turn the entire previous window can still be shown sideways.
  const red = largest.filter(i => stripe[i] === -1), cyan = largest.filter(i => stripe[i] === 1);
  if (!red.length || !cyan.length) throw new Error('cannot identify both ends of the video colour bars');
  const mean = (pixels, project) => pixels.reduce((sum, i) => sum + project(i), 0) / pixels.length;
  const delta = project => mean(cyan, project) - mean(red, project);
  const dx = delta(i => i % w), dy = delta(i => Math.floor(i / w));
  // Only the outermost bright points of each row can touch the bounding box.
  const first = new Int32Array(h).fill(w), last = new Int32Array(h).fill(-1);
  for (const index of largest) {
    if (!bright[index]) continue;
    const x = index % w, y = Math.floor(index / w);
    first[y] = Math.min(first[y], x);
    last[y] = Math.max(last[y], x);
  }
  const edges = [];
  for (let y = 0; y < h; y++) if (last[y] >= 0) edges.push(y * w + first[y], y * w + last[y]);
  let pictureWidth = 0, pictureHeight = 0, area = Infinity, rotation = 0;
  for (let tenth = 0; tenth < 900; tenth++) {
    const angle = tenth / 10;
    const a = Math.cos(angle * Math.PI / 180), b = Math.sin(angle * Math.PI / 180);
    let l = Infinity, r = -Infinity, t = Infinity, d = -Infinity;
    for (const index of edges) {
      const x = index % w, y = Math.floor(index / w);
      const u = x * a + y * b, v = y * a - x * b;
      l = Math.min(l, u); r = Math.max(r, u);
      t = Math.min(t, v); d = Math.max(d, v);
    }
    const across = r - l + 1, down = d - t + 1;
    if (across * down < area) {
      area = across * down;
      const along = Math.abs(dx * a + dy * b) >= Math.abs(dy * a - dx * b);
      rotation = along ? angle : angle - 90;
      pictureWidth = Math.round((along ? across : down) * step);
      pictureHeight = Math.round((along ? down : across) * step);
    }
  }
  const touchesEdge = largest.some(i => i % w === 0 || i % w === w - 1 || i < w || i >= w * (h - 1));
  return { width, height, pictureWidth, pictureHeight, rotation, touchesEdge };
}

// Capture on the device. Waiting for each HDC round trip would miss the old
// buffer being composed into the new window before the first landscape frame.
export async function tapThroughRotation(hdc, x, y) {
  const dir = await mkdtemp(join(tmpdir(), 'lingxia-turn-'));
  const remote = `/data/local/tmp/${basename(dir)}`;
  const count = 16;
  const paths = Array.from({ length: count }, (_, i) => `${remote}/${i}.jpeg`);
  try {
    await hdc(['shell', `mkdir ${remote} || exit 1
      snapshot_display -f ${paths[0]} >/dev/null || exit 1
      uitest uiInput click ${x} ${y} &
      i=1
      while [ $i -lt ${count - 1} ]; do
        snapshot_display -f ${remote}/$i.jpeg >/dev/null &
        i=$((i+1))
        sleep 0.06
      done
      wait
      snapshot_display -f ${paths.at(-1)} >/dev/null`]);
    await hdc(['file', 'recv', remote, dir]);
    const shots = paths.map(path => join(dir, basename(remote), basename(path)));
    await execute('sips', ['-s', 'format', 'bmp', ...shots, '--out', dir], { timeout: 15000 });
    const frames = [];
    for (let i = 0; i < count; i++) {
      frames.push(videoFrame(await readFile(join(dir, `${i}.bmp`))));
    }
    return frames;
  } finally {
    await hdc(['shell', 'rm', '-f', ...paths]).catch(() => {});
    await hdc(['shell', 'rmdir', remote]).catch(() => {});
    await rm(dir, { recursive: true, force: true });
  }
}

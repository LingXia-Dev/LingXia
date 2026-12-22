#!/usr/bin/env node
// Pictures of every gallery page on the macOS Runner at fixed sizes, light and dark, for a person to
// look at: a contact sheet of one capture, and a before-and-after of one change.
//
//   node scripts/visual-diff.mjs capture   run the capture spec per preset into gallery/.visual/current
//   node scripts/visual-diff.mjs sheet     contact sheets of a capture: each page light and dark side by side
//   node scripts/visual-diff.mjs diff --against <name>
//                                          compare current with a capture kept aside; list the pictures that
//                                          moved and draw a sheet of them, before next to after
//
//   --into <name>       capture into (or sheet, or diff from) gallery/.visual/<name> instead of current
//   --against <name>    with diff: the before, a capture in gallery/.visual/<name>
//   --tolerance <n>, --share <x>   with diff: how far a channel may move, and what share of pixels may, before a picture counts as moved
//   --gallery <dir>     another copy of the gallery, such as one scripts/gallery-with-theme.mjs wrote
//   --theme <name>      with --gallery: the copy is that theme's; its pictures go under gallery/.visual/<name>
//   --presets <a,b>     only these size presets
//   --pages <a,b>       only these gallery pages, by name
//   --except <a,b>      every gallery page but these
//   --changed <rev>     only the pages the changes since <rev> (or in <a>..<b>) reach through their imports
//                       (scripts/reach.mjs); a change it cannot place, such as a theme or a token, names every page
//
// Before a renderer, theme or token change, and before a release, capture the whole gallery before and
// after on the same machine and look at the diff sheets: nothing else sees a shift on every page.
// The pictures stay out of git (gallery/.visual). `capture` needs a Runner session (`LXDEV_SESSION`, by
// default the macOS one) with the gallery open, and takes the window for a few minutes: it sets the
// Runner's size preset and puts it back.
import { execFileSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { changedSince, galleryPages, pagesReaching } from './reach.mjs';
import { deflateSync, inflateSync } from 'node:zlib';

const liuli = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const option = name => { const at = process.argv.indexOf(`--${name}`); return at > 0 ? process.argv[at + 1] : undefined; };
const gallery = resolve(option('gallery') ?? join(liuli, 'gallery'));
const into = option('into') ?? 'current';
// A theme's gallery is a copy outside the repository; its pictures stay with Liuli's gallery.
const theme = option('theme');
if (theme && !option('gallery')) throw Error('--theme needs --gallery: the copy scripts/gallery-with-theme.mjs wrote');
const root = theme ? join(liuli, 'gallery', '.visual', theme) : join(gallery, '.visual');
// A phone and a desk: the two forms every page has.
const presets = option('presets')?.split(',') ?? ['iphone-15-pro', 'desktop-1280'];
const except = option('except')?.split(',');
let named = option('pages')?.split(',')
  ?? (except && galleryPages(gallery).map(page => page.name).filter(page => !except.includes(page)));
if (option('changed')) {
  const { pages, why } = pagesReaching(changedSince(option('changed')), gallery);
  console.log(why ? `every page: ${why}` : `${pages.length} pages reached: ${pages.join(', ')}`);
  named = why ? named : pages.filter(page => !named || named.includes(page));
}
// A picture is `<page>-<theme>.png` under its preset.
const ofNamed = name => !named || named.some(page => new RegExp(`/${page}-(light|dark)\\.png$`).test(name));
// Text edges move by a shade between runs; layout does not.
const channelTolerance = Number(option('tolerance') ?? 12);
const movedShare = Number(option('share') ?? 0.001);

const lxdev = process.env.LXDEV ?? 'lxdev';
const session = process.env.LXDEV_SESSION ?? 'macos';
const run = (args, options = {}) => execFileSync(lxdev, ['--session', session, ...args], { cwd: gallery, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'], ...options });

function capture() {
  const appId = JSON.parse(readFileSync(join(gallery, 'lxapp.json'), 'utf8')).appId;
  const before = run(['simulate', 'get']).trim();
  const [, previous] = /\(([\w-]+)\)/.exec(before) ?? [];
  const wasLandscape = /landscape/.test(before);
  rmSync(join(root, into), { recursive: true, force: true });
  const started = Date.now();
  // A host that has lost its GPU draws on the CPU renderer, whose pictures are not the device's: none of them is kept.
  const onGpu = () => {
    const fallen = run(['logs', '--grep', 'CPU renderer', '--limit', '20', '--jsonl']).split('\n').filter(Boolean).some(line => JSON.parse(line).timestamp_ms >= started);
    if (fallen) { rmSync(join(root, into), { recursive: true, force: true }); throw Error('the host fell back to the CPU renderer during the capture; nothing was captured'); }
  };
  try {
    for (const preset of presets) {
      run(['simulate', 'set', '--preset', preset, preset.startsWith('desktop') ? '--landscape' : '--portrait']);
      const out = join(root, into, preset);
      mkdirSync(out, { recursive: true });
      // Fresh pages: one left scrolled by an earlier run or by a person would be shot where it was left.
      run(['app', 'restart', '--app', appId]);
      // A run that did not start or did not pass leaves the last run's pictures behind: copy nothing from it.
      const only = named ? ['--grep', `^screen: (${named.join('|')})$`] : [];
      try { run(['test', 'zz-tests/screens.test.ts', ...only], { stdio: 'inherit' }); } catch { onGpu(); throw Error(`${preset}: the capture spec did not run or did not pass; nothing was captured`); }
      onGpu();
      const attachments = join(gallery, 'test-results', 'latest', 'attachments');
      for (const file of walk(attachments)) if (file.endsWith('.png') && !file.endsWith('failure.png')) cpSync(file, join(out, file.slice(file.lastIndexOf('/') + 1)));
      console.log(`${preset}: ${readdirSync(out).length} pictures`);
    }
  } finally {
    if (previous) run(['simulate', 'set', '--preset', previous, wasLandscape ? '--landscape' : '--portrait']);
  }
}

function* walk(dir) {
  if (!existsSync(dir)) return;
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) yield* walk(path); else yield path;
  }
}

const pictures = which => presets.flatMap(preset => (existsSync(join(root, which, preset)) ? readdirSync(join(root, which, preset)).filter(name => name.endsWith('.png')).sort().map(name => `${preset}/${name}`) : [])).filter(ofNamed);
const read = (which, name) => decode(readFileSync(join(root, which, name)));

// The share of two pictures' pixels that differ by more than the tolerance in a channel; 1 when their sizes differ.
function differing(a, b) {
  if (a.width !== b.width || a.height !== b.height) return 1;
  let count = 0;
  for (let i = 0; i < a.data.length; i += 4)
    if (Math.max(Math.abs(a.data[i] - b.data[i]), Math.abs(a.data[i + 1] - b.data[i + 1]), Math.abs(a.data[i + 2] - b.data[i + 2])) > channelTolerance) count += 1;
  return count / (a.width * a.height);
}

// Contact sheets: cells of pictures shrunk to about a phone column's width, four pairs to a row and
// two rows to a sheet; the console says which pages each sheet holds.
function sheets(name, pairs) {
  const out = join(root, 'sheets', name);
  rmSync(out, { recursive: true, force: true });
  mkdirSync(out, { recursive: true });
  for (let at = 0, n = 1; at < pairs.length; at += 8, n += 1) {
    const group = pairs.slice(at, at + 8);
    const cells = group.flatMap(pair => pair.images);
    const scale = Math.max(1, Math.ceil(Math.max(...cells.map(image => image.width)) / 400));
    const shrunk = cells.map(image => shrink(image, scale));
    const file = join(out, `${String(n).padStart(2, '0')}.png`);
    writeFileSync(file, encode(grid(shrunk, 8)));
    console.log(`${file.slice(gallery.length + 1)}: ${group.map(pair => pair.label).join(', ')}`);
  }
}

function sheet() {
  for (const preset of presets) {
    const names = pictures(into).filter(name => name.startsWith(`${preset}/`) && name.endsWith('-light.png'));
    if (!names.length) continue;
    sheets(`${into}-${preset}`, names.map(name => ({
      label: name.slice(preset.length + 1, -'-light.png'.length),
      images: [read(into, name), read(into, name.replace(/-light\.png$/, '-dark.png'))],
    })));
  }
}

function diff() {
  const against = option('against');
  if (!against) throw Error('diff needs --against <name>: a capture kept aside, the before of this change');
  const before = new Set(pictures(against));
  const after = pictures(into);
  if (!after.length) throw Error(`nothing captured in .visual/${into}: run \`capture\` first`);
  const moved = [];
  for (const name of after) {
    if (!before.has(name)) { console.log(`${name}: new`); continue; }
    const [a, b] = [read(against, name), read(into, name)];
    const share = differing(a, b);
    if (share > movedShare) { console.log(`${name}: ${(share * 100).toFixed(2)}% of pixels moved`); moved.push({ label: name, images: [a, b] }); }
  }
  for (const name of before) if (!after.includes(name)) console.log(`${name}: gone`);
  if (moved.length) sheets(`diff-${against}`, moved);
  console.log(`${moved.length} of ${after.length} pictures moved`);
}

// A PNG reader and writer for what a screenshot is: 8-bit RGB or RGBA, not interlaced.
function decode(file) {
  let offset = 8, width = 0, height = 0, channels = 4;
  const chunks = [];
  while (offset < file.length) {
    const length = file.readUInt32BE(offset);
    const type = file.toString('latin1', offset + 4, offset + 8);
    const body = file.subarray(offset + 8, offset + 8 + length);
    if (type === 'IHDR') {
      width = body.readUInt32BE(0); height = body.readUInt32BE(4);
      if (body[8] !== 8 || ![2, 6].includes(body[9]) || body[12] !== 0) throw Error('a baseline picture is an 8-bit RGB or RGBA PNG, not interlaced');
      channels = body[9] === 6 ? 4 : 3;
    } else if (type === 'IDAT') chunks.push(body);
    offset += 12 + length;
  }
  const raw = inflateSync(Buffer.concat(chunks));
  const stride = width * channels;
  const data = Buffer.alloc(width * height * 4);
  let previous = Buffer.alloc(stride);
  for (let y = 0; y < height; y += 1) {
    const filter = raw[y * (stride + 1)];
    const line = Buffer.from(raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1)));
    for (let x = 0; x < stride; x += 1) {
      const left = x >= channels ? line[x - channels] : 0, up = previous[x], upLeft = x >= channels ? previous[x - channels] : 0;
      const p = left + up - upLeft, pa = Math.abs(p - left), pb = Math.abs(p - up), pc = Math.abs(p - upLeft);
      const predicted = filter === 1 ? left : filter === 2 ? up : filter === 3 ? (left + up) >> 1 : filter === 4 ? (pa <= pb && pa <= pc ? left : pb <= pc ? up : upLeft) : 0;
      line[x] = (line[x] + predicted) & 255;
    }
    for (let x = 0; x < width; x += 1) {
      data[(y * width + x) * 4] = line[x * channels]; data[(y * width + x) * 4 + 1] = line[x * channels + 1];
      data[(y * width + x) * 4 + 2] = line[x * channels + 2]; data[(y * width + x) * 4 + 3] = channels === 4 ? line[x * channels + 3] : 255;
    }
    previous = line;
  }
  return { width, height, data };
}

function shrink(image, scale) {
  const width = Math.ceil(image.width / scale), height = Math.ceil(image.height / scale);
  const data = Buffer.alloc(width * height * 4);
  for (let y = 0; y < height; y += 1)
    for (let x = 0; x < width; x += 1) {
      const from = (Math.min(image.height - 1, y * scale) * image.width + Math.min(image.width - 1, x * scale)) * 4;
      image.data.copy(data, (y * width + x) * 4, from, from + 4);
    }
  return { width, height, data };
}

function grid(images, columns) {
  const gap = 16;
  const cellWidth = Math.max(...images.map(image => image.width)), cellHeight = Math.max(...images.map(image => image.height));
  const rows = Math.ceil(images.length / columns);
  const width = Math.min(columns, images.length) * (cellWidth + gap) - gap, height = rows * (cellHeight + gap) - gap;
  const data = Buffer.alloc(width * height * 4, 255);
  images.forEach((image, index) => {
    const left = (index % columns) * (cellWidth + gap), top = Math.floor(index / columns) * (cellHeight + gap);
    for (let y = 0; y < image.height; y += 1) image.data.copy(data, ((top + y) * width + left) * 4, y * image.width * 4, (y + 1) * image.width * 4);
  });
  return { width, height, data };
}

const crcTable = Array.from({ length: 256 }, (_, n) => { let c = n; for (let k = 0; k < 8; k += 1) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; return c >>> 0; });
const crc = buffer => { let c = 0xffffffff; for (const byte of buffer) c = crcTable[(c ^ byte) & 255] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; };
function encode({ width, height, data }) {
  const chunk = (type, body) => {
    const out = Buffer.alloc(12 + body.length);
    out.writeUInt32BE(body.length, 0); out.write(type, 4, 'latin1'); body.copy(out, 8);
    out.writeUInt32BE(crc(out.subarray(4, 8 + body.length)), 8 + body.length);
    return out;
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0); header.writeUInt32BE(height, 4); header[8] = 8; header[9] = 6;
  const raw = Buffer.alloc((width * 4 + 1) * height);
  for (let y = 0; y < height; y += 1) data.copy(raw, y * (width * 4 + 1) + 1, y * width * 4, (y + 1) * width * 4);
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', header), chunk('IDAT', deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}

const command = { capture, sheet, diff }[process.argv[2]];
if (!command) { console.error('usage: visual-diff.mjs capture | sheet | diff --against <name>'); process.exit(2); }
command();

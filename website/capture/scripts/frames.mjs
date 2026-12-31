// Turns the recordings into the page's files: node capture/scripts/frames.mjs <folder>   (from website/)
// <folder> holds what record.sh, shoot.sh and loop.sh wrote: pictures, and loop-<language>/ with the glass steps.
import sharp from 'sharp';
import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, readdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const from = process.argv[2];
const frames = fileURLToPath(new URL('../../src/assets/frames/', import.meta.url));
const loops = fileURLToPath(new URL('../../public/loops/', import.meta.url));
mkdirSync(frames, { recursive: true });
mkdirSync(loops, { recursive: true });

/** `<page>-<device>-<light|dark>-<language>` as shoot.sh names it; pages with one look drop it. */
const named = file => {
  const [, page, device, look, lang] = file.match(/^(\w+)-(iphone-15-pro|ipad|desktop-1440)-(light|dark)-(en|zh)\.png$/) ?? [];
  if (!page) return file.match(/^((?:theme-\w+-(?:light|dark)|save-(?:before|after)|game-\w+)-(?:en|zh)|inspector)\.png$/)?.[1];
  if (/^(trip|journal)$/.test(page)) return `${page}-${lang}`;
  return `${page}${{ 'desktop-1440': '-wide', ipad: '-ipad' }[device] ?? ''}-${look}-${lang}`;
};
/** `lingxia dev` lays its error report over the page, in this red: a picture with it is not one to publish. */
const reported = async file => {
  const { data, info } = await sharp(join(from, file)).removeAlpha().raw().toBuffer({ resolveWithObject: true });
  let red = 0;
  for (let i = 0; i < data.length; i += info.channels * 7) if (Math.abs(data[i] - 162) < 4 && Math.abs(data[i + 1] - 44) < 4 && Math.abs(data[i + 2] - 45) < 4) red++;
  return red > data.length / info.channels / 7 / 200;
};
await Promise.all(readdirSync(from).filter(named).map(async file => {
  const name = named(file);
  if (await reported(file)) throw new Error(`${file} shows an error report: fix the page and record it again`);
  return sharp(join(from, file)).resize({ width: /^(wall|game-coaster)/.test(name) ? 2432 : /-wide-/.test(name) ? 1800 : /-ipad-/.test(name) ? 1300 : 900, withoutEnlargement: true }).webp({ quality: 86, smartSubsample: true }).toFile(`${frames}${name}.webp`);
}));

// sheet.sh: one lxapp risen over another. The Runner shows the sheet in a window of its own and its windows at 1x, so the
// picture is put together from each lxapp's 3x page with RunnerSheet.swift's measures, then held against those windows.
const files = readdirSync(from);
for (const lang of ['en', 'zh'].filter(lang => files.includes(`sheet-shop-${lang}.png`))) {
  const part = name => join(from, `${name}-${lang}.png`), W = 1179, H = 2556;
  const shop = await sharp(part('sheet-shop')).metadata(), top = H - shop.height;
  const svg = (w, h, body) => Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w / 3} ${h / 3}">${body}</svg>`);
  const sheet = await sharp(part('sheet-shop')).composite([
    { input: svg(W, shop.height, `<rect x="178.5" y="7.5" width="36" height="5" rx="2.5" fill="#3c3c43" fill-opacity=".3"/>
      <rect x="297.25" y="26.25" width="83.5" height="31.5" rx="15.75" fill="#fff" fill-opacity=".9" stroke="#000" stroke-opacity=".1" stroke-width=".5"/><path d="M339 32v20" stroke="#000" stroke-opacity=".15" stroke-width=".5"/>
      <g fill="#3c3c43"><circle cx="313.5" cy="42" r="1.3"/><circle cx="320" cy="42" r="2"/><circle cx="326.5" cy="42" r="1.3"/><circle cx="358.5" cy="42" r="2"/></g><circle cx="358.5" cy="42" r="5.6" fill="none" stroke="#3c3c43" stroke-width="1.4"/>`) },
    { input: svg(W, shop.height, `<path d="M0 ${shop.height}V16a16 16 0 0 1 16-16h361a16 16 0 0 1 16 16v${shop.height}z"/>`), blend: 'dest-in' },
  ]).png().toBuffer();
  const whole = await sharp(part('sheet-home')).composite([{ input: svg(W, H, '<path fill-opacity=".4" d="M0 0h393v852H0z"/>') }, { input: sheet, top, left: 0 }]).png().toBuffer();
  const pixels = image => image.removeAlpha().raw().toBuffer();
  const mine = sharp(await sharp(whole).resize(393).png().toBuffer()), at = Math.round(top / 3);
  for (const [name, area, real] of [
    ['home', { left: 0, top: 120, width: 280, height: at - 140 }, sharp(part('window-Simulator')).extract({ left: 4, top: 168, width: 280, height: at - 140 })],
    ['sheet', { left: 0, top: at + 4, width: 393, height: 840 - at }, sharp(part('window-Sheet')).extract({ left: 0, top: 4, width: 393, height: 840 - at })],
  ]) {
    const [a, b] = await Promise.all([pixels(mine.clone().extract(area)), pixels(real)]);
    const off = a.reduce((sum, v, i) => sum + Math.abs(v - b[i]), 0) / a.length;
    console.log(`host-${lang} ${name}: ${off.toFixed(1)} of 255 off the window`);
    if (off > 6) throw new Error(`host-${lang}: the ${name} is not what the window shows`);
  }
  await sharp(whole).resize(1000).webp({ quality: 86, smartSubsample: true }).toFile(`${frames}host-${lang}.webp`);
}

// `--pictures` leaves the films as they are.
if (!process.argv.includes('--pictures')) for (const lang of ['en', 'zh']) {
  const steps = join(from, `loop-${lang}`);
  const files = readdirSync(steps).filter(f => f.endsWith('.png')).sort();
  await sharp(join(steps, files[0])).webp({ quality: 86, smartSubsample: true }).toFile(`${frames}glass-${lang}.webp`);
  // Apart, then together again.
  const order = [...files, ...files.slice(1, -1).reverse()], work = mkdtempSync(join(tmpdir(), 'loop-'));
  order.forEach((file, i) => copyFileSync(join(steps, file), join(work, `${String(i).padStart(3, '0')}.png`)));
  const encode = (...args) => execFileSync('ffmpeg', ['-v', 'error', '-y', '-framerate', '20', '-i', join(work, '%03d.png'), '-vf', 'scale=1920:-2,format=yuv420p', '-an', ...args]);
  encode('-c:v', 'libx264', '-crf', '24', '-preset', 'slow', '-movflags', '+faststart', `${loops}glass-${lang}.mp4`);
  encode('-c:v', 'libvpx-vp9', '-crf', '34', '-b:v', '0', '-row-mt', '1', `${loops}glass-${lang}.webm`);
  rmSync(work, { recursive: true });
}

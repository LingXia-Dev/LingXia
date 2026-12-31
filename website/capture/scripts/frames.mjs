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

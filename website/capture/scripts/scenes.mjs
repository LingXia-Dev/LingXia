// Draws the lake scenes: those the capture lxapp shows, and the wide one behind the landing page's hero.
// Drawn, so the site carries no photo it would need a licence for.
//   node capture/scripts/scenes.mjs   (from website/)
import sharp from 'sharp';
import { mkdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const out = fileURLToPath(new URL('../public/', import.meta.url));
const wide = fileURLToPath(new URL('../../src/assets/scenes/', import.meta.url));
let W = 1200, H = 1800, SHORE = 1010;

const random = seed => () => ((seed = (seed * 1664525 + 1013904223) >>> 0) / 2 ** 32);

/** A ridge by midpoint displacement: `rough` is how fast the detail fades. */
function ridge(seed, base, height, rough, peaks) {
  const next = random(seed);
  let points = peaks.map(([x, y]) => [x * W, base - y * height]);
  for (let pass = 0; pass < 7; pass++) {
    const spread = height * 0.2 * rough ** pass;
    points = points.flatMap((p, i) => {
      const q = points[i + 1];
      return q ? [p, [(p[0] + q[0]) / 2, (p[1] + q[1]) / 2 + (next() - 0.5) * spread]] : [p];
    });
  }
  return points;
}
const line = points => points.map(([x, y]) => `${x.toFixed(1)} ${y.toFixed(1)}`).join('L');
const body = (points, floor) => `M-40 ${points[0][1]}L${line(points)}L${W + 40} ${points.at(-1)[1]}V${floor}H-40Z`;

function pines(seed, y, size, count, from, to) {
  const next = random(seed);
  return Array.from({ length: count }, () => {
    const x = (from + next() * (to - from)) * W, h = size * (0.55 + next() * 0.75), w = h * 0.2, b = y + next() * size * 0.12;
    const tiers = 6, left = [], right = [];
    for (let i = 0; i < tiers; i++) {
      const top = b - h + (h * i) / tiers, low = b - h + (h * (i + 1.25)) / tiers, half = (w * (i + 1.1)) / tiers;
      left.push(`${x - half * 0.38} ${top + h * 0.05}L${x - half} ${low}`);
      right.unshift(`${x + half} ${low}L${x + half * 0.38} ${top + h * 0.05}`);
    }
    return `M${x} ${b - h}L${left.join('L')}L${right.join('L')}Z`;
  }).join('');
}

const scenes = {
  dusk: {
    sky: ['#1b1f4b', '#4b3b82', '#b0568f', '#f58a6b', '#ffd08a'], sun: ['#fff3cf', 0.6, 905, 58], glow: '#ffc27a',
    ridges: ['#8f5b92', '#5f4482', '#3a2f66', '#1f1f48'], trees: '#0f1230', water: ['#f0957a', '#8a4f8c', '#2b2a5e', '#11132f'], stars: 60,
  },
  dawn: {
    sky: ['#2f7fa6', '#63aebf', '#a9d6cd', '#e4ecd2', '#fff1cd'], sun: ['#fffdf0', 0.33, 870, 50], glow: '#fff3c4',
    ridges: ['#8dbcc0', '#5b98a3', '#2f7280', '#155058'], trees: '#08343a', water: ['#dbe9d3', '#78b7bd', '#2d7d8d', '#0c454f'], stars: 0,
  },
  night: {
    sky: ['#050b1f', '#0a1a3b', '#123258', '#1d5474', '#3d8791'], sun: ['#f3f7ff', 0.72, 430, 38], glow: '#9fd0e8',
    ridges: ['#2a5f78', '#1b4560', '#102d47', '#081b30'], trees: '#030a18', water: ['#3a818d', '#17496a', '#0a2140', '#040a1b'], stars: 320,
  },
};

function draw(name, s) {
  const next = random(name.length * 977);
  const back = ridge(11, SHORE - 60, 330, 0.52, [[0, 0.5], [0.12, 0.72], [0.27, 0.48], [0.44, 1], [0.6, 0.55], [0.78, 0.82], [1, 0.4]]);
  const mid = ridge(29, SHORE - 30, 270, 0.55, [[0, 0.95], [0.16, 0.6], [0.34, 0.3], [0.55, 0.36], [0.74, 0.5], [0.9, 0.98], [1, 0.8]]);
  const near = ridge(47, SHORE, 170, 0.55, [[0, 0.9], [0.2, 0.5], [0.38, 0.12], [0.6, 0.1], [0.8, 0.45], [1, 0.95]]);
  const [disc, sx, sy, r] = s.sun, x = sx * W;
  const stops = list => list.map((c, i) => `<stop offset="${i / (list.length - 1)}" stop-color="${c}"/>`).join('');
  const stars = Array.from({ length: s.stars }, () => `<circle cx="${next() * W}" cy="${next() ** 1.4 * 620}" r="${0.6 + next() ** 3 * 1.9}" fill="#fff" opacity="${0.25 + next() * 0.65}"/>`).join('');
  const land = `
    <path d="${body(back, SHORE)}" fill="url(#r0)"/>
    <rect x="-40" y="${SHORE - 190}" width="${W + 80}" height="190" fill="url(#mist)"/>
    <path d="${body(mid, SHORE)}" fill="${s.ridges[1]}"/>
    <rect x="-40" y="${SHORE - 130}" width="${W + 80}" height="130" fill="url(#mist)" opacity=".8"/>
    <path d="${body(near, SHORE)}" fill="${s.ridges[2]}"/>
    <path d="${pines(3, SHORE + 2, 64, 90, 0, 0.36)}${pines(9, SHORE + 2, 58, 90, 0.66, 1)}${pines(15, SHORE + 2, 30, 60, 0.3, 0.72)}" fill="${s.ridges[3]}"/>`;
  const glints = Array.from({ length: 95 }, (_, i) => {
    const d = (i / 95) ** 1.5, w = (14 + d * 120) * (0.35 + next()), y = SHORE + 6 + d * 560;
    return `<rect x="${x - w / 2 + (next() - 0.5) * (30 + d * 150)}" y="${y}" width="${w}" height="${1.4 + d * 3.4}" rx="2" fill="${disc}" opacity="${(0.62 - d * 0.5).toFixed(2)}"/>`;
  }).join('');
  const ripples = Array.from({ length: 130 }, () => {
    const d = next(), w = 60 + next() * 320 * (0.3 + d);
    return `<rect x="${next() * W - w / 2}" y="${SHORE + 8 + d ** 1.4 * 760}" width="${w}" height="${1 + d * 2.4}" rx="1.5" fill="${next() > 0.5 ? '#fff' : s.water[3]}" opacity="${0.04 + next() * 0.1}"/>`;
  }).join('');
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${W}" height="${H}" viewBox="0 0 ${W} ${H}">
  <defs>
    <linearGradient id="sky" x1="0" y1="0" x2="0" y2="${SHORE}" gradientUnits="userSpaceOnUse">${stops(s.sky)}</linearGradient>
    <linearGradient id="r0" x1="0" y1="0" x2="0" y2="1"><stop stop-color="${s.ridges[0]}"/><stop offset="1" stop-color="${s.glow}" stop-opacity=".9"/></linearGradient>
    <linearGradient id="mist" x1="0" y1="0" x2="0" y2="1"><stop stop-color="${s.glow}" stop-opacity="0"/><stop offset="1" stop-color="${s.glow}" stop-opacity=".5"/></linearGradient>
    <linearGradient id="water" x1="0" y1="0" x2="0" y2="1">${stops(s.water)}</linearGradient>
    <radialGradient id="glow">${Array.from({ length: 13 }, (_, i) => `<stop offset="${i / 12}" stop-color="${s.glow}" stop-opacity="${(0.9 * (1 - i / 12) ** 3.2).toFixed(4)}"/>`).join('')}</radialGradient>
    <linearGradient id="fade" x1="0" y1="${SHORE - 420}" x2="0" y2="${SHORE}" gradientUnits="userSpaceOnUse"><stop stop-color="#000"/><stop offset="1" stop-color="#fff"/></linearGradient>
    <mask id="m"><rect width="${W}" height="${H}" fill="url(#fade)"/></mask>
    <filter id="soft" x="-5%" width="110%"><feGaussianBlur stdDeviation="7 2"/></filter>
  </defs>
  <rect width="${W}" height="${SHORE + 2}" fill="url(#sky)"/>${stars}
  <circle cx="${x}" cy="${sy}" r="${r * 11}" fill="url(#glow)"/><circle cx="${x}" cy="${sy}" r="${r}" fill="${disc}"/>
  ${land}
  <rect y="${SHORE}" width="${W}" height="${H - SHORE}" fill="url(#water)"/>
  <g transform="translate(0 ${2 * SHORE}) scale(1 -1)" opacity=".5" filter="url(#soft)" mask="url(#m)">${land}</g>
  ${ripples}${glints}
  <rect y="${SHORE - 1}" width="${W}" height="2" fill="${s.glow}" opacity=".3"/>
  <path d="M0 ${H}V${H - 250}C160 ${H - 235} 250 ${H - 130} 430 ${H - 92}S800 ${H - 40} ${W} ${H - 120}V${H}Z" fill="${s.trees}"/>
  <path d="${pines(21, H - 128, 420, 7, -0.02, 0.2)}${pines(33, H - 48, 250, 9, 0.16, 0.42)}${pines(39, H - 62, 330, 7, 0.86, 1.02)}" fill="${s.trees}"/>
</svg>`;
}

/** Clipped by 30 px at each side, where the blurred reflection runs out. */
const save = (svg, file, quality) =>
  sharp(Buffer.from(svg)).extract({ left: 30, top: 0, width: W - 60, height: H }).webp({ quality }).toFile(file);

await Promise.all(Object.entries(scenes).map(([name, scene]) => save(draw(name, scene), `${out}${name}.webp`, 90)));

mkdirSync(wide, { recursive: true });
/** The page's own scenes: tall enough for a hero with phones in it, and drawn at the size a dense screen needs. */
const page = async (name, sun, more = {}) =>
  sharp(Buffer.from(draw(name, { ...scenes[name], ...more, sun })), { density: 96 })
    .extract({ left: 30, top: 0, width: W - 60, height: H }).webp({ quality: 90, smartSubsample: true }).toFile(`${wide}${name}.webp`);
[W, H, SHORE] = [3060, 2400, 1560];
await page('dusk', ['#fff3cf', 0.5, 1235, 92], {
  // Dark well below the headline, so white text holds without a shade over the picture
  sky: ['#100f33', '#131237', '#191742', '#241f54', '#3d2d6e', '#7a437f', '#d9727a', '#ffc58a'], stars: 170,
});
[W, H, SHORE] = [3060, 1900, 1200];
await page('dawn', ['#fffdf0', 0.72, 900, 64], { sky: ['#e6f4f1', '#dcf0ec', '#cfeae4', '#d9ecd9', '#fff1cd'] });
[W, H, SHORE] = [2620, 1500, 1010];
await save(draw('night', { ...scenes.night, sun: ['#f3f7ff', 0.8, 330, 40], stars: 420 }), `${out}night-wide.webp`, 88);

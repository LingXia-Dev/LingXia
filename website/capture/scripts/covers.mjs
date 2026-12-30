// Draws the record covers of the `records` page and the camp of the `chat` page: node capture/scripts/covers.mjs   (from website/)
import sharp from 'sharp';
import { mkdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const out = fileURLToPath(new URL('../public/covers/', import.meta.url));
mkdirSync(out, { recursive: true });
const S = 600, range = n => Array.from({ length: n }, (_, i) => i);
const covers = {
  arcs: `<rect width="600" height="600" fill="#f3e6d3"/>${range(7).map(i => `<circle cx="300" cy="600" r="${520 - i * 72}" fill="${['#d9502e', '#f3e6d3', '#e89a3c', '#f3e6d3', '#1f4e5f', '#f3e6d3', '#d9502e'][i]}"/>`).join('')}`,
  tide: `<rect width="600" height="600" fill="#0e2a47"/><circle cx="410" cy="190" r="92" fill="#f7d9a3"/>${range(9).map(i => `<path d="M-20 ${300 + i * 36}q80 -46 160 0t160 0t160 0t160 0V640H-20Z" fill="${`hsl(${205 - i * 4} ${52 + i * 2}% ${27 + i * 5}%)`}"/>`).join('')}`,
  tiles: `<rect width="600" height="600" fill="#fbf3ea"/>${range(16).map(i => { const x = (i % 4) * 150, y = Math.floor(i / 4) * 150, c = ['#e4572e', '#17616b', '#f2b134', '#2c2c54'][(i * 7 + Math.floor(i / 4)) % 4], r = [[0, 0], [150, 0], [150, 150], [0, 150]][(i * 3 + 1) % 4]; return `<svg x="${x}" y="${y}" width="150" height="150"><circle cx="${r[0]}" cy="${r[1]}" r="150" fill="${c}"/></svg>`; }).join('')}`,
  bloom: `<rect width="600" height="600" fill="#f6b8b0"/>${range(12).map(i => `<ellipse cx="300" cy="160" rx="62" ry="150" fill="${i % 2 ? '#c8354b' : '#e8604f'}" opacity=".88" transform="rotate(${i * 30} 300 300)"/>`).join('')}<circle cx="300" cy="300" r="58" fill="#ffd36e"/>`,
  lines: `<rect width="600" height="600" fill="#15171c"/>${range(26).map(i => `<path d="M60 ${90 + i * 17}C200 ${90 + i * 17} 210 ${90 + i * 17 - 120 * Math.exp(-(((i - 13) / 7) ** 2))} 300 ${90 + i * 17 - 60 * Math.exp(-(((i - 9) / 5) ** 2))}S420 ${90 + i * 17} 540 ${90 + i * 17}" fill="#15171c" stroke="#f2efe6" stroke-width="3"/>`).join('')}`,
  moons: `<rect width="600" height="600" fill="#22223b"/>${range(9).map(i => `<circle cx="${120 + (i % 3) * 180}" cy="${120 + Math.floor(i / 3) * 180}" r="68" fill="#f2e9e4"/>${i === 4 ? '' : `<circle cx="${120 + (i % 3) * 180 + (i < 4 ? i * 34 - 136 - 4 : i * 34 - 136 + 4)}" cy="${120 + Math.floor(i / 3) * 180}" r="70" fill="#22223b"/>`}`).join('')}`,
  sails: `<rect width="600" height="600" fill="#bfe3e0"/>${range(5).map(i => `<path d="M${40 + i * 110} 440V${120 + (i % 3) * 60}L${160 + i * 110} 440Z" fill="${['#ef6f53', '#ffffff', '#f6b93b', '#ffffff', '#246a73'][i]}"/>`).join('')}<rect y="450" width="600" height="150" fill="#246a73"/>`,
  weave: `<rect width="600" height="600" fill="#f4efe6"/>${range(6).map(i => `<rect x="${i * 100 + 18}" width="64" height="600" fill="#3b5bdb"/>`).join('')}${range(36).map(i => (Math.floor(i / 6) + i) % 2 ? '' : `<rect x="${(i % 6) * 100}" y="${Math.floor(i / 6) * 100 + 18}" width="100" height="64" fill="#ffb8a3"/>`).join('')}`,
  peaks: `<rect width="600" height="600" fill="#ffe3d3"/>${range(5).map(i => `<path d="M${-120 + i * 60} 600L${180 + i * 60} ${150 + i * 70}L${480 + i * 60} 600Z" fill="${['#ff9f80', '#f0716a', '#b9486b', '#6d2f63', '#331d4a'][i]}"/>`).join('')}`,
  drops: `<rect width="600" height="600" fill="#0b7a63"/>${range(25).map(i => `<circle cx="${60 + (i % 5) * 120}" cy="${60 + Math.floor(i / 5) * 120}" r="${14 + ((i * 7) % 5) * 9}" fill="${i % 4 ? '#c9f2dc' : '#ffcf5c'}"/>`).join('')}`,
  dunes: `<rect width="600" height="600" fill="#fbd6a2"/><circle cx="180" cy="180" r="70" fill="#fff4dc"/><path d="M0 330C160 230 300 420 600 270V600H0Z" fill="#ea9a57"/><path d="M0 430C220 330 330 520 600 380V600H0Z" fill="#c9633a"/><path d="M0 530C180 450 380 590 600 490V600H0Z" fill="#7c2f2f"/>`,
};
await Promise.all(Object.entries(covers).map(([name, art]) =>
  sharp(Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="${S}" height="${S}">${art}</svg>`)).webp({ quality: 90 }).toFile(`${out}${name}.webp`)));

const camp = `<rect width="1200" height="600" fill="#cfe9f5"/><circle cx="930" cy="130" r="58" fill="#fff3c4"/>
<path d="M0 330L210 170 330 260 520 110 760 300 930 210 1200 340V600H0Z" fill="#8fb8c9"/><path d="M520 110L455 161l45 22 28-14 40 26 24-8z" fill="#fff"/>
<path d="M0 400C220 320 420 380 640 350S1020 320 1200 390V600H0Z" fill="#6fa483"/><path d="M0 470C300 410 760 450 1200 430V600H0Z" fill="#4d8a68"/>
<path d="M560 500L700 300 840 500Z" fill="#f2703f"/><path d="M700 300L840 500H905L725 300Z" fill="#c94f26"/><path d="M655 500L700 380 745 500Z" fill="#5a2415"/>
${[[90, 300], [170, 250], [250, 320], [1010, 290], [1090, 240], [1160, 310]].map(([x, h]) => `<path d="M${x} ${510 - h}L${x + 62} 510H${x - 62}Z" fill="#1f5a45"/>`).join('')}`;
await sharp(Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="600">${camp}</svg>`)).webp({ quality: 90 }).toFile(fileURLToPath(new URL('../public/camp.webp', import.meta.url)));

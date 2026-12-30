// @ts-check
/** @typedef {{ x: number, y: number, width: number, height: number }} Box */

/**
 * Identify the public/AppIcon.png mark and read the ink polarity of the
 * neighbouring LingXia title in the composited window. The host reports the
 * page's size but not its offset inside the window.
 * @param {{width: number, height: number, at(x: number, y: number): number[]}} image
 * @param {{width: number, height: number}} page
 * @param {number} scale
 * @param {Box} logo
 * @param {Box} title
 */
export function homeAppearance(image, page, scale, logo, title) {
  /** @param {number[]} rgb */
  const brightness = ([r, g, b]) => (r + 2 * g + b) / 4;
  if (logo.width <= 0 || logo.height <= 0 || title.width <= 0 || title.height <= 0
    || title.y < logo.y + logo.height) return 'missing home layout';
  const distance = Math.max(1, Math.round(scale));
  const maxX = image.width - Math.round(page.width * scale) + distance;
  const maxY = image.height - Math.round(page.height * scale) + distance;
  for (let dy = -distance; dy <= maxY; dy += distance) {
    if (dy + logo.y * scale < 0 || dy + (title.y + title.height) * scale > image.height) continue;
    for (let dx = -distance; dx <= maxX; dx += distance) {
      if (dx + Math.min(logo.x, title.x) * scale < 0
        || dx + Math.max(logo.x + logo.width, title.x + title.width) * scale > image.width) continue;
      /** @param {number} x @param {number} y */
      const mark = (x, y) => image.at(dx + Math.round((logo.x + x * logo.width) * scale),
        dy + Math.round((logo.y + y * logo.height) * scale));
      // A coloured dot above a dark U on a pale ground, in both appearances.
      const [r, g, b] = mark(.5, .4);
      if (g - r < 60 || b - r < 40) continue;
      if (brightness(mark(.5, .2)) < 190 || brightness(mark(.5, .56)) < 190
        || brightness(mark(.28, .51)) > 95 || brightness(mark(.72, .51)) > 95
        || brightness(mark(.5, .68)) > 95) continue;

      const samples = [];
      for (let y = 0; y < title.height; y++) {
        for (let x = 0; x < title.width; x++) {
          samples.push(brightness(image.at(dx + Math.round((title.x + x) * scale),
            dy + Math.round((title.y + y) * scale))));
        }
      }
      samples.sort((a, b) => a - b);
      const median = samples[Math.floor(samples.length / 2)];
      if (median > 150 && median - samples[Math.floor(samples.length * .05)] > 80) return 'light';
      if (median < 120 && samples[Math.floor(samples.length * .95)] - median > 80) return 'dark';
    }
  }
  return 'home mark or contrasting title missing';
}

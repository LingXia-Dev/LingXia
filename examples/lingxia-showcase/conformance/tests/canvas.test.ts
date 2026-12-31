import { expect, test } from '@lingxia/test';
import { openDemo } from './open-demo';
import { apart, reveal, sample, type Fixture } from './pixels';
import { decodePng } from './png.js';

// The squares of the "Every drawing call" demo: square `i` of a canvas sits `CELL` points apart
// in rows of four, each drawn white before its call, with the element's background in between.
const CELL = 80;
const WHITE = [255, 255, 255], RED = [255, 0, 0], GREEN = [0, 170, 0], BLUE = [0, 0, 255];
const BLACK = [0, 0, 0], LIME = [0, 255, 0], YELLOW = [255, 255, 0];

const near = (pixel: number[], rgb: number[], within = 48) => rgb.every((value, i) => Math.abs(pixel[i] - value) <= within);
const isRed = ([r, g, b]: number[]) => r > 180 && g < 100 && b < 100;

type Probe = { square: number; at: [number, number]; is: number[] | ((pixel: number[]) => boolean); what: string };

/** Reads every probe's pixel off one screenshot of `canvas`, brought on screen first. */
async function probe(t: Fixture, canvas: string, probes: Probe[]) {
  const locator = t.app.view.testId(canvas);
  // The demo ends a long page: past the reach of `reveal`'s swipes alone.
  await locator.scrollIntoView();
  await reveal(t, locator);
  const box = await locator.boundingBox();
  const point = (square: number, [x, y]: [number, number]): [number, number] =>
    [box.x + (square % 4) * CELL + x, box.y + Math.floor(square / 4) * CELL + y];
  const matches = (pixel: number[], is: Probe['is']) => typeof is === 'function' ? is(pixel) : near(pixel, is);
  const read = () => sample(t, probes.map(({ square, at }) => point(square, at)));
  // Images bind asynchronously: wait for every square, then name the one that never came.
  let pixels = await read();
  await expect.poll(async () => (pixels = await read()).every((pixel, i) => matches(pixel, probes[i].is)),
    { timeout: 10_000 }).toBe(true).catch(() => {});
  probes.forEach(({ is, what }, i) => {
    expect(matches(pixels[i], is), `${what}: got rgb(${pixels[i].slice(0, 3).join(', ')})`).toBe(true);
  });
  return { box, point };
}

/** Counts the red pixels a square of `canvas` has inside `[x0, x1) × [y0, y1)`, every point,
 * off one screenshot decoded once: a decode per count outruns the test's timeout. */
async function redCounter(t: Fixture, canvas: string) {
  const view = t.app.view;
  const box = await view.testId(canvas).boundingBox();
  const viewport = await view.viewport();
  let scale = 1;
  const shot = await decodePng((await view.screenshot()).base64, width => {
    scale = width / viewport.width;
    return Math.round((box.y + box.height - viewport.top + 2) * scale);
  }, () => Math.round((box.x + box.width - viewport.left + 2) * scale));
  return (square: number, [x0, x1]: [number, number], [y0, y1]: [number, number]) => {
    let red = 0;
    for (let y = y0; y < y1; y++) for (let x = x0; x < x1; x++) {
      const px = box.x + (square % 4) * CELL + x + 0.5 - viewport.left;
      const py = box.y + Math.floor(square / 4) * CELL + y + 0.5 - viewport.top;
      if (isRed(shot.at(Math.round(px * scale), Math.round(py * scale)))) red++;
    }
    return red;
  };
}

async function checkContext(t: Fixture) {
  const check = t.app.view.testId('lab-calls-check');
  await check.scrollIntoView();
  // Let the grid finish presenting the scroll before timing the single tap.
  await t.app.view.settled();
  const before = await state(t, 'lab-calls-runs');
  expect(before).toMatch(/^renders=\d+ draws=\d+$/);
  await check.click();
  await expect(t.app.view.testId('lab-calls-hits')).not.toHaveAttribute('data-state', '');
  expect(await state(t, 'lab-calls-runs'), 'checking state leaves the drawing grids alone').toBe(before);
}

// What one press of Check reports: each value the context ignored, once.
const CHECK_REPORTS = [
  /fillStyle = "not-a-color" was ignored \(invalid\)/,
  /fillStyle = "rgb\(from red r g b\)" was ignored \(valid CSS, not supported\)/,
  /font = "caption" was ignored \(valid CSS, not supported\)/,
  /font = "nope" was ignored \(invalid\)/,
  /globalCompositeOperation = "clear" was ignored \(valid CSS, not supported\)/,
  /globalCompositeOperation = "nope" was ignored \(invalid\)/,
];

const state = async (t: Fixture, id: string) => (await t.app.view.testId(id).getAttribute('data-state')) ?? '';

test('every path, stroke and transform call draws where the standard puts it', {
  id: 'CANVAS-SHAPES-001', covers: ['view:canvas'], start: openDemo('calls'),
}, async (t) => {
  await t.app.view.environment({ appearance: 'light', still: true });
  try {
    const canvas = 'lab-calls-shapes';
    const box = await t.app.view.testId(canvas).boundingBox();
    expect([box.width, box.height]).toEqual([320, 320]);
    const { point } = await probe(t, canvas, [
      { square: 0, at: [38, 38], is: RED, what: 'fillRect fills its rectangle' },
      { square: 0, at: [6, 6], is: WHITE, what: 'fillRect leaves the rest' },
      { square: 1, at: [16, 38], is: BLUE, what: 'strokeRect strokes its edge' },
      { square: 1, at: [38, 38], is: WHITE, what: 'strokeRect leaves the inside' },
      { square: 2, at: [6, 6], is: BLUE, what: 'clearRect keeps the fill around it' },
      { square: 3, at: [14, 38], is: GREEN, what: 'an evenodd fill fills the ring' },
      { square: 3, at: [38, 38], is: WHITE, what: 'an evenodd fill leaves the hole' },
      { square: 4, at: [38, 38], is: RED, what: 'arc fills its circle' },
      { square: 4, at: [66, 66], is: WHITE, what: 'arc stops at its radius' },
      { square: 5, at: [38, 64], is: BLUE, what: 'a rotated ellipse runs its long radius down' },
      { square: 5, at: [64, 38], is: WHITE, what: 'a rotated ellipse is narrow across' },
      { square: 6, at: [30, 40], is: GREEN, what: 'arcTo fills inside the corner' },
      { square: 6, at: [64, 12], is: WHITE, what: 'arcTo rounds the corner off' },
      { square: 7, at: [38, 38], is: RED, what: 'roundRect fills its middle' },
      { square: 7, at: [10, 10], is: WHITE, what: 'roundRect rounds its corners' },
      { square: 8, at: [38, 38], is: BLUE, what: 'quadraticCurveTo passes its midpoint' },
      { square: 8, at: [38, 20], is: WHITE, what: 'quadraticCurveTo stays below its control point' },
      { square: 9, at: [38, 30], is: RED, what: 'bezierCurveTo passes its midpoint' },
      { square: 9, at: [38, 50], is: WHITE, what: 'bezierCurveTo leaves the inside' },
      { square: 10, at: [9, 38], is: BLACK, what: 'setLineDash draws a dash' },
      { square: 10, at: [19, 38], is: WHITE, what: 'setLineDash leaves a gap, with butt caps by default' },
      { square: 11, at: [14, 38], is: BLACK, what: 'a square cap reaches past the end' },
      { square: 11, at: [6, 38], is: WHITE, what: 'a square cap reaches half the width' },
      { square: 12, at: [38, 13], is: BLACK, what: 'a miter join comes to a point' },
      { square: 13, at: [38, 13], is: WHITE, what: 'miterLimit 1 bevels the join' },
      { square: 13, at: [38, 24], is: BLACK, what: 'a bevelled join still joins' },
      { square: 14, at: [38, 38], is: BLACK, what: 'transform moves what follows' },
      { square: 14, at: [8, 8], is: WHITE, what: 'transform moves it off its origin' },
      { square: 15, at: [48, 48], is: BLACK, what: 'rotate and scale turn a bar onto the diagonal' },
      { square: 15, at: [48, 28], is: WHITE, what: 'rotate turns it off the horizontal' },
    ]);
    // A cleared rectangle shows what lies under the canvas: its background, as in the gaps.
    const [cleared, gap] = await sample(t, [point(2, [38, 38]), point(2, [78, 38])]);
    expect(near(cleared, gap, 6), `clearRect shows the background: rgb(${cleared}) against rgb(${gap})`).toBe(true);
    expect(near(cleared, WHITE, 6)).toBe(false);
    await t.attach('canvas-shapes.png', await t.app.view.screenshot());
  } finally {
    await t.app.view.environment(null);
  }
});

test('gradients, text, images and state draw as the standard says', {
  id: 'CANVAS-PAINTS-001', covers: ['view:canvas'], start: openDemo('calls'),
}, async (t) => {
  await t.app.view.environment({ appearance: 'light', still: true });
  try {
    const canvas = 'lab-calls-paints';
    const reddish = ([r, g, b]: number[]) => r > 180 && g < 80 && b < 90;
    const bluish = ([r, g, b]: number[]) => b > 180 && r < 90 && g < 80;
    const blended = ([r, g]: number[]) => r > 60 && g > 60 && r < 230 && g < 230;
    await probe(t, canvas, [
      { square: 0, at: [4, 15], is: reddish, what: 'a linear gradient starts at its first stop' },
      { square: 0, at: [72, 15], is: bluish, what: 'a linear gradient ends at its last stop' },
      { square: 0, at: [4, 56], is: reddish, what: 'a gradient stroke starts at its first stop' },
      { square: 0, at: [72, 56], is: bluish, what: 'a gradient stroke ends at its last stop' },
      { square: 0, at: [38, 42], is: WHITE, what: 'the gradient stroke keeps to its width' },
      { square: 1, at: [38, 38], is: reddish, what: 'a radial gradient starts at its centre' },
      { square: 1, at: [74, 38], is: bluish, what: 'a radial gradient ends at its radius' },
      { square: 2, at: [70, 38], is: reddish, what: 'a conic gradient starts at angle 0, to the right' },
      { square: 2, at: [6, 38], is: bluish, what: 'a conic gradient is halfway round on the left' },
      { square: 8, at: [20, 20], is: RED, what: 'drawImage scales the top-left pixel' },
      { square: 8, at: [56, 20], is: LIME, what: 'drawImage scales the top-right pixel' },
      { square: 8, at: [20, 56], is: BLUE, what: 'drawImage scales the bottom-left pixel' },
      { square: 8, at: [56, 56], is: YELLOW, what: 'drawImage scales the bottom-right pixel' },
      { square: 9, at: [12, 12], is: YELLOW, what: 'drawImage with a source rectangle draws only that part' },
      { square: 9, at: [64, 64], is: YELLOW, what: 'drawImage with a source rectangle fills its destination' },
      { square: 10, at: [30, 30], is: RED, what: 'drawImage at a point draws its own size, scaled by the transform' },
      { square: 10, at: [50, 50], is: YELLOW, what: 'drawImage at a point draws the whole image' },
      { square: 10, at: [10, 10], is: WHITE, what: 'drawImage at a point starts at the point' },
      { square: 11, at: [38, 20], is: blended, what: 'imageSmoothingEnabled blends neighbouring pixels' },
      { square: 12, at: [20, 20], is: BLACK, what: 'points draws its first dot' },
      { square: 12, at: [56, 56], is: BLACK, what: 'points draws its second dot' },
      { square: 12, at: [58, 16], is: BLACK, what: 'rects draws its rectangle' },
      { square: 12, at: [38, 38], is: WHITE, what: 'points and rects draw nothing between' },
      { square: 13, at: [38, 38], is: [128, 128, 128], what: 'globalAlpha 0.5 lets half the white through' },
      { square: 14, at: [38, 38], is: RED, what: 'restore brings the saved fill back' },
      { square: 15, at: [19, 38], is: RED, what: 'resetTransform drops the moves before it' },
      { square: 15, at: [57, 38], is: BLUE, what: 'setTransform takes a matrix object' },
      { square: 16, at: [38, 38], is: RED, what: 'clip keeps the fill inside its circle' },
      { square: 16, at: [6, 6], is: WHITE, what: 'clip drops the fill outside its circle' },
      { square: 18, at: [24, 38], is: BLACK, what: 'lineDashOffset shifts the dashes' },
      { square: 18, at: [14, 38], is: WHITE, what: 'lineDashOffset shifts the gaps' },
      { square: 19, at: [38, 66], is: BLACK, what: 'closePath strokes the closing side' },
      { square: 19, at: [38, 44], is: WHITE, what: 'a stroked path is not filled' },
      { square: 20, at: [19, 19], is: RED, what: 'short hex is a colour' },
      { square: 20, at: [57, 19], is: BLUE, what: 'rgb() is a colour' },
      { square: 20, at: [19, 57], is: GREEN, what: 'hsl() is a colour' },
      { square: 20, at: [57, 57], is: YELLOW, what: 'a named colour is a colour' },
      { square: 21, at: [57, 38], is: RED, what: 'light-dark() takes its light side in light' },
    ]);
    const redIn = await redCounter(t, canvas);
    // Text: where its alignment, baseline, direction and maxWidth put it.
    expect(redIn(4, [41, 76], [20, 56]), 'left-aligned text starts at x').toBeGreaterThan(20);
    expect(redIn(4, [0, 37], [0, 76]), 'left-aligned text draws nothing before x').toBe(0);
    expect(redIn(5, [0, 36], [40, 76]), 'rtl start text ends at x, below a top baseline').toBeGreaterThan(20);
    expect(redIn(5, [39, 76], [0, 76]), 'rtl start text draws nothing after x').toBe(0);
    expect(redIn(5, [0, 76], [0, 37]), 'top-baseline text draws nothing above y').toBe(0);
    expect(redIn(17, [5, 35], [20, 56]), 'maxWidth text still draws').toBeGreaterThan(10);
    expect(redIn(17, [38, 76], [0, 76]), 'maxWidth squeezes the text into its width').toBe(0);
    const stroked = redIn(6, [0, 76], [0, 76]);
    const filled = redIn(7, [0, 76], [0, 76]);
    expect(stroked, 'strokeText draws the outline').toBeGreaterThan(20);
    expect(stroked, 'strokeText leaves the glyph hollow').toBeLessThan(filled * 0.6);
    expect(redIn(22, [0, 76], [0, 76]), 'an em font draws at the element\'s size').toBeGreaterThan(100);
    expect(redIn(23, [0, 76], [0, 76]), 'a pt font draws').toBeGreaterThan(100);
    await t.attach('canvas-paints.png', await t.app.view.screenshot());
  } finally {
    await t.app.view.environment(null);
  }
});

test('theme colours in a drawing resolve to the page palette in light and in dark', {
  id: 'CANVAS-THEME-001', covers: ['view:canvas', 'view:environment'], start: openDemo('calls'),
}, async (t) => {
  const view = t.app.view;
  const canvas = view.testId('lab-calls-paints');
  const read = async () => {
    await canvas.scrollIntoView();
    await reveal(t, canvas);
    await view.settled();
    const box = await canvas.boundingBox();
    const [accent, current, mix, pair] = await sample(t, [
      [box.x + 3 * CELL + 19, box.y + 38], [box.x + 3 * CELL + 57, box.y + 38],
      [box.x + CELL + 19, box.y + 5 * CELL + 38], [box.x + CELL + 57, box.y + 5 * CELL + 38],
    ]);
    // The swatches sit below the canvas, past one screen: read them on their own.
    const swatch = view.testId('lab-calls-accent');
    await swatch.scrollIntoView();
    await reveal(t, swatch);
    await view.settled();
    const centre = (rect: { x: number; y: number; width: number; height: number }): [number, number] =>
      [rect.x + rect.width / 2, rect.y + rect.height / 2];
    const [accentSwatch, dangerSwatch] = await sample(t, [
      centre(await swatch.boundingBox()), centre(await view.testId('lab-calls-danger').boundingBox()),
    ]);
    return { accent, current, accentSwatch, dangerSwatch, mix, pair };
  };
  const matches = (seen: Awaited<ReturnType<typeof read>>) => {
    const halfway = seen.accentSwatch.slice(0, 3).map((value, i) => (value + seen.dangerSwatch[i]) / 2);
    return near(seen.accent, seen.accentSwatch, 8)
      && near(seen.current, seen.dangerSwatch, 8)
      && near(seen.mix, halfway, 10);
  };
  const readSettled = async () => {
    const deadline = Date.now() + 20_000;
    let seen = await read();
    while (!matches(seen) && Date.now() < deadline) {
      await view.settled();
      await new Promise<void>(resolve => setTimeout(resolve, 150));
      seen = await read();
    }
    return seen;
  };
  try {
    await view.environment({ appearance: 'light', still: true });
    await view.settled();
    const light = await readSettled();
    await t.attach('canvas-light.png', await view.screenshot());
    await view.environment({ appearance: 'dark', still: true });
    await view.settled();
    const dark = await readSettled();
    await t.attach('canvas-dark.png', await view.screenshot());
    for (const [theme, seen] of [['light', light], ['dark', dark]] as const) {
      expect(near(seen.accent, seen.accentSwatch, 8), `${theme}: 'accent' is the accent role: rgb(${seen.accent}) against rgb(${seen.accentSwatch})`).toBe(true);
      expect(near(seen.current, seen.dangerSwatch, 8), `${theme}: currentColor is the element's text colour: rgb(${seen.current}) against rgb(${seen.dangerSwatch})`).toBe(true);
      const halfway = seen.accentSwatch.slice(0, 3).map((value, i) => (value + seen.dangerSwatch[i]) / 2);
      expect(near(seen.mix, halfway, 10), `${theme}: color-mix of two roles is halfway between them: rgb(${seen.mix}) against rgb(${halfway})`).toBe(true);
    }
    expect(near(light.pair, RED, 8) && near(dark.pair, BLUE, 8), 'light-dark() takes the side of the appearance').toBe(true);
    expect(apart(light.accent, dark.accent) || apart(light.current, dark.current), 'the theme colours change with the appearance').toBe(true);
  } finally {
    await view.environment(null);
  }
});

test('a draw or an append from a handler repaints only its canvas', {
  id: 'CANVAS-LIVE-001', covers: ['view:canvas', 'view:button'], start: openDemo('calls'),
}, async (t) => {
  const view = t.app.view;
  const small = view.testId('lab-calls-small');
  await small.scrollIntoView();
  await reveal(t, small);
  // Measured at each read: a click may scroll the page.
  const halves = async () => {
    const box = await small.boundingBox();
    const [left, right] = await sample(t, [[box.x + 38, box.y + 38], [box.x + CELL + 38, box.y + 38]]);
    return { left, right };
  };
  const renders = await state(t, 'lab-calls-runs');
  // The tone alternates between red and blue; a page opened before may have left either.
  const first = near((await halves()).left, RED) ? RED : BLUE;
  const second = first === RED ? BLUE : RED;
  expect(near((await halves()).left, first)).toBe(true);
  const poll = { timeout: 15_000 };
  await view.testId('lab-calls-repaint').click();
  await expect.poll(async () => near((await halves()).left, second), { ...poll, message: 'Repaint redraws the canvas' }).toBe(true);
  await view.testId('lab-calls-append').click();
  await expect.poll(async () => near((await halves()).right, GREEN), { ...poll, message: 'Append adds to what the canvas shows' }).toBe(true);
  expect(near((await halves()).left, second), 'an append keeps what was drawn').toBe(true);
  await view.testId('lab-calls-repaint').click();
  await expect.poll(async () => near((await halves()).right, WHITE), { ...poll, message: 'a draw replaces the appends' }).toBe(true);
  expect(near((await halves()).left, first)).toBe(true);
  expect(await state(t, 'lab-calls-runs'), 'neither rendered the page or recorded its other canvases').toBe(renders);
});

test('compositing, Path2D, lines, letter spacing and measured text draw as the standard says', {
  id: 'CANVAS-MORE-001', covers: ['view:canvas'], start: openDemo('calls'),
}, async (t) => {
  await t.app.view.environment({ appearance: 'light', still: true });
  try {
    const canvas = 'lab-calls-more';
    const { point } = await probe(t, canvas, [
      { square: 0, at: [6, 6], is: BLUE, what: 'destination-out keeps what lies outside the shape' },
      { square: 1, at: [38, 38], is: [128, 0, 0], what: 'multiply darkens red by grey' },
      { square: 1, at: [6, 6], is: RED, what: 'multiply leaves what it does not cover' },
      { square: 2, at: [19, 38], is: RED, what: 'destination-over draws under what is there' },
      { square: 2, at: [57, 38], is: BLUE, what: 'destination-over shows where the canvas was empty' },
      { square: 3, at: [38, 50], is: BLUE, what: 'source-in draws where both are' },
      { square: 4, at: [14, 38], is: GREEN, what: 'a Path2D from SVG data fills its ring' },
      { square: 4, at: [38, 38], is: WHITE, what: 'a Path2D fills by the rule it is given' },
      { square: 5, at: [38, 60], is: RED, what: 'clip(path) keeps the fill inside the triangle' },
      { square: 5, at: [8, 20], is: WHITE, what: 'clip(path) drops it outside' },
      { square: 5, at: [38, 22], is: BLUE, what: 'addPath places a path by its transform' },
      { square: 6, at: [16, 38], is: BLACK, what: 'lines strokes its first leg' },
      { square: 6, at: [58, 38], is: BLACK, what: 'lines strokes its last leg' },
      { square: 6, at: [38, 12], is: WHITE, what: 'lines draws nothing between the legs' },
    ]);
    // Erased and cleared squares show what lies under the canvas, as its gaps do.
    const [erased, outside, gap] = await sample(t, [point(0, [38, 38]), point(3, [38, 6]), point(0, [78, 38])]);
    expect(near(erased, gap, 6), `destination-out erases: rgb(${erased}) against rgb(${gap})`).toBe(true);
    expect(near(outside, gap, 6), `source-in clears outside the source: rgb(${outside})`).toBe(true);
    const redIn = await redCounter(t, canvas);
    expect(redIn(3, [20, 56], [16, 34]), 'source-in clears the destination outside the source').toBe(0);
    // letterSpacing 20px carries the second H to the square's right edge.
    expect(redIn(7, [52, 76], [20, 56]), 'letterSpacing spaces the letters out').toBeGreaterThan(10);
    // The measured ink, centred: as much red each side of the middle, and a margin all round.
    const [left, right] = [redIn(8, [0, 38], [0, 76]), redIn(8, [38, 76], [0, 76])];
    const [top, bottom] = [redIn(8, [0, 76], [0, 38]), redIn(8, [0, 76], [38, 76])];
    expect(Math.abs(left - right) / (left + right), `measureText centres the ink across: ${left} | ${right}`).toBeLessThan(0.2);
    expect(Math.abs(top - bottom) / (top + bottom), `measureText centres the ink down: ${top} / ${bottom}`).toBeLessThan(0.25);
    await t.attach('canvas-more.png', await t.app.view.screenshot());
  } finally {
    await t.app.view.environment(null);
  }
});

const PINK = [255, 128, 128];
const grey = ([r, g, b]: number[]) => r > 110 && r < 240 && Math.abs(r - g) < 12 && Math.abs(r - b) < 12;
const halfRed = ([r, g, b]: number[]) => r > 200 && g > 60 && g < 200 && Math.abs(g - b) < 20;

/** The effects canvas's squares, as drawn; the saved picture shows the same. */
const EFFECT_PROBES: Probe[] = [
  // Both fills start at (8, 8). A filter clipping the source by its 16-point offset still passes at (20, 20).
  { square: 0, at: [12, 12], is: RED, what: 'the shadow offset leaves the top-left of the fill intact' },
  { square: 0, at: [20, 20], is: RED, what: 'a shadowed fill draws its shape' },
  { square: 0, at: [56, 56], is: BLUE, what: 'the shadow falls by its offset' },
  { square: 0, at: [66, 12], is: WHITE, what: 'the shadow is only where the shape lands' },
  { square: 1, at: [38, 38], is: RED, what: 'a blurred shadow keeps its shape on top' },
  { square: 1, at: [14, 38], is: grey, what: 'shadowBlur fades the shadow out past the edge' },
  { square: 2, at: [18, 38], is: halfRed, what: 'filter blur softens the edge' },
  { square: 2, at: [4, 38], is: WHITE, what: 'filter blur fades out' },
  { square: 3, at: [12, 12], is: RED, what: 'drop-shadow leaves the top-left of the fill intact' },
  { square: 3, at: [20, 20], is: RED, what: 'drop-shadow keeps the shape' },
  { square: 3, at: [56, 56], is: BLUE, what: 'drop-shadow falls by its offset' },
  { square: 4, at: [38, 38], is: PINK, what: 'filter opacity halves the fill' },
  { square: 5, at: [5, 5], is: RED, what: 'a pattern starts at its origin' },
  { square: 5, at: [15, 5], is: LIME, what: 'a pattern scales by its transform' },
  { square: 5, at: [25, 5], is: RED, what: 'a repeating pattern tiles across' },
  { square: 5, at: [5, 25], is: RED, what: 'a repeating pattern tiles down' },
  { square: 6, at: [25, 25], is: RED, what: 'a no-repeat pattern sits where its transform puts it' },
  { square: 6, at: [35, 35], is: YELLOW, what: 'a no-repeat pattern shows the whole image' },
  { square: 6, at: [60, 60], is: WHITE, what: 'a no-repeat pattern does not tile' },
  { square: 7, at: [38, 24], is: BLUE, what: 'putImageData lands at canvas points at full alpha' },
  { square: 7, at: [38, 50], is: GREEN, what: 'putImageData puts every row' },
  { square: 7, at: [10, 10], is: WHITE, what: 'putImageData puts only its rectangle' },
];

test('shadows, filters, patterns and put pixels draw as the standard says', {
  id: 'CANVAS-EFFECTS-001', covers: ['view:canvas'], start: openDemo('calls'),
}, async (t) => {
  await t.app.view.environment({ appearance: 'light', still: true });
  try {
    await probe(t, 'lab-calls-effects', EFFECT_PROBES);
    await t.attach('canvas-effects.png', await t.app.view.screenshot());
  } finally {
    await t.app.view.environment(null);
  }
});

test('toImage saves the picture to a file the page shows, and the effect settings read back as set', {
  id: 'CANVAS-PICTURE-001', covers: ['view:canvas'], start: openDemo('calls'),
  // Valid CSS the canvas does not draw, and an invalid value: each ignored and reported once.
  expectErrors: [/filter = "grayscale\(1\)" was ignored \(valid CSS, not supported\)/, /filter = "blur\(-1px\)" was ignored \(invalid\)/],
}, async (t) => {
  await t.app.view.environment({ appearance: 'light', still: true });
  try {
    const save = t.app.view.testId('lab-calls-picture');
    await save.scrollIntoView();
    await save.click();
    await expect(t.app.view.testId('lab-calls-effect-reads')).not.toHaveAttribute('data-state', '');
    expect(await state(t, 'lab-calls-effect-reads')).toBe([
      'shadow=rgba(0, 0, 0, 0),0,0,0', 'filter=none',
      // A negative blur and the refused filters are ignored; the last accepted value stays.
      'set=accent,0,4,blur(2px) opacity(50%)',
      'image=3,2,24,srgb', 'repetition=SyntaxError', 'size=IndexSizeError', 'put=TypeError',
    ].join(';'));
    await expect.poll(async () => state(t, 'lab-calls-picture-path'), { timeout: 15_000 }).toMatch(/^lx:\/\/temp\/./);
    await probe(t, 'lab-calls-picture-image', EFFECT_PROBES);
  } finally {
    await t.app.view.environment(null);
  }
});

test('hit tests, measured text and the text settings read back as the standard defines them', {
  id: 'CANVAS-MORE-002', covers: ['view:canvas'], start: openDemo('calls'),
  expectErrors: CHECK_REPORTS,
}, async (t) => {
  await checkContext(t);
  expect(await state(t, 'lab-calls-hits')).toBe([
    'in=true,false', 'ring=true,false',
    // Half the 4-point line width each side of the edge.
    'stroke=true,false',
    // The transform moves the path, not the point; the current path keeps where it was built.
    'moved=true,false', 'current=true,false', 'rule=TypeError',
  ].join(';'));
  const metrics = Object.fromEntries((await state(t, 'lab-calls-metrics')).split(';').map(pair => {
    const [name, value] = pair.split('=');
    return [name, Number(value)];
  }));
  // Font metrics differ per platform: check how the fields relate, as the standard defines them.
  expect(metrics.w, 'width').toBeGreaterThan(40);
  expect(metrics.l + metrics.r, 'the ink is narrower than its advance plus a pixel').toBeLessThanOrEqual(metrics.w + 2);
  expect(metrics.a, 'H rises most of the font size').toBeGreaterThan(20);
  expect(metrics.d, 'g descends below the baseline').toBeGreaterThan(3);
  expect(metrics.fa, 'the font ascent clears the ink').toBeGreaterThanOrEqual(metrics.a - 1);
  expect(Math.abs(metrics.ea + metrics.ed - 40), 'the em box is the font size').toBeLessThanOrEqual(0.2);
  expect(metrics.ab, 'the alphabetic baseline is the baseline').toBe(0);
  expect(Math.abs(metrics.ib + metrics.fd), 'the ideographic baseline is the font descent').toBeLessThanOrEqual(0.2);
  expect(metrics.hb, 'the hanging baseline is below the font ascent').toBeLessThan(metrics.fa);
  expect(await state(t, 'lab-calls-settings')).toBe([
    'gco=source-over', 'ls=0px', 'fk=auto', 'fs=normal', 'fvc=normal', 'tr=auto', 'isq=low', 'dir=inherit',
    'set=xor,0.5em,3pt,none,condensed,small-caps,optimizeLegibility,high',
    // The font shorthand sets the stretch and caps it names; reset returns every default.
    'font=expanded,small-caps', 'reset=source-over,0px,10px sans-serif,true',
  ].join(';'));
});

test('the context reads back the standard defaults, ignores what it cannot take and throws where the standard throws', {
  id: 'CANVAS-STATE-001', covers: ['view:canvas'], start: openDemo('calls'),
  // An ignored colour or font is reported once, so a page that relies on one fails its test.
  expectErrors: CHECK_REPORTS,
}, async (t) => {
  await checkContext(t);
  await expect(t.app.view.testId('lab-calls-reads')).not.toHaveAttribute('data-state', '');
  expect(await state(t, 'lab-calls-reads')).toBe([
    'lw=1', 'ml=10', 'ga=1', 'ta=start', 'tb=alphabetic', 'font=10px sans-serif', 'ldo=0', 'is=true',
    // An out-of-range value is ignored, as on the web.
    'kept=1,1,start,10',
    'm=2,0,0,3,5,6', 'id=false', 'reset=true',
    // An odd dash list repeats; an empty one draws solid.
    'dash=1,2,3,1,2,3', 'solid=0', 'depth=64',
  ].join(';'));
  expect(await state(t, 'lab-calls-styles')).toBe([
    // Fixed colours read back serialised; theme colours, mixes and light-dark() as written.
    'colors=#ff0000|rgba(0, 0, 255, 0.5)|#008000|#663399|canvas|color-mix(in srgb, accent 40%, danger 60%)|light-dark(#ffffff,#000000)',
    'ignored=accent', 'pt=16px serif', 'em=italic bold 1.5em Inter, serif',
  ].join(';'));
  expect(await state(t, 'lab-calls-refusals')).toBe([
    'stop=SyntaxError', 'offset=IndexSizeError', 'image=TypeError', 'radius=IndexSizeError', 'radii=RangeError',
    // A non-finite argument ignores the call before a negative radius would throw.
    'nan=none', 'save=VIEW_CANVAS', 'append=VIEW_CANVAS',
  ].join(';'));
});

test('a finger on the drawing pad draws a stroke where it moved', {
  id: 'CANVAS-PAD-001', covers: ['view:canvas', 'view:pointer'], start: openDemo('sketch'),
}, async (t) => {
  const view = t.app.view;
  const pad = view.testId('lab-sketch-pad');
  const strokes = view.testId('lab-sketch-strokes');
  await reveal(t, view.testId('lab-sketch-clear'));
  await view.testId('lab-sketch-clear').click();
  await expect(strokes).toHaveAttribute('data-state', 'strokes=0');
  const box = await pad.boundingBox();
  const y = box.y + box.height / 2;
  const [before] = await sample(t, [[box.x + box.width / 2, y]]);
  // A pressed pointer draws; a desktop swipe is a trackpad scroll and presses nothing.
  await view.scrub(pad, { from: [24, box.height / 2], to: [box.width - 24, box.height / 2], durationMs: 600 });
  await expect(strokes).toHaveAttribute('data-state', 'strokes=1');
  const [after] = await sample(t, [[box.x + box.width / 2, y]]);
  expect(apart(before, after), `the stroke crosses the middle: rgb(${after})`).toBe(true);
});

test('a finger scratches the foil off the card and the prize shows through', {
  id: 'CANVAS-SCRATCH-001', covers: ['view:canvas', 'view:pointer'], start: openDemo('scratch'),
}, async (t) => {
  const view = t.app.view;
  const card = view.testId('lab-scratch-card');
  await card.scrollIntoView();
  await reveal(t, view.testId('lab-scratch-reset'));
  await view.testId('lab-scratch-reset').click();
  await expect(view.testId('lab-scratch-shown')).toHaveAttribute('data-state', 'shown=0');
  const box = await card.boundingBox();
  const y = box.y + box.height * 0.25;
  const spot: [number, number] = [box.x + box.width / 2, y];
  const [foil] = await sample(t, [spot]);
  const swipe = (row: number) => {
    const at = box.height * row;
    return view.scrub(card, { from: [20, at], to: [box.width - 20, at], durationMs: 600 });
  };
  const low: [number, number] = [box.x + box.width / 2, box.y + box.height * 0.85];
  await swipe(0.25);
  await expect(view.testId('lab-scratch-shown')).not.toHaveAttribute('data-state', 'shown=0');
  const [scratched, untouched] = await sample(t, [spot, low]);
  expect(apart(foil, scratched), `the prize's ground shows where the finger went: rgb(${scratched})`).toBe(true);
  expect(near(untouched, foil, 24), 'the foil stays where the finger did not go').toBe(true);
  // Hundreds of clears in one drawing, each as cheap as its own circle; past 60% the foil goes.
  for (const row of [0.45, 0.65, 0.85]) await swipe(row);
  await expect.poll(async () => Number((await view.testId('lab-scratch-shown').getAttribute('data-state'))?.slice(6)),
    { message: 'most of the card is scratched' }).toBeGreaterThanOrEqual(60);
  await expect.poll(async () => apart(foil, (await sample(t, [[box.x + 8, box.y + 8]]))[0]),
    { timeout: 15_000, message: 'the rest of the foil comes off' }).toBe(true);
  await view.testId('lab-scratch-reset').click();
  await expect.poll(async () => near((await sample(t, [spot]))[0], foil, 24), { timeout: 15_000, message: 'Reset puts the foil back' }).toBe(true);
});

test('a stroke in the kaleidoscope is drawn again, turned and mirrored, in every sector', {
  id: 'CANVAS-KALEIDOSCOPE-001', covers: ['view:canvas', 'view:pointer'], start: openDemo('kaleidoscope'),
}, async (t) => {
  const view = t.app.view;
  const canvas = view.testId('lab-kaleidoscope');
  await canvas.scrollIntoView();
  await reveal(t, canvas);
  await view.testId('lab-kaleidoscope-clear').click();
  await expect(view.testId('lab-kaleidoscope-state')).toHaveAttribute('data-state', 'sectors=6 strokes=0 playing=false');
  const box = await canvas.boundingBox();
  const [cx, cy] = [box.x + box.width / 2, box.y + box.height / 2];
  // The stroke's middle sits at radius r, angle a; its copies are at ±a + k·60°, none at 30°.
  const r = Math.hypot(70, 10), a = Math.atan2(10, 70);
  const at = (angle: number): [number, number] => [cx + r * Math.cos(angle), cy + r * Math.sin(angle)];
  const copies = [0, 1, 2, 3, 4, 5].flatMap(k => [at(a + k * Math.PI / 3), at(-a + k * Math.PI / 3)]);
  const free = at(Math.PI / 6);
  const before = await sample(t, [...copies, free]);
  await view.scrub(canvas, { from: [box.width / 2 + 40, box.height / 2 + 10], to: [box.width / 2 + 100, box.height / 2 + 10], durationMs: 600 });
  await expect(view.testId('lab-kaleidoscope-state')).toHaveAttribute('data-state', 'sectors=6 strokes=1 playing=false');
  const after = await sample(t, [...copies, free]);
  copies.forEach((_, i) => expect(apart(before[i], after[i]), `copy ${i} is drawn: rgb(${after[i]})`).toBe(true));
  expect(apart(before[copies.length], after[copies.length]), 'nothing is drawn between the copies').toBe(false);
});

test('a playing kaleidoscope moves its pattern frame by frame, holds it when paused and keeps it mirrored', {
  id: 'CANVAS-KALEIDOSCOPE-002', covers: ['view:canvas'], start: openDemo('kaleidoscope'),
}, async (t) => {
  const view = t.app.view;
  // Frames run only when stepped, so each picture is known.
  await view.environment({ appearance: 'light', still: true });
  t.defer(() => view.environment(null));
  const canvas = view.testId('lab-kaleidoscope');
  const state = view.testId('lab-kaleidoscope-state');
  await canvas.scrollIntoView();
  await reveal(t, view.testId('lab-kaleidoscope-play'));
  await view.testId('lab-kaleidoscope-clear').click();
  await view.testId('lab-kaleidoscope-play').click();
  await expect(state).toHaveAttribute('data-state', 'sectors=6 strokes=0 playing=true');
  // A click may scroll the page, and a short window then leaves the canvas above the top:
  // bring it back and measure it again before each read.
  const centre = async (): Promise<[number, number]> => {
    await reveal(t, canvas);
    const box = await canvas.boundingBox();
    return [box.x + box.width / 2, box.y + box.height / 2];
  };
  // A ring of points across one sector, as far from the centre as the pieces go.
  const ringAt = ([cx, cy]: [number, number]) => [0.2, 0.35, 0.5, 0.65, 0.8].flatMap(f => [40, 70, 100].map(d =>
    [cx + d * Math.cos(f * Math.PI / 3), cy + d * Math.sin(f * Math.PI / 3)] as [number, number]));
  const ring = ringAt(await centre());
  await view.advanceFrames(1, 0);
  await view.settled();
  const first = await sample(t, ring);
  expect(near((await sample(t, ring))[0], first[0], 8), 'without a step the pattern holds').toBe(true);
  await view.advanceFrames(30, 33);
  await view.settled();
  const moved = await sample(t, ring);
  expect(moved.some((pixel, i) => apart(first[i], pixel)), 'a second of frames moves the pattern').toBe(true);
  await view.testId('lab-kaleidoscope-play').click();
  await expect(state).toHaveAttribute('data-state', 'sectors=6 strokes=0 playing=false');
  await view.settled();
  const [cx, cy] = await centre();
  const paused = await sample(t, ringAt([cx, cy]));
  paused.forEach((pixel, i) => expect(near(pixel, moved[i], 8), `paused, point ${i} stays where the last frame left it`).toBe(true));
  // The same point mirrored across the sector's edge and turned by a sector reads the same colour.
  const at = (d: number, angle: number): [number, number] => [cx + d * Math.cos(angle), cy + d * Math.sin(angle)];
  const points = [[50, 0.4], [80, 0.7], [110, 0.25]].flatMap(([d, a]) =>
    [at(d, a), at(d, -a), at(d, a + Math.PI / 3), at(d, Math.PI - a)]);
  const read = await sample(t, points);
  for (let i = 0; i < read.length; i += 4)
    for (const j of [1, 2, 3])
      expect(near(read[i + j], read[i], 24), `copy ${j} of point ${i / 4} matches: rgb(${read[i + j]}) vs rgb(${read[i]})`).toBe(true);
});

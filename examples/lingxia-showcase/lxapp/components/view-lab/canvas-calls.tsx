// Every call of the canvas context, one per square, each where a spec reads back what it drew.
import { ImageData, Path2D, useCanvas, useLocal, type CanvasContext } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Readout, useSay } from './demo';
import { labels, readouts } from './text';

/** A square is `CELL` points apart, `SIDE` of it drawn; the gap shows the element's background. */
export const CELL = 80;
export const SIDE = 76;
export const QUADRANTS = 'public/quadrants.png';

type Call = (ctx: CanvasContext, x: number, y: number) => void;

const red = '#ff0000' as const, green = '#00aa00', blue = '#0000ff' as const, black = '#000000';

const squares = (ctx: CanvasContext, calls: readonly Call[]) => calls.forEach((call, i) => {
  const x = (i % 4) * CELL, y = Math.floor(i / 4) * CELL;
  ctx.save();
  ctx.translate(x, y);
  ctx.beginPath(); ctx.rect(0, 0, SIDE, SIDE); ctx.clip();
  ctx.fillStyle = '#ffffff'; ctx.fillRect(0, 0, SIDE, SIDE);
  call(ctx, x, y);
  ctx.restore();
});

const line = (ctx: CanvasContext, x0: number, y0: number, x1: number, y1: number) => {
  ctx.beginPath(); ctx.moveTo(x0, y0); ctx.lineTo(x1, y1); ctx.stroke();
};

const text = (ctx: CanvasContext, font: string) => { ctx.fillStyle = red; ctx.strokeStyle = red; ctx.font = font; };

/** Paths, strokes and transforms. */
export const shapes: readonly Call[] = [
  ctx => { ctx.fillStyle = red; ctx.fillRect(16, 16, 44, 44); },
  ctx => { ctx.strokeStyle = blue; ctx.lineWidth = 6; ctx.strokeRect(16, 16, 44, 44); },
  ctx => { ctx.fillStyle = blue; ctx.fillRect(0, 0, SIDE, SIDE); ctx.clearRect(18, 18, 40, 40); },
  ctx => { ctx.fillStyle = green; ctx.beginPath(); ctx.rect(8, 8, 60, 60); ctx.rect(24, 24, 28, 28); ctx.fill('evenodd'); },
  ctx => { ctx.fillStyle = red; ctx.beginPath(); ctx.arc(38, 38, 24, 0, 2 * Math.PI); ctx.fill(); },
  ctx => { ctx.fillStyle = blue; ctx.beginPath(); ctx.ellipse(38, 38, 30, 10, Math.PI / 2, 0, 2 * Math.PI); ctx.fill(); },
  ctx => {
    ctx.fillStyle = green;
    ctx.beginPath(); ctx.moveTo(8, 8); ctx.arcTo(68, 8, 68, 68, 30); ctx.lineTo(68, 68); ctx.lineTo(8, 68); ctx.closePath(); ctx.fill();
  },
  ctx => { ctx.fillStyle = red; ctx.beginPath(); ctx.roundRect(8, 8, 60, 60, 20); ctx.fill(); },
  ctx => { ctx.strokeStyle = blue; ctx.lineWidth = 6; ctx.beginPath(); ctx.moveTo(8, 68); ctx.quadraticCurveTo(38, 8, 68, 68); ctx.stroke(); },
  ctx => { ctx.strokeStyle = red; ctx.lineWidth = 6; ctx.beginPath(); ctx.moveTo(8, 60); ctx.bezierCurveTo(8, 20, 68, 20, 68, 60); ctx.stroke(); },
  ctx => { ctx.strokeStyle = black; ctx.lineWidth = 8; ctx.setLineDash([10, 10]); line(ctx, 4, 38, 72, 38); },
  ctx => { ctx.strokeStyle = black; ctx.lineWidth = 16; ctx.lineCap = 'square'; line(ctx, 20, 38, 56, 38); },
  ctx => {
    ctx.strokeStyle = black; ctx.lineWidth = 10; ctx.lineJoin = 'miter';
    ctx.beginPath(); ctx.moveTo(10, 60); ctx.lineTo(38, 20); ctx.lineTo(66, 60); ctx.stroke();
  },
  ctx => {
    ctx.strokeStyle = black; ctx.lineWidth = 10; ctx.lineJoin = 'miter'; ctx.miterLimit = 1;
    ctx.beginPath(); ctx.moveTo(10, 60); ctx.lineTo(38, 20); ctx.lineTo(66, 60); ctx.stroke();
  },
  ctx => { ctx.fillStyle = black; ctx.transform(1, 0, 0, 1, 30, 30); ctx.fillRect(0, 0, 16, 16); },
  ctx => { ctx.fillStyle = black; ctx.translate(38, 38); ctx.rotate(Math.PI / 4); ctx.scale(2, 1); ctx.fillRect(-10, -2, 20, 4); },
];

/** Paint, text, images and state. */
export const paints: readonly Call[] = [
  ctx => {
    const g = ctx.createLinearGradient(0, 0, SIDE, 0);
    g.addColorStop(0, red); g.addColorStop(1, blue);
    ctx.fillStyle = g; ctx.fillRect(0, 0, SIDE, 30);
    ctx.strokeStyle = g; ctx.lineWidth = 12; line(ctx, 0, 56, SIDE, 56);
  },
  ctx => {
    const g = ctx.createRadialGradient(38, 38, 0, 38, 38, 36);
    g.addColorStop(0, red); g.addColorStop(1, blue);
    ctx.fillStyle = g; ctx.fillRect(0, 0, SIDE, SIDE);
  },
  ctx => {
    const g = ctx.createConicGradient(0, 38, 38);
    g.addColorStop(0, red); g.addColorStop(0.5, blue); g.addColorStop(1, red);
    ctx.fillStyle = g; ctx.fillRect(0, 0, SIDE, SIDE);
  },
  ctx => { ctx.fillStyle = 'accent'; ctx.fillRect(0, 0, 38, SIDE); ctx.fillStyle = 'currentColor'; ctx.fillRect(38, 0, 38, SIDE); },
  ctx => { text(ctx, 'bold 32px sans-serif'); ctx.textAlign = 'left'; ctx.textBaseline = 'middle'; ctx.fillText('Hg', 40, 38); },
  ctx => {
    text(ctx, 'bold 32px sans-serif'); ctx.direction = 'rtl'; ctx.textAlign = 'start'; ctx.textBaseline = 'top';
    ctx.fillText('Hg', 36, 40);
  },
  ctx => { text(ctx, 'bold 56px sans-serif'); ctx.textAlign = 'center'; ctx.textBaseline = 'middle'; ctx.strokeText('H', 38, 38); },
  ctx => { text(ctx, 'bold 56px sans-serif'); ctx.textAlign = 'center'; ctx.textBaseline = 'middle'; ctx.fillText('H', 38, 38); },
  ctx => { ctx.imageSmoothingEnabled = false; ctx.drawImage(QUADRANTS, 8, 8, 60, 60); },
  ctx => { ctx.imageSmoothingEnabled = false; ctx.drawImage(QUADRANTS, 1, 1, 1, 1, 8, 8, 60, 60); },
  ctx => { ctx.imageSmoothingEnabled = false; ctx.scale(20, 20); ctx.drawImage(QUADRANTS, 1, 1); },
  ctx => { ctx.drawImage(QUADRANTS, 8, 8, 60, 60); },
  ctx => { ctx.fillStyle = black; ctx.points([20, 20, 56, 56], 6); ctx.rects([50, 8, 18, 18]); },
  ctx => { ctx.fillStyle = black; ctx.globalAlpha = 0.5; ctx.fillRect(0, 0, SIDE, SIDE); },
  ctx => { ctx.fillStyle = red; ctx.save(); ctx.fillStyle = blue; ctx.restore(); ctx.fillRect(8, 8, 60, 60); },
  (ctx, x, y) => {
    ctx.translate(500, 500); ctx.resetTransform();
    ctx.fillStyle = red; ctx.fillRect(x + 4, y + 4, 30, 68);
    ctx.setTransform({ e: x + 42, f: y + 4 });
    ctx.fillStyle = blue; ctx.fillRect(0, 0, 30, 68);
  },
  ctx => { ctx.beginPath(); ctx.arc(38, 38, 20, 0, 2 * Math.PI); ctx.clip(); ctx.fillStyle = red; ctx.fillRect(0, 0, SIDE, SIDE); },
  ctx => { text(ctx, 'bold 24px sans-serif'); ctx.textAlign = 'left'; ctx.textBaseline = 'middle'; ctx.fillText('HHHHHHHH', 4, 38, 30); },
  ctx => { ctx.strokeStyle = black; ctx.lineWidth = 8; ctx.setLineDash([10, 10]); ctx.lineDashOffset = 5; line(ctx, 4, 38, 72, 38); },
  ctx => {
    ctx.strokeStyle = black; ctx.lineWidth = 6;
    ctx.beginPath(); ctx.moveTo(10, 66); ctx.lineTo(38, 10); ctx.lineTo(66, 66); ctx.closePath(); ctx.stroke();
  },
  // Any CSS color: short hex, rgb(), hsl() and a named color, one a quadrant.
  ctx => {
    ctx.fillStyle = '#f00'; ctx.fillRect(0, 0, 38, 38);
    ctx.fillStyle = 'rgb(0 0 255)'; ctx.fillRect(38, 0, 38, 38);
    ctx.fillStyle = 'hsl(120 100% 33.3%)'; ctx.fillRect(0, 38, 38, 38);
    ctx.fillStyle = 'yellow'; ctx.fillRect(38, 38, 38, 38);
  },
  // A mix of two roles and a light-dark pair, both following the appearance without a redraw.
  ctx => {
    ctx.fillStyle = 'color-mix(in srgb, accent, danger)'; ctx.fillRect(0, 0, 38, SIDE);
    ctx.fillStyle = 'light-dark(#ff0000, #0000ff)'; ctx.fillRect(38, 0, 38, SIDE);
  },
  // An em font follows the element's font size; a pt font is fixed.
  ctx => { text(ctx, 'bold 3em sans-serif'); ctx.textAlign = 'center'; ctx.textBaseline = 'middle'; ctx.fillText('H', 38, 38); },
  ctx => { text(ctx, 'bold 30pt serif'); ctx.textAlign = 'center'; ctx.textBaseline = 'middle'; ctx.fillText('H', 38, 38); },
];

/** Compositing, Path2D, lines, spacing and measured text; a composed square starts transparent. */
export const more: readonly Call[] = [
  ctx => {
    ctx.clearRect(0, 0, SIDE, SIDE); ctx.fillStyle = blue; ctx.fillRect(0, 0, SIDE, SIDE);
    ctx.globalCompositeOperation = 'destination-out'; ctx.beginPath(); ctx.arc(38, 38, 20, 0, 2 * Math.PI); ctx.fill();
  },
  ctx => { ctx.fillStyle = red; ctx.fillRect(0, 0, SIDE, SIDE); ctx.globalCompositeOperation = 'multiply'; ctx.fillStyle = '#808080'; ctx.fillRect(18, 18, 40, 40); },
  ctx => {
    ctx.clearRect(0, 0, SIDE, SIDE); ctx.fillStyle = red; ctx.fillRect(0, 0, 38, SIDE);
    ctx.globalCompositeOperation = 'destination-over'; ctx.fillStyle = blue; ctx.fillRect(0, 0, SIDE, SIDE);
  },
  ctx => {
    ctx.clearRect(0, 0, SIDE, SIDE); ctx.fillStyle = red; ctx.beginPath(); ctx.arc(38, 38, 24, 0, 2 * Math.PI); ctx.fill();
    ctx.globalCompositeOperation = 'source-in'; ctx.fillStyle = blue; ctx.fillRect(0, 38, SIDE, 38);
  },
  ctx => { ctx.fillStyle = green; ctx.fill(new Path2D('M8 8h60v60H8z M24 24h28v28H24z'), 'evenodd'); },
  ctx => {
    const triangle = new Path2D('M38 6 L70 70 L6 70 Z');
    const moved = new Path2D(); moved.addPath(triangle, { a: 0.5, d: 0.5, e: 19, f: 19 });
    ctx.clip(triangle); ctx.fillStyle = red; ctx.fillRect(0, 0, SIDE, SIDE);
    ctx.strokeStyle = blue; ctx.lineWidth = 4; ctx.stroke(moved);
  },
  ctx => { ctx.strokeStyle = black; ctx.lineWidth = 6; ctx.lines([6, 66, 26, 10, 46, 66, 70, 10]); },
  ctx => { text(ctx, 'bold 24px sans-serif'); ctx.letterSpacing = '20px'; ctx.textBaseline = 'middle'; ctx.fillText('HH', 4, 38); },
  // The ink of `Hg` centered on the square by its measured box.
  ctx => {
    text(ctx, 'bold 40px sans-serif');
    const m = ctx.measureText('Hg');
    ctx.fillText('Hg', 38 - (m.actualBoundingBoxRight - m.actualBoundingBoxLeft) / 2,
      38 + (m.actualBoundingBoxAscent - m.actualBoundingBoxDescent) / 2);
  },
];

/** Shadows, filters, patterns and put pixels. */
export const effects: readonly Call[] = [
  ctx => { ctx.shadowColor = blue; ctx.shadowOffsetX = 16; ctx.shadowOffsetY = 16; ctx.fillStyle = red; ctx.fillRect(8, 8, 40, 40); },
  ctx => { ctx.shadowColor = black; ctx.shadowBlur = 12; ctx.fillStyle = red; ctx.fillRect(18, 18, 40, 40); },
  ctx => { ctx.filter = 'blur(4px)'; ctx.fillStyle = red; ctx.fillRect(18, 18, 40, 40); },
  ctx => { ctx.filter = 'drop-shadow(16px 16px 0 #0000ff)'; ctx.fillStyle = red; ctx.fillRect(8, 8, 40, 40); },
  ctx => { ctx.filter = 'opacity(50%)'; ctx.fillStyle = red; ctx.fillRect(0, 0, SIDE, SIDE); },
  // The 2×2 image as 10-point quadrants, tiled, then once at (20, 20).
  ctx => { const tiles = ctx.createPattern(QUADRANTS, 'repeat'); tiles.setTransform({ a: 10, d: 10 }); ctx.fillStyle = tiles; ctx.fillRect(0, 0, SIDE, SIDE); },
  ctx => { const once = ctx.createPattern(QUADRANTS, 'no-repeat'); once.setTransform({ a: 10, d: 10, e: 20, f: 20 }); ctx.fillStyle = once; ctx.fillRect(0, 0, SIDE, SIDE); },
  // Put pixels ignore the transform and alpha: canvas points, at full strength.
  (ctx, x, y) => {
    const image = ctx.createImageData(40, 40);
    for (let i = 0; i < 1600; i++) image.data.set(i < 800 ? [0, 0, 255, 255] : [0, 170, 0, 255], i * 4);
    ctx.globalAlpha = 0.3;
    ctx.putImageData(image, x + 18, y + 18);
  },
];

// The standard's error name, or VIEW_CANVAS for a LingXia limit.
const caught = (run: () => void) => {
  try { run(); return 'none'; } catch (error) {
    const { name, message } = error as Error;
    return name === 'Error' && message.startsWith('VIEW_CANVAS') ? 'VIEW_CANVAS' : name;
  }
};

/** Colors as the context reads them back, `|` apart. */
const IGNORED_COLORS = ['not-a-color', 'rgb(from red r g b)'];
const IGNORED_FONTS = ['caption', 'nope'];
const COLORS = ['#f00', 'RGB(0 0 255 / 50%)', 'hsl(120 100% 25%)', 'RebeccaPurple', 'Canvas',
  'color-mix(in srgb, accent 40%, danger)', 'light-dark(white, black)'];

/** What the context reads back (its state, then its colors and fonts) and which calls it refuses, as `name=value` pairs a spec compares. */
function standard(ctx: CanvasContext): { reads: string; styles: string; refusals: string } {
  const reads: string[] = [], styles: string[] = [], refusals: string[] = [];
  const pair = (name: string, value: unknown) => `${name}=${Array.isArray(value) ? value.join(',') : String(value)}`;
  const read = (name: string, value: unknown) => reads.push(pair(name, value));
  const style = (name: string, value: unknown) => styles.push(pair(name, value));
  const refuse = (name: string, run: () => void) => refusals.push(`${name}=${caught(run)}`);
  ctx.save();
  read('lw', ctx.lineWidth); read('ml', ctx.miterLimit); read('ga', ctx.globalAlpha); read('ta', ctx.textAlign);
  read('tb', ctx.textBaseline); read('font', ctx.font); read('ldo', ctx.lineDashOffset); read('is', ctx.imageSmoothingEnabled);
  ctx.lineWidth = -1; ctx.globalAlpha = 2; ctx.textAlign = 'bogus' as never; ctx.miterLimit = 0;
  read('kept', [ctx.lineWidth, ctx.globalAlpha, ctx.textAlign, ctx.miterLimit]);
  ctx.translate(5, 6); ctx.scale(2, 3);
  const m = ctx.getTransform();
  read('m', [m.a, m.b, m.c, m.d, m.e, m.f]); read('id', m.isIdentity);
  ctx.resetTransform(); read('reset', ctx.getTransform().isIdentity);
  ctx.setLineDash([1, 2, 3]); read('dash', ctx.getLineDash());
  ctx.setLineDash([]); read('solid', ctx.getLineDash().length);
  style('colors', COLORS.map(color => { ctx.fillStyle = color as never; return ctx.fillStyle; }).join('|'));
  // A color or font the canvas cannot take is ignored and the previous one stays, as on the web.
  // They pass through a parameter: the build refuses one it can see.
  const assign = (set: (value: string) => void, values: readonly string[]) => values.forEach(set);
  ctx.fillStyle = 'accent';
  assign(value => { ctx.fillStyle = value as never; }, IGNORED_COLORS);
  style('ignored', ctx.fillStyle);
  ctx.font = '12pt serif'; style('pt', ctx.font);
  ctx.font = 'italic bolder 1.5em/2 Inter, serif';
  assign(value => { ctx.font = value; }, IGNORED_FONTS);
  style('em', ctx.font);
  const gradient = ctx.createLinearGradient(0, 0, 1, 0);
  refuse('stop', () => gradient.addColorStop(0, 'not-a-color' as never));
  refuse('offset', () => gradient.addColorStop(2, 'accent'));
  refuse('image', () => (ctx.drawImage as (...args: unknown[]) => void)(QUADRANTS, 1, 2, 3));
  refuse('radius', () => ctx.arc(0, 0, -1, 0, 1));
  refuse('radii', () => ctx.roundRect(0, 0, 1, 1, -1));
  refuse('nan', () => ctx.arc(0, 0, -1, NaN, 1));
  ctx.restore();
  let depth = 0;
  refuse('save', () => { for (; depth < 100; depth++) ctx.save(); });
  read('depth', depth);
  for (let i = 0; i < depth; i++) ctx.restore();
  return { reads: reads.join(';'), styles: styles.join(';'), refusals: refusals.join(';') };
}

/** Shadow, filter and pixel settings read back, and what they refuse, as `name=value` pairs. */
function effectReads(ctx: CanvasContext): string {
  const reads = [`shadow=${ctx.shadowColor},${ctx.shadowBlur},${ctx.shadowOffsetX},${ctx.shadowOffsetY}`, `filter=${ctx.filter}`];
  ctx.save();
  ctx.shadowColor = 'accent'; ctx.shadowBlur = -1; ctx.shadowOffsetX = 4;
  ctx.filter = 'blur(2px) opacity(50%)';
  // Valid CSS the canvas does not draw, and a negative blur: both ignored and reported.
  ctx.filter = 'grayscale(1)'; ctx.filter = 'blur(-1px)';
  reads.push(`set=${ctx.shadowColor},${ctx.shadowBlur},${ctx.shadowOffsetX},${ctx.filter}`);
  ctx.restore();
  const image = ctx.createImageData(3, 2);
  reads.push(`image=${image.width},${image.height},${image.data.length},${image.colorSpace}`);
  reads.push(`repetition=${caught(() => ctx.createPattern(QUADRANTS, 'tile' as never))}`);
  reads.push(`size=${caught(() => new ImageData(0, 1))}`);
  reads.push(`put=${caught(() => ctx.putImageData({} as ImageData, 0, 0))}`);
  return reads.join(';');
}

/** Hit tests, measured text and the text settings, read back as `name=value` pairs. */
function extras(ctx: CanvasContext): { hits: string; metrics: string; settings: string } {
  const square = new Path2D('M10 10h20v20H10z');
  const ring = new Path2D('M0 0h40v40H0z M10 10h20v20H10z');
  ctx.save();
  ctx.lineWidth = 4;
  const hits = [
    `in=${ctx.isPointInPath(square, 15, 15)},${ctx.isPointInPath(square, 5, 5)}`,
    `ring=${ctx.isPointInPath(ring, 20, 20)},${ctx.isPointInPath(ring, 20, 20, 'evenodd')}`,
    `stroke=${ctx.isPointInStroke(square, 8, 20)},${ctx.isPointInStroke(square, 20, 20)}`,
  ];
  ctx.translate(100, 0);
  hits.push(`moved=${ctx.isPointInPath(square, 115, 15)},${ctx.isPointInPath(square, 15, 15)}`);
  ctx.beginPath(); ctx.arc(0, 50, 10, 0, 2 * Math.PI);
  hits.push(`current=${ctx.isPointInPath(100, 50)},${ctx.isPointInPath(0, 50)}`);
  hits.push(`rule=${caught(() => ctx.isPointInPath(square, 1, 1, 'odd' as never))}`);
  ctx.restore();
  ctx.save();
  ctx.font = 'bold 40px sans-serif';
  const m = ctx.measureText('Hg');
  const r = (n: number) => Math.round(n * 10) / 10;
  const metrics = [
    `w=${r(m.width)}`, `l=${r(m.actualBoundingBoxLeft)}`, `r=${r(m.actualBoundingBoxRight)}`,
    `a=${r(m.actualBoundingBoxAscent)}`, `d=${r(m.actualBoundingBoxDescent)}`,
    `fa=${r(m.fontBoundingBoxAscent)}`, `fd=${r(m.fontBoundingBoxDescent)}`,
    `ea=${r(m.emHeightAscent)}`, `ed=${r(m.emHeightDescent)}`,
    `hb=${r(m.hangingBaseline)}`, `ab=${r(m.alphabeticBaseline)}`, `ib=${r(m.ideographicBaseline)}`,
  ];
  ctx.restore();
  ctx.save();
  const settings = [
    `gco=${ctx.globalCompositeOperation}`, `ls=${ctx.letterSpacing}`, `fk=${ctx.fontKerning}`, `fs=${ctx.fontStretch}`,
    `fvc=${ctx.fontVariantCaps}`, `tr=${ctx.textRendering}`, `isq=${ctx.imageSmoothingQuality}`, `dir=${ctx.direction}`,
  ];
  // `clear` is valid CSS the canvas does not draw: ignored and reported, as an unknown keyword is.
  ctx.globalCompositeOperation = 'xor'; ctx.globalCompositeOperation = 'clear' as never; ctx.globalCompositeOperation = 'nope' as never;
  ctx.letterSpacing = '0.5em'; ctx.wordSpacing = '3pt'; ctx.fontKerning = 'none'; ctx.fontStretch = 'condensed';
  ctx.fontVariantCaps = 'small-caps'; ctx.textRendering = 'optimizeLegibility'; ctx.imageSmoothingQuality = 'high';
  ctx.letterSpacing = 'wide';
  settings.push(`set=${[ctx.globalCompositeOperation, ctx.letterSpacing, ctx.wordSpacing, ctx.fontKerning, ctx.fontStretch,
    ctx.fontVariantCaps, ctx.textRendering, ctx.imageSmoothingQuality].join(',')}`);
  ctx.font = 'small-caps expanded 12px serif';
  settings.push(`font=${ctx.fontStretch},${ctx.fontVariantCaps}`);
  ctx.reset();
  settings.push(`reset=${[ctx.globalCompositeOperation, ctx.letterSpacing, ctx.font, ctx.getTransform().isIdentity].join(',')}`);
  return { hits: hits.join(';'), metrics: metrics.join(';'), settings: settings.join(';') };
}

// The small canvas's left half takes the tone; its right half is where appends land.
const live = { tone: red as typeof red | typeof blue, renders: 0, draws: 0 };
const toned = (ctx: CanvasContext) => {
  ctx.fillStyle = live.tone; ctx.fillRect(0, 0, SIDE, SIDE);
  ctx.fillStyle = '#ffffff'; ctx.fillRect(CELL, 0, SIDE, SIDE);
};

export function CallsDemo() {
  return (
    <>
      <CallGrids />
      <ContextChecks />
    </>
  );
}

// The checks update their own readouts. Re-recording the grids would replace
// the filtered drawing, including its putImageData pixels, on every check.
function CallGrids() {
  const t = useSay();
  const small = useCanvas();
  const effected = useCanvas();
  const effectChecked = useLocal({ reads: '', picture: '' });
  live.renders++;
  // Reads the effect settings back, then saves the picture and shows the file it wrote.
  const picture = async () => {
    let reads = '';
    effected.draw(ctx => { reads = effectReads(ctx); squares(ctx, effects); });
    effectChecked.set({ reads, picture: '' });
    try {
      effectChecked.set({ reads, picture: await effected.toImage({ scale: 2 }) });
    } catch (error) {
      effectChecked.set({ reads, picture: `failed: ${(error as Error).message}` });
    }
  };
  const repaint = () => { live.tone = live.tone === red ? blue : red; small.draw(toned); };
  const append = () => small.append(ctx => { ctx.fillStyle = green; ctx.fillRect(CELL + 18, 18, 40, 40); });
  return (
    <>
      <canvas data-testid="lab-calls-small" ref={small} paint={toned} aria-label={t(labels.canvasSelf)} className="w-40 h-20 bg-surface-sunken" />
      <view className="flex-row items-center gap-3">
        <Button variant="primary" data-testid="lab-calls-repaint" size="sm" onClick={repaint} label={t(labels.repaint)} />
        <Button variant="primary" data-testid="lab-calls-append" size="sm" onClick={append} label={t(labels.append)} />
        <Readout data-testid="lab-calls-runs" state={`renders=${live.renders} draws=${live.draws}`}>{t(readouts.callsRuns(live.renders, live.draws))}</Readout>
      </view>
      <canvas data-testid="lab-calls-shapes" paint={ctx => squares(ctx, shapes)} aria-label={t(labels.canvasShapes)} className="w-80 h-80 bg-surface-sunken" />
      <canvas data-testid="lab-calls-paints" paint={ctx => { live.draws++; squares(ctx, paints); }} aria-label={t(labels.canvasPaints)} className="w-80 h-120 bg-surface-sunken text-danger" />
      <canvas data-testid="lab-calls-more" paint={ctx => squares(ctx, more)} aria-label={t(labels.canvasMore)} className="w-80 h-60 bg-surface-sunken text-danger" />
      <canvas data-testid="lab-calls-effects" ref={effected} paint={ctx => squares(ctx, effects)} aria-label={t(labels.canvasEffects)} className="w-80 h-40 bg-surface-sunken" />
      <view className="flex-row items-center gap-3">
        <Button variant="primary" data-testid="lab-calls-picture" size="sm" onClick={picture} label={t(labels.savePicture)} />
        <Readout data-testid="lab-calls-effect-reads" state={effectChecked.value.reads} />
        <Readout data-testid="lab-calls-picture-path" state={effectChecked.value.picture} />
      </view>
      {effectChecked.value.picture.startsWith('lx://') && (
        <image data-testid="lab-calls-picture-image" src={effectChecked.value.picture} alt="" className="w-80 h-40" />
      )}
    </>
  );
}

// The readbacks need a fresh context. Run them on the colour swatch so checking
// state does not redraw both large grids and then repaint the entire demo.
function ContextChecks() {
  const t = useSay();
  const sample = useCanvas();
  const appendInRender = caught(() => sample.append(toned));
  // What the context reads back, found by a check from a handler: `paint` only draws.
  const checked = useLocal({ reads: '', styles: '', refusals: '' });
  const extraChecked = useLocal({ hits: '', metrics: '', settings: '' });
  const check = () => sample.draw(ctx => {
    checked.set(standard(ctx));
    ctx.reset();
    extraChecked.set(extras(ctx));
    // Leave the CSS colour visible as an independent reference for paint tests.
    ctx.reset();
  });
  return (
    <view className="flex-row items-center gap-3">
      <canvas aria-label={t(labels.canvasSwatch)} ref={sample} paint={ctx => ctx.reset()} data-testid="lab-calls-accent" className="w-8 h-8 rounded bg-accent" />
      <view data-testid="lab-calls-danger" className="w-8 h-8 rounded bg-danger" />
      <Button variant="primary" data-testid="lab-calls-check" size="sm" onClick={check} label={t(labels.check)} />
      <Readout data-testid="lab-calls-reads" state={checked.value.reads}>
        {t(readouts.callsChecked(checked.value.reads ? checked.value.reads.split(';').length : 0))}
      </Readout>
      <Readout data-testid="lab-calls-styles" state={checked.value.styles} />
      <Readout data-testid="lab-calls-refusals" state={checked.value.reads ? `${checked.value.refusals};append=${appendInRender}` : ''} />
      <Readout data-testid="lab-calls-hits" state={extraChecked.value.hits} />
      <Readout data-testid="lab-calls-metrics" state={extraChecked.value.metrics} />
      <Readout data-testid="lab-calls-settings" state={extraChecked.value.settings} />
    </view>
  );
}

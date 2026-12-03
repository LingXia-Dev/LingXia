// Every call of the canvas context, one per square, each where a spec reads back what it drew.
import { useCanvas, type CanvasContext } from '@lingxia/view';
import { Button } from '../ui';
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
];

const caught = (run: () => void) => {
  try { run(); return 'none'; } catch (error) {
    const { name, message } = error as Error;
    return message.startsWith('UI_CANVAS') ? 'UI_CANVAS' : name;
  }
};

/** What the context reads back, and which calls it refuses, as `name=value` pairs a spec compares. */
function standard(ctx: CanvasContext): { reads: string; refusals: string } {
  const reads: string[] = [], refusals: string[] = [];
  const read = (name: string, value: unknown) => reads.push(`${name}=${Array.isArray(value) ? value.join(',') : String(value)}`);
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
  refuse('colour', () => { ctx.fillStyle = 'not-a-colour' as never; });
  refuse('font', () => { ctx.font = '12pt serif'; });
  refuse('image', () => (ctx.drawImage as (...args: unknown[]) => void)(QUADRANTS, 1, 2, 3));
  refuse('radius', () => ctx.arc(0, 0, -1, 0, 1));
  ctx.restore();
  let depth = 0;
  refuse('save', () => { for (; depth < 100; depth++) ctx.save(); });
  read('depth', depth);
  for (let i = 0; i < depth; i++) ctx.restore();
  return { reads: reads.join(';'), refusals: refusals.join(';') };
}

// The small canvas's left half takes the tone; its right half is where appends land.
const live = { tone: red as typeof red | typeof blue, renders: 0, draws: 0, reads: '', refusals: '' };
const toned = (ctx: CanvasContext) => {
  ctx.fillStyle = live.tone; ctx.fillRect(0, 0, SIDE, SIDE);
  ctx.fillStyle = '#ffffff'; ctx.fillRect(CELL, 0, SIDE, SIDE);
};

export function CallsDemo() {
  const t = useSay();
  const shapesCanvas = useCanvas('calls-shapes');
  const paintsCanvas = useCanvas('calls-paints');
  const small = useCanvas('calls-small');
  live.renders++;
  shapesCanvas.draw(ctx => squares(ctx, shapes));
  paintsCanvas.draw(ctx => { live.draws++; ({ reads: live.reads, refusals: live.refusals } = standard(ctx)); squares(ctx, paints); });
  small.draw(toned);
  const appendInRender = caught(() => small.append(toned));
  const repaint = () => { live.tone = live.tone === red ? blue : red; small.draw(toned); };
  const append = () => small.append(ctx => { ctx.fillStyle = green; ctx.fillRect(CELL + 18, 18, 40, 40); });
  return (
    <>
      <canvas data-testid="lab-calls-small" canvas={small} aria-label="A canvas redrawn on its own" className="w-40 h-20 bg-surface-sunken" />
      <view className="flex-row items-center gap-3">
        <Button testId="lab-calls-repaint" size="sm" onClick={repaint}>{t(labels.repaint)}</Button>
        <Button testId="lab-calls-append" size="sm" onClick={append}>{t(labels.append)}</Button>
        <Readout testId="lab-calls-runs" state={`renders=${live.renders} draws=${live.draws}`}>{t(readouts.callsRuns(live.renders, live.draws))}</Readout>
      </view>
      <canvas data-testid="lab-calls-shapes" canvas={shapesCanvas} aria-label="Paths, strokes and transforms" className="w-80 h-80 bg-surface-sunken" />
      <canvas data-testid="lab-calls-paints" canvas={paintsCanvas} aria-label="Paint, text and images" className="w-80 h-100 bg-surface-sunken text-danger" />
      <view className="flex-row items-center gap-3">
        <view data-testid="lab-calls-accent" className="w-8 h-8 rounded bg-accent" />
        <view data-testid="lab-calls-danger" className="w-8 h-8 rounded bg-danger" />
        <Readout testId="lab-calls-reads" state={live.reads}>{t(readouts.callsChecked(live.reads.split(';').length))}</Readout>
        <Readout testId="lab-calls-refusals" state={`${live.refusals};append=${appendInRender}`} />
      </view>
    </>
  );
}

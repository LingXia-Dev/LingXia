// Two canvas toys: a scratch card erased by a finger, and a kaleidoscope that mirrors each stroke.
import { useCanvas, useLocal, type CanvasContext, type PointerEvent } from '@lingxia/view';
import { Button } from '../ui';
import { Readout, useSay } from './demo';
import { labels, readouts } from './text';

const TAU = 2 * Math.PI;

// ---- Scratch card -------------------------------------------------------------------------------

const BRUSH = 16;
/** Which cells of a coarse grid the finger has erased, to say how much of the card shows. */
const GRID = { columns: 24, rows: 10 };
const scratch = {
  cells: new Set<number>(), last: null as [number, number] | null, size: [0, 0] as [number, number],
  /** Every erased run, so a render redraws the card as the appends left it. */
  trail: [] as [[number, number], [number, number]][],
};

const cover = (ctx: CanvasContext) => {
  const { width, height } = ctx;
  scratch.size = [width, height];
  const foil = ctx.createLinearGradient(0, 0, width, height);
  foil.addColorStop(0, '#8d949e'); foil.addColorStop(0.5, '#c3c8cf'); foil.addColorStop(1, '#7d848e');
  ctx.fillStyle = foil; ctx.fillRect(0, 0, width, height);
  ctx.fillStyle = '#eef0f3'; ctx.font = '600 15px sans-serif'; ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
  ctx.fillText('· · ·', width / 2, height / 2);
};

/** Erases a run of brush-sized circles from `from` to `to`: clearRect inside a circular clip. */
const erase = (ctx: CanvasContext, [x0, y0]: [number, number], [x1, y1]: [number, number]) => {
  const steps = Math.max(1, Math.ceil(Math.hypot(x1 - x0, y1 - y0) / (BRUSH / 2)));
  for (let i = 0; i <= steps; i++) {
    const x = x0 + (x1 - x0) * i / steps, y = y0 + (y1 - y0) * i / steps;
    ctx.save();
    ctx.beginPath(); ctx.arc(x, y, BRUSH, 0, TAU); ctx.clip();
    ctx.clearRect(x - BRUSH, y - BRUSH, 2 * BRUSH, 2 * BRUSH);
    ctx.restore();
    const [width, height] = scratch.size;
    if (!width || !height) continue;
    // Every cell whose centre the brush covers.
    const [w, h] = [width / GRID.columns, height / GRID.rows];
    for (let row = Math.max(0, Math.floor((y - BRUSH) / h)); row < Math.min(GRID.rows, Math.ceil((y + BRUSH) / h)); row++)
      for (let column = Math.max(0, Math.floor((x - BRUSH) / w)); column < Math.min(GRID.columns, Math.ceil((x + BRUSH) / w)); column++)
        if (Math.hypot((column + 0.5) * w - x, (row + 0.5) * h - y) <= BRUSH) scratch.cells.add(row * GRID.columns + column);
  }
};

/** The foil with every erased run taken out of it; nothing once the card is revealed. */
const card = (revealed: number) => (ctx: CanvasContext) => {
  if (revealed >= 60) return;
  cover(ctx);
  for (const [from, to] of scratch.trail) erase(ctx, from, to);
};

const shown = () => Math.round(scratch.cells.size / (GRID.columns * GRID.rows) * 100);

export function ScratchDemo() {
  const t = useSay();
  const canvas = useCanvas('scratch');
  // Kept only when a stroke ends: the page does not render while the finger moves.
  const revealed = useLocal('scratch-revealed', 0);
  canvas.draw(card(revealed.value));
  const onPointer = (event: PointerEvent) => {
    const at: [number, number] = [event.x, event.y];
    if (event.phase === 'down') {
      scratch.last = at;
      scratch.trail.push([at, at]);
      canvas.append(ctx => erase(ctx, at, at));
    } else if (event.phase === 'move' && scratch.last) {
      const from = scratch.last;
      scratch.last = at;
      scratch.trail.push([from, at]);
      canvas.append(ctx => erase(ctx, from, at));
    } else if (event.phase === 'up' || event.phase === 'cancel') {
      scratch.last = null;
      // Past 60%, the rest of the foil goes at once, as a card would.
      revealed.set(shown());
    }
  };
  const reset = () => { scratch.cells.clear(); scratch.trail = []; scratch.last = null; revealed.set(0); canvas.draw(card(0)); };
  return (
    <>
      <view className="relative h-28 rounded-xl overflow-hidden bg-accent-soft items-center justify-center">
        <text data-testid="lab-scratch-prize" className="text-2xl font-bold text-accent">{t(labels.scratchPrize)}</text>
        <canvas data-testid="lab-scratch-card" canvas={canvas} aria-label="A scratch card" onPointer={onPointer} className="absolute inset-0" />
      </view>
      <view className="flex-row items-center gap-3">
        <Button testId="lab-scratch-reset" size="sm" onClick={reset}>{t(labels.reset)}</Button>
        <Readout testId="lab-scratch-shown" state={`shown=${revealed.value}`}>{t(readouts.scratch(revealed.value))}</Readout>
      </view>
    </>
  );
}

// ---- Kaleidoscope -------------------------------------------------------------------------------

const INKS = ['chart-1', 'chart-2', 'chart-3', 'chart-4', 'chart-5', 'chart-6'] as const;
const kaleido = { strokes: [] as { ink: number; points: number[] }[], last: null as [number, number] | null, appended: 0 };

/** One segment, drawn in each of `sectors` turns and mirrored in each: 2 × `sectors` copies. */
const mirrored = (ctx: CanvasContext, sectors: number, ink: number, [x0, y0, x1, y1]: number[]) => {
  const cx = ctx.width / 2, cy = ctx.height / 2;
  ctx.strokeStyle = INKS[ink % INKS.length]; ctx.lineWidth = 3; ctx.lineCap = 'round'; ctx.globalAlpha = 0.9;
  for (let i = 0; i < sectors; i++) {
    for (const flip of [1, -1]) {
      ctx.setTransform(1, 0, 0, 1, cx, cy);
      ctx.rotate(i * TAU / sectors);
      ctx.scale(1, flip);
      ctx.beginPath(); ctx.moveTo(x0 - cx, y0 - cy); ctx.lineTo(x1 - cx, y1 - cy); ctx.stroke();
    }
  }
};

const backdrop = (ctx: CanvasContext, sectors: number) => {
  const cx = ctx.width / 2, cy = ctx.height / 2, r = Math.hypot(cx, cy);
  ctx.strokeStyle = 'line'; ctx.lineWidth = 1; ctx.setLineDash([2, 6]);
  for (let i = 0; i < sectors; i++) {
    const a = i * TAU / sectors;
    ctx.beginPath(); ctx.moveTo(cx, cy); ctx.lineTo(cx + r * Math.cos(a), cy + r * Math.sin(a)); ctx.stroke();
  }
  ctx.setLineDash([]);
};

const whole = (ctx: CanvasContext, sectors: number) => {
  backdrop(ctx, sectors);
  for (const { ink, points } of kaleido.strokes)
    for (let i = 2; i < points.length; i += 2) mirrored(ctx, sectors, ink, points.slice(i - 2, i + 2));
};

export function KaleidoscopeDemo() {
  const t = useSay();
  const canvas = useCanvas('kaleidoscope');
  const sectors = useLocal('kaleidoscope-sectors', 6);
  const strokes = useLocal('kaleidoscope-strokes', 0);
  canvas.draw(ctx => whole(ctx, sectors.value));
  const onPointer = (event: PointerEvent) => {
    const at: [number, number] = [event.x, event.y];
    if (event.phase === 'down') {
      kaleido.last = at;
      kaleido.strokes.push({ ink: kaleido.strokes.length, points: [...at] });
    } else if (event.phase === 'move' && kaleido.last) {
      const stroke = kaleido.strokes[kaleido.strokes.length - 1];
      const segment = [...kaleido.last, ...at];
      kaleido.last = at;
      stroke.points.push(...at);
      // Each move sends one segment's copies; after many, one draw replaces the appends.
      if (++kaleido.appended > 400) { kaleido.appended = 0; canvas.draw(ctx => whole(ctx, sectors.value)); }
      else canvas.append(ctx => mirrored(ctx, sectors.value, stroke.ink, segment));
    } else if (event.phase === 'up' || event.phase === 'cancel') {
      kaleido.last = null;
      strokes.set(kaleido.strokes.length);
    }
  };
  const clear = () => { kaleido.strokes = []; kaleido.appended = 0; strokes.set(0); canvas.draw(ctx => backdrop(ctx, sectors.value)); };
  const more = () => sectors.set(sectors.value === 12 ? 4 : sectors.value + 2);
  return (
    <>
      <canvas data-testid="lab-kaleidoscope" canvas={canvas} aria-label="A kaleidoscope" onPointer={onPointer}
        className="h-80 rounded-xl bg-surface-sunken" />
      <view className="flex-row items-center gap-3">
        <Button testId="lab-kaleidoscope-clear" size="sm" onClick={clear}>{t(labels.clear)}</Button>
        <Button testId="lab-kaleidoscope-sectors" size="sm" onClick={more}>{t(labels.sectors)}</Button>
        <Readout testId="lab-kaleidoscope-state" state={`sectors=${sectors.value} strokes=${strokes.value}`}>
          {t(readouts.kaleidoscope(sectors.value, strokes.value))}
        </Readout>
      </view>
      <text data-testid="lab-canvas-limits" className="text-xs text-muted">{t(labels.canvasLimits)}</text>
    </>
  );
}

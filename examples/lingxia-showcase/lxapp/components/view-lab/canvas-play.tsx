// Two canvas toys: a scratch card erased by a finger, and a kaleidoscope that mirrors each stroke.
import { useCanvas, useLocal, useRef, type CanvasContext, type CanvasFrame, type CanvasSize, type PointerInputEvent } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Readout, useSay } from './demo';
import { labels, readouts } from './text';

const TAU = 2 * Math.PI;
type Point = [number, number];

// ---- Scratch card -------------------------------------------------------------------------------

const BRUSH = 16;
/** Which cells of a coarse grid the finger has erased, to say how much of the card shows. */
const GRID = { columns: 24, rows: 10 };
type Scratch = { cells: Set<number>; last: Point | null; trail: [Point, Point][] };

const cover = (ctx: CanvasContext, { width, height }: CanvasSize) => {
  const foil = ctx.createLinearGradient(0, 0, width, height);
  foil.addColorStop(0, '#8d949e'); foil.addColorStop(0.5, '#c3c8cf'); foil.addColorStop(1, '#7d848e');
  ctx.fillStyle = foil; ctx.fillRect(0, 0, width, height);
  ctx.fillStyle = '#eef0f3'; ctx.font = '600 15px sans-serif'; ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
  ctx.fillText('· · ·', width / 2, height / 2);
};

/** Erases a run of brush-sized circles from `from` to `to` (clearRect inside a circular clip), marking the cells it uncovers. */
const erase = (ctx: CanvasContext, { width, height }: CanvasSize, cells: Set<number>, [x0, y0]: Point, [x1, y1]: Point) => {
  const steps = Math.max(1, Math.ceil(Math.hypot(x1 - x0, y1 - y0) / (BRUSH / 2)));
  const [w, h] = [width / GRID.columns, height / GRID.rows];
  for (let i = 0; i <= steps; i++) {
    const x = x0 + (x1 - x0) * i / steps, y = y0 + (y1 - y0) * i / steps;
    ctx.save();
    ctx.beginPath(); ctx.arc(x, y, BRUSH, 0, TAU); ctx.clip();
    ctx.clearRect(x - BRUSH, y - BRUSH, 2 * BRUSH, 2 * BRUSH);
    ctx.restore();
    for (let row = Math.max(0, Math.floor((y - BRUSH) / h)); row < Math.min(GRID.rows, Math.ceil((y + BRUSH) / h)); row++)
      for (let column = Math.max(0, Math.floor((x - BRUSH) / w)); column < Math.min(GRID.columns, Math.ceil((x + BRUSH) / w)); column++)
        if (Math.hypot((column + 0.5) * w - x, (row + 0.5) * h - y) <= BRUSH) cells.add(row * GRID.columns + column);
  }
};

export function ScratchDemo() {
  const t = useSay();
  const pad = useCanvas();
  const scratch = useRef<Scratch>({ cells: new Set(), last: null, trail: [] });
  // Kept only when a stroke ends: the page does not render while the finger moves.
  const revealed = useLocal(0);
  // The foil with every erased run taken out; past 60% the rest goes at once, as a card would.
  const paint = (ctx: CanvasContext, size: CanvasSize) => {
    if (revealed.value >= 60) return;
    cover(ctx, size);
    for (const [from, to] of scratch.current.trail) erase(ctx, size, scratch.current.cells, from, to);
  };
  const stroke = (from: Point, to: Point) => {
    scratch.current.trail.push([from, to]);
    pad.append((ctx, size) => erase(ctx, size, scratch.current.cells, from, to));
  };
  const onPointer = (event: PointerInputEvent) => {
    const at: Point = [event.x, event.y];
    const { last } = scratch.current;
    if (event.phase === 'down') { scratch.current.last = at; stroke(at, at); }
    else if (event.phase === 'move' && last) { scratch.current.last = at; stroke(last, at); }
    else if (event.phase === 'up' || event.phase === 'cancel') {
      scratch.current.last = null;
      revealed.set(Math.round(scratch.current.cells.size / (GRID.columns * GRID.rows) * 100));
    }
  };
  const reset = () => { scratch.current = { cells: new Set(), last: null, trail: [] }; revealed.set(0); pad.draw(paint); };
  return (
    <>
      <view className="relative h-28 rounded-xl overflow-hidden bg-accent-soft items-center justify-center">
        <text data-testid="lab-scratch-prize" className="text-2xl font-bold text-accent">{t(labels.scratchPrize)}</text>
        <canvas data-testid="lab-scratch-card" ref={pad} paint={paint} aria-label={t(labels.scratchCard)} onPointer={onPointer} className="absolute inset-0" />
      </view>
      <view className="flex-row items-center gap-3">
        <Button variant="primary" data-testid="lab-scratch-reset" size="sm" onClick={reset} label={t(labels.reset)} />
        <Readout data-testid="lab-scratch-shown" state={`shown=${revealed.value}`}>{t(readouts.scratch(revealed.value))}</Readout>
      </view>
    </>
  );
}

// ---- Kaleidoscope -------------------------------------------------------------------------------

const INKS = ['chart-1', 'chart-2', 'chart-3', 'chart-4', 'chart-5', 'chart-6'] as const;
type Stroke = { ink: number; points: number[] };

/** One segment, drawn in each of `sectors` turns and mirrored in each: 2 × `sectors` copies. */
const mirrored = (ctx: CanvasContext, { width, height }: CanvasSize, sectors: number, ink: number, [x0, y0, x1, y1]: number[]) => {
  const cx = width / 2, cy = height / 2;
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

const strokesOf = (ctx: CanvasContext, size: CanvasSize, sectors: number, strokes: readonly Stroke[]) => {
  for (const { ink, points } of strokes)
    for (let i = 2; i < points.length; i += 2) mirrored(ctx, size, sectors, ink, points.slice(i - 2, i + 2));
};

const backdrop = (ctx: CanvasContext, { width, height }: CanvasSize, sectors: number) => {
  const cx = width / 2, cy = height / 2, r = Math.hypot(cx, cy);
  ctx.strokeStyle = 'line'; ctx.lineWidth = 1; ctx.setLineDash([2, 6]);
  for (let i = 0; i < sectors; i++) {
    const a = i * TAU / sectors;
    ctx.beginPath(); ctx.moveTo(cx, cy); ctx.lineTo(cx + r * Math.cos(a), cy + r * Math.sin(a)); ctx.stroke();
  }
  ctx.setLineDash([]);
};

/** Six pieces, each with its own pace: drift along the radius and across the half sector, spin and size. */
const PIECES = [0, 1, 2, 3, 4, 5].map(k => ({
  shape: k % 3, radial: 0.31 + k * 0.07, across: 0.43 + k * 0.05, spin: (k % 2 ? 1 : -1) * (0.6 + k * 0.15),
  phase: k * 1.7, size: 0.11 + (k % 3) * 0.03,
}));

/** The pieces at `seconds`, drawn in half a sector and mirrored into every sector. */
const pattern = (ctx: CanvasContext, { width, height }: CanvasSize, sectors: number, seconds: number) => {
  const cx = width / 2, cy = height / 2, r = Math.min(cx, cy), half = Math.PI / sectors;
  for (let i = 0; i < sectors; i++) {
    for (const flip of [1, -1]) {
      ctx.save();
      ctx.setTransform(1, 0, 0, 1, cx, cy);
      ctx.rotate(i * 2 * half);
      ctx.scale(1, flip);
      ctx.beginPath(); ctx.moveTo(0, 0); ctx.arc(0, 0, r, 0, half); ctx.closePath(); ctx.clip();
      ctx.globalAlpha = 0.75;
      PIECES.forEach((piece, k) => {
        const t = seconds + piece.phase;
        const along = r * (0.15 + 0.75 * (0.5 + 0.5 * Math.sin(t * piece.radial)));
        const angle = half * (0.5 + 0.5 * Math.sin(t * piece.across));
        const size = r * piece.size * (0.8 + 0.4 * Math.sin(t * 0.9));
        ctx.save();
        ctx.translate(along * Math.cos(angle), along * Math.sin(angle));
        ctx.rotate(t * piece.spin);
        ctx.fillStyle = INKS[k];
        ctx.beginPath();
        if (piece.shape === 0) ctx.arc(0, 0, size, 0, TAU);
        else if (piece.shape === 1) { ctx.moveTo(0, -size); ctx.lineTo(size * 0.9, size * 0.6); ctx.lineTo(-size * 0.9, size * 0.6); ctx.closePath(); }
        else ctx.roundRect(-size, -size * 0.6, 2 * size, 1.2 * size, size * 0.3);
        ctx.fill();
        ctx.restore();
      });
      ctx.restore();
    }
  }
};

// The moving pattern and the strokes are two canvases, one over the other: a frame records only the
// pattern, never every stroke drawn so far.
export function KaleidoscopeDemo() {
  const t = useSay();
  const ink = useCanvas();
  const sectors = useLocal(6);
  const strokes = useLocal(0);
  const playing = useLocal(false);
  const kaleido = useRef({ strokes: [] as Stroke[], last: null as Point | null, seconds: 0 });
  // Paused, the pattern stays where it stopped; before it first plays, the guides show.
  const still = (ctx: CanvasContext, size: CanvasSize) => kaleido.current.seconds
    ? pattern(ctx, size, sectors.value, kaleido.current.seconds) : backdrop(ctx, size, sectors.value);
  const paintFrame = (ctx: CanvasContext, frame: CanvasFrame) => {
    kaleido.current.seconds += frame.deltaMs / 1000;
    pattern(ctx, frame, sectors.value, kaleido.current.seconds);
  };
  const drawn = (ctx: CanvasContext, size: CanvasSize) => strokesOf(ctx, size, sectors.value, kaleido.current.strokes);
  const onPointer = (event: PointerInputEvent) => {
    const k = kaleido.current, at: Point = [event.x, event.y];
    if (event.phase === 'down') {
      k.last = at;
      k.strokes.push({ ink: k.strokes.length, points: [...at] });
    } else if (event.phase === 'move' && k.last) {
      const stroke = k.strokes[k.strokes.length - 1];
      const segment = [...k.last, ...at];
      k.last = at;
      stroke.points.push(...at);
      // Each move sends one segment's copies; native flattens a long chain.
      ink.append((ctx, size) => mirrored(ctx, size, sectors.value, stroke.ink, segment));
    } else if (event.phase === 'up' || event.phase === 'cancel') {
      k.last = null;
      strokes.set(k.strokes.length);
    }
  };
  const clear = () => { kaleido.current.strokes = []; strokes.set(0); ink.draw(drawn); };
  const more = () => sectors.set(sectors.value === 12 ? 4 : sectors.value + 2);
  return (
    <>
      <view className="relative size-80 self-center rounded-full overflow-hidden bg-surface-sunken">
        <canvas data-testid="lab-kaleidoscope-pattern" aria-label={t(labels.kaleidoPattern)}
          paint={still} paintFrame={playing.value ? paintFrame : undefined} className="absolute inset-0" />
        <canvas data-testid="lab-kaleidoscope" ref={ink} paint={drawn} aria-label={t(labels.kaleidoscope)} onPointer={onPointer}
          className="absolute inset-0" />
      </view>
      <view className="flex-row flex-wrap items-center gap-3">
        <Button variant="primary" data-testid="lab-kaleidoscope-play" size="sm" onClick={() => playing.set(!playing.value)} label={t(playing.value ? labels.pause : labels.play)} />
        <Button variant="primary" data-testid="lab-kaleidoscope-clear" size="sm" onClick={clear} label={t(labels.clear)} />
        <Button variant="primary" data-testid="lab-kaleidoscope-sectors" size="sm" onClick={more} label={t(labels.sectors)} />
        <Readout data-testid="lab-kaleidoscope-state" state={`sectors=${sectors.value} strokes=${strokes.value} playing=${playing.value}`}>
          {t(readouts.kaleidoscope(sectors.value, strokes.value))}
        </Readout>
      </view>
      <text data-testid="lab-canvas-limits" className="text-xs text-muted">{t(labels.canvasLimits)}</text>
    </>
  );
}

import type { CanvasContext, CanvasFrame, CanvasSize } from '@lingxia/webview';

// Typed against the View's context: the same functions draw in a GPU page's `<canvas>`.

/** A week of values as bars with their numbers, in theme roles. */
export function drawWeek(ctx: CanvasContext, { width, height }: CanvasSize, values: readonly number[]): void {
  const top = Math.max(...values);
  const step = width / values.length;
  const base = height - 20;
  const bars: number[] = [];
  values.forEach((value, i) => {
    const bar = ((base - 8) * value) / top;
    bars.push(i * step + 6, base - bar, step - 12, bar);
  });
  ctx.fillStyle = 'chart-1/70';
  ctx.rects(bars);
  ctx.strokeStyle = 'line';
  ctx.lines([0, base + 0.5, width, base + 0.5]);
  ctx.fillStyle = 'text-muted';
  ctx.font = '0.75em sans-serif';
  ctx.textAlign = 'center';
  values.forEach((value, i) => ctx.fillText(String(value), i * step + step / 2, height - 4));
}

/** Three dots circling the centre, one turn every four seconds. */
export function drawOrbit(ctx: CanvasContext, { width, height, timeMs }: CanvasFrame): void {
  const radius = Math.min(width, height) / 2 - 16;
  ctx.translate(width / 2, height / 2);
  ctx.strokeStyle = 'line';
  ctx.beginPath();
  ctx.arc(0, 0, radius, 0, Math.PI * 2);
  ctx.stroke();
  (['accent', 'chart-2', 'chart-3'] as const).forEach((color, i) => {
    const angle = (timeMs / 4000) * Math.PI * 2 + (i * Math.PI * 2) / 3;
    ctx.fillStyle = color;
    ctx.points([Math.cos(angle) * radius, Math.sin(angle) * radius], 8);
  });
}

/** One segment of ink between two points. */
export function drawStroke(ctx: CanvasContext, from: readonly [number, number], to: readonly [number, number]): void {
  ctx.strokeStyle = 'accent';
  ctx.lineWidth = 3;
  ctx.lineCap = 'round';
  ctx.beginPath();
  ctx.moveTo(from[0], from[1]);
  ctx.lineTo(to[0], to[1]);
  ctx.stroke();
}

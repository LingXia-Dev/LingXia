// A draw function written for the View, typed only against `@lingxia/view`.
import type { CanvasContext, CanvasFrame, CanvasSize } from '@lingxia/view';

export function drawWeek(ctx: CanvasContext, { width, height }: CanvasSize, values: readonly number[]): void {
  const top = Math.max(...values);
  const step = width / values.length;
  ctx.strokeStyle = 'line';
  ctx.lines([0, height - 20, width, height - 20]);
  const bars: number[] = [];
  values.forEach((value, i) => bars.push(i * step + 4, height - 20 - (height - 24) * value / top, step - 8, (height - 24) * value / top));
  ctx.fillStyle = 'chart-1/60';
  ctx.rects(bars);
  ctx.fillStyle = 'accent';
  ctx.points(values.flatMap((value, i) => [i * step + step / 2, height - 20 - (height - 24) * value / top]), 3);
  ctx.save();
  ctx.translate(step / 2, 0);
  ctx.fillStyle = 'text-muted';
  ctx.font = '0.75em sans-serif';
  ctx.textAlign = 'center';
  values.forEach((value, i) => ctx.fillText(String(value), i * step, height - 4));
  ctx.restore();
  ctx.drawImage('icons/flag.png', width - 20, 4, 16, 16);
  // Untouched by the function: the default colour.
  ctx.fillRect(0, 0, 4, 4);
}

export function spin(ctx: CanvasContext, { width, height, timeMs }: CanvasFrame): void {
  ctx.translate(width / 2, height / 2);
  ctx.rotate(timeMs / 1000);
  ctx.fillStyle = 'light-dark(#111, #eee)';
  ctx.fillRect(-10, -10, 20, 20);
}

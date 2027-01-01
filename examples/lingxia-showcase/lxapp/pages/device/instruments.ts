import type { CanvasContext, CanvasSize, Color, MotionSample } from '@lingxia/view';

const turn = 2 * Math.PI;
const degree = Math.PI / 180;
const mint = '#6ff5cd';
const coral = '#ff806a';
const white = '#edf6ff';
const grid = '#36516a';

type Tilt = MotionSample['tilt'];
type Point = { x: number; y: number };

export function relativeTilt(tilt: Tilt, zero: Tilt | null): Tilt {
  return { pitchDeg: tilt.pitchDeg - (zero?.pitchDeg ?? 0), rollDeg: tilt.rollDeg - (zero?.rollDeg ?? 0) };
}

// A positive pitch raises the top edge, a positive roll lowers the right one. Canvas Y grows down.
export function downhill({ pitchDeg, rollDeg }: Tilt): Point {
  const range = Math.max(20, Math.hypot(pitchDeg, rollDeg));
  return { x: rollDeg / range, y: pitchDeg / range };
}

function circle(ctx: CanvasContext, radius: number, color: Color, width = 0) {
  ctx.beginPath();
  ctx.arc(0, 0, radius, 0, turn);
  if (width) {
    ctx.strokeStyle = color;
    ctx.lineWidth = width;
    ctx.stroke();
  } else {
    ctx.fillStyle = color;
    ctx.fill();
  }
}

function dial(ctx: CanvasContext, { width, height }: CanvasSize) {
  ctx.translate(width / 2, height / 2);
  const scale = Math.min(width, height) / 300;
  ctx.scale(scale, scale);
  circle(ctx, 134, '#14293e');
  circle(ctx, 134, grid, 1);
  circle(ctx, 107, '#0e2032');
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
}

function ticks(ctx: CanvasContext, offset: number) {
  ctx.save();
  ctx.rotate(offset);
  for (let i = 0; i < 72; i++) {
    const major = i % 6 === 0;
    ctx.fillStyle = major ? white : '#64809a';
    ctx.fillRect(-0.8, -128, 1.6, major ? 13 : 6);
    ctx.rotate(turn / 72);
  }
  ctx.restore();
}

export function drawLevel(ctx: CanvasContext, size: CanvasSize, tilt: Tilt | null) {
  dial(ctx, size);
  ticks(ctx, 0);
  circle(ctx, 95, grid, 1);
  circle(ctx, 47.5, grid, 1);
  ctx.fillStyle = grid;
  ctx.fillRect(-107, -0.5, 214, 1);
  ctx.fillRect(-0.5, -107, 1, 214);
  if (!tilt) return;
  const { x, y } = downhill(tilt);
  const level = Math.hypot(x, y) <= 0.05;
  const color = level ? mint : '#ffd186';
  // An air bubble rises to the high edge, opposite the direction of gravity.
  ctx.save();
  ctx.translate(-95 * x, -95 * y);
  circle(ctx, 12, color);
  circle(ctx, 9, level ? '#16b397' : '#ec9133');
  ctx.translate(-3, -4);
  circle(ctx, 3, white);
  ctx.restore();
  circle(ctx, 17, color, 2);
  if (level) circle(ctx, 107, mint, 2);
}

export function drawCompass(ctx: CanvasContext, size: CanvasSize, heading: number | undefined) {
  dial(ctx, size);
  const angle = -(heading ?? 0) * degree;
  ticks(ctx, angle);
  ctx.fillStyle = mint;
  ctx.beginPath();
  ctx.moveTo(0, -129);
  ctx.lineTo(-6, -142);
  ctx.lineTo(6, -142);
  ctx.fill();
  if (heading === undefined) return;
  ctx.font = 'bold 17px sans-serif';
  for (const [i, label] of ['N', 'E', 'S', 'W'].entries()) {
    const a = angle + i * turn / 4;
    ctx.fillStyle = i === 0 ? coral : white;
    ctx.fillText(label, 94 * Math.sin(a), -94 * Math.cos(a));
  }
  ctx.save();
  ctx.rotate(angle);
  for (const color of [coral, '#7592ad'] as const) {
    ctx.fillStyle = color;
    ctx.beginPath();
    ctx.moveTo(0, -78);
    ctx.lineTo(12, 0);
    ctx.lineTo(-12, 0);
    ctx.fill();
    ctx.rotate(Math.PI);
  }
  ctx.restore();
  circle(ctx, 34, '#14293e');
  circle(ctx, 34, grid, 1);
  ctx.fillStyle = white;
  ctx.font = 'bold 22px sans-serif';
  ctx.fillText(Math.round(heading) % 360 + '°', 0, 1);
}

export class LightTrail {
  origin: Tilt | null = null;
  points: (Point & { time: number })[] = [];

  update(sample: MotionSample | null) {
    const last = this.points[this.points.length - 1];
    if (!sample || !last || sample.timeStamp < last.time || sample.timeStamp - last.time > 250) {
      this.origin = sample && sample.tilt;
      this.points.length = 0;
    } else if (sample.timeStamp === last.time) return;
    if (!sample) return;
    this.points.push({ ...downhill(relativeTilt(sample.tilt, this.origin)), time: sample.timeStamp });
    while (this.points.length > 120 || sample.timeStamp - this.points[0].time > 1800) this.points.shift();
  }

  draw(ctx: CanvasContext, size: CanvasSize) {
    dial(ctx, size);
    for (const radius of [32, 64, 96, 128]) circle(ctx, radius, grid, 1);
    circle(ctx, 3, white);
    const head = this.points[this.points.length - 1];
    if (!head) return;
    ctx.lineCap = 'round';
    for (let i = 1; i < this.points.length; i++) {
      const a = this.points[i - 1], b = this.points[i];
      const fade = 1 - (head.time - b.time) / 1800;
      ctx.globalAlpha = fade;
      ctx.strokeStyle = fade < 0.5 ? '#729aff' : mint;
      ctx.lineWidth = 1 + 5 * fade;
      ctx.beginPath();
      ctx.moveTo(a.x * 120, a.y * 120);
      ctx.lineTo(b.x * 120, b.y * 120);
      ctx.stroke();
    }
    ctx.translate(head.x * 120, head.y * 120);
    ctx.globalAlpha = 0.2;
    circle(ctx, 14, mint);
    ctx.globalAlpha = 1;
    circle(ctx, 7, mint);
    circle(ctx, 4, white);
  }
}

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { drawWeek, spin } from './shared-draw.ts';
import { record } from '../../lingxia-view/src/runtime/canvas.js';
import { wrapContext } from '../dist/canvas/context.js';
import { rewriteColor } from '../dist/canvas/colors.js';

const week = [12, 19, 8, 15, 22, 17, 25];

// The browser's 2D context, reduced to a call log.
class Recorder {
  calls: unknown[][] = [];
  [key: string]: unknown;
  constructor() {
    return new Proxy(this, {
      get: (target, key) => {
        if (key in target) return target[key as string];
        return (...args: unknown[]) => { target.calls.push([key, ...args]); };
      },
      set: (target, key, value) => { target.calls.push([`=${String(key)}`, value]); return true; },
    });
  }
}
class FakePath {
  ops: unknown[][] = [];
  moveTo(...a: number[]) { this.ops.push(['moveTo', ...a]); }
  lineTo(...a: number[]) { this.ops.push(['lineTo', ...a]); }
  arc(...a: number[]) { this.ops.push(['arc', ...a]); }
  rect(...a: number[]) { this.ops.push(['rect', ...a]); }
}
(globalThis as Record<string, unknown>).Path2D = FakePath;

function webCanvas(loaded: boolean) {
  const raw = new Recorder();
  const image = { src: 'icons/flag.png' };
  const asked: string[] = [];
  const { ctx, begin } = wrapContext(raw as unknown as CanvasRenderingContext2D, {
    color: (value: string) => {
      asked.push(value);
      const { css, live } = rewriteColor(value);
      return live ? `resolved(${css})` : css;
    },
    image: (src: string) => (loaded && src === image.src ? (image as unknown as CanvasImageSource) : undefined),
    scale: () => 2,
    reset: () => {},
  });
  return { raw, ctx, begin, image, asked };
}

test('a View draw function runs unchanged in the View recorder and on a WebView canvas', () => {
  const view = record(drawWeek, { width: 280, height: 120 }, week);
  assert.ok(view.ops.length > 0);
  assert.deepEqual([...view.styles].sort(), ['accent', 'chart-1/60', 'line', 'text-muted']);

  const { raw, ctx, begin, image } = webCanvas(true);
  begin();
  drawWeek(ctx, { width: 280, height: 120 }, week);
  const calls = (raw as unknown as Recorder).calls;
  const named = (name: string) => calls.filter((call) => call[0] === name);
  assert.deepEqual(named('=strokeStyle').map((c) => c[1]), ['resolved(currentColor)', 'resolved(var(--lx-line))']);
  assert.deepEqual(named('=fillStyle').map((c) => c[1]), [
    'resolved(currentColor)',
    'resolved(color-mix(in srgb, var(--lx-chart-1) 60%, transparent))',
    'resolved(var(--lx-accent))',
    'resolved(var(--lx-text-muted))',
  ]);
  const [rects] = named('fill').map((c) => c[1] as FakePath);
  assert.equal(rects.ops.length, week.length);
  const dots = named('fill')[1][1] as FakePath;
  assert.deepEqual(dots.ops.slice(0, 2), [['moveTo', 23, 120 - 20 - 96 * 12 / 25], ['arc', 20, 120 - 20 - 96 * 12 / 25, 3, 0, Math.PI * 2]]);
  assert.deepEqual((named('stroke')[0][1] as FakePath).ops, [['moveTo', 0, 100], ['lineTo', 280, 100]]);
  assert.equal(named('fillText').length, week.length);
  assert.deepEqual(named('drawImage'), [['drawImage', image, 260, 4, 16, 16]]);
  assert.deepEqual(named('fillRect').at(-1), ['fillRect', 0, 0, 4, 4]);
  assert.equal('canvas' in ctx, false, 'size lives in the argument, never on the context');
});

test('an image still loading draws nothing; its load repaints', () => {
  const { raw, ctx, begin } = webCanvas(false);
  begin();
  drawWeek(ctx, { width: 280, height: 120 }, week);
  assert.equal((raw as unknown as Recorder).calls.filter((c) => c[0] === 'drawImage').length, 0);
});

test('an paintFrame function runs on both, and transforms stay in points on the web', () => {
  const frame = { width: 100, height: 100, time: 500, delta: 16 };
  assert.ok(record(spin, frame).ops.length > 0);
  const { raw, ctx, begin } = webCanvas(true);
  begin();
  spin(ctx, frame);
  ctx.setTransform(1, 0, 0, 1, 5, 6);
  ctx.resetTransform();
  const calls = (raw as unknown as Recorder).calls;
  assert.deepEqual(calls.filter((c) => c[0] === 'setTransform'), [['setTransform', 2, 0, 0, 2, 10, 12], ['setTransform', 2, 0, 0, 2, 0, 0]]);
  assert.ok(calls.some((c) => c[0] === '=fillStyle' && c[1] === 'resolved(light-dark(#111, #eee))'));
});

test('colours: roles, alphas, app and system colours become the host variables; fixed ones pass through', () => {
  assert.deepEqual(rewriteColor('#0a7cff'), { css: '#0a7cff', live: false });
  assert.deepEqual(rewriteColor('rgb(1 2 3 / 50%)'), { css: 'rgb(1 2 3 / 50%)', live: false });
  assert.deepEqual(rewriteColor('tomato'), { css: 'tomato', live: false });
  assert.deepEqual(rewriteColor('text-faint'), { css: 'var(--lx-text-faint)', live: true });
  assert.deepEqual(rewriteColor('app.brand/40'), { css: 'color-mix(in srgb, var(--lx-app-brand) 40%, transparent)', live: true });
  assert.deepEqual(rewriteColor('CanvasText'), { css: 'var(--lx-text)', live: true });
  assert.deepEqual(
    rewriteColor('color-mix(in oklab, accent 30%, light-dark(white, black))'),
    { css: 'color-mix(in oklab, var(--lx-accent) 30%, light-dark(white, black))', live: true },
  );
  assert.equal(rewriteColor('currentColor').live, true);
});

test('a refused gradient stop throws the browser error; a resolved one passes the resolved colour', () => {
  const stops: unknown[] = [];
  const { ctx } = wrapContext(
    { createLinearGradient: () => ({ addColorStop: (o: number, c: string) => stops.push([o, c]) }) } as unknown as CanvasRenderingContext2D,
    { color: (v: string) => (v === 'accent' ? '#123456' : undefined), image: () => undefined, scale: () => 1, reset: () => {} },
  );
  const gradient = ctx.createLinearGradient(0, 0, 1, 1);
  gradient.addColorStop(0, 'accent');
  gradient.addColorStop(1, 'nope' as 'accent');
  assert.deepEqual(stops, [[0, '#123456'], [1, 'nope']]);
});

// MIT License, Copyright (c) 2019 Preet Shihn; the notice is in NOTICE.md.
import { hachureLines } from './hachure.ts';
import { lineOps } from './strokes.ts';
import type { Line, Op, Pen, Point } from './types.ts';

const ANGLE = -41;

function hachure(polygons: [number, number][][], pen: Pen, gap: number, angle = ANGLE): Line[] {
  const step = pen.roughness >= 1 && pen.random() > 0.7 ? gap : 1;
  return hachureLines(polygons, gap, angle + 90, step || 1);
}

const strokes = (lines: readonly Line[], pen: Pen): Op[] => lines.flatMap(([from, to]) => lineOps(...from, ...to, pen, false));

/** The strokes that fill `polygons` with the pen's pattern. */
export function patternOps(polygons: readonly (readonly Point[])[], pen: Pen): Op[] {
  // The scan turns the points in place and back; the second pass of a cross-hatch must start from that
  // rounding, or a line whose length sits on a threshold is drawn differently than elsewhere.
  const turned = polygons.map(points => points.map(([x, y]): [number, number] => [x, y]));
  const gap = Math.max(pen.gap ?? 4, 0.1);
  if (pen.fill === 'zigzag') {
    const angle = (Math.PI / 180) * ANGLE;
    const dx = gap * 0.5 * Math.cos(angle);
    const dy = gap * 0.5 * Math.sin(angle);
    const lines = hachure(turned, pen, gap).filter(([a, b]) => a[0] !== b[0] || a[1] !== b[1]);
    return strokes(
      lines.flatMap(([a, b]): Line[] => [
        [[a[0] - dx, a[1] + dy], [...b]],
        [[a[0] + dx, a[1] - dy], [...b]],
      ]),
      pen,
    );
  }
  const ops = strokes(hachure(turned, pen, gap), pen);
  return pen.fill === 'cross-hatch' ? [...ops, ...strokes(hachure(turned, pen, gap, ANGLE + 90), pen)] : ops;
}

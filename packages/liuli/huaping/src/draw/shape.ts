// MIT License; the notice is in NOTICE.md.
import { distance, isElbow, sliceOf } from '../geometry/box.ts';
import { cornerRadius, isTransparent } from '../geometry/outline.ts';
import { type Op, type OpSet, type RoughFill, type RoughOptions, type Segment, roughCurve, roughLine, roughOval, roughPath, roughPolygon, roughPolyline, roughWedge, simplify } from '../rough/index.ts';
import type { ArrowElement, Arrowhead, DrawingElement, LineElement, Point } from '../schema/types.ts';
import { ELBOW_RADIUS, headPlace } from './arrowhead.ts';
import { evenOutline, outlinePath, variableOutline } from './freehand.ts';
import { notePath } from './note.ts';

/** Which of the element's colors a piece takes; colors are looked up when it is painted. */
export type Ink = 'stroke' | 'fill' | 'paper' | 'shadow' | 'edge';

/** One path of an element, from its `x`, `y`. */
export interface Piece {
  /** Path data, or the steps it would be written from: a canvas takes those as they are, many times faster than it reads text. */
  readonly path: string | readonly Op[];
  readonly ink: Ink;
  /** The line's width; absent fills the path. */
  readonly width?: number;
  readonly dash?: readonly number[];
  readonly isEvenOdd?: boolean;
}

const dashFor = (element: DrawingElement, width = element.strokeWidth): readonly number[] | undefined =>
  element.strokeStyle === 'dashed' ? [8, 8 + width] : element.strokeStyle === 'dotted' ? [1.5, 6 + width] : undefined;

/** A small shape is drawn more carefully, or the wobble would be all there is to see. */
function steadiness(element: DrawingElement): number {
  const [most, least] = [Math.max(element.width, element.height), Math.min(element.width, element.height)];
  const canRound = element.type === 'rectangle' || element.type === 'line' || element.type === 'diamond' || element.type === 'embeddable' || element.type === 'iframe';
  const isLarge = (least >= 20 && most >= 50) || (least >= 15 && element.roundness !== null && canRound) || ((element.type === 'line' || element.type === 'arrow') && most >= 50);
  return isLarge ? element.roughness : Math.min(element.roughness / (most < 10 ? 3 : 2), 2.5);
}

function optionsFor(element: DrawingElement, isFilled: boolean, isContinuous = false): RoughOptions {
  return {
    seed: element.seed,
    roughness: steadiness(element),
    gap: element.strokeWidth * 4,
    singleStroke: element.strokeStyle !== 'solid',
    keepCorners: isContinuous || element.roughness < 2,
    ...(isFilled && !isTransparent(element.backgroundColor) ? { fill: element.fillStyle as RoughFill } : {}),
  };
}

function pieces(element: DrawingElement, sets: readonly OpSet[], isEvenOdd: boolean, ink: Ink = 'stroke'): Piece[] {
  return sets.map(({ type, ops }): Piece => {
    if (type === 'area') return { path: ops, ink: 'fill', ...(isEvenOdd ? { isEvenOdd } : {}) };
    if (type === 'pattern') return { path: ops, ink: 'fill', width: element.strokeWidth / 2 };
    const dash = dashFor(element);
    // Dashes get one pass, so a little more width makes up for the second.
    return { path: ops, ink, width: element.strokeWidth + (dash ? 0.5 : 0), ...(dash ? { dash } : {}) };
  });
}

function roundedBox(width: number, height: number, r: number): Segment[] {
  return [
    ['M', r, 0], ['L', width - r, 0], ['Q', width, 0, width, r], ['L', width, height - r], ['Q', width, height, width - r, height],
    ['L', r, height], ['Q', 0, height, 0, height - r], ['L', 0, r], ['Q', 0, 0, r, 0],
  ];
}

function diamondPath(width: number, height: number, roundness: DrawingElement['roundness']): { tips: Point[]; path: Segment[] | null } {
  const [middle, side] = [Math.floor(width / 2) + 1, Math.floor(height / 2) + 1];
  const tips: Point[] = [[middle, 0], [width, side], [middle, height], [0, side]];
  if (!roundness) return { tips, path: null };
  const [rx, ry] = [cornerRadius(Math.abs(middle), roundness), cornerRadius(Math.abs(side), roundness)];
  const path: Segment[] = [
    ['M', middle + rx, ry], ['L', width - rx, side - ry], ['C', width, side, width, side, width - rx, side + ry],
    ['L', middle + rx, height - ry], ['C', middle, height, middle, height, middle - rx, height - ry],
    ['L', rx, side + ry], ['C', 0, side, 0, side, rx, side - ry],
    ['L', middle - rx, ry], ['C', middle, 0, middle, 0, middle + rx, ry],
  ];
  return { tips, path };
}

/** Right angles with their corners rounded; a jog too short to see is drawn straight. */
function elbowPath(run: readonly Point[]): Segment[] {
  const isJog = (i: number) => {
    if (i < 2 || i > run.length - 2) return false;
    const [a, b, c, d] = run.slice(i - 2, i + 2);
    return distance(b, c) < 1 && distance(a, b) >= 1 && distance(c, d) >= 1 && (b[0] - a[0]) * (d[0] - c[0]) + (b[1] - a[1]) * (d[1] - c[1]) > 0;
  };
  const points = run.filter((_, i) => !isJog(i) && !isJog(i + 1));
  const path: Segment[] = [['M', ...points[0]]];
  const isAcross = (from: Point, to: Point) => {
    const [x, y] = [to[0] - from[0], to[1] - from[1]];
    return x > Math.abs(y) || x <= -Math.abs(y);
  };
  for (let i = 1; i < points.length - 1; i++) {
    const [before, point, after] = [points[i - 1], points[i], points[i + 1]];
    const corner = Math.min(ELBOW_RADIUS, distance(point, after) / 2, distance(point, before) / 2);
    const off = (other: Point): Point => (isAcross(point, other) ? [point[0] + (other[0] < point[0] ? -corner : corner), point[1]] : [point[0], point[1] + (other[1] < point[1] ? -corner : corner)]);
    path.push(['L', ...off(before)], ['Q', ...point, ...off(after)]);
  }
  return [...path, ['L', ...points[points.length - 1]]];
}

function headPieces(element: ArrowElement | LineElement, run: OpSet['ops'], end: 'start' | 'end', head: Arrowhead): Piece[] {
  const options = optionsFor(element, false);
  const { strokeWidth } = element;
  // A dotted line's head is dotted closer, to stay a head; any other is solid.
  const dash = element.strokeStyle === 'dotted' ? [1.5, 6 + strokeWidth - 2] : undefined;
  const width = strokeWidth + (element.strokeStyle === 'solid' ? 0 : 0.5);
  const line = (a: Point, b: Point): Piece => ({ path: roughLine(...a, ...b, { ...options, roughness: Math.min(1, options.roughness) })[0].ops, ink: 'stroke', width, ...(dash ? { dash } : {}) });
  // Filled along its own outline: apart they would show daylight on something this small.
  const closed = (sets: readonly OpSet[], ink: Ink, isEvenOdd: boolean): Piece[] => {
    const { ops } = sets[0];
    const area = ops.map((op, i) => (i > 0 && op.op === 'move' ? { ...op, op: 'line' as const } : op));
    return [{ path: area, ink, ...(isEvenOdd ? { isEvenOdd } : {}) }, { path: ops, ink: 'stroke', width }];
  };
  const place = (as: Arrowhead, offset = 0) => headPlace(element, run, end, as, offset);
  const toTip = (as: Arrowhead): Piece[] => {
    const at = place(as);
    return at ? [line(at.sides[0], at.tip), line(at.sides[1], at.tip)] : [];
  };
  const bar = (offset = 0): Piece[] => {
    const at = place('cardinality_one', offset);
    return at ? [line(...at.sides)] : [];
  };
  const circle = (as: Arrowhead, ink: Ink, offset = 0, scale = 1): Piece[] => {
    const at = place(as, offset);
    if (!at) return [];
    const diameter = at.diameter * scale;
    return closed(roughOval(...at.tip, diameter, diameter, { ...options, roughness: Math.min(0.5, options.roughness), singleStroke: true }, 0.95), ink, false);
  };
  const polygon = (ink: Ink, points: (at: NonNullable<ReturnType<typeof place>>) => Point[]): Piece[] => {
    const at = place(head);
    return at ? closed(roughPolygon(points(at), { ...options, roughness: Math.min(1, options.roughness), singleStroke: true, keepCorners: true }), ink, true) : [];
  };
  switch (head) {
    case 'circle': return circle(head, 'stroke');
    case 'circle_outline': return circle(head, 'paper');
    case 'triangle': return polygon('stroke', at => [at.tip, ...at.sides]);
    case 'triangle_outline': return polygon('paper', at => [at.tip, ...at.sides]);
    case 'diamond': return polygon('stroke', at => [at.tip, at.sides[0], at.tail, at.sides[1]]);
    case 'diamond_outline': return polygon('paper', at => [at.tip, at.sides[0], at.tail, at.sides[1]]);
    case 'cardinality_one': return bar();
    case 'cardinality_many': return toTip(head);
    case 'cardinality_one_or_many': return [...toTip('cardinality_many'), ...bar(-0.25)];
    case 'cardinality_exactly_one': return [...bar(-0.5), ...bar()];
    case 'cardinality_zero_or_one': return [...circle('circle_outline', 'paper', 1.5, 0.8), ...bar(-0.5)];
    case 'cardinality_zero_or_many': return [...toTip('cardinality_many'), ...circle('circle_outline', 'paper', 1.5, 0.8)];
    default: return toTip(head);
  }
}

const isLoop = (points: readonly Point[]) => points.length >= 3 && distance(points[0], points[points.length - 1]) <= 8;

function linePieces(element: ArrowElement | LineElement): Piece[] {
  const points = element.points as Point[];
  const options = optionsFor(element, element.type === 'line' && isLoop(points));
  let sets: OpSet[];
  if (isElbow(element)) {
    if (!points.every(([x, y]) => Math.abs(x) <= 1e6 && Math.abs(y) <= 1e6)) return [];
    sets = roughPath(elbowPath(points), optionsFor(element, false, true));
  } else if (element.roundness) sets = roughCurve(points, options);
  else sets = options.fill ? roughPolygon(points, options) : roughPolyline(points, options);
  const run = sets[0].ops;
  const drawn = pieces(element, sets, true);
  if (element.type !== 'arrow' || !run.length) return drawn;
  if (element.startArrowhead) drawn.push(...headPieces(element, run, 'start', element.startArrowhead));
  if (element.endArrowhead) drawn.push(...headPieces(element, run, 'end', element.endArrowhead));
  return drawn;
}

/** The paths an element is drawn with; none for text, pictures and frames. */
export function drawElement(element: DrawingElement): Piece[] {
  const { width, height } = element;
  switch (element.type) {
    case 'rectangle':
    case 'embeddable':
    case 'iframe': {
      if (!element.roundness) return pieces(element, roughPolygon([[0, 0], [width, 0], [width, height], [0, height]], optionsFor(element, true)), false);
      return pieces(element, roughPath(roundedBox(width, height, cornerRadius(Math.min(width, height), element.roundness)), optionsFor(element, true, true)), true);
    }
    case 'diamond': {
      const { tips, path } = diamondPath(width, height, element.roundness);
      return pieces(element, path ? roughPath(path, optionsFor(element, true, true)) : roughPolygon(tips, optionsFor(element, true)), true);
    }
    case 'ellipse': {
      const options = optionsFor(element, true);
      const slice = sliceOf(element);
      const sets = slice ? roughWedge(width / 2, height / 2, width, height, slice.start, slice.sweep, options) : roughOval(width / 2, height / 2, width, height, options);
      return pieces(element, sets, false);
    }
    case 'stickynote': {
      const paper = notePath(element, false);
      return [{ path: notePath(element, true), ink: 'shadow' }, { path: paper, ink: 'fill' }, { path: paper, ink: 'edge', width: 0.5 }];
    }
    case 'line':
    case 'arrow':
      return linePieces(element);
    case 'freedraw': {
      const points = element.points as Point[];
      const { variability = 'variable', streamline = 0.5 } = element.strokeOptions ?? {};
      const outline =
        variability === 'constant'
          ? evenOutline(points, element.strokeWidth * 1.4, streamline)
          : variableOutline(points, element.simulatePressure ? null : element.pressures, element.strokeWidth * 4.25, streamline);
      const stroke: Piece = { path: outlinePath(outline), ink: 'stroke' };
      if (!isLoop(points) || isTransparent(element.backgroundColor)) return [stroke];
      return [...pieces(element, roughCurve(simplify(points, 0.75), { ...optionsFor(element, true), outline: false }), true), stroke];
    }
    default:
      return [];
  }
}

const DRAWN = ['type', 'width', 'height', 'points', 'pressures', 'simulatePressure', 'seed', 'roughness', 'strokeWidth', 'strokeStyle', 'fillStyle', 'roundness', 'startArrowhead', 'endArrowhead', 'elbowed', 'arc', 'strokeOptions'] as const;

/** Keeps each element's paths while only its place or colors change. */
export class ShapeCache {
  private readonly kept = new Map<string, { readonly element: DrawingElement; readonly pieces: readonly Piece[] }>();

  get size(): number {
    return this.kept.size;
  }

  piecesOf(element: DrawingElement): readonly Piece[] {
    const kept = this.kept.get(element.id);
    if (kept && (kept.element === element || this.isDrawnAlike(kept.element, element))) return kept.pieces;
    const drawn = drawElement(element);
    this.kept.set(element.id, { element, pieces: drawn });
    return drawn;
  }

  /** Lets go of elements that are no longer there. */
  prune(ids: ReadonlySet<string>): void {
    for (const id of this.kept.keys()) if (!ids.has(id)) this.kept.delete(id);
  }

  private isDrawnAlike(a: DrawingElement, b: DrawingElement): boolean {
    const [x, y] = [a, b] as unknown as Record<string, unknown>[];
    return DRAWN.every(key => x[key] === y[key]) && isTransparent(a.backgroundColor) === isTransparent(b.backgroundColor);
  }
}

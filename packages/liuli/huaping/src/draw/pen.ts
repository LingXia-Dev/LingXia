import { Path2D } from '@lingxia/view';
import type { FreedrawElement, Point } from '../schema/types';
import { type StrokeTrail, variableOutline } from './freehand';

const rounded = (v: number) => Math.round(v * 100) / 100;
const middle = ([x, y]: Point, [u, v]: Point): Point => [rounded(x + (u - x) * 0.5), rounded(y + (v - y) * 0.5)];

// Saving several curves together keeps the closing edges short in the canvas stream.
const SECTION = 16;

/** Edges go out along the left and back along the right. The closing edges between sections cancel in one fill. */
export class PenPath {
  private last?: FreedrawElement;
  private trail: StrokeTrail = {};
  private settled = new Path2D();
  private left = 0;
  private right = 0;

  pathOf(stroke: FreedrawElement): Path2D {
    const { points, pressures, simulatePressure, strokeWidth, strokeOptions } = stroke;
    const { last } = this;
    if (last && (last.points[last.points.length - 1] !== points[last.points.length - 1] || last.strokeWidth !== strokeWidth || last.strokeOptions?.streamline !== strokeOptions?.streamline)) {
      this.trail = {};
      this.settled = new Path2D();
      this.left = this.right = 0;
    }
    this.last = stroke;
    const outline = variableOutline(points, simulatePressure ? null : pressures, strokeWidth * 4.25, strokeOptions?.streamline ?? 0.5, this.trail);
    const count = outline.length;
    const start = (path: Path2D) => {
      if (this.left) path.moveTo(...middle(outline[this.left - 1], outline[this.left]));
      else path.moveTo(rounded(outline[0][0]), rounded(outline[0][1]));
    };
    const curves = (path: Path2D, from: number, to: number) => {
      for (let i = from; i < to; i++) {
        const point = outline[i];
        path.quadraticCurveTo(rounded(point[0]), rounded(point[1]), ...middle(point, outline[(i + 1) % count]));
      }
    };
    const { sides, cap = 0 } = this.trail;
    const left = (sides?.left.length ?? 0) - 1;
    const right = (sides?.right.length ?? 0) - 1 + cap;
    if (left >= this.left + SECTION && right >= this.right + SECTION) {
      start(this.settled);
      curves(this.settled, this.left, left);
      this.settled.lineTo(...middle(outline[count - right - 1], outline[count - right]));
      curves(this.settled, count - right, count - this.right);
      this.settled.closePath();
      this.left = left;
      this.right = right;
    }
    // The copy constructor spreads the path's numbers as arguments. Sharp bends can exceed the stack.
    const large = this.left + this.right > 10_000;
    const path = large ? new Path2D() : new Path2D(this.settled);
    if (large) path.addPath(this.settled);
    start(path);
    curves(path, this.left, count - this.right);
    path.closePath();
    return path;
  }
}

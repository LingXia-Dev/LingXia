import { type CanvasContext, type Local, useRef } from '@lingxia/view';
import { type Trail, widthAt } from '../draw/laser';
import { huapingText } from '../i18n/text';
import { type Camera, onScreen } from '../internal/camera';
import type { Point } from '../schema/types';
import { huapingEditorRecipe as r } from './HuapingEditor.recipe';

export interface LaserProps {
  readonly trails: { readonly current: readonly Trail[] };
  /** Whether any of them may still show: only then is there anything to redraw. */
  readonly isLit: Local<boolean>;
  /** Whether the pointer is still down: where it is stays lit. */
  readonly isPointing: () => boolean;
  readonly camera: Local<Camera | null>;
  readonly rest: Camera;
}

const between = ([ax, ay]: Point, [bx, by]: Point): Point => [(ax + bx) / 2, (ay + by) / 2];

function paintTrail(ctx: CanvasContext, trail: Trail, now: number, camera: Camera, isHeld: boolean) {
  const points = trail.map(({ at }) => onScreen(camera, at));
  const last = points.length - 1;
  points.forEach((point, i) => {
    const width = isHeld && i === last ? widthAt({ ...trail[i], time: now }, now) : widthAt(trail[i], now);
    if (!width) return;
    ctx.beginPath();
    if (!last) {
      ctx.arc(point[0], point[1], width / 2, 0, Math.PI * 2);
      ctx.fill();
      return;
    }
    // From middle to middle around each place, so that the trail has no corners.
    ctx.moveTo(...(i ? between(points[i - 1], point) : point));
    if (i < last) ctx.quadraticCurveTo(...point, ...between(point, points[i + 1]));
    else ctx.lineTo(...point);
    ctx.lineWidth = width;
    ctx.stroke();
  });
}

/** What the laser points at, on its place in the drawing until it has faded. */
export function Laser({ trails, isLit, isPointing, camera, rest }: LaserProps) {
  // The hand and the canvas count from different moments: a new place tells how far apart these are.
  const ahead = useRef(-Infinity);
  if (!isLit.value) {
    ahead.current = -Infinity;
    return null;
  }
  return (
    <canvas
      aria-label={huapingText('@huaping.canvas')}
      className={r.overlay.base}
      paintFrame={(ctx, { timeMs }) => {
        for (const trail of trails.current) ahead.current = Math.max(ahead.current, trail[trail.length - 1].time - timeMs);
        ctx.fillStyle = 'danger';
        ctx.strokeStyle = 'danger';
        ctx.lineCap = 'round';
        trails.current.forEach((trail, i, { length }) => paintTrail(ctx, trail, timeMs + ahead.current, camera.value ?? rest, i === length - 1 && isPointing()));
      }}
    />
  );
}

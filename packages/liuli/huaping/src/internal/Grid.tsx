import { type Color, type Local, Path2D } from '@lingxia/view';
import { huapingText } from '../i18n/text';
import { type Camera, type Size, onScreen } from './camera';
import { stageRecipe as r } from './stage.recipe';

/** Lines closer than this on the screen would be a gray paper. */
const CLOSEST = 10;

/** Fine lines, and a stronger one every `step` cells. It covers one large cell more than the board, to be moved without being drawn again. */
function Lines({ cell, step, width, height }: { readonly cell: number; readonly step: number; readonly width: number; readonly height: number }) {
  return (
    <canvas
      aria-label={huapingText('@huaping.canvas')}
      className={r.tile}
      style={{ left: 0, top: 0, width, height }}
      paint={ctx => {
        const [fine, strong] = [new Path2D(), new Path2D()];
        const draw = (length: number, line: (path: Path2D, at: number) => void) => {
          for (let i = 0; i * cell <= length; i++) if (i % step === 0 || cell >= CLOSEST) line(i % step ? fine : strong, i * cell);
        };
        draw(width, (path, at) => { path.moveTo(at, 0); path.lineTo(at, height); });
        draw(height, (path, at) => { path.moveTo(0, at); path.lineTo(width, at); });
        ctx.lineWidth = 1;
        ctx.strokeStyle = 'text/6' as Color;
        ctx.stroke(fine);
        ctx.strokeStyle = 'text/12' as Color;
        ctx.stroke(strong);
      }}
    />
  );
}

/** The grid under a drawing. */
export function Grid({ size: cell, step, camera, rest, board }: { readonly size: number; readonly step: number; readonly camera: Local<Camera | null>; readonly rest: Camera; readonly board: Size }) {
  const at = camera.value ?? rest;
  // Seen from far away, only every fifth line is left, then every twenty-fifth.
  let wide = cell * at.zoom;
  while (wide * step < CLOSEST) wide *= step;
  const large = wide * step;
  const [x, y] = onScreen(at, [0, 0]).map(from => (from % large + large) % large - large);
  return (
    <view aria-hidden className={r.layer} style={{ translate: [x, y] }}>
      <Lines cell={wide} step={step} width={Math.ceil(board.width + large)} height={Math.ceil(board.height + large)} />
    </view>
  );
}

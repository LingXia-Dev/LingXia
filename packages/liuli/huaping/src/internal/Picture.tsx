import { type CanvasContext, type Child, type Color, useAbortSignal, useCanvas, useLocal, useRef } from '@lingxia/view';
import { shownColor } from '../draw/color';
import { aroundOf } from '../draw/around';
import type { Look } from '../draw/marks';
import type { Pictures } from '../draw/paint';
import type { ShapeCache } from '../draw/shape';
import { shownBounds } from '../draw/svg';
import { isTransparent } from '../geometry/outline';
import { grown } from '../geometry/box';
import { huapingText } from '../i18n/text';
import { withParts } from '../edit/edit';
import { checkIds } from '../edit/public';
import type { HuapingImageOptions } from '../nav';
import { PAPER } from '../schema/defaults';
import type { DrawingElement } from '../schema/types';
import { paintPlaced } from './paintPlaced';
import { stageRecipe as r } from './stage.recipe';
import { type Placed, layersOf } from './tiles';

/** A picture that was asked for and is on its way. */
interface PictureRequest {
  readonly elements: readonly DrawingElement[];
  readonly scale: number;
  readonly hasBackground: boolean;
  readonly isDark: boolean;
  readonly resolve: (path: string) => void;
  readonly reject: (error: unknown) => void;
}

const MOST_PIXELS = 8192;
/** The most a view may measure. */
const MOST_SIZE = 16_000;
const PADDING = 16;

/** What to draw for a picture, or why there can be none. */
function pictureOf({ elements, scale }: Pick<PictureRequest, 'elements' | 'scale'>, shapes: ShapeCache) {
  const bounds = shownBounds(elements);
  if (!bounds) throw Error('Huaping: there is nothing to make a picture of.');
  const box = grown(bounds, PADDING);
  const around = aroundOf(elements);
  const longest = Math.max(box.width, box.height);
  const zoom = Math.min(1, MOST_SIZE / longest);
  const [layer, ...more] = layersOf(elements.filter(({ isDeleted }) => !isDeleted).map((element): Placed => ({ element, around: around(element) })), zoom, shapes);
  if (more.length) throw Object.assign(Error('Huaping: the drawing holds too much for one picture; name fewer `ids`, or make an SVG of it with `drawingToSvg`.'), { code: 'TOO_FULL' });
  return { box, layer, zoom, scale: Math.min(scale / zoom, 4, Math.floor(MOST_PIXELS / (longest * zoom)) || MOST_PIXELS / (longest * zoom)) };
}

function paintPicture(ctx: CanvasContext, { box, layer, zoom }: Pick<ReturnType<typeof pictureOf>, 'box' | 'layer' | 'zoom'>, look: Look, hasBackground: boolean, shapes: ShapeCache, pictures: Pictures) {
  ctx.scale(zoom, zoom);
  if (hasBackground && !isTransparent(look.paper)) {
    ctx.fillStyle = shownColor(look.paper, look.isDark, PAPER) as Color;
    ctx.fillRect(0, 0, box.width, box.height);
  }
  ctx.translate(-box.x, -box.y);
  paintPlaced(ctx, layer, zoom, look, shapes, pictures);
}

/** The picture as it would be, as large as fits in a box of `width` and `height`; null when there can be none. */
export function Preview({ elements, look, hasBackground, width, height, shapes, pictures, className, testId }: { elements: readonly DrawingElement[]; look: Look; hasBackground: boolean; width: number; height: number; shapes: ShapeCache; pictures: Pictures; className?: string; testId?: string }) {
  let made: ReturnType<typeof pictureOf>;
  try {
    made = pictureOf({ elements, scale: 1 }, shapes);
  } catch {
    return null;
  }
  const zoom = Math.min(1, width / made.box.width, height / made.box.height);
  return <canvas aria-label={huapingText('@huaping.preview')} data-testid={testId} className={className} style={{ width: made.box.width * zoom, height: made.box.height * zoom }} paint={ctx => paintPicture(ctx, { ...made, zoom }, look, hasBackground, shapes, pictures)} />;
}

/** Draws the picture where nobody sees it, writes it to a file and tells the path. */
function Picture({ request, look, shapes, pictures, onDone }: { request: PictureRequest; look: Look; shapes: ShapeCache; pictures: Pictures; onDone: () => void }) {
  const canvas = useCanvas();
  const { box, layer, zoom, scale } = pictureOf(request, shapes);
  return (
    <canvas
      ref={canvas}
      aria-label={huapingText('@huaping.canvas')}
      className={r.picture}
      style={{ width: box.width * zoom, height: box.height * zoom }}
      paint={ctx => {
        paintPicture(ctx, { box, layer, zoom }, { ...look, isDark: request.isDark }, request.hasBackground, shapes, pictures);
      }}
      onLayout={() => {
        canvas.toImage({ type: 'png', scale }).then(request.resolve, request.reject).then(onDone, onDone);
      }}
    />
  );
}

/** Makes pictures of a board, one after another: `node` has to be on the page, which must not be hidden. */
export function usePicture(elementsNow: () => readonly DrawingElement[], look: Look, shapes: ShapeCache, pictures: Pictures, isComing: (fileId: string) => boolean): { readonly toImage: (options?: HuapingImageOptions) => Promise<string>; readonly node: Child } {
  /** The first is being made. */
  const queue = useRef<readonly PictureRequest[]>([]);
  const step = useLocal(0);
  const signal = useAbortSignal();
  const toImage = (options: HuapingImageOptions = {}) =>
    new Promise<string>((resolve, reject) => {
      checkIds('nav.toImage', options);
      const { scale = 2, ids, hasBackground = true, dark = false } = options;
      if (!(scale >= 0.1 && scale <= 4)) throw RangeError('Huaping: `scale` is 0.1 to 4.');
      const all = elementsNow().filter(({ isDeleted }) => !isDeleted);
      const wanted = ids === undefined ? null : withParts(all, typeof ids === 'string' ? [ids] : ids);
      const request: PictureRequest = { elements: wanted ? all.filter(({ id }) => wanted.has(id)) : all, scale, hasBackground, isDark: dark, resolve, reject };
      pictureOf(request, shapes);
      signal.addEventListener('abort', () => reject(signal.reason), { once: true });
      queue.current = [...queue.current, request];
      if (queue.current.length === 1) step.set(step.value + 1);
    });
  const onDone = () => {
    queue.current = queue.current.slice(1);
    step.set(step.value + 1);
  };
  const [next] = queue.current;
  // One that was only just put on the board would be left blank.
  const isWaiting = next?.elements.some(element => element.type === 'image' && element.fileId && isComing(element.fileId));
  return { toImage, node: next && !isWaiting && <Picture key={step.value} request={next} look={look} shapes={shapes} pictures={pictures} onDone={onDone} /> };
}

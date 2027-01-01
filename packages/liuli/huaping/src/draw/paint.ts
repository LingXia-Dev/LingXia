import { type CanvasContext, type Color, type ImageBitmap, Path2D } from '@lingxia/view';
import { boundsOf, boxOf, centerOf, contains, isLinear, rotated, sliceOf } from '../geometry/box.ts';
import { hundredth } from '../rough/index.ts';
import { cornerRadius, isTransparent, outlineOf } from '../geometry/outline.ts';
import type { DrawingElement, Point } from '../schema/types.ts';
import type { Around } from './around.ts';
import { shownColor } from './color.ts';
import { labelGap } from './gap.ts';
import { type Look, type Mark, FRAME_RADIUS, boxPath, isRightToLeft, marksOf } from './marks.ts';
import type { Piece, ShapeCache } from './shape.ts';

/**
 * Embedded pictures by file id, decoded: a canvas takes no address as long as theirs. `width` and `height` are those of
 * the file, where the bitmap may be smaller. Null is one that cannot be shown.
 */
export type Pictures = ReadonlyMap<string, { readonly image: ImageBitmap; readonly width: number; readonly height: number } | null>;

export const isEmbedded = (address: string) => address.startsWith('data:');

const paths = new WeakMap<Piece, Path2D>();

function pathOf(piece: Piece): Path2D {
  let path = paths.get(piece);
  if (path) return path;
  if (typeof piece.path === 'string') path = new Path2D(piece.path);
  else {
    path = new Path2D();
    for (const { op, data } of piece.path) {
      const [a, b, c, d, e, f] = data;
      if (op === 'move') path.moveTo(hundredth(a), hundredth(b));
      else if (op === 'line') path.lineTo(hundredth(a), hundredth(b));
      else path.bezierCurveTo(hundredth(a), hundredth(b), hundredth(c), hundredth(d), hundredth(e), hundredth(f));
    }
  }
  paths.set(piece, path);
  return path;
}

function paintMark(ctx: CanvasContext, mark: Mark, pictures?: Pictures) {
  if (mark.kind === 'path') {
    const { piece, color } = mark;
    if (piece.width === undefined) {
      ctx.fillStyle = color as Color;
      ctx.fill(pathOf(piece), piece.isEvenOdd ? 'evenodd' : 'nonzero');
      return;
    }
    ctx.strokeStyle = color as Color;
    ctx.lineWidth = piece.width;
    ctx.setLineDash(piece.dash ?? []);
    ctx.stroke(pathOf(piece));
  } else if (mark.kind === 'text') {
    // In px: the lettering is part of the picture and grows with its zoom, not with the page's text.
    const font = `${mark.size}px ${mark.family}`;
    ctx.font = font;
    ctx.fillStyle = mark.color as Color;
    ctx.textAlign = mark.align;
    ctx.textBaseline = 'alphabetic';
    ctx.direction = isRightToLeft(mark.lines) ? 'rtl' : 'ltr';
    mark.lines.forEach((line, i) => {
      if (line) ctx.fillText(line, mark.x, mark.y + i * mark.step, mark.most);
    });
  } else {
    const { width, height, crop, mirror, radius } = mark;
    const decoded = pictures?.get(mark.fileId);
    const picture = isEmbedded(mark.src) ? decoded?.image : mark.src;
    if (!picture) return;
    ctx.save();
    if (radius) ctx.clip(new Path2D(boxPath(0, 0, width, height, radius)));
    if (mirror[0] < 0 || mirror[1] < 0) {
      ctx.translate(mirror[0] < 0 ? width : 0, mirror[1] < 0 ? height : 0);
      ctx.scale(Math.sign(mirror[0]) || 1, Math.sign(mirror[1]) || 1);
    }
    if (crop) {
      const [sx, sy] = decoded ? [decoded.image.width / decoded.width, decoded.image.height / decoded.height] : [1, 1];
      ctx.drawImage(picture, crop.x * sx, crop.y * sy, crop.width * sx, crop.height * sy, 0, 0, width, height);
    }
    else ctx.drawImage(picture, 0, 0, width, height);
    ctx.restore();
  }
}

/** Paints one element where it stands on the drawing, whose own coordinates the context is in. */
export function paintElement(ctx: CanvasContext, element: DrawingElement, look: Look, cache: ShapeCache, { frame, isUncut, label }: Around = {}, pictures?: Pictures): void {
  const opacity = (element.opacity / 100) * (frame ? frame.opacity / 100 : 1);
  if (opacity <= 0) return;
  ctx.save();
  if (frame && !isUncut) ctx.clip(new Path2D(boxPath(frame.x, frame.y, frame.width, frame.height, FRAME_RADIUS)));
  if (label) ctx.clip(new Path2D(labelGap(element, label)), 'evenodd');
  ctx.globalAlpha = opacity;
  ctx.lineCap = 'round';
  ctx.lineJoin = 'round';
  if (element.angle) {
    const [cx, cy] = centerOf(element);
    ctx.translate(cx, cy);
    ctx.rotate(element.angle);
    ctx.translate(element.x - cx, element.y - cy);
  } else ctx.translate(element.x, element.y);
  const isUnreadable = element.type === 'image' && element.fileId !== null && pictures?.get(element.fileId) === null;
  for (const mark of marksOf(isUnreadable ? { ...element, fileId: null } : element, look, cache)) paintMark(ctx, mark, pictures);
  ctx.restore();
}

const SMALL_SIDE = 28;
const SMALL_TEXT = 4;
/** Nearer than this a hand-drawn line is told from a ruled one, however small the shape. */
const FAR = 0.5;
/** The pen's own width, on screen, up to which its swelling is not seen. */
const THIN_PEN = 1.5;

/** About how wide a pen's stroke comes out. */
const penWidth = ({ strokeWidth, strokeOptions }: Extract<DrawingElement, { type: 'freedraw' }>) => strokeWidth * (strokeOptions?.variability === 'constant' ? 1.4 : 2.8);

/** Whether an element is so small on screen that its hand-drawn lines would run together. */
export function isTiny(element: DrawingElement, zoom: number): boolean {
  if (element.type === 'text') return element.fontSize * zoom < SMALL_TEXT;
  if (element.type === 'image' || element.type === 'frame' || element.type === 'magicframe') return false;
  const isNear = element.type === 'freedraw' ? penWidth(element) * zoom > THIN_PEN : zoom >= FAR;
  return !isNear && Math.max(element.width, element.height) * zoom < SMALL_SIDE;
}

const isOpen = (element: DrawingElement): element is Extract<DrawingElement, { points: readonly Point[] }> => isLinear(element) || element.type === 'freedraw';

/** A plain head at `tip`, whatever its kind: which way an arrow goes is told from afar too. */
function farHead(ctx: CanvasContext, tip: Point, before: Point) {
  const [dx, dy] = [before[0] - tip[0], before[1] - tip[1]];
  const length = Math.hypot(dx, dy);
  if (!length) return;
  const by = Math.min(25, length / 2) / length;
  const back: Point = [tip[0] + dx * by, tip[1] + dy * by];
  ctx.moveTo(...rotated(back, tip, 0.45));
  ctx.lineTo(tip[0], tip[1]);
  ctx.lineTo(...rotated(back, tip, -0.45));
}

/** An element's plain outline where it stands. In the canvas's own shapes: from far away thousands are painted at once. */
function traceFar(ctx: CanvasContext, element: DrawingElement) {
  ctx.beginPath();
  if (isOpen(element)) {
    const { points, x, y } = element;
    const every = Math.max(1, Math.ceil(points.length / 16));
    points.forEach(([px, py], i) => {
      if (!i) ctx.moveTo(x + px, y + py);
      else if (i % every === 0 || i === points.length - 1) ctx.lineTo(x + px, y + py);
    });
    if (!isLinear(element) || points.length < 2) return;
    const at = (i: number): Point => [x + points[i][0], y + points[i][1]];
    if (element.startArrowhead) farHead(ctx, at(0), at(1));
    if (element.endArrowhead) farHead(ctx, at(points.length - 1), at(points.length - 2));
    return;
  }
  const { x, y, width, height } = boxOf(element);
  if (element.type === 'ellipse' && !sliceOf(element)) ctx.ellipse(x + width / 2, y + height / 2, width / 2, height / 2, 0, 0, Math.PI * 2);
  else if (element.type === 'ellipse' || element.type === 'diamond') {
    outlineOf(element).forEach(([px, py], i) => (i ? ctx.lineTo(px, py) : ctx.moveTo(px, py)));
    ctx.closePath();
  } else ctx.roundRect(x, y, width, height, element.type === 'rectangle' ? cornerRadius(Math.min(width, height), element.roundness) : 0);
}

/** Paints an element from far away: its plain outline and fill, and bars for its words. */
export function paintTiny(ctx: CanvasContext, element: DrawingElement, look: Look, zoom: number, { frame, isUncut }: Around = {}): void {
  const opacity = (element.opacity / 100) * (frame ? frame.opacity / 100 : 1);
  if (opacity <= 0) return;
  if (frame && !isUncut && !contains(frame, boundsOf(element))) {
    ctx.beginPath();
    ctx.rect(frame.x, frame.y, frame.width, frame.height);
    ctx.clip();
  }
  ctx.globalAlpha = opacity;
  if (element.angle) {
    const [cx, cy] = centerOf(element);
    ctx.translate(cx, cy);
    ctx.rotate(element.angle);
    ctx.translate(-cx, -cy);
  }
  const ink = shownColor(element.strokeColor, look.isDark) as Color;
  if (element.type === 'text') {
    ctx.fillStyle = ink;
    ctx.globalAlpha *= 0.4;
    const step = element.fontSize * element.lineHeight;
    const rows = Math.max(1, Math.round(element.height / step));
    for (let i = 0; i < rows; i++) ctx.fillRect(element.x, element.y + step * (i + 0.3), element.width, step * 0.4);
    return;
  }
  traceFar(ctx, element);
  if (!isOpen(element) && !isTransparent(element.backgroundColor)) {
    ctx.fillStyle = shownColor(element.backgroundColor, look.isDark, 'transparent') as Color;
    ctx.fill();
  }
  ctx.strokeStyle = ink;
  ctx.lineCap = 'round';
  ctx.lineJoin = 'round';
  ctx.lineWidth = Math.max(element.type === 'freedraw' ? penWidth(element) : element.strokeWidth, 0.75 / zoom);
  ctx.stroke();
}

import { type CanvasContext, type Color, type Local, Path2D, useRef } from '@lingxia/view';
import { aroundOf } from '../draw/around';
import { paintedBox } from '../draw/svg';
import { type Look, boxPath } from '../draw/marks';
import { type Pictures, isTiny } from '../draw/paint';
import { PenPath } from '../draw/pen';
import { shownColor } from '../draw/color';
import type { ShapeCache } from '../draw/shape';
import type { Live } from '../edit/act';
import { type PictureSize, isImage, wholeOf } from '../edit/crop';
import { type PlacedHandle, cropHandles, handlesOf, isByPoints, isOwnPoint, pickedOf, selectionCorners, selectionOf } from '../edit/handles';
import { centerOf, cornersOf, distance, middleOf, overlaps, rotated, turnedCorners } from '../geometry/box';
import { isTransparent } from '../geometry/outline';
import { huapingText } from '../i18n/text';
import { type Camera, type Size, onScreen, visibleBox } from '../internal/camera';
import { paintPlaced } from '../internal/paintPlaced';
import { Sheet } from '../internal/Sheet';
import { type Placed, layersOf } from '../internal/tiles';
import { nearIn } from '../schema/near';
import type { Drawing, DrawingElement, ImageElement, Point } from '../schema/types';
import type { Ghost } from '../source/ghost';
import { Laser, type LaserProps } from './Laser';
import { MOST_OUTLINES, MarkedOutlines, outlinePath, paintOutlines, suggestionOutlines } from './outlines';
import { huapingEditorRecipe as r } from './HuapingEditor.recipe';

export interface OverlayProps {
  readonly drawing: Drawing;
  readonly camera: Local<Camera | null>;
  readonly rest: Camera;
  readonly size: Size;
  readonly live: { readonly current: Live };
  /** Goes up with every step of a gesture: this layer reads it, and the bars around the board need not. */
  readonly step: Local<number>;
  readonly selected: ReadonlySet<string>;
  readonly ghost: Ghost | null;
  /** What an agent has just drawn, outlined until its notice goes. */
  readonly marked: readonly string[];
  readonly isCoarse: boolean;
  /** While words are typed the handles would be in the way. */
  readonly hasHandles: boolean;
  /** Only the points of a line, while they are picked one by one. */
  readonly isPicking: boolean;
  /** The points of the selected line that are picked. */
  readonly points?: readonly number[];
  /** What the laser has drawn, and whether any of it still shows. */
  readonly trails: LaserProps['trails'];
  readonly isLit: LaserProps['isLit'];
  readonly isPointing: LaserProps['isPointing'];
  /** A selected shape offers the next one beside it. */
  readonly isGrowing: boolean;
  /** The suggested change looked at now, when they are gone through one by one. */
  readonly focusId: string | null;
  /** The picture being cropped: all of it shows, and its edges can be moved. */
  readonly cropping: { readonly element: ImageElement; readonly size: PictureSize } | null;
  readonly look: Look;
  readonly shapes: ShapeCache;
  readonly pictures: Pictures;
  /** Goes up when a picture may have become ready. */
  readonly pictureCount: number;
}

/** Light enough to tell a suggestion from the drawing, dark enough to read. */
const GHOST = 0.8;

/** What is cut off a picture, while it is being cropped. */
const CUT = 0.35;

interface Marks {
  readonly picked: readonly DrawingElement[];
  readonly selection: ReturnType<typeof selectionOf>;
  readonly handles: readonly PlacedHandle[];
}
const none: ReadonlySet<string> = new Set();

function trace(ctx: CanvasContext, points: readonly Point[], isClosed = true) {
  ctx.beginPath();
  points.forEach(([x, y], i) => (i ? ctx.lineTo(x, y) : ctx.moveTo(x, y)));
  if (isClosed) ctx.closePath();
}

function paintHandle(ctx: CanvasContext, { handle }: PlacedHandle, [x, y]: Point, isCoarse: boolean, isPicked: boolean) {
  if (handle.kind === 'grow') {
    const arm = isCoarse ? 5 : 4;
    ctx.beginPath();
    ctx.arc(x, y, isCoarse ? 13 : 9, 0, Math.PI * 2);
    ctx.fillStyle = 'surface';
    ctx.fill();
    ctx.stroke();
    ctx.beginPath();
    ctx.moveTo(x - arm, y);
    ctx.lineTo(x + arm, y);
    ctx.moveTo(x, y - arm);
    ctx.lineTo(x, y + arm);
    ctx.stroke();
    return;
  }
  const isLesser = handle.kind === 'stretch' || (handle.kind === 'point' && handle.isNew);
  const size = isLesser ? (isCoarse ? 5 : 3.5) : isCoarse ? 7 : 4.5;
  if (isPicked) {
    ctx.beginPath();
    ctx.arc(x, y, size + (isCoarse ? 6 : 4), 0, Math.PI * 2);
    ctx.fillStyle = 'accent/30' as Color;
    ctx.fill();
  }
  ctx.beginPath();
  if (handle.kind === 'size' && !isCoarse) ctx.roundRect(x - size, y - size, size * 2, size * 2, 2);
  else ctx.arc(x, y, size, 0, Math.PI * 2);
  ctx.fillStyle = isLesser || isPicked ? 'accent' : 'surface';
  ctx.fill();
  ctx.stroke();
}

/** Less space than its number needs says nothing of it. */
const LEAST_SPACE = 28;
/** Half of the longest note. */
const NOTE_ROOM = 48;

/** A few letters on a pill, about a point of the screen. */
function paintNote(ctx: CanvasContext, text: string, [x, y]: Point, paper: Color, ink: Color) {
  ctx.save();
  ctx.font = '0.75em sans-serif';
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  const half = ctx.measureText(text).width / 2 + 6;
  // As high as two digits are wide, which grows with the text of the page.
  const high = Math.max(9, ctx.measureText('00').width * 0.65);
  ctx.beginPath();
  ctx.roundRect(x - half, y - high, half * 2, high * 2, 5);
  ctx.fillStyle = paper;
  ctx.fill();
  ctx.fillStyle = ink;
  ctx.fillText(text, x, y);
  ctx.restore();
}

/** A corner, or a bar on an edge, of the part of a picture that is kept. */
function paintCropMark(ctx: CanvasContext, [sx, sy]: Point, [x, y]: Point, angle: number, length: number) {
  ctx.save();
  ctx.translate(x, y);
  ctx.rotate(angle);
  if (sx && sy) trace(ctx, [[-sx * length, 0], [0, 0], [0, -sy * length]], false);
  else trace(ctx, sx ? [[0, -length / 2], [0, length / 2]] : [[-length / 2, 0], [length / 2, 0]], false);
  ctx.stroke();
  ctx.restore();
}

/** All of a picture, where it stands around the part that is kept. */
function uncut(element: ImageElement, size: PictureSize): ImageElement {
  const whole = wholeOf(element, size);
  const [x, y] = rotated(middleOf(whole), centerOf(element), element.angle);
  return { ...element, x: x - whole.width / 2, y: y - whole.height / 2, width: whole.width, height: whole.height, crop: null, roundness: null };
}

/** The layer over the drawing: what a gesture moves or makes, the selection and its handles, guides, and an agent's suggestion. */
export function Overlay({ drawing, camera, rest, size, live, step, selected, ghost, marked, isCoarse, hasHandles, isPicking, points, trails, isLit, isPointing, isGrowing, focusId, cropping, look, shapes, pictures, pictureCount }: OverlayProps) {
  void step.value;
  const at = camera.value ?? rest;
  const { current } = live;
  /** An element as the gesture has it. */
  const shownAs = (id: string) => nearIn(current).find(id) ?? nearIn(drawing).find(id);
  const seen = visibleBox(at, size);
  const placed: Placed[] = [];
  const put = (list: readonly DrawingElement[], over: readonly DrawingElement[], dimOf?: (element: DrawingElement) => number | undefined) => {
    if (!list.length) return;
    const around = aroundOf(drawing.elements, over);
    for (const element of list) {
      const dim = dimOf?.(element);
      if (overlaps(seen, paintedBox(element))) placed.push({ element, around: around(element), ...(dim === undefined ? {} : { dim }) });
    }
  };
  const suggestion = useRef<{ ghost: Ghost; from: Drawing['elements']; items: Placed[]; outlines: ReturnType<typeof suggestionOutlines> } | null>(null);
  if (!ghost) suggestion.current = null;
  else if (suggestion.current?.ghost !== ghost || suggestion.current.from !== drawing.elements) {
    const news = nearIn({ elements: ghost.put });
    const around = aroundOf(drawing.elements, ghost.put);
    const items = ghost.shown.map(element => ({
      element: news.find(element.id) ? { ...element, opacity: element.opacity * GHOST } : element,
      around: around(element),
    }));
    suggestion.current = { ghost, from: drawing.elements, items, outlines: suggestionOutlines(drawing, ghost) };
  }
  const proposed = suggestion.current;
  if (proposed) for (const item of proposed.items) if (overlaps(seen, paintedBox(item.element))) placed.push(item);
  const highlights = useRef<MarkedOutlines | null>(null);
  const news = (highlights.current ??= new MarkedOutlines()).forDrawing(drawing, marked);
  const cropped = cropping && (current.elements.find(isImage) ?? cropping.element);
  if (cropping && cropped) put([uncut(cropped, cropping.size)], [], () => CUT);
  const pen = useRef<PenPath | null>(null);
  const { stroke } = current;
  if (!stroke) pen.current = null;
  // A closed stroke with a fill also needs the shape's fill pattern.
  const ink = stroke && !isTiny(stroke, at.zoom) && (isTransparent(stroke.backgroundColor) || distance(stroke.points[0], stroke.points[stroke.points.length - 1]) > 8) ? stroke : null;
  if (!ink) put(current.elements, current.elements);
  const path = ink && (pen.current ??= new PenPath()).pathOf(ink);
  const { carried } = current;
  // What is carried keeps its marks too, which move along.
  const marks = useRef<{ from: Drawing['elements']; selected: ReadonlySet<string>; zoom: number; isCoarse: boolean; hasHandles: boolean; made: Marks } | null>(null);
  const pickedOnes = () => pickedOf(drawing.elements, selected);
  const marksOf = (list: readonly DrawingElement[]): Marks => ({ picked: list, selection: selectionOf(list, selected), handles: hasHandles ? handlesOf(list, selected, at.zoom, isCoarse, isGrowing).filter(({ handle }) => !isPicking || isOwnPoint(handle)) : [] });
  const kept = marks.current;
  if (carried && !(kept?.from === drawing.elements && kept.selected === selected && kept.zoom === at.zoom && kept.isCoarse === isCoarse && kept.hasHandles === hasHandles))
    marks.current = { from: drawing.elements, selected, zoom: at.zoom, isCoarse, hasHandles, made: marksOf(pickedOnes()) };
  else if (!carried) marks.current = null;
  const { picked, selection: around, handles } = marks.current?.made ?? marksOf(current.elements.length ? pickedOnes().map(element => shownAs(element.id) ?? element) : pickedOnes());

  const paint = (ctx: CanvasContext) => {
    const toScreen = (points: readonly Point[]) => points.map(point => onScreen(at, point));
    const highlight = (element: DrawingElement, color: Color, width: number) => {
      ctx.save();
      ctx.translate(at.x, at.y);
      ctx.scale(at.zoom, at.zoom);
      ctx.strokeStyle = color;
      ctx.lineWidth = width / at.zoom;
      ctx.stroke(outlinePath(element, at.zoom));
      ctx.restore();
    };

    if (ink && path && !isTransparent(ink.strokeColor)) {
      ctx.save();
      ctx.translate(...onScreen(at, [ink.x, ink.y]));
      ctx.scale(at.zoom, at.zoom);
      ctx.globalAlpha = ink.opacity / 100;
      ctx.fillStyle = shownColor(ink.strokeColor, look.isDark) as Color;
      ctx.fill(path);
      ctx.restore();
    }
    ctx.lineJoin = 'round';
    ctx.lineCap = 'round';
    if (proposed || news.length) {
      const focused = focusId === null ? undefined : (ghost && (nearIn({ elements: ghost.put }).find(focusId) ?? nearIn({ elements: ghost.gone }).find(focusId))) ?? nearIn(drawing).find(focusId);
      paintOutlines(ctx, at, seen, proposed?.outlines ?? null, news, focused);
    }
    const taking = current.frameId ? shownAs(current.frameId) : undefined;
    if (taking) highlight(taking, 'accent', 2);
    const target = current.targetId ? shownAs(current.targetId) : undefined;
    if (target) highlight(target, 'accent/40' as Color, 6);

    ctx.strokeStyle = 'accent';
    ctx.lineWidth = 1;
    const selection = cropped ? null : around;
    if (selection) {
      ctx.save();
      const zoom = at.zoom * (carried?.scale ?? 1);
      const scaled = { ...at, zoom };
      const place = (point: Point) => onScreen(scaled, point);
      if (carried) {
        ctx.translate(at.x + carried.by[0] * at.zoom, at.y + carried.by[1] * at.zoom);
        if (carried.angle) ctx.rotate(carried.angle);
        ctx.translate(-at.x, -at.y);
      }
      if (picked.length > 1 && picked.length <= MOST_OUTLINES)
        for (const element of picked) {
          trace(ctx, turnedCorners(element).map(place));
          ctx.stroke();
        }
      if (!isByPoints(picked)) {
        const corners = selectionCorners(selection, zoom).map(place);
        if (picked.length > 1) ctx.setLineDash([4, 3]);
        trace(ctx, corners);
        ctx.stroke();
        ctx.setLineDash([]);
      }
      if (hasHandles) {
        ctx.lineWidth = 1.5;
        for (const placed of handles) {
          let point = place(placed.at);
          // Keep the gap from a scaled corner or the top edge in screen pixels.
          if (carried?.scale) {
            const [sx, sy] = placed.handle.kind === 'size' ? placed.handle.side : [0, -1];
            const { x, y, width, height } = selection.box;
            const anchor: Point = [x + (sx + 1) * width / 2, y + (sy + 1) * height / 2];
            point = [point[0] + (placed.at[0] - anchor[0]) * (at.zoom - zoom), point[1] + (placed.at[1] - anchor[1]) * (at.zoom - zoom)];
          }
          paintHandle(ctx, placed, point, isCoarse, placed.handle.kind === 'point' && !placed.handle.isNew && points?.includes(placed.handle.index) === true);
        }
      }
      ctx.restore();
    }
    ctx.lineWidth = 1;
    ctx.strokeStyle = 'danger';
    for (const { axis, at: line, from, to, isSpace } of current.guides) {
      const ends = toScreen(axis === 'x' ? [[line, from], [line, to]] : [[from, line], [to, line]]);
      trace(ctx, ends, false);
      ctx.stroke();
      if (isSpace && Math.abs(to - from) * at.zoom > LEAST_SPACE) paintNote(ctx, String(Math.round(to - from)), [(ends[0][0] + ends[1][0]) / 2, (ends[0][1] + ends[1][1]) / 2], 'danger', 'on-danger');
    }
    if (cropped) {
      const corners = toScreen(cornersOf(cropped, middleOf(cropped), cropped.angle));
      ctx.strokeStyle = 'accent';
      ctx.lineWidth = 1;
      trace(ctx, corners);
      ctx.stroke();
      ctx.lineWidth = 4;
      ctx.lineCap = 'butt';
      for (const { handle, at: place } of cropHandles(cropped)) if (handle.kind === 'size') paintCropMark(ctx, handle.side, onScreen(at, place), cropped.angle, isCoarse ? 24 : 16);
    }
    if (current.loop) {
      trace(ctx, toScreen(current.loop));
      ctx.fillStyle = 'accent/12' as Color;
      ctx.fill();
      ctx.strokeStyle = 'accent';
      ctx.setLineDash([5, 4]);
      ctx.stroke();
      ctx.setLineDash([]);
    }
    if (current.marquee) {
      const [[x, y], , [right, bottom]] = toScreen(cornersOf(current.marquee));
      ctx.fillStyle = 'accent/12' as Color;
      ctx.strokeStyle = 'accent';
      const box = new Path2D(boxPath(x, y, right - x, bottom - y, 2));
      ctx.fill(box);
      if (current.isTouching) ctx.setLineDash([5, 4]);
      ctx.stroke(box);
      ctx.setLineDash([]);
    }
    if (current.note) {
      const { box, text } = current.note;
      const [x, y] = onScreen(at, [box.x + box.width / 2, box.y + box.height]);
      // Out of the hand's way, and in sight where the box goes on below.
      const below = y + (isCoarse ? 34 : 20);
      paintNote(ctx, text, [Math.max(NOTE_ROOM, Math.min(size.width - NOTE_ROOM, x)), below < size.height - 80 ? below : Math.max(24, onScreen(at, [0, box.y])[1] - (isCoarse ? 52 : 40))], 'accent', 'on-accent');
    }
  };
  return (
    <view aria-hidden className={r.overlay.base}>
      {carried && <Sheet elements={carried.elements} hidden={none} faded={none} camera={camera} rest={rest} size={size} look={look} shapes={shapes} pictures={pictures} pictureCount={pictureCount} by={carried.by} scale={carried.scale} angle={carried.angle} />}
      {layersOf(placed, at.zoom, shapes).map((layer, i) => (
        <canvas
          key={i}
          aria-label={huapingText('@huaping.canvas')}
          className={r.overlay.base}
          paint={ctx => {
            ctx.translate(at.x, at.y);
            ctx.scale(at.zoom, at.zoom);
            paintPlaced(ctx, layer, at.zoom, look, shapes, pictures);
          }}
        />
      ))}
      <canvas key="marks" aria-label={huapingText('@huaping.canvas')} className={r.overlay.base} paint={paint} />
      <Laser key="laser" trails={trails} isLit={isLit} isPointing={isPointing} camera={camera} rest={rest} />
    </view>
  );
}

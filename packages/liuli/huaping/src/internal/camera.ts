import { type Box, boxAround, cornersOf, middleOf, rotated } from '../geometry/box.ts';
import type { Point } from '../schema/types.ts';

/** Where the drawing stands on screen: a point of it is shown at `x + px * zoom`, `y + py * zoom`. */
export interface Camera {
  readonly x: number;
  readonly y: number;
  readonly zoom: number;
  /** The zoom its tiles are drawn at; they are stretched from it while a gesture runs. */
  readonly drawnAt: number;
}

export interface Size {
  readonly width: number;
  readonly height: number;
}

export const MIN_ZOOM = 0.1;
export const MAX_ZOOM = 10;
/** Room at the edges, for what lies over the board. */
export interface Inset {
  readonly left: number;
  readonly top: number;
  readonly right: number;
  readonly bottom: number;
}

const PADDING: Inset = { left: 24, top: 24, right: 24, bottom: 24 };
/** View moves a layer by at most 16,384; a layer's own zero is therefore kept within this of the screen. */
const REGION = 4_096;
/** Stretched further than this, tiles are drawn again without waiting for the gesture to end. */
const STRETCH = 1.8;

const between = (low: number, value: number, high: number) => Math.max(low, Math.min(high, value));

export const settledCamera = (camera: Camera): Camera => (camera.drawnAt === camera.zoom ? camera : { ...camera, drawnAt: camera.zoom });

export const onDrawing = ({ x, y, zoom }: Camera, sx: number, sy: number): Point => [(sx - x) / zoom, (sy - y) / zoom];
export const onScreen = ({ x, y, zoom }: Camera, [px, py]: Point): Point => [x + px * zoom, y + py * zoom];

export const visibleBox = ({ x, y, zoom }: Camera, { width, height }: Size, margin = 0): Box => ({
  x: (-x - margin) / zoom, y: (-y - margin) / zoom, width: (width + margin * 2) / zoom, height: (height + margin * 2) / zoom,
});

/** Where a layer that moves with the drawing has its zero: `at` in its own pixels, `translate` on screen. */
export function layerOrigin({ x, y, zoom, drawnAt }: Camera): { readonly at: Point; readonly translate: Point } {
  const stretch = zoom / drawnAt;
  // Half a region off, so that a drawing whose corner is about the screen's, as Fit leaves it, does not change its zero with every small pan.
  const start = (offset: number) => Math.floor(-offset / stretch / REGION + 0.5) * REGION;
  const at: Point = [start(x), start(y)];
  return { at, translate: [x + at[0] * stretch, y + at[1] * stretch] };
}

/** Undo the layer's turn to find the tiles in sight and keep the layer origin close to the screen. */
export function sheetPlacement(camera: Camera, size: Size, margin: number, by: Point, scale: number, angle: number) {
  const [x, y] = rotated(onScreen(camera, by), [0, 0], -angle);
  const at = { ...camera, x, y, zoom: camera.zoom * scale };
  const layer = layerOrigin(at);
  const box = visibleBox(at, size, margin);
  const view = angle ? boxAround(cornersOf(box, onDrawing(at, 0, 0), -angle)) : box;
  return { ...layer, translate: rotated(layer.translate, [0, 0], angle), view, scale: at.zoom / at.drawnAt };
}

export const panned = (camera: Camera, dx: number, dy: number): Camera => ({ ...camera, x: camera.x + dx, y: camera.y + dy });

/** Zoomed by `factor` with the point at `sx`, `sy` staying where it is. */
export function zoomedAt(camera: Camera, sx: number, sy: number, factor: number): Camera {
  const zoom = between(MIN_ZOOM, camera.zoom * factor, MAX_ZOOM);
  const by = zoom / camera.zoom;
  const stretch = zoom / camera.drawnAt;
  return { x: sx - (sx - camera.x) * by, y: sy - (sy - camera.y) * by, zoom, drawnAt: stretch > STRETCH || stretch < 1 / STRETCH ? zoom : camera.drawnAt };
}

/** Whether a box shows whole, clear of the bars. */
export function isWithin(box: Box, camera: Camera, { width, height }: Size, { left, top, right, bottom }: Inset): boolean {
  const [x1, y1] = onScreen(camera, [box.x, box.y]);
  const [x2, y2] = onScreen(camera, [box.x + box.width, box.y + box.height]);
  return x1 >= left - 1 && y1 >= top - 1 && x2 <= width - right + 1 && y2 <= height - bottom + 1;
}

/** The whole of `box` in the middle of the screen, enlarged to at most `most`. */
export function fitted(box: Box | null, { width, height }: Size, most = 1, { left, top, right, bottom } = PADDING): Camera {
  if (!box || !width || !height) return { x: width / 2, y: height / 2, zoom: 1, drawnAt: 1 };
  const room = [Math.max(1, width - left - right), Math.max(1, height - top - bottom)];
  const zoom = between(MIN_ZOOM, Math.min(room[0] / Math.max(1, box.width), room[1] / Math.max(1, box.height)), most);
  const [cx, cy] = middleOf(box);
  return { x: (left + width - right) / 2 - cx * zoom, y: (top + height - bottom) / 2 - cy * zoom, zoom, drawnAt: zoom };
}

/** Keeps a corner of what is drawn on screen, so a reader cannot lose it. */
export function kept(camera: Camera, box: Box | null, { width, height }: Size): Camera {
  if (!box) return camera;
  const least = Math.min(64, width / 4, height / 4);
  const { zoom } = camera;
  return {
    ...camera,
    x: between(least - (box.x + box.width) * zoom, camera.x, width - least - box.x * zoom),
    y: between(least - (box.y + box.height) * zoom, camera.y, height - least - box.y * zoom),
  };
}

/** The next step of the zoom buttons, on round numbers. */
export function zoomStep(zoom: number, direction: 1 | -1): number {
  const steps = [0.1, 0.25, 0.5, 0.75, 1, 1.5, 2, 3, 4, 6, 10];
  const next = direction > 0 ? steps.find(step => step > zoom * 1.01) : [...steps].reverse().find(step => step < zoom * 0.99);
  return next ?? zoom;
}

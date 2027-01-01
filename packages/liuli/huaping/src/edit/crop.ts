import { type Box, centerOf, rotated } from '../geometry/box.ts';
import type { DrawingElement, ImageElement, Point } from '../schema/types.ts';

/** The size of a picture's own pixels. */
export interface PictureSize {
  readonly width: number;
  readonly height: number;
}

/** As little of a picture as may be left, on the drawing. */
const LEAST = 16;

/** Where all of the picture would stand, before the element is turned about its middle. */
export function wholeOf(element: ImageElement, size: PictureSize): Box {
  const crop = element.crop ?? { x: 0, y: 0, width: size.width, height: size.height };
  const [sx, sy] = [element.width / crop.width, element.height / crop.height];
  // Mirrored, what is cut off at the left stands at the right.
  const left = element.scale[0] < 0 ? size.width - crop.x - crop.width : crop.x;
  const top = element.scale[1] < 0 ? size.height - crop.y - crop.height : crop.y;
  return { x: element.x - left * sx, y: element.y - top * sy, width: size.width * sx, height: size.height * sy };
}

/** The picture cut to `box`, which lies in `whole`; both stand as the element does before it is turned. */
function cutTo(element: ImageElement, size: PictureSize, whole: Box, box: Box): ImageElement {
  const [sx, sy] = [size.width / whole.width, size.height / whole.height];
  const [width, height] = [box.width * sx, box.height * sy];
  const [left, top] = [(box.x - whole.x) * sx, (box.y - whole.y) * sy];
  const isWhole = size.width - width < 0.5 && size.height - height < 0.5;
  // The middle moves in the direction the picture is turned.
  const center = rotated([box.x + box.width / 2, box.y + box.height / 2], centerOf(element), element.angle);
  return {
    ...element,
    x: center[0] - box.width / 2, y: center[1] - box.height / 2, width: box.width, height: box.height,
    crop: isWhole ? null : { x: element.scale[0] < 0 ? size.width - left - width : left, y: element.scale[1] < 0 ? size.height - top - height : top, width, height, naturalWidth: size.width, naturalHeight: size.height },
  };
}

const between = (low: number, value: number, high: number) => Math.max(low, Math.min(high, value));

/** The picture with the edges on `side` moved by `by`, as far as there is picture. */
export function cropped(element: ImageElement, size: PictureSize, [sx, sy]: Point, by: Point): ImageElement {
  const whole = wholeOf(element, size);
  const [dx, dy] = rotated(by, [0, 0], -element.angle);
  const edges = (side: number, start: number, length: number, delta: number, from: number, room: number) => {
    const least = Math.min(LEAST, length);
    const low = side < 0 ? between(from, start + delta, start + length - least) : start;
    const high = side > 0 ? between(start + least, start + length + delta, from + room) : start + length;
    return [low, high - low] as const;
  };
  const [x, width] = edges(sx, element.x, element.width, dx, whole.x, whole.width);
  const [y, height] = edges(sy, element.y, element.height, dy, whole.y, whole.height);
  return cutTo(element, size, whole, { x, y, width, height });
}

/** Another part of the picture shown in the same place. */
export function slid(element: ImageElement, size: PictureSize, by: Point): ImageElement {
  const whole = wholeOf(element, size);
  const [dx, dy] = rotated(by, [0, 0], -element.angle);
  const { x, y, width, height } = element;
  const moved = { ...whole, x: between(x + width - whole.width, whole.x + dx, x), y: between(y + height - whole.height, whole.y + dy, y) };
  return cutTo(element, size, moved, { x, y, width, height });
}

export const isImage = (element: DrawingElement | undefined): element is ImageElement => element?.type === 'image' && !element.isDeleted;

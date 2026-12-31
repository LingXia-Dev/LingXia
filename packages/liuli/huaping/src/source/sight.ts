import { type Box, boundsOf, boxOf, contains, cornersOf, holds, isLinear, middleOf, rotated } from '../geometry/box.ts';
import { isTransparent } from '../geometry/outline.ts';
import { saysItsWords } from '../geometry/text.ts';
import { PAPER } from '../schema/defaults.ts';
import type { Drawing, DrawingElement, Point } from '../schema/types.ts';

/** Whether what is on a drawing can be seen, by its own look and by what is around it. */

/** An element painted all over in one color. */
interface Fill {
  readonly element: DrawingElement;
  readonly place: number;
  readonly box: Box;
}

/** Finds elements, and what they are in, on and under, in one state of a drawing. */
export interface Sight {
  readonly find: ReadonlyMap<string, DrawingElement>;
  readonly paper: string;
  place(id: string): number;
  labelsOn(id: string): readonly DrawingElement[];
  /** The full ones at a point, in no order. */
  fillsAt(point: Point): readonly Fill[];
}

const CELL = 400;
/** One over more cells than this is looked at everywhere. */
const MOST_CELLS = 64;
const cellsOf = ({ x, y, width, height }: Box) => [Math.floor(x / CELL), Math.floor(y / CELL), Math.floor((x + width) / CELL), Math.floor((y + height) / CELL)] as const;

function filled(drawing: Drawing): (point: Point) => readonly Fill[] {
  const cells = new Map<string, Fill[]>();
  const wide: Fill[] = [];
  drawing.elements.forEach((element, place) => {
    if (element.isDeleted || !isFull(element)) return;
    const fill: Fill = { element, place, box: boundsOf(element) };
    const [left, top, right, bottom] = cellsOf(fill.box);
    if (!((right - left + 1) * (bottom - top + 1) <= MOST_CELLS)) return void wide.push(fill);
    for (let x = left; x <= right; x++)
      for (let y = top; y <= bottom; y++) {
        const cell = cells.get(`${x} ${y}`);
        if (cell) cell.push(fill);
        else cells.set(`${x} ${y}`, [fill]);
      }
  });
  return point => [...wide, ...(cells.get(point.map(each => Math.floor(each / CELL)).join(' ')) ?? [])].filter(({ box }) => holds(box, point));
}

const known = new WeakMap<readonly DrawingElement[], Sight>();
export function sightOf(drawing: Drawing): Sight {
  const paper = drawing.appState.viewBackgroundColor ?? PAPER;
  const before = known.get(drawing.elements);
  if (before?.paper === paper) return before;
  let made: { find: Map<string, DrawingElement>; places: Map<string, number>; labels: Map<string, DrawingElement[]> } | null = null;
  let fills: ReturnType<typeof filled> | null = null;
  const all = () => {
    if (made) return made;
    const [find, places, labels] = [new Map<string, DrawingElement>(), new Map<string, number>(), new Map<string, DrawingElement[]>()];
    drawing.elements.forEach((element, i) => {
      places.set(element.id, i);
      if (element.isDeleted) return;
      find.set(element.id, element);
      if (element.type !== 'text' || !element.containerId) return;
      const others = labels.get(element.containerId);
      if (others) others.push(element);
      else labels.set(element.containerId, [element]);
    });
    return (made = { find, places, labels });
  };
  const sight: Sight = {
    paper,
    get find() {
      return all().find;
    },
    place: id => all().places.get(id) ?? -1,
    labelsOn: id => all().labels.get(id) ?? [],
    fillsAt: point => (fills ??= filled(drawing))(point),
  };
  known.set(drawing.elements, sight);
  return sight;
}

/** Whether nothing shows through it. */
export function isFull(element: DrawingElement): boolean {
  if (element.opacity < 95) return false;
  if (element.type === 'image') return true;
  return ['rectangle', 'diamond', 'ellipse', 'stickynote'].includes(element.type) && !isTransparent(element.backgroundColor) && (element.type === 'stickynote' || element.fillStyle === 'solid');
}

/** Whether all of a box is within the outline of a full one. */
function isUnder(box: Box, { element }: Fill): boolean {
  const own = boxOf(element);
  const [cx, cy] = middleOf(own);
  const [across, down] = [own.width / 2, own.height / 2];
  return cornersOf(box).every(corner => {
    const [x, y] = rotated(corner, [cx, cy], -element.angle);
    const [dx, dy] = [Math.abs(x - cx) / across, Math.abs(y - cy) / down];
    return element.type === 'diamond' ? dx + dy <= 1 : element.type === 'ellipse' ? dx * dx + dy * dy <= 1 : dx <= 1.01 && dy <= 1.01;
  });
}

const partsOf = (color: string): readonly number[] | null => {
  const digits = /^#([0-9a-f]{3,8})$/i.exec(color)?.[1];
  if (!digits) return null;
  const all = digits.length < 6 ? [...digits].map(digit => digit + digit).join('') : digits;
  return [0, 2, 4].map(at => parseInt(all.slice(at, at + 2), 16));
};
/** Of two colors nobody can tell apart. */
const NEAR = 12;
function isSameColor(a: string, b: string): boolean {
  const [one, two] = [partsOf(a), partsOf(b)];
  return one && two ? one.every((part, i) => Math.abs(part - two[i]) <= NEAR) : a.toLowerCase() === b.toLowerCase();
}

/** Its ink, for what is drawn with nothing else. */
const isInked = (element: DrawingElement) => element.type === 'text' || isLinear(element) || element.type === 'freedraw' || (['rectangle', 'diamond', 'ellipse'].includes(element.type) && isTransparent(element.backgroundColor));

/** What it is painted on: null where something shows through or several colors meet. */
function groundOf(element: DrawingElement, { fillsAt, place, paper }: Sight): string | null {
  const at = place(element.id);
  const [under] = fillsAt(middleOf(boundsOf(element))).filter(fill => fill.place < at).sort((a, b) => b.place - a.place);
  if (!under) return isTransparent(paper) ? PAPER : paper;
  return under.element.type !== 'image' && isUnder(boundsOf(element), under) ? under.element.backgroundColor : null;
}

/**
 * Why an element that is there cannot be seen. `own`: it or its frame has no color left, or it has no size. `around`: it has the color of
 * what it stands on, or something stands before it. `apart`: its frame cuts it off, it shows other words than it has, or it is lost on its shape.
 */
export type Hiding = 'own' | 'around' | 'apart';

export function hidingOf(element: DrawingElement, sight: Sight): Hiding | null {
  const { find, place, labelsOn, fillsAt } = sight;
  const isText = element.type === 'text';
  const container = isText && element.containerId ? find.get(element.containerId) : undefined;
  const frame = element.frameId ? find.get(element.frameId) : undefined;
  if (element.opacity <= 0 || (frame && frame.opacity <= 0)) return 'own';
  if (isInked(element) && isTransparent(element.strokeColor)) return 'own';
  const own = boundsOf(element);
  if (isText ? own.width < 1 || own.height < 1 || element.fontSize < 1 : element.type !== 'freedraw' && own.width < 1 && own.height < 1) return isText && !element.originalText ? null : 'own';
  if (isText) {
    if (!saysItsWords(element)) return 'apart';
    if (element.containerId && !container) return 'apart';
    if (container && labelsOn(container.id).length > 1) return 'apart';
    if (container && !isLinear(container) && !isTransparent(container.backgroundColor) && place(element.id) < place(container.id)) return 'apart';
  }
  // Arrows and their labels lead out of a frame, which cuts off all else.
  if (frame && element.type !== 'arrow' && container?.type !== 'arrow' && !holds(boundsOf(frame), middleOf(own))) return 'apart';
  if (isInked(element)) {
    const ground = groundOf(element, sight);
    if (ground !== null && isSameColor(element.strokeColor, ground)) return 'around';
  }
  if (isText || element.type === 'image') {
    const at = place(element.id);
    // What a frame cuts off covers nothing beside it.
    const isInSight = ({ element: { frameId } }: Fill) => !frameId || !find.has(frameId) || contains(boundsOf(find.get(frameId)!), own);
    if (fillsAt(middleOf(own)).some(fill => fill.place > at && isInSight(fill) && isUnder(own, fill))) return 'around';
  }
  return null;
}

import { type Box, boundsOf, contains, middleOf, union } from '../geometry/box.ts';
import type { Side } from '../geometry/place.ts';
import { roughMeter } from '../geometry/text.ts';
import { canHoldText } from '../schema/defaults.ts';
import { type Near, nearIn } from '../schema/near.ts';
import { type DrawingOp, applyOps } from '../schema/ops.ts';
import type { ArrowElement, Drawing, DrawingElement, Point, TextElement } from '../schema/types.ts';
import { DEFAULT_STYLE, newText } from './create.ts';
import { textOps } from './edit.ts';

/** What a change was aimed at: the same change to a drawing that went on since lands where that is by then. */
export interface Aim {
  /** What the change places, or whose words it writes. */
  readonly id: string;
  readonly of: readonly string[];
  /** Beside or inside it; `around` all of them; `on` it, for the words of a shape. */
  readonly side: Side | 'around' | 'on';
  /** Where that was; left out for what the same change makes. */
  readonly box?: Box;
}

const given = new WeakMap<readonly DrawingOp[], readonly Aim[]>();
/** Notes on ops what they were aimed at, which the ops themselves do not say; `aimsOf` finds where that was. */
export function withAims<Ops extends readonly DrawingOp[]>(ops: Ops, aims: readonly Aim[]): Ops {
  if (aims.length) given.set(ops, aims);
  return ops;
}

const isPlacing = (op: DrawingOp): op is Extract<DrawingOp, { readonly op: 'update' }> => op.op === 'update' && ('x' in op.set || 'y' in op.set);
const labelOf = (element: DrawingElement | undefined): string | null => (element?.type === 'text' ? element.containerId : null);
const boxAroundAll = (near: Near, ids: readonly string[]) => union(ids.flatMap(id => (near.find(id) ? [boundsOf(near.find(id)!)] : [])));

/** Gives each what it is aimed at a place, where the drawing has that; `after` is the drawing with the change. */
function boxed(near: Near, aims: readonly Aim[], after: () => Drawing): readonly Aim[] {
  let then: Near | undefined;
  return aims.map(aim => {
    if (aim.box) return aim;
    const box = aim.side === 'around' ? boxAroundAll((then ??= nearIn(after())), aim.of) : near.find(aim.of[0]) && boundsOf(near.find(aim.of[0])!);
    return box ? { ...aim, box } : aim;
  });
}

/** Aims of what waits on, once the rest of the change is on the drawing: what that made has a place now. */
export const settledAims = (drawing: Drawing, ops: readonly DrawingOp[], aims: readonly Aim[]): readonly Aim[] => boxed(nearIn(drawing), aims, () => applyOps(drawing, ops, { lenient: true }).drawing);

/** What ops for `drawing` are aimed at: what was said of them where they were `made`, what is in a frame, and what words stand on. */
export function aimsOf(drawing: Drawing, ops: readonly DrawingOp[], made = ops): readonly Aim[] {
  const near = nearIn(drawing);
  const said = given.get(made) ?? [];
  const known = new Set(said.map(({ id }) => id));
  const inFrame = (id: string, element: DrawingElement | undefined, frameId: string | null | undefined): Aim[] => {
    if (!frameId || known.has(id) || labelOf(element) || element?.type === 'arrow') return [];
    known.add(id);
    return [{ id, of: [frameId], side: 'inside' }];
  };
  const found = ops.flatMap((op): Aim[] => {
    if (op.op === 'add') return op.elements.flatMap(element => inFrame(element.id, element, element.frameId));
    if (op.op !== 'update') return [];
    const element = near.find(op.id);
    const container = op.set.originalText ? labelOf(element) : null;
    if (container && !known.has(op.id)) {
      known.add(op.id);
      return [{ id: op.id, of: [container], side: 'on' }];
    }
    return isPlacing(op) && element?.frameId && op.set.frameId === undefined ? inFrame(op.id, element, element.frameId) : [];
  });
  return boxed(near, [...said, ...found], () => applyOps(drawing, ops, { lenient: true }).drawing);
}

const isSameSize = (a: Box, b: Box) => Math.abs(a.width - b.width) < 1e-6 && Math.abs(a.height - b.height) < 1e-6;

/** How far what was put beside or in a box goes with it. */
function shiftBy(side: Side, was: Box, is: Box, own: Box | null): Point {
  const [[fromX, fromY], [toX, toY]] = [middleOf(was), middleOf(is)];
  switch (side) {
    case 'right':
      return [is.x + is.width - was.x - was.width, toY - fromY];
    case 'left':
      return [is.x - was.x, toY - fromY];
    case 'bottom':
      return [toX - fromX, is.y + is.height - was.y - was.height];
    case 'top':
      return [toX - fromX, is.y - was.y];
    case 'inside': {
      if (isSameSize(was, is) || !own) return [is.x - was.x, is.y - was.y];
      // Made larger or smaller, it leaves what is in it where that is, as long as it holds it.
      if (contains(is, own)) return [0, 0];
      const within = (at: number, size: number, from: number, room: number) => (size > room ? from + (room - size) / 2 : Math.max(from, Math.min(from + room - size, at)));
      return [within(own.x, own.width, is.x, is.width) - own.x, within(own.y, own.height, is.y, is.height) - own.y];
    }
  }
}

export interface Aimed {
  readonly ops: readonly DrawingOp[];
  readonly aims: readonly Aim[];
  /** The label that has the words by now, by the id of the one they were written for. */
  readonly renamed: ReadonlyMap<string, string>;
}
const NONE: ReadonlyMap<string, string> = new Map();

/** The same ops for the drawing as it is by now, relative to what they were aimed at, and that as it is by now. */
export function aimedAnew(drawing: Drawing, ops: readonly DrawingOp[], aims: readonly Aim[]): Aimed {
  const near = nearIn(drawing);
  const isSame = ({ of, box, side }: Aim) => side !== 'on' && side !== 'around' && box !== undefined && (!near.find(of[0]) || isSameBox(boundsOf(near.find(of[0])!), box));
  if (aims.every(aim => (aim.side === 'on' ? near.find(aim.id) !== undefined : aim.box === undefined || isSame(aim)))) return { ops, aims, renamed: NONE };

  const byId = new Map(aims.map(aim => [aim.id, aim]));
  const made = new Map(ops.flatMap(op => (op.op === 'add' ? op.elements.map(element => [element.id, element] as const) : [])));
  const placed = new Map<string, Readonly<Record<string, unknown>>>();
  for (const op of ops) if (isPlacing(op)) placed.set(op.id, { ...placed.get(op.id), ...op.set });
  const isMoved = (id: string) => made.has(id) || placed.has(id);
  const elementOf = (id: string) => {
    const element = made.get(id) ?? near.find(id);
    return element && ({ ...element, ...placed.get(id) } as DrawingElement);
  };
  const shifts = new Map<string, Point>();
  const shiftOf = (id: string): Point => {
    const known = shifts.get(id);
    if (known) return known;
    // Ends what goes around in a circle.
    shifts.set(id, [0, 0]);
    const [aim, element] = [byId.get(id), elementOf(id)];
    let shift: Point = [0, 0];
    if (aim && aim.side !== 'on' && aim.side !== 'around') {
      const [of] = aim.of;
      const target = near.find(of);
      if (isMoved(of)) shift = shiftOf(of);
      else if (aim.box && target) shift = shiftBy(aim.side, aim.box, boundsOf(target), element ? boundsOf(element) : null);
    } else if (isMoved(id) && labelOf(element)) shift = shiftOf(labelOf(element)!);
    else if (isMoved(id) && element?.type === 'arrow') {
      const { startBinding, endBinding } = element as ArrowElement;
      const [from, to] = [startBinding, endBinding].map(end => (end && isMoved(end.elementId) ? shiftOf(end.elementId) : null));
      if (from && to && from[0] === to[0] && from[1] === to[1]) shift = from;
    }
    shifts.set(id, shift);
    return shift;
  };

  let isOther = false;
  const renamed = new Map<string, string>();
  let next = ops.flatMap((op): readonly DrawingOp[] => {
    if (op.op === 'add') {
      const elements = op.elements.map(element => {
        const [dx, dy] = shiftOf(element.id);
        return dx || dy ? { ...element, x: element.x + dx, y: element.y + dy } : element;
      });
      if (elements.every((element, i) => element === op.elements[i])) return [op];
      isOther = true;
      return [{ ...op, elements }];
    }
    if (op.op !== 'update') return [op];
    const words = op.set.originalText;
    const aim = byId.get(op.id);
    if (words && aim?.side === 'on' && !near.find(op.id)) {
      const again = writtenAnew(drawing, near, op, aim.of[0], words);
      if (!again) return [op];
      isOther = true;
      renamed.set(op.id, again.id);
      return again.ops;
    }
    const [dx, dy] = isPlacing(op) ? shiftOf(op.id) : [0, 0];
    if (!dx && !dy) return [op];
    isOther = true;
    return [{ ...op, set: { ...op.set, ...(typeof op.set.x === 'number' ? { x: op.set.x + dx } : {}), ...(typeof op.set.y === 'number' ? { y: op.set.y + dy } : {}) } }];
  });
  const around = aims.filter(({ side, box }) => side === 'around' && box);
  if (around.length) {
    const then = nearIn(applyOps(drawing, next, { lenient: true }).drawing);
    for (const { id, of, box: was } of around) {
      const is = boxAroundAll(then, of);
      if (!is || isSameBox(is, was!)) continue;
      isOther = true;
      const wider = (element: DrawingElement) => ({ ...element, x: element.x + is.x - was!.x, y: element.y + is.y - was!.y, width: element.width + is.width - was!.width, height: element.height + is.height - was!.height });
      next = next.map(op => (op.op === 'add' && op.elements.some(each => each.id === id) ? { ...op, elements: op.elements.map(each => (each.id === id ? wider(each) : each)) } : op));
    }
  }
  if (!isOther) return { ops, aims, renamed };
  const after = around.length ? nearIn(applyOps(drawing, next, { lenient: true }).drawing) : null;
  return {
    ops: next,
    renamed,
    aims: aims.map(given => {
      const aim = renamed.has(given.id) ? { ...given, id: renamed.get(given.id)! } : given;
      const box = !aim.box ? null : aim.side === 'around' ? boxAroundAll(after!, aim.of) : near.find(aim.of[0]) ? boundsOf(near.find(aim.of[0])!) : null;
      return box ? { ...aim, box } : aim;
    }),
  };
}

const isSameBox = (a: Box, b: Box) => isSameSize(a, b) && Math.abs(a.x - b.x) < 1e-6 && Math.abs(a.y - b.y) < 1e-6;

/** New words for a label that is gone, on the shape it was on: in the label that has by now, or in one of its own. */
function writtenAnew(drawing: Drawing, near: Near, op: Extract<DrawingOp, { readonly op: 'update' }>, on: string, words: string): { readonly id: string; readonly ops: readonly DrawingOp[] } | null {
  const container = near.find(on);
  if (!container || !canHoldText(container)) return null;
  const label = near.on(on).find(id => labelOf(near.find(id)) === on);
  if (label) return { id: label, ops: [{ op: 'update', id: label, set: { originalText: words, text: words }, ...(op.wordsBefore !== undefined ? { wordsBefore: op.wordsBefore } : {}) }] };
  let id = `${op.id}-again`;
  while (near.get(id)) id += '+';
  return { id, ops: textOps(drawing, on, words, roughMeter, (shape): TextElement => ({ ...newText(words, { x: 0, y: 0 }, DEFAULT_STYLE, shape), id })) };
}

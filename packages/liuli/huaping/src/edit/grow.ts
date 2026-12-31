import { bindTo, isBindable } from '../geometry/binding.ts';
import { boundsOf, centerOf } from '../geometry/box.ts';
import type { TextMeter } from '../geometry/text.ts';
import { nearIn } from '../schema/near.ts';
import { type DrawingOp, applyOps } from '../schema/ops.ts';
import type { Drawing, DrawingElement, Point } from '../schema/types.ts';
import { placeBeside } from '../geometry/place.ts';
import { type Style, newId, newLinear, newSeed } from './create.ts';
import { addOps } from './edit.ts';

const GROWS: ReadonlySet<string> = new Set(['rectangle', 'diamond', 'ellipse', 'stickynote']);

/** Whether a shape offers a next one beside it. */
export const canGrow = (element: DrawingElement) => GROWS.has(element.type) && !element.locked;

const sideOf = ([x, y]: Point) => (x > 0 ? 'right' : x < 0 ? 'left' : y > 0 ? 'bottom' : 'top');

/** The shape an arrow leads here from: where Shift+Tab goes back to. */
export function grownFrom(drawing: Drawing, id: string): string | null {
  const present = new Set(drawing.elements.filter(({ isDeleted }) => !isDeleted).map(element => element.id));
  const into = [...drawing.elements].reverse().find(element => element.type === 'arrow' && !element.isDeleted && element.endBinding?.elementId === id && element.startBinding !== null && present.has(element.startBinding.elementId));
  return into?.type === 'arrow' ? into.startBinding!.elementId : null;
}

/** The shape an arrow leads to from here, where Tab goes; the one after `last` when that is one of several. */
export function grownTo(drawing: Drawing, id: string, last: string | null = null): string | null {
  const present = new Set(drawing.elements.filter(({ isDeleted }) => !isDeleted).map(element => element.id));
  const next = drawing.elements.flatMap(element => (element.type === 'arrow' && !element.isDeleted && element.startBinding?.elementId === id && element.endBinding && element.endBinding.elementId !== id && present.has(element.endBinding.elementId) ? [element.endBinding.elementId] : []));
  return next[(last === null ? -1 : next.indexOf(last)) + 1] ?? next[0] ?? null;
}

/** The way a diagram runs into a shape, along the arrow that leads there. */
export function flowInto(drawing: Drawing, id: string): Point | null {
  const from = grownFrom(drawing, id);
  const [a, b] = [from, id].map(own => drawing.elements.find(element => element.id === own));
  if (!a || !b) return null;
  const [dx, dy] = [centerOf(b)[0] - centerOf(a)[0], centerOf(b)[1] - centerOf(a)[1]];
  return Math.abs(dx) >= Math.abs(dy) ? [Math.sign(dx) || 1, 0] : [0, Math.sign(dy)];
}

/** Keep the order of the picks even when the second shape is behind the first. */
export function connection(drawing: Drawing, selected: ReadonlySet<string>): readonly [DrawingElement, DrawingElement] | null {
  if (selected.size !== 2) return null;
  const near = nearIn(drawing);
  const [from, to] = [...selected].map(near.get);
  if (!from || !to || from.locked || to.locked || !isBindable(from) || !isBindable(to)) return null;
  const joined = near.on(from.id).some(id => {
    const arrow = near.get(id);
    return arrow?.type === 'arrow' && (arrow.startBinding?.elementId === to.id || arrow.endBinding?.elementId === to.id);
  });
  return joined ? null : [from, to];
}

export function arrowBetween(from: DrawingElement, to: DrawingElement, style: Style): DrawingElement {
  const start = centerOf(from);
  const end = centerOf(to);
  return {
    ...newLinear('arrow', [start, end], style),
    startBinding: bindTo(from, start, 'orbit', style.elbowed),
    endBinding: bindTo(to, end, 'orbit', style.elbowed),
  } as DrawingElement;
}

/** The next shape of a diagram: like `id`, without its words, on one side of it and joined by an arrow. */
export function growOps(drawing: Drawing, id: string, side: Point, style: Style, meter: TextMeter): { readonly ops: DrawingOp[]; readonly madeId: string } | null {
  const from = drawing.elements.find(element => element.id === id && !element.isDeleted);
  if (!from) return null;
  const { x, y } = placeBeside(drawing.elements, from, sideOf(side), boundsOf(from));
  const seed = newSeed();
  const { customData: _own, ...look } = from as DrawingElement & { customData?: unknown };
  const made = { ...look, id: newId(), seed, versionNonce: seed, version: 1, index: null, link: null, groupIds: [], boundElements: null, x, y } as DrawingElement;
  const arrow = arrowBetween(from, made, { ...style, strokeColor: from.strokeColor, strokeWidth: from.strokeWidth, roughness: from.roughness, strokeStyle: 'solid', opacity: from.opacity, startArrowhead: null, endArrowhead: 'arrow' });
  const shape = addOps(drawing, [made], meter);
  const { drawing: next } = applyOps(drawing, shape);
  return { ops: [...shape, ...addOps(next, [arrow], meter)], madeId: made.id };
}

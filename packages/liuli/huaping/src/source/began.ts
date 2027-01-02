import { nearIn } from '../schema/near.ts';
import { withoutEdits } from '../schema/originals.ts';
import { type Applied, type DrawingOp, applyOps, isSameValue } from '../schema/ops.ts';
import type { Drawing, DrawingElement } from '../schema/types.ts';

/** How what a step touched was before it: of the rest nothing is kept, and nothing has to be looked at. */
export interface Began {
  /** Null for what was not there. */
  readonly was: Map<string, DrawingElement | null>;
  readonly background: string;
  readonly unread: Drawing['unreadFields'];
  /** What was there has gone to another place in the order, or was taken off: whether all is as it was is not known then. */
  isMoved: boolean;
}

export const beginning = ({ appState, unreadFields }: Drawing): Began => ({ was: new Map(), background: appState.viewBackgroundColor, unread: unreadFields, isMoved: false });

/** The step goes on with this change of `before`. */
export function goOn(began: Began, before: Drawing, { touched, inverse }: Pick<Applied, 'touched' | 'inverse'>): void {
  const { was } = began;
  const near = nearIn(before);
  for (const id of touched) if (!was.has(id)) was.set(id, near.find(id) ?? null);
  began.isMoved ||= inverse.some(op => (op.op === 'reorder' ? op.ids.some(id => was.get(id)) : op.op === 'add' && op.elements.some(({ id }) => was.get(id))));
}

/** The same for a step that is on the drawing already, from what takes it back, newest first. */
export function beganBefore(drawing: Drawing, inverses: readonly (readonly DrawingOp[])[]): Began {
  const ops = inverses.flat();
  const back = applyOps(drawing, ops, { lenient: true });
  const began = beginning(withoutEdits(drawing, back.drawing, inverses));
  goOn(began, back.drawing, { touched: back.touched, inverse: ops });
  return began;
}

/** What adding and taking away again leaves of a number; far less than can be seen. */
const DUST = 1e-7;
/** Whether two values are the same but for how their numbers were rounded. */
export function isNearValue(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true;
  if (typeof a === 'number' && typeof b === 'number') return Math.abs(a - b) < DUST;
  if (typeof a !== 'object' || typeof b !== 'object' || a === null || b === null || Array.isArray(a) !== Array.isArray(b)) return false;
  const [from, to] = [a, b] as readonly Readonly<Record<string, unknown>>[];
  const keys = Object.keys(from);
  return keys.length === Object.keys(to).length && keys.every(key => key in to && isNearValue(from[key], to[key]));
}

/** What a drawing counts and makes itself. */
const OWN: ReadonlySet<string> = new Set(['version', 'versionNonce', 'updated', 'index', 'boundElements']);
/** What moving, turning and scaling reckon with. In all else a small number may mean something. */
const GEOMETRY: ReadonlySet<string> = new Set(['x', 'y', 'width', 'height', 'angle', 'points', 'startBinding', 'endBinding', 'fixedSegments', 'crop', 'fontSize']);
function differs(a: DrawingElement, b: DrawingElement, isRounded = false): string[] {
  const [from, to] = [a, b] as unknown as readonly Readonly<Record<string, unknown>>[];
  return [...new Set([...Object.keys(from), ...Object.keys(to)])].filter(key => !OWN.has(key) && !(isRounded && GEOMETRY.has(key) ? isNearValue : isSameValue)(from[key] ?? null, to[key] ?? null));
}

/** When all is as it was before the step, the ops that take away what rounding left; null when something of the step is left, or may be. */
export function leftOf({ was, background, unread, isMoved }: Began, drawing: Drawing): readonly DrawingOp[] | null {
  if (isMoved || background !== drawing.appState.viewBackgroundColor || !isSameValue(unread ?? null, drawing.unreadFields ?? null)) return null;
  const near = nearIn(drawing);
  const rounded: [DrawingElement, DrawingElement][] = [];
  for (const [id, old] of was) {
    const now = near.find(id) ?? null;
    if (old === now) continue;
    if (!old || !now || differs(old, now, true).length) return null;
    rounded.push([old, now]);
  }
  return rounded.flatMap(([old, now]): DrawingOp[] => {
    const keys = differs(old, now);
    return keys.length ? [{ op: 'update', id: old.id, set: Object.fromEntries(keys.map(key => [key, (old as unknown as Readonly<Record<string, unknown>>)[key] ?? null])) }] : [];
  });
}

/** Whether ops that take something back set all to what it is. */
export const amountsToNothing = (inverse: readonly DrawingOp[]): boolean => inverse.every(op => op.op === 'update' && isSameValue(op.set, op.expect));

import { type DrawingOp, isSameValue } from '../schema/ops.ts';
import type { Drawing, DrawingElement, Problem } from '../schema/types.ts';

/** What changes when an element only goes where another goes. */
const FOLLOWS: ReadonlySet<string> = new Set(['x', 'y', 'width', 'height', 'points', 'text', 'startBinding', 'endBinding', 'containerId', 'frameId']);
/** What the drawing keeps itself. */
const KEPT: ReadonlySet<string> = new Set(['version', 'versionNonce', 'updated', 'index', 'boundElements']);

/** What an element is on or in, or goes with. */
function holdersOf(element: DrawingElement, elements: readonly DrawingElement[]): string[] {
  const { groupIds } = element;
  return [
    ...(element.type === 'arrow' ? [element.startBinding?.elementId, element.endBinding?.elementId] : element.type === 'text' ? [element.containerId] : []),
    element.frameId,
    ...(groupIds.length ? elements.filter(other => other !== element && other.groupIds.some(id => groupIds.includes(id))).map(({ id }) => id) : []),
  ].filter(id => typeof id === 'string');
}

/**
 * An element that somebody locked meanwhile, as `isNew` tells, and that ops would change or take off. One that only goes
 * along with its shape, its frame or its group does not count: that is how locked elements move. An agent's ops
 * neither unlock anything nor change the words on a locked shape.
 */
export function lockedSince(before: Drawing, after: Drawing, ops: readonly DrawingOp[], isNew: (id: string) => boolean, isAgents = false): DrawingElement | null {
  const old = new Map(before.elements.map(element => [element.id, element]));
  const isHeld = (element: DrawingElement | undefined) => element !== undefined && element.locked && !element.isDeleted && isNew(element.id);
  const shapeOf = (element: DrawingElement) => (isAgents && element.type === 'text' && element.containerId ? old.get(element.containerId) : undefined);
  const locked = before.elements.filter(element => !element.isDeleted && (isHeld(element) || isHeld(shapeOf(element))));
  if (!locked.length) return null;
  const labeled = isAgents ? after.elements.find(element => !old.has(element.id) && !element.isDeleted && isHeld(shapeOf(element))) : undefined;
  if (labeled) return shapeOf(labeled)!;
  const find = new Map(after.elements.map(element => [element.id, element]));
  const ordered = new Set(ops.flatMap(op => (op.op === 'reorder' ? op.ids : [])));
  for (const element of locked) {
    const now = find.get(element.id) as Record<string, unknown> | undefined;
    if (!now || ordered.has(element.id)) return element;
    if ((now as unknown) === element) continue;
    const was = element as unknown as Record<string, unknown>;
    const changed = [...new Set([...Object.keys(was), ...Object.keys(now)])].filter(key => !KEPT.has(key) && !isSameValue(was[key] ?? null, now[key] ?? null));
    if (!changed.length || (!isAgents && changed.includes('locked'))) continue;
    if (!changed.every(key => FOLLOWS.has(key)) || !holdersOf(element, before.elements).some(id => find.get(id) !== old.get(id))) return element;
  }
  return null;
}

export const lockedProblem = ({ id }: DrawingElement): Problem => ({ code: 'LOCKED_ELEMENT', message: `"${id}" was locked since.`, elementId: id });

export const lockedForAgents = (id: string): Problem => ({ code: 'LOCKED_ELEMENT', message: `"${id}" is locked. The person has to unlock it before you can change it.`, elementId: id });

import { ghostOf, ridersIn } from './ghost.ts';
import { type DrawingOp, applyOps } from '../schema/ops.ts';
import type { ArrowElement, Binding, Drawing, DrawingElement } from '../schema/types.ts';
import type { AimedSuggestion, SuggestionAnswer } from './types.ts';

const endsOf = ({ startBinding, endBinding }: ArrowElement) => [startBinding, endBinding].flatMap(end => (end ? [end.elementId] : []));

/** The elements that ops make, change, take off or put elsewhere. */
export const idsIn = (ops: readonly DrawingOp[]): string[] => ops.flatMap(op => (op.op === 'add' ? op.elements.map(({ id }) => id) : op.op === 'update' ? [op.id] : 'ids' in op ? op.ids : []));

/**
 * What of a suggestion changes the elements that are `picked`, given what it does. Their labels go along, and what is in a frame moves with
 * it or stays with it. An arrow already there is left as it is, but for following its shapes when the part is applied.
 */
function partOf(drawing: Drawing, { ops }: AimedSuggestion, picked: ReadonlySet<string>): DrawingOp[] {
  const whole = applyOps(drawing, ops, { lenient: true }).drawing;
  const there = new Set(drawing.elements.map(({ id }) => id));
  const both: readonly DrawingElement[] = [...drawing.elements, ...whole.elements];
  const kept = new Set(picked);
  // A new arrow without one of the shapes it came for would end on bare paper.
  for (const element of both) if (element.type === 'arrow' && !there.has(element.id) && endsOf(element).some(end => !there.has(end) && !picked.has(end))) kept.delete(element.id);
  for (const element of both) if (element.type === 'text' && element.containerId && kept.has(element.containerId)) kept.add(element.id);

  const riders = ridersIn(new Map(drawing.elements.map(element => [element.id, element])), new Map(whole.elements.map(element => [element.id, element])));

  // What only comes off another because that one goes stays on it where that one stays.
  const spared = new Set(ops.flatMap(op => (op.op === 'delete' ? op.ids.filter(id => !kept.has(id)) : [])));
  const now = new Map(drawing.elements.map(element => [element.id, element]));
  const isLeft = (id: string, key: string) => {
    const element = now.get(id) as Record<string, unknown> | undefined;
    const holder = key === 'startBinding' || key === 'endBinding' ? (element?.[key] as Binding | null | undefined)?.elementId : key === 'frameId' || key === 'containerId' ? element?.[key] : undefined;
    return typeof holder === 'string' && spared.has(holder);
  };

  const pictures = new Set(whole.elements.map(element => (element.type === 'image' && kept.has(element.id) ? element.fileId : null)));
  const part = ops.flatMap((op): DrawingOp[] => {
    switch (op.op) {
      case 'add': {
        const elements = op.elements.filter(({ id }) => kept.has(id));
        return elements.length ? [{ ...op, elements }] : [];
      }
      case 'update': {
        const ridden = riders.get(op.id);
        if (kept.has(op.id) || (ridden && kept.has(ridden))) {
          const isAsked = (key: string) => (ridden && (key === 'x' || key === 'y') ? kept.has(ridden) : kept.has(op.id));
          const set = Object.fromEntries(Object.entries(op.set).filter(([key, value]) => isAsked(key) && (value !== null || !isLeft(op.id, key))));
          return Object.keys(set).length ? [{ ...op, set }] : [];
        }
        // What a kept frame takes in belongs to the frame's own change.
        const { frameId } = op.set;
        return frameId && kept.has(frameId) ? [{ op: 'update', id: op.id, set: { frameId } }] : [];
      }
      case 'delete':
      case 'reorder': {
        const ids = op.ids.filter(id => kept.has(id));
        return ids.length ? [{ ...op, ids }] : [];
      }
      case 'add-files': {
        const files = Object.fromEntries(Object.entries(op.files).filter(([id]) => pictures.has(id)));
        return Object.keys(files).length ? [{ op: 'add-files', files }] : [];
      }
      case 'background':
        return [];
    }
  });
  return part;
}

/** What ops do besides what `taken`, a part of them, does. */
function without(ops: readonly DrawingOp[], taken: readonly DrawingOp[]): DrawingOp[] {
  const [added, deleted, moved] = [new Set<string>(), new Set<string>(), new Set<string>()];
  const set = new Map<string, Set<string>>();
  for (const op of taken)
    if (op.op === 'add') for (const { id } of op.elements) added.add(id);
    else if (op.op === 'update') set.set(op.id, new Set([...(set.get(op.id) ?? []), ...Object.keys(op.set)]));
    else if (op.op === 'delete' || op.op === 'reorder') for (const id of op.ids) (op.op === 'delete' ? deleted : moved).add(id);
  const left = ops.flatMap((op): DrawingOp[] => {
    if (op.op === 'add') {
      const elements = op.elements.filter(({ id }) => !added.has(id));
      return elements.length ? [{ ...op, elements }] : [];
    }
    if (op.op === 'update') {
      const rest = Object.fromEntries(Object.entries(op.set).filter(([key]) => !set.get(op.id)?.has(key)));
      return Object.keys(rest).length ? [{ ...op, set: rest }] : [];
    }
    if (op.op !== 'delete' && op.op !== 'reorder') return [op];
    const ids = op.ids.filter(id => !(op.op === 'delete' ? deleted : moved).has(id));
    return ids.length ? [{ ...op, ids }] : [];
  });
  const shown = new Set(left.flatMap((op): readonly object[] => (op.op === 'add' ? op.elements : op.op === 'update' ? [op.set] : [])).map(each => (each as { readonly fileId?: string | null }).fileId));
  return left.flatMap((op): DrawingOp[] => {
    if (op.op !== 'add-files') return [op];
    const files = Object.fromEntries(Object.entries(op.files).filter(([id]) => shown.has(id)));
    return Object.keys(files).length ? [{ op: 'add-files', files }] : [];
  });
}

/** A suggestion as it was answered in part. */
export interface Split {
  readonly part: readonly DrawingOp[];
  /** What waits on, empty when that is nothing. The background is always in it: no id names it. */
  readonly rest: readonly DrawingOp[];
  /** The elements whose changes the part is about, as a person counts them. */
  readonly ids: readonly string[];
}

/** Takes the changes to `only` these elements out of a suggestion; null when it has none. A new arrow goes with a new shape that is turned down. */
export function split(drawing: Drawing, suggestion: AimedSuggestion, answer: SuggestionAnswer, only: readonly string[]): Split | null {
  const { ops } = suggestion;
  const { ids: all, put, gone } = ghostOf(drawing, suggestion);
  // A label names its shape's change, and is nothing without it.
  const shapes = new Map([...drawing.elements, ...put, ...gone].flatMap(element => (element.type === 'text' && element.containerId ? [[element.id, element.containerId] as const] : [])));
  const named = new Set(only.flatMap(id => [id, shapes.get(id) ?? id]));
  const picked = all.filter(id => named.has(id));
  if (!picked.length) return null;
  const isNew = new Set(all.filter(id => !drawing.elements.some(each => each.id === id)));
  const goesToo = (id: string) => {
    const element = put.find(each => each.id === id);
    return isNew.has(id) && element?.type === 'arrow' && endsOf(element).some(end => isNew.has(end) && named.has(end));
  };
  const turned = answer === 'reject' ? all.filter(id => named.has(id) || goesToo(id)) : picked;
  if (answer === 'accept') {
    const part = partOf(drawing, suggestion, new Set(picked));
    if (!part.length) return null;
    const known = new Set(all);
    const now = new Map(drawing.elements.map(element => [element.id, element]));
    // An arrow that only follows does so by itself, with each part.
    const rest = without(ops, part).filter(op => op.op !== 'update' || known.has(op.id) || now.get(op.id)?.type !== 'arrow');
    return { part, rest, ids: picked.filter(id => idsIn(part).includes(id) || part.some(op => op.op === 'update' && shapes.get(op.id) === id)) };
  }
  const other = new Set(all.filter(id => !turned.includes(id)));
  const rest = [...partOf(drawing, suggestion, other), ...ops.filter(({ op }) => op === 'background')];
  return { part: without(ops, rest), rest, ids: turned };
}

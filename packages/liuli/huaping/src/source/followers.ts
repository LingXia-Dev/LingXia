import { reframed, settled, withParts } from '../edit/edit.ts';
import { laidOut, roughMeter } from '../geometry/text.ts';
import { type DrawingOp, applyOps, byHand, opsBetween, withWords } from '../schema/ops.ts';
import type { Drawing } from '../schema/types.ts';
import { awayFromFrame } from './late.ts';

const PLACE = ['type', 'x', 'y', 'width', 'height', 'angle'];
const WORDS = ['originalText', 'fontSize', 'fontFamily', 'lineHeight'];

/** The ops an app or an agent wrote, and what they leave out: which words they are to change, and what follows from their updates: new words wrapped in their shape, labels and arrows kept to a shape that moved, and nothing left in a frame it is outside of. */
export function withFollowers(drawing: Drawing, asked: readonly DrawingOp[]): readonly DrawingOp[] {
  if (!Array.isArray(asked) || !asked.some(op => op?.op === 'update' || op?.op === 'delete')) return asked;
  const given = byHand(drawing, asked);
  const applied = applyOps(drawing, given);
  const { drawing: next, problems } = applied;
  if (problems.length) return given;
  const ops = withWords(drawing, given);
  const said = new Map<string, Set<string>>();
  for (const op of ops) if (op.op === 'update') said.set(op.id, new Set([...(said.get(op.id) ?? []), ...Object.keys(op.set)]));
  const isSaid = (id: string, fields: readonly string[]) => fields.some(field => said.get(id)?.has(field));
  const isReworded = (id: string) => isSaid(id, WORDS) && !isSaid(id, ['width', 'height']);
  const changed = new Set<string>();
  const free = new Set<string>();
  const laid = new Set<string>();
  for (const element of next.elements) {
    if (element.isDeleted) continue;
    if (element.type === 'text' && isReworded(element.id)) {
      (element.containerId ? changed : free).add(element.id);
      laid.add(element.id);
      if (element.containerId) laid.add(element.containerId);
    }
    if (element.type !== 'arrow' && element.type !== 'text' && isSaid(element.id, PLACE)) {
      changed.add(element.id);
      laid.add(element.id);
    }
  }
  const away = awayFromFrame(drawing, applied);
  if (!laid.size && !away.size) return ops;
  const done = settled(next.elements, changed, roughMeter, drawing.elements);
  // What the ops do say about a label or an arrow stands.
  const elements = next.elements.map((element, i) => (element.type === 'text' && free.has(element.id) ? laidOut(element, roughMeter) : laid.has(element.id) || !said.has(element.id) ? done[i] : element));
  return [...ops, ...opsBetween(next, away.size ? reframed(elements, withParts(elements, away)) : elements)];
}

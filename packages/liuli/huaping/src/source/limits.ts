import { isLinear } from '../geometry/box.ts';
import { LIMITS } from '../schema/defaults.ts';
import { nearIn } from '../schema/near.ts';
import { writtenIn } from '../schema/ops.ts';
import type { Drawing, DrawingElement, Problem } from '../schema/types.ts';

export { LIMITS };

interface Size {
  /** About how much of the file it is. */
  readonly bytes: number;
  /** What a person or an app put in: the element itself, its words and points, not where it is or how it looks. */
  readonly content: number;
}

const NOTHING: Size = { bytes: 0, content: 0 };
const countOf = (elements: readonly DrawingElement[]) => elements.reduce((count, { isDeleted }) => count + (isDeleted ? 0 : 1), 0);

/** What an element takes in a file before its words and points, and what each of those adds; to write them out just to count would take longer than the change itself. */
const FRAME = 600;
const POINT = 16;

/** A box may bring a field of that name from a file, with anything in it. */
const pointsIn = (element: DrawingElement) => (element.type === 'freedraw' || isLinear(element) ? element.points.length : 0);

function sizeOf(element: DrawingElement | undefined): Size {
  // One that is deleted stays in the file for other apps alone: nobody could make room by taking it off.
  if (!element || element.isDeleted) return NOTHING;
  const words = writtenIn(element).length;
  const points = pointsIn(element);
  const data = element.customData ? JSON.stringify(element.customData).length : 0;
  return { bytes: FRAME + words * 2 + points * POINT + data, content: 1 + words + points + data };
}

const totals = new WeakMap<readonly DrawingElement[], Size>();

function totalOf({ elements }: Drawing): Size {
  let total = totals.get(elements);
  if (!total) {
    let [bytes, content] = [0, 0];
    for (const element of elements) {
      const size = sizeOf(element);
      bytes += size.bytes;
      content += size.content;
    }
    totals.set(elements, (total = { bytes, content }));
  }
  return total;
}

/** Counts a drawing that a change `touched` from what it was before, so that the next change need not count it all. */
function totalAfter(next: Drawing, before: Drawing, touched: ReadonlySet<string>): Size {
  const known = totals.get(next.elements);
  if (known) return known;
  let { bytes, content } = totalOf(before);
  const [old, now] = [nearIn(before), nearIn(next)];
  for (const id of touched) {
    const [was, is] = [sizeOf(old.find(id)), sizeOf(now.find(id))];
    bytes += is.bytes - was.bytes;
    content += is.content - was.content;
  }
  const total = { bytes, content };
  totals.set(next.elements, total);
  return total;
}

/** What the pictures on the drawing take; one no element shows any more is left out of the file. */
export function pictureBytes({ elements, files }: Drawing): number {
  if (!Object.keys(files).length) return 0;
  const shown = new Set(elements.map(element => (element.type === 'image' && !element.isDeleted ? element.fileId : null)));
  return Object.entries(files).reduce((sum, [id, file]) => sum + (shown.has(id) ? String(file.dataURL ?? '').length : 0), 0);
}

const inMegabytes = (bytes: number) => `${bytes / 1_000_000} MB`;

/** Whether a drawing, from a file say, takes in nothing more. */
export const isTooLarge = (drawing: Drawing): boolean =>
  totalOf(drawing).bytes > LIMITS.bytes || (drawing.elements.length > LIMITS.elements && countOf(drawing.elements) > LIMITS.elements) || pictureBytes(drawing) > LIMITS.pictureBytes;

/** What makes a drawing too large to stay quick on a phone. One that is already gets smaller, moves and is styled, but takes in nothing more. */
export function overLimit(next: Drawing, before: Drawing, touched: ReadonlySet<string>): Problem | null {
  const tooLarge = (message: string, elementId?: string): Problem => ({ code: 'TOO_LARGE', message, ...(elementId ? { elementId } : {}) });
  const was = totalOf(before);
  const now = totalAfter(next, before, touched);
  if (next.elements.length > LIMITS.elements && countOf(next.elements) > Math.max(LIMITS.elements, countOf(before.elements))) return tooLarge(`A drawing holds at most ${LIMITS.elements} elements.`);
  for (const id of touched) {
    const element = nearIn(next).find(id);
    if (!element || pointsIn(element) <= LIMITS.strokePoints) continue;
    const old = nearIn(before).find(id);
    if (!old || pointsIn(old) < pointsIn(element)) return tooLarge(`A stroke has at most ${LIMITS.strokePoints} points.`, element.id);
  }
  if (next.files !== before.files) {
    const pictures = pictureBytes(next);
    if (pictures > LIMITS.pictureBytes && pictures > pictureBytes(before)) return tooLarge(`The pictures of a drawing take at most ${inMegabytes(LIMITS.pictureBytes)}.`);
  }
  if (now.bytes <= LIMITS.bytes) return null;
  return now.bytes > was.bytes && now.content > was.content ? tooLarge(`A drawing holds at most ${inMegabytes(LIMITS.bytes)} without its pictures.`) : null;
}

import { type Box, boundsOf, middleOf, union } from '../geometry/box.ts';
import { type TextMeter, roughMeter } from '../geometry/text.ts';
import { parseDrawing, picturesMissing } from '../schema/parse.ts';
import { type DrawingOp, pictureId } from '../schema/ops.ts';
import type { Drawing, DrawingElement, DrawingFile, Point } from '../schema/types.ts';
import { addCopiesOps, copied, takenOffOps, withParts } from './edit.ts';
import { nearIn } from '../schema/near.ts';

/** What was copied, with its pictures. */
export interface Clip {
  readonly elements: readonly DrawingElement[];
  readonly files: Readonly<Record<string, DrawingFile>>;
  /** Something of what was copied could not be read. */
  readonly isPart?: boolean;
}

const CLIP_TYPES: ReadonlySet<unknown> = new Set(['excalidraw/clipboard', 'excalidraw-api/clipboard', 'excalidraw']);

export const clipOf = (drawing: Drawing, ids: Iterable<string>): Clip => clipWith(drawing, withParts(drawing.elements, ids));

/** What a cut puts on the clipboard, and takes off with `cutOps`: what goes with the elements too, and nothing locked. */
export function cutOf(drawing: Drawing, ids: Iterable<string>): Clip {
  const { find } = nearIn(drawing);
  const isFree = (id: string) => {
    const element = find(id);
    // A label is as free as its shape.
    return element !== undefined && !((element.type === 'text' && element.containerId ? find(element.containerId) : undefined) ?? element).locked;
  };
  return clipWith(drawing, new Set([...withParts(drawing.elements, [...ids].filter(isFree))].filter(isFree)));
}

/** Takes off exactly what the clip has; null when some of it is no longer what the clip has. */
export function cutOps(drawing: Drawing, clip: Clip): DrawingOp[] | null {
  const now = cutOf(drawing, clip.elements.map(({ id }) => id));
  const versions = ({ elements }: Clip) => elements.map(({ id, version }) => `${id} ${version}`).join();
  return versions(now) === versions(clip) ? takenOffOps(drawing, clip.elements.map(({ id }) => id)) : null;
}

function clipWith(drawing: Drawing, all: ReadonlySet<string>): Clip {
  const elements = drawing.elements.filter(({ id, isDeleted }) => all.has(id) && !isDeleted).map(element => (element.frameId && !all.has(element.frameId) ? { ...element, frameId: null } : element));
  const used = new Set(elements.map(element => (element.type === 'image' ? element.fileId : null)));
  return { elements, files: Object.fromEntries(Object.entries(drawing.files).filter(([id]) => used.has(id))) };
}

/** As text for the system clipboard, which other apps of the open scene format paste. */
export const clipText = ({ elements, files }: Clip): string => JSON.stringify({ type: 'excalidraw/clipboard', elements, files });

/** `clipText`, or null when it is longer than `most`, told without writing all of it. */
export function clipTextWithin(clip: Clip, most: number): string | null {
  let room = most;
  for (const file of Object.values(clip.files)) if ((room -= file.dataURL?.length ?? 0) < 0) return null;
  for (const element of clip.elements) if ((room -= JSON.stringify(element).length) < 0) return null;
  return clipText(clip);
}

/** Elements copied as text, here or in another app of the format; null for any other text. */
export function parseClip(text: string): Clip | null {
  if (!/^\s*\{/.test(text)) return null;
  let raw: unknown;
  try {
    raw = JSON.parse(text);
  } catch {
    return null;
  }
  const { type, elements, files } = raw as Record<string, unknown>;
  if (!CLIP_TYPES.has(type) || !Array.isArray(elements)) return null;
  const { drawing } = parseDrawing({ type: 'excalidraw', elements, files });
  const left = drawing?.elements.filter(({ isDeleted }) => !isDeleted) ?? [];
  if (!left.length) return null;
  const isPart = Boolean(drawing!.unreadElements?.length) || picturesMissing(drawing!).length > 0;
  return { elements: left, files: drawing!.files, ...(isPart ? { isPart } : {}) };
}

/** Puts a clip on the drawing around a point, and tells the ids to select. */
export function pasteOps(drawing: Drawing, clip: Clip, [x, y]: Point, meter: TextMeter = roughMeter): { readonly ops: DrawingOp[]; readonly ids: string[] } {
  const [cx, cy] = middleOf(union(clip.elements.map(boundsOf)) as Box);
  return copyInto(drawing, clip, x - cx, y - cy, meter);
}

export function copyInto(drawing: Drawing, clip: Clip, dx: number, dy: number, meter: TextMeter = roughMeter, prefix?: string) {
  // Two apps may have given one id to two pictures.
  const pictures = new Map<string, string>();
  const files: Record<string, DrawingFile> = {};
  const used = { ...drawing.files };
  for (const [was, file] of Object.entries(clip.files)) {
    const id = pictureId(was, file, used);
    pictures.set(was, id);
    if (used[id]) continue;
    files[id] = used[id] = id === was ? file : { ...file, id };
  }
  const elements = copied(clip.elements, clip.elements.map(({ id }) => id), dx, dy, prefix).map(element => (element.type === 'image' && element.fileId ? { ...element, fileId: pictures.get(element.fileId) ?? element.fileId } : element));
  return {
    ops: [...(Object.keys(files).length ? [{ op: 'add-files', files } as const] : []), ...addCopiesOps(drawing, elements, meter)],
    ids: elements.filter(element => !(element.type === 'text' && element.containerId)).map(({ id }) => id),
  };
}

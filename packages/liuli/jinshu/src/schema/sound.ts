import { isRecord } from './fields.ts';
import { isId } from './newIds.ts';
import type { JinshuDocument } from './types.ts';
import { loadDocument } from './validate.ts';
import { visitBlocks } from './visit.ts';

/** Each document looked at, to the one to work with. */
const soundOf = new WeakMap<JinshuDocument, JinshuDocument>();

/**
 * `doc` when each block, item, column and row has a well-formed id of its own, else a copy where each does, the
 * same for the page that draws it and the `applyOps` that edits it.
 */
export function soundDocument(doc: JinshuDocument): JinshuDocument {
  if (!isRecord(doc) || !Array.isArray(doc.blocks)) return doc;
  const known = soundOf.get(doc);
  if (known) return known;
  const ids = new Set<unknown>();
  let isSound = true;
  const look = ({ id }: Readonly<Record<string, unknown>>) => {
    if (!isId(id) || ids.has(id)) isSound = false;
    ids.add(id);
  };
  visitBlocks(doc.blocks, { block: look, nested: look });
  const sound = isSound ? doc : loadDocument(doc);
  soundOf.set(doc, sound);
  soundOf.set(sound, sound);
  return sound;
}

/** Notes that `next`, made from the sound `doc`, needs no look. */
export function keepSound(doc: JinshuDocument, next: JinshuDocument): JinshuDocument {
  if (soundOf.get(doc) === doc) soundOf.set(next, next);
  return next;
}

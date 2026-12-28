/**
 * A document with the Markdown file it stands in. The title of a link and a link definition are in the file and in no
 * block, so whatever is kept, moved, set aside, compared or brought back is this and never the document alone.
 */
import type { MarkdownOriginal } from '../schema/markdown.ts';
import type { JinshuDocument } from '../schema/types.ts';

export interface Content {
  readonly doc: JinshuDocument;
  /** Null for a JSON document, and for one that has been in no file yet. */
  readonly file: MarkdownOriginal | null;
}

const bares = new WeakMap<MarkdownOriginal, MarkdownOriginal>();
/** `content` as it goes to the device, without what only an undo asks of its file, as no draft outlives those. */
export function bareContent({ doc, file }: Content): Content {
  if (!file) return { doc, file };
  const bare = bares.get(file) ?? { text: file.text, segments: file.segments };
  bares.set(file, bare);
  return { doc, file: bare };
}

/** What the device gave back as one; undefined when it is none. A file it no longer has right is left out. */
export function storedContent(value: unknown): Content | undefined {
  const { doc, file } = (value !== null && typeof value === 'object' ? value : {}) as { readonly doc?: JinshuDocument; readonly file?: MarkdownOriginal | null };
  if (doc === null || typeof doc !== 'object' || !Array.isArray(doc.blocks)) return undefined;
  const isFile = file !== null && typeof file === 'object' && typeof file.text === 'string' && Array.isArray(file.segments);
  return { doc, file: isFile ? file : null };
}

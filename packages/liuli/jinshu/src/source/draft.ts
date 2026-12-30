/** The unsaved draft on the device: written whole now and then, and after each change what differs from that. */
import type { JinshuDocument, Suggestion } from '../schema/types.ts';
import type { TextSection } from '../internal/sections.ts';
import type { TextPatch } from '../internal/textPatch.ts';
import type { Aside, TypedText } from './aside.ts';
import { storedContent, type Content } from './content.ts';
import type { TypedOver, TypedSource } from './markdownMode.ts';
import type { UnfinishedUpload } from './uploads.ts';
import { newBlockId } from '../schema/helpers.ts';
import { applyDocDelta, documentDelta, patchSuggestions, suggestionsDelta, type DocDelta, type ListDelta } from './delta.ts';

/** What of a source is kept. */
export interface Draft {
  /** Absent when nothing of the document itself is unsaved: the stored one then opens. */
  readonly content?: Content;
  readonly baseVersion: string;
  readonly suggestions: readonly Suggestion[];
  /** The text of the stored file it started from. */
  readonly savedText?: string;
  /** The stored file was gone, or a conflict waited, when this draft was kept. */
  readonly compareContent?: true;
  /** The stored file was gone: this is all there is. */
  readonly isOnlyCopy?: true;
  /** What was sent to the store with no answer yet, each as it differs from `savedText`: found there, it is this draft's own. */
  readonly sent: readonly TextPatch[];
  /** The text in the open fields of each page. */
  readonly typed: readonly TypedText[];
  /** Markdown source that is not in the document yet. */
  readonly sources: readonly TypedSource[];
  /** Words that are in no document, until the person answers. */
  readonly asides: readonly Aside[];
  /** Files that blocks show from this device, or are to show, and that no store has. */
  readonly uploads: readonly UnfinishedUpload[];
  /** The source whose draft this is as it was opened, with nothing added. */
  readonly openedOf?: string;
  /** How far the source was with its edits; the same words at another point were written again. */
  readonly edits?: string;
}

/** Typed source as written: its sections and what it was typed over, each as it differs from the whole draft. */
interface WrittenSource {
  readonly id: string;
  /** Each part of what it was typed over is absent where the whole draft has it as it is. */
  readonly over: {
    readonly text?: string;
    readonly delta?: DocDelta;
    /** Instead of `delta`, when it shares too little with the draft. */
    readonly doc?: JinshuDocument;
    /** The text is not known. */
    readonly isAdrift?: boolean;
  };
  readonly sections: readonly TextSection[];
  readonly order: readonly string[];
}

/** The draft as last written whole. */
export interface WholeDraft extends Draft {
  /** Names this writing, so changes to an older one are not taken for changes to it. */
  readonly stamp: string;
  /** The source that wrote it. */
  readonly writer: string;
  readonly updatedAt: number;
}

type WrittenWhole = Omit<WholeDraft, 'sources'> & { readonly sources?: readonly WrittenSource[] };

/** What differs from the whole one. */
export interface DraftChanges {
  readonly since: string;
  readonly edits?: string | undefined;
  readonly updatedAt: number;
  readonly doc?: DocDelta;
  readonly suggestions?: ListDelta<Suggestion>;
  readonly typed: readonly TypedText[];
  readonly sent: readonly TextPatch[];
  readonly sources?: readonly WrittenSource[];
}

/** Under this many blocks a draft is always written whole. */
const FEW = 64;

const isSameList = <T>(a: readonly T[], b: readonly T[], isSame: (x: T, y: T) => boolean = Object.is) => a.length === b.length && a.every((entry, i) => isSame(entry, b[i]));

const isSameFile = (x: UnfinishedUpload, y: UnfinishedUpload) => x.blockId === y.blockId && x.src === y.src && x.over === y.over && x.by === y.by;

/** For each thing a draft holds, whether two drafts have the same. */
const SAME: { readonly [K in keyof Required<Draft>]: (a: Draft, b: Draft) => boolean } = {
  content: (a, b) => a.content?.doc === b.content?.doc && a.content?.file === b.content?.file,
  baseVersion: (a, b) => a.baseVersion === b.baseVersion,
  suggestions: (a, b) => a.suggestions === b.suggestions,
  savedText: (a, b) => a.savedText === b.savedText,
  compareContent: (a, b) => a.compareContent === b.compareContent,
  isOnlyCopy: (a, b) => a.isOnlyCopy === b.isOnlyCopy,
  sent: (a, b) => isSameList(a.sent, b.sent),
  typed: (a, b) => isSameList(a.typed, b.typed),
  sources: (a, b) => isSameList(a.sources, b.sources, (x, y) => x.id === y.id && x.over === y.over && x.sections === y.sections),
  asides: (a, b) => isSameList(a.asides, b.asides),
  uploads: (a, b) => isSameList(a.uploads, b.uploads, isSameFile),
  openedOf: (a, b) => a.openedOf === b.openedOf,
  // It says when the rest was written, and changes with it.
  edits: () => true,
};

/** Whether writing `b` after `a` would write the same. */
export const isSameDraft = (a: Draft | null | undefined, b: Draft | null | undefined): boolean => a === b || Boolean(a && b && Object.values(SAME).every(isSame => isSame(a, b)));

function writtenSource({ id, over, sections }: TypedSource, whole: JinshuDocument, known?: TypedSource): WrittenSource {
  const delta = over.doc === whole ? undefined : documentDelta(whole, over.doc);
  const had = new Set(known?.sections);
  return {
    id,
    over: {
      ...(over.text === undefined ? { isAdrift: true } : over.text === known?.over.text ? {} : { text: over.text }),
      ...(delta === null ? { doc: over.doc } : delta ? { delta } : {}),
    },
    sections: sections.filter(section => !had.has(section)),
    order: sections.map(section => section.id),
  };
}

function readSource({ id, over, sections: news, order }: WrittenSource, whole: JinshuDocument, known?: WrittenSource): TypedSource {
  const sections = new Map([...(known?.sections ?? []), ...news].map(section => [section.id, section]));
  const typedOver: TypedOver = { text: over.isAdrift ? undefined : (over.text ?? known?.over.text), doc: over.doc ?? (over.delta ? applyDocDelta(whole, over.delta) : whole) };
  return { id, over: typedOver, sections: order.flatMap(each => sections.get(each) ?? []) };
}

/** `whole` as it goes to the device. */
export const writtenWhole = ({ sources, ...draft }: WholeDraft): WrittenWhole => ({ ...draft, ...(draft.content && sources.length > 0 ? { sources: sources.map(source => writtenSource(source, draft.content!.doc)) } : {}) });

export const wholeDraft = (draft: Draft, writer: string): WholeDraft => ({ ...draft, writer, stamp: newBlockId('dr'), updatedAt: Date.now() });

/**
 * What to write for `draft` over `whole`; null when it is time to write it whole. That is once the blocks in the
 * changes, with the `written` ones since then, are as many as the document has: so neither kind outgrows the other.
 */
export function draftChanges(whole: WholeDraft, draft: Draft, written: number): DraftChanges | null {
  const [over, now] = [whole.content, draft.content];
  if (!over || !now || now.doc.blocks.length < FEW || !isSameList(whole.asides, draft.asides) || !isSameList(whole.uploads, draft.uploads)) return null;
  if (whole.baseVersion !== draft.baseVersion || whole.compareContent !== draft.compareContent || whole.isOnlyCopy !== draft.isOnlyCopy || over.file !== now.file || whole.savedText !== draft.savedText || whole.openedOf !== draft.openedOf) return null;
  const known = new Map(whole.sources.map(source => [source.id, source]));
  if (draft.sources.some(source => !known.has(source.id))) return null;
  const doc = over.doc === now.doc ? undefined : documentDelta(over.doc, now.doc);
  if (doc === null || (doc && written + doc.blocks.length > now.doc.blocks.length)) return null;
  const suggestions = suggestionsDelta(whole.suggestions, draft.suggestions);
  const sources = draft.sources.map(source => writtenSource(source, over.doc, known.get(source.id)));
  return { since: whole.stamp, edits: draft.edits, updatedAt: Date.now(), ...(doc ? { doc } : {}), ...(suggestions ? { suggestions } : {}), typed: draft.typed, sent: draft.sent, ...(sources.length > 0 ? { sources } : {}) };
}

/**
 * The draft as it was last written, from what is stored; the whole one alone when the changes are not to it.
 * `unread` holds the blocks of changes that are to it and do not fit.
 */
export function storedDraft(written: Partial<WrittenWhole>, changes: unknown): Partial<WholeDraft> & { readonly unread?: JinshuDocument['blocks'] } {
  const { sources: given = [], content, ...rest } = written;
  const over = storedContent(content);
  const whole = { ...rest, ...(over ? { content: over } : {}) };
  if (!over) return whole;
  const later = changes as Partial<DraftChanges> | null | undefined;
  try {
    if (!later || typeof later !== 'object' || later.since === undefined || later.since !== whole.stamp) return { ...whole, sources: given.map(source => readSource(source, over.doc)) };
    return {
      ...whole,
      content: { ...over, doc: later.doc ? applyDocDelta(over.doc, later.doc) : over.doc },
      suggestions: later.suggestions ? patchSuggestions(whole.suggestions ?? [], later.suggestions) : whole.suggestions,
      ...(later.edits !== undefined ? { edits: later.edits } : {}),
      typed: later.typed,
      sent: later.sent,
      sources: (later.sources ?? []).map(source => readSource(source, over.doc, given.find(({ id }) => id === source.id))),
      updatedAt: later.updatedAt,
    };
  } catch {
    const blocks = later?.doc?.blocks;
    return { ...whole, ...(Array.isArray(blocks) ? { unread: blocks } : {}) };
  }
}

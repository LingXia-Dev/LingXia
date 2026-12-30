/** What a Markdown file and its blocks were before, for a document that says again what it said: each text as what differs from the one after it. */
import { patched, patchOf, type TextPatch } from '../internal/textPatch.ts';
import type { MarkdownOriginalSegment } from './markdown.ts';
import { hashString } from './helpers.ts';

/** The bytes some blocks had. */
export interface BlockBytes {
  readonly ids: readonly string[];
  readonly text: string;
  /** The writing by hand they come from. */
  readonly hand?: string;
}

/** What is known of bytes without reading them: `key` tells apart what they say with the link definitions `refs`, null where that is not known. */
type Says = Omit<BlockBytes, 'text'> & { readonly refs: string; readonly key: string | null; readonly length: number };

export interface WholeFile {
  readonly text: string;
  readonly segments: readonly MarkdownOriginalSegment[];
  readonly hands?: Readonly<Record<string, string>>;
  /** Tells apart what it says. */
  readonly key: string;
}

/** A part of the file by its distance from the one before, which an edit elsewhere leaves as it is. */
interface Step extends Pick<MarkdownOriginalSegment, 'kind' | 'ids'> {
  readonly gap: number;
  readonly length: number;
}

interface StepsPatch {
  readonly from: number;
  readonly rest: number;
  readonly put: readonly Step[];
}

/** Newest first; the first stands whole, as what differs from nothing. */
type Chain<About> = readonly { readonly about: About; readonly patch: TextPatch }[];
type FileAbout = Pick<WholeFile, 'hands' | 'key'> & { readonly steps: StepsPatch };

export interface SourceMemory {
  /** By the first block, those changed last at the end. */
  readonly blocks: ReadonlyMap<string, Chain<Says>>;
  readonly files: Chain<FileAbout>;
}

export const NO_MEMORY: SourceMemory = { blocks: new Map(), files: [] };

/** The most that is kept, in characters and entries, of blocks and of whole files. Far more than the steps an undo can reach leave behind, short of a large file rewritten each time. */
const MOST_TEXT = 4_000_000;
const MOST_BLOCKS = 20_000;
const MOST_FILES = 2_000;
/** How much of what a block was is compared with text that is none of it. */
const MOST_LIKE = 1_000_000;
const MOST_LIKE_COUNT = 60;

export const shortKey = (said: string): string => `${hashString(said)}-${said.length}`;

const isSameIds = (a: readonly string[], b: readonly string[]) => a.length === b.length && a.every((id, i) => id === b[i]);
export const isSameBytes = (a: BlockBytes | undefined, b: BlockBytes): boolean => a !== undefined && a.hand === b.hand && a.text === b.text && isSameIds(a.ids, b.ids);

/** The texts of a chain in turn, until `visit` says true: that one's place. */
function walk<About>(chain: Chain<About>, visit: (about: About, text: () => string, at: number) => boolean): number {
  let [text, read] = ['', 0];
  return chain.findIndex(({ about }, at) => visit(about, () => {
    for (; read <= at; read++) text = patched(text, chain[read].patch);
    return text;
  }, at));
}

const textAt = <About>(chain: Chain<About>, at: number): string => {
  let text = '';
  for (let i = 0; i <= at; i++) text = patched(text, chain[i].patch);
  return text;
};

/** `chain` with one more in front, or moved there when it had it at `had`. */
function withText<About>(chain: Chain<About>, about: About, text: string, had: number): Chain<About> {
  let rest = chain;
  if (had >= 0) {
    const next = chain[had + 1];
    const others = [...chain.slice(0, had), ...(next ? [{ ...next, patch: patchOf(had === 0 ? '' : textAt(chain, had - 1), textAt(chain, had + 1)) }] : []), ...chain.slice(had + 2)];
    rest = others;
  }
  const [first, ...older] = rest;
  return [{ about, patch: patchOf('', text) }, ...(first ? [{ ...first, patch: patchOf(text, first.patch.put) }] : []), ...older];
}

/** `memory` with `news`, which are the latest. */
export function withBlocks(memory: SourceMemory, news: readonly (BlockBytes & Pick<Says, 'refs' | 'key'>)[]): SourceMemory {
  const blocks = new Map(memory.blocks);
  for (const { text, ...about } of news) {
    const [id] = about.ids;
    const chain = blocks.get(id) ?? [];
    const had = walk(chain, (says, read) => says.length === text.length && says.hand === about.hand && isSameIds(says.ids, about.ids) && read() === text);
    blocks.delete(id);
    blocks.set(id, withText(chain, { ...about, length: text.length }, text, had));
  }
  let [room, places] = [MOST_TEXT, MOST_BLOCKS];
  const kept = [...blocks].reverse().map(([id, chain]) => {
    // Without the ones before it, one that differs from them says nothing.
    const most = chain.findIndex(({ patch }) => (room -= patch.put.length) < 0 || --places < 0);
    return [id, most < 0 ? chain : chain.slice(0, most)] as const;
  });
  return { ...memory, blocks: new Map(kept.filter(([, chain]) => chain.length > 0).reverse()) };
}

const isSameStep = (a: Step, b: Step) => a.kind === b.kind && a.gap === b.gap && a.length === b.length && isSameIds(a.ids, b.ids);

function stepsPatch(was: readonly Step[], to: readonly Step[]): StepsPatch {
  const most = Math.min(was.length, to.length);
  let from = 0;
  while (from < most && isSameStep(was[from], to[from])) from++;
  let rest = 0;
  while (rest < most - from && isSameStep(was[was.length - 1 - rest], to[to.length - 1 - rest])) rest++;
  return { from, rest, put: to.slice(from, to.length - rest) };
}
const stepped = (was: readonly Step[], { from, rest, put }: StepsPatch): Step[] => [...was.slice(0, from), ...put, ...(rest > 0 ? was.slice(-rest) : [])];
const stepsAt = (files: SourceMemory['files'], at: number): readonly Step[] => files.slice(0, at + 1).reduce<readonly Step[]>((steps, { about }) => stepped(steps, about.steps), []);

const stepsOf = (segments: readonly MarkdownOriginalSegment[]): Step[] => segments.map(({ kind, ids, start, end }, i) => ({ kind, ids, gap: start - (i === 0 ? 0 : segments[i - 1].end), length: end - start }));
function segmentsOf(steps: readonly Step[]): MarkdownOriginalSegment[] {
  let end = 0;
  return steps.map(({ kind, ids, gap, length }) => {
    const start = end + gap;
    return { kind, ids, start, end: (end = start + length) };
  });
}

/** `memory` with `file`, which is the latest. */
export function withFile(memory: SourceMemory, file: WholeFile): SourceMemory {
  const { files } = memory;
  const steps = stepsOf(file.segments);
  // The same text can stand for documents with other ids.
  const had = walk(files, ({ key }, read) => key === file.key && read() === file.text);
  let rest = files;
  if (had >= 0 && files[had + 1]) {
    const next = files[had + 1];
    rest = [...files.slice(0, had + 1), { ...next, about: { ...next.about, steps: stepsPatch(had === 0 ? [] : stepsAt(files, had - 1), stepsAt(files, had + 1)) } }, ...files.slice(had + 2)];
  }
  const about: FileAbout = { key: file.key, ...(file.hands ? { hands: file.hands } : {}), steps: stepsPatch([], steps) };
  const [first, second, ...older] = withText(rest, about, file.text, had);
  const all = [first, ...(second ? [{ ...second, about: { ...second.about, steps: stepsPatch(steps, second.about.steps.put) } }] : []), ...older];
  let room = MOST_TEXT;
  const most = all.findIndex(({ patch, about: { steps: { put } } }, i) => (room -= patch.put.length + 40 * put.length) < 0 || i >= MOST_FILES);
  // The latest stays whatever its size.
  return { ...memory, files: most < 0 ? all : all.slice(0, Math.max(1, most)) };
}

/** The latest file that says `key` and that `suits`. */
export function fileWith({ files }: SourceMemory, key: string, suits: (file: WholeFile) => boolean): WholeFile | undefined {
  let found: WholeFile | undefined;
  walk(files, ({ steps: _, ...about }, read, at) => {
    if (about.key !== key) return false;
    const file: WholeFile = { ...about, text: read(), segments: segmentsOf(stepsAt(files, at)) };
    if (suits(file)) found = file;
    return found !== undefined;
  });
  return found;
}

const asBytes = ({ ids, hand }: Says, text: string): BlockBytes => ({ ids, text, ...(hand !== undefined ? { hand } : {}) });

/** The latest bytes that `suit`; `read` gives their text. */
export function blockThat(chain: Chain<Says>, suits: (says: Says, read: () => string) => boolean): BlockBytes | undefined {
  let found: BlockBytes | undefined;
  walk(chain, (says, read) => {
    if (suits(says, read)) found = asBytes(says, read());
    return found !== undefined;
  });
  return found;
}

/** The latest of them, as many as can be compared; `about` is the same object each time. */
export function latestOf(chain: Chain<Says>): { readonly about: object; readonly bytes: BlockBytes }[] {
  const out: { about: object; bytes: BlockBytes }[] = [];
  let room = MOST_LIKE;
  walk(chain, (says, read) => {
    if (out.length >= MOST_LIKE_COUNT || (room -= says.length) < 0) return true;
    out.push({ about: says, bytes: asBytes(says, read()) });
    return false;
  });
  return out;
}

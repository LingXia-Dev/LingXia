/** What a block says, for a place or a format that cannot take the block: no field that holds words is left out. */
import { blockFields, type FieldSpec } from './fields.ts';
import { paragraph } from './helpers.ts';
import { cueLines, wordsMissing } from './pastedWords.ts';
import { mathWritable } from './profile.ts';
import type { Inline, JinshuBlock } from './types.ts';
import { validateLink } from './validate.ts';

/** Lines as the text of one block. */
const inOne = (lines: readonly (readonly Inline[])[]): Inline[] => lines.flatMap((line, i) => [...(i > 0 ? [{ break: true } as Inline] : []), ...line]);
const plain = (text: string): Inline[] => inOne(text.replace(/\r\n?/g, '\n').split('\n').map(line => (line ? [{ text: line }] : [])));

const timeOf = (ms: unknown): string => {
  const seconds = Math.floor(Math.max(0, Number(ms) || 0) / 1000);
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;
};

/** `label` as the link to `src`, or beside it where a link cannot lead there. */
const leadTo = (label: readonly Inline[], src: string): Inline[] => {
  const shown = label.length > 0 ? label : [{ text: src }];
  if (validateLink(src) === null) return shown.map(run => ('text' in run ? { ...run, link: src } : run));
  return label.length > 0 ? [...shown, { text: ` (${src})` }] : [...shown];
};

/** The field that names what `src` is. */
const LABELS: Readonly<Partial<Record<string, string>>> = { image: 'alt', video: 'caption', audio: 'title', file: 'name' };

/**
 * `block` as paragraphs with its words, and the blocks it holds as they are. Read from the table of fields, so a
 * new field that holds words is in it.
 */
export function blockAsText(block: JinshuBlock): readonly JinshuBlock[] {
  if (block.type === 'paragraph') return [block];
  if (block.type === 'list') return block.items.flatMap(({ runs, blocks, checked }) => [paragraph(block.style === 'task' ? [{ text: checked ? '[x] ' : '[ ] ' }, ...runs] : runs), ...(blocks ?? [])]);
  if (block.type === 'table') return [paragraph(inOne(block.rows.flatMap(row => row.cells.map(cell => cell.runs)).filter(runs => runs.length > 0)))];
  const fields = blockFields(block.type) ?? [];
  const of = block as unknown as Record<string, unknown>;
  const label = LABELS[block.type];
  const textOf = (value: unknown): readonly Inline[] => (Array.isArray(value) ? (value as readonly Inline[]) : typeof value === 'string' && value !== '' ? plain(value) : []);
  const said = fields.flatMap((spec: FieldSpec): readonly JinshuBlock[] => {
    const value = of[spec.name];
    if (spec.name === label || value === undefined || value === '') return [];
    if (spec.type === 'inlines') return [paragraph(value as readonly Inline[])];
    if (spec.type === 'blocks') return value as readonly JinshuBlock[];
    if (spec.type === 'columns') return (value as readonly { readonly blocks: readonly JinshuBlock[] }[]).flatMap(({ blocks }) => blocks);
    if (spec.type === 'chapters') return [paragraph(inOne((value as readonly Record<string, unknown>[]).map(({ atMs, title }) => plain(`${timeOf(atMs)} ${String(title)}`))))];
    if (spec.type === 'subtitles') return (value as readonly Record<string, unknown>[]).flatMap(({ label: name, src, vtt }) => [
      paragraph(typeof src === 'string' ? leadTo(plain(String(name)), src) : plain(String(name))),
      ...(typeof vtt === 'string' ? [paragraph(inOne(cueLines(vtt).map(plain)))] : []),
    ]);
    if (spec.holds === 'address' && label) return [paragraph(leadTo(textOf(of[label]), String(value)))];
    if (spec.name === 'latex' && mathWritable(String(value), 'markdown')) return [paragraph([{ math: String(value) }])];
    return spec.holds === 'words' ? [paragraph(plain(String(value)))] : [];
  });
  // What an app's block falls back to is mostly what the text in it says.
  if (typeof of.fallback !== 'string' || of.fallback === '' || said.length < 2) return said.filter(hasText);
  const [fallback, ...rest] = said;
  return (wordsMissing(of.fallback, rest).length > 0 ? [fallback, ...rest] : rest).filter(hasText);
}

const hasText = (block: JinshuBlock) => block.type !== 'paragraph' || block.runs.length > 0;

/** All that `blocks` say as lines of text, through whatever holds it. */
export const linesOf = (blocks: readonly JinshuBlock[]): (readonly Inline[])[] => blocks.flatMap(block => (block.type === 'paragraph' ? (block.runs.length > 0 ? [block.runs] : []) : linesOf(blockAsText(block))));

/** The same as the text of one block. */
export const inOneBlock = (blocks: readonly JinshuBlock[]): readonly Inline[] => inOne(linesOf(blocks));

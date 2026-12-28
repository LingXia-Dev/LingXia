import {
  isRecord,
  BLOCK_FIELDS,
  CHAPTER_FIELDS,
  DOC_FIELDS,
  CUSTOM_BLOCK_FIELDS,
  INLINE_FIELDS,
  LIST_ITEM_FIELDS,
  SUBTITLE_FIELDS,
  TABLE_ROW_FIELDS,
  attributeFields,
  isBuiltinBlockType,
  type FieldSpec,
} from './fields.ts';
import { headOf } from '../internal/wholeText.ts';
import { extractOutline, inlineKind, newBlockId, plainText } from './helpers.ts';
import { isId, isLinkHeld, renamedProblem, withMovedLinks, withoutHeldLinks, type NewId } from './newIds.ts';
import { emptyRegistry } from './registry.ts';
import { normalizeInlines, validateLink } from './validate.ts';
import { visitBlocks } from './visit.ts';
import type {
  CustomBlock,
  HeadingLevel,
  Inline,
  TableCell,
  InlineAtom,
  InlineMarks, InlineRun,
  JinshuBlock,
  JinshuDocument,
  JinshuRegistry,
  Problem,
  CheckOptions,
} from './types.ts';

type Rec = Record<string, unknown>;

function escapeText(text: string): string {
  return text
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;');
}

function escapeAttribute(text: string): string {
  return escapeText(text).replace(/"/g, '&quot;');
}

const ENTITIES: Readonly<Record<string, string>> = { quot: '"', gt: '>', lt: '<', amp: '&', apos: "'", nbsp: '\u00a0' };

function unescapeXml(text: string): string {
  return text.replace(/&(?:(quot|gt|lt|amp|apos|nbsp)|#(\d{1,7})|#x([\da-f]{1,6}));/gi, (whole, name: string | undefined, dec: string | undefined, hex: string | undefined) => {
    if (name) return ENTITIES[name] ?? whole;
    const code = dec ? Number(dec) : parseInt(hex!, 16);
    return code > 31 && code <= 0x10ffff && (code < 0xd800 || code > 0xdfff) ? String.fromCodePoint(code) : whole;
  });
}

function longestBacktickRun(code: string): number {
  let max = 0;
  let cur = 0;
  for (let i = 0; i < code.length; i++) {
    if (code.charCodeAt(i) === 96) {
      cur += 1;
      if (cur > max) max = cur;
    } else {
      cur = 0;
    }
  }
  return max;
}

// ============================================================================
// Field attributes: same name and unit as the JSON field
// ============================================================================

function formatAttributeValue(value: unknown): string {
  if (Array.isArray(value)) return value.map(v => String(v)).join(',');
  return String(value);
}

/** `name="value"` for every attribute-typed field present, in field-table order. */
function fieldAttributes(raw: Rec, fields: readonly FieldSpec[]): string {
  let out = '';
  for (const f of attributeFields(fields)) {
    const v = raw[f.name];
    if (v === undefined) continue;
    out += ` ${f.name}="${escapeAttribute(formatAttributeValue(v))}"`;
  }
  return out;
}

function parseScalar(raw: string, spec: FieldSpec): unknown {
  switch (spec.type) {
    case 'integer':
    case 'number': {
      const n = Number(raw.trim());
      return raw.trim() !== '' && Number.isFinite(n) ? n : raw;
    }
    case 'boolean':
    case 'true':
      return raw === 'true' || raw === '' ? true : raw === 'false' ? false : raw;
    default:
      return raw;
  }
}

/** Reads attribute-typed fields from markup attributes. Bad values pass through for validation to report. */
function readFieldAttributes(attributes: Record<string, string>, fields: readonly FieldSpec[], out: Rec): void {
  for (const f of attributeFields(fields)) {
    const raw = attributes[f.name];
    if (raw === undefined) continue;
    if (f.type === 'number-list' || f.type === 'integer-list' || f.type === 'enum-list') {
      const parts = raw.split(',').map(p => p.trim()).filter(p => p.length > 0);
      out[f.name] = f.type === 'enum-list' ? parts : parts.map(p => parseScalar(p, { ...f, type: 'number' }));
    } else {
      out[f.name] = parseScalar(raw, f);
    }
  }
}

function jsonChild(tag: string, value: unknown, indent: string): string {
  return `${indent}<${tag}>${escapeText(JSON.stringify(value))}</${tag}>`;
}

// ============================================================================
// Serializer
// ============================================================================

function trackToMarkup(track: Rec, indent: string): string {
  const attributes = fieldAttributes(track, SUBTITLE_FIELDS);
  return typeof track.vtt === 'string' && track.vtt !== '' ? `${indent}<track${attributes}>${escapeText(track.vtt)}</track>` : `${indent}<track${attributes}/>`;
}

function atomToMarkup(atom: InlineAtom): string {
  const raw = atom as unknown as Rec;
  const attributes = fieldAttributes({ ...raw, version: raw.version === 1 ? undefined : raw.version }, INLINE_FIELDS.atom);
  const hasAttributes = isRecord(atom.attributes) && Object.keys(atom.attributes).length > 0;
  return hasAttributes
    ? `<${atom.inline}${attributes}><attributes>${escapeText(JSON.stringify(atom.attributes))}</attributes></${atom.inline}>`
    : `<${atom.inline}${attributes}/>`;
}

/** Serializes `Inline[]` to Jinshu Markup in canonical nesting order: a > mark > b > i > u > s > sub/sup > code. */
export function inlinesToMarkup(inlines: readonly Inline[]): string {
  if (!Array.isArray(inlines)) return '';
  let out = '';
  for (const item of inlines) {
    switch (inlineKind(item)) {
      case 'break':
        out += '<br/>';
        break;
      case 'math':
        out += `<math>${escapeText(String((item as { math: unknown }).math))}</math>`;
        break;
      case 'atom':
        out += atomToMarkup(item as InlineAtom);
        break;
      case 'text': {
        const run = item as InlineRun;
        let piece = escapeText(String(run.text));
        if (run.code) piece = `<code>${piece}</code>`;
        if (run.script === 'sub') piece = `<sub>${piece}</sub>`;
        else if (run.script === 'super') piece = `<sup>${piece}</sup>`;
        if (run.strike) piece = `<s>${piece}</s>`;
        if (run.underline) piece = `<u>${piece}</u>`;
        if (run.italic) piece = `<i>${piece}</i>`;
        if (run.bold) piece = `<b>${piece}</b>`;
        if (run.highlight) {
          const tone = run.highlight === 'accent' ? '' : ` tone="${escapeAttribute(String(run.highlight))}"`;
          piece = `<mark${tone}>${piece}</mark>`;
        }
        if (run.link) piece = `<a href="${escapeAttribute(run.link)}">${piece}</a>`;
        out += piece;
        break;
      }
    }
  }
  return out;
}

function childBlocks(blocks: unknown, registry: JinshuRegistry, indent: string, options?: { includeLineNumbers?: boolean }): string[] {
  return Array.isArray(blocks) ? blocks.map(b => toBlockMarkup(b as JinshuBlock, registry, indent, options)) : [];
}

function wrap(indent: string, open: string, close: string, parts: readonly string[]): string {
  return parts.length === 0 ? `${indent}${open.replace(/>$/, '/>')}` : `${indent}${open}\n${parts.join('\n')}\n${indent}${close}`;
}

function chapterParts(chapters: unknown, indent: string): string[] {
  if (!Array.isArray(chapters)) return [];
  return chapters.map(ch => `${indent}<chapter${fieldAttributes(ch as Rec, CHAPTER_FIELDS)}>${escapeText(String((ch as Rec).title ?? ''))}</chapter>`);
}

/** Serializes one block to Jinshu Markup. Lossless for every field in the field table. */
export function toBlockMarkup(
  block: JinshuBlock,
  registry: JinshuRegistry = emptyRegistry,
  indent = '',
  options?: {
    /** @default false */
    includeLineNumbers?: boolean;
  },
): string {
  const raw = block as unknown as Rec;
  const inner = indent + '  ';
  if (!isBuiltinBlockType(block.type)) {
    if (typeof block.type !== 'string' || !block.type.startsWith('x-')) return `${indent}<!-- unsupported block "${String(block.type)}" -->`;
    const ext = block as CustomBlock;
    const spec = registry.blocks.get(ext.type);
    const fallback = spec ? safeFallbackText(spec, ext.attributes, ext.fallback) : ext.fallback;
    const attributes = fieldAttributes({ ...raw, version: raw.version === 1 ? undefined : raw.version, fallback }, CUSTOM_BLOCK_FIELDS);
    const hasAttributes = isRecord(ext.attributes) && Object.keys(ext.attributes).length > 0;
    const attributesEl = hasAttributes ? `<attributes>${escapeText(JSON.stringify(ext.attributes))}</attributes>` : '';
    if (Array.isArray(ext.blocks) && ext.blocks.length > 0) {
      const parts = [...(hasAttributes ? [`${inner}${attributesEl}`] : []), ...childBlocks(ext.blocks, registry, inner, options)];
      return `${indent}<${ext.type}${attributes}>\n${parts.join('\n')}\n${indent}</${ext.type}>`;
    }
    const body = attributesEl + (Array.isArray(ext.runs) ? inlinesToMarkup(ext.runs) : '');
    return body ? `${indent}<${ext.type}${attributes}>${body}</${ext.type}>` : `${indent}<${ext.type}${attributes}/>`;
  }

  const attributes = fieldAttributes(raw, BLOCK_FIELDS[block.type]);
  switch (block.type) {
    case 'paragraph':
      return `${indent}<p${attributes}>${inlinesToMarkup(block.runs)}</p>`;
    case 'heading':
      return `${indent}<h${block.level}${attributes}>${inlinesToMarkup(block.runs)}</h${block.level}>`;
    case 'quote':
      return wrap(indent, `<quote${attributes}>`, '</quote>', childBlocks(block.blocks, registry, inner, options));
    case 'callout':
      return wrap(indent, `<callout${attributes}>`, '</callout>', [
        ...(Array.isArray(block.title) && block.title.length > 0 ? [`${inner}<title>${inlinesToMarkup(block.title)}</title>`] : []),
        ...childBlocks(block.blocks, registry, inner, options),
      ]);
    case 'details':
      return wrap(indent, `<details${attributes}>`, '</details>', [
        `${inner}<summary>${inlinesToMarkup(block.summary)}</summary>`,
        ...childBlocks(block.blocks, registry, inner, options),
      ]);
    case 'list': {
      const items = (Array.isArray(block.items) ? block.items : []).map(item => {
        const liAttributes = fieldAttributes(item as unknown as Rec, LIST_ITEM_FIELDS);
        if (!Array.isArray(item.blocks) || item.blocks.length === 0) {
          return `${inner}<li${liAttributes}>${inlinesToMarkup(item.runs)}</li>`;
        }
        const parts: string[] = [];
        if (Array.isArray(item.runs) && item.runs.length > 0) parts.push(`${inner}  <p>${inlinesToMarkup(item.runs)}</p>`);
        parts.push(...childBlocks(item.blocks, registry, inner + '  ', options));
        return `${inner}<li${liAttributes}>\n${parts.join('\n')}\n${inner}</li>`;
      });
      return wrap(indent, `<list${attributes}>`, '</list>', items);
    }
    case 'code': {
      const code = String(block.code ?? '');
      if (code.length === 0) return `${indent}<code${attributes}/>`;
      const fence = '`'.repeat(Math.max(3, longestBacktickRun(code) + 1));
      const body = options?.includeLineNumbers
        ? code.split('\n').map((line, i) => `L${i + 1}: ${line}`).join('\n')
        : code;
      return `${indent}<code${attributes}>\n${fence}\n${body}\n${fence}\n${indent}</code>`;
    }
    case 'math':
      return `${indent}<math${attributes}>${escapeText(String(block.latex ?? ''))}</math>`;
    case 'table': {
      const rows = (Array.isArray(block.rows) ? block.rows : []).map((row, r) => {
        const cellTag = r === 0 && block.headerRow ? 'th' : 'td';
        const cells = (Array.isArray(row.cells) ? row.cells : []).map((c: TableCell) => `<${cellTag}>${inlinesToMarkup(c.runs)}</${cellTag}>`).join('');
        return `${inner}<tr${fieldAttributes(row as unknown as Rec, TABLE_ROW_FIELDS)}>${cells}</tr>`;
      });
      return wrap(indent, `<table${attributes}>`, '</table>', rows);
    }
    case 'columns': {
      const cols = (Array.isArray(block.columns) ? block.columns : []).map(col =>
        wrap(inner, `<col id="${escapeAttribute(String(col.id))}">`, '</col>', childBlocks(col.blocks, registry, inner + '  ', options)),
      );
      return wrap(indent, `<columns${attributes}>`, '</columns>', cols);
    }
    case 'divider':
      return `${indent}<divider${attributes}/>`;
    case 'image':
      return wrap(indent, `<image${attributes}>`, '</image>',
        Array.isArray(block.caption) && block.caption.length > 0 ? [`${inner}<caption>${inlinesToMarkup(block.caption)}</caption>`] : []);
    case 'video':
      return wrap(indent, `<video${attributes}>`, '</video>', [
        ...(Array.isArray(block.caption) && block.caption.length > 0 ? [`${inner}<caption>${inlinesToMarkup(block.caption)}</caption>`] : []),
        ...chapterParts(block.chapters, inner),
        ...(Array.isArray(block.subtitles) ? block.subtitles.map(t => trackToMarkup(t as unknown as Rec, inner)) : []),
      ]);
    case 'audio':
      return wrap(indent, `<audio${attributes}>`, '</audio>', [
        ...chapterParts(block.chapters, inner),
        ...childBlocks(block.transcript, registry, inner, options),
      ]);
    case 'file':
      return `${indent}<file${attributes}/>`;
  }
  return '';
}

function safeFallbackText(spec: { fallbackText: (attributes: any) => string }, attributes: unknown, current: string): string {
  try {
    const text = spec.fallbackText(attributes);
    return typeof text === 'string' ? text : current;
  } catch {
    return current;
  }
}

/** Finds an inline atom of the document by id. */
export interface ExistingAtoms {
  get(id: string): InlineAtom | undefined;
}

/** What of a document `documentToMarkup` writes. */
export interface MarkupWriteOptions {
  /** The app's own blocks and inlines, to read what they hold. */
  readonly registry?: JinshuRegistry;
  /** The headings, or without any each block with its first words. @default false */
  readonly outline?: boolean;
  /** Top-level blocks, both ends included; an id inside a block stands for that block. */
  readonly range?: { readonly from?: string; readonly to?: string };
  /** Only blocks holding this text, whatever its case, each with its neighbors. */
  readonly search?: string;
  /** Stops at the end of the last block that fits, with a comment that names the next. @default no limit */
  readonly maxChars?: number;
  /** Numbers the lines of code, for ops with a `lineRange`. @default false */
  readonly includeLineNumbers?: boolean;
}

/** Document-level attributes and `<meta>` for the `<doc>` wrapper, or `null` when there is nothing to carry. */
function docWrapper(doc: JinshuDocument): { open: string; meta?: string } | null {
  const raw = doc as unknown as Rec;
  const attributes = fieldAttributes({ ...raw, version: raw.version === 1 ? undefined : raw.version, title: raw.title === '' ? undefined : raw.title }, DOC_FIELDS);
  const hasMeta = isRecord(raw.meta) && Object.keys(raw.meta).length > 0;
  if (!attributes && !hasMeta) return null;
  return { open: `<doc${attributes}>`, ...(hasMeta ? { meta: jsonChild('meta', raw.meta, '') } : {}) };
}

/** The place among `blocks` of the one that has `id`, or has it inside; -1 where none does. */
export function topIndexOf(blocks: readonly JinshuBlock[], id: string): number {
  const at = blocks.findIndex(block => block.id === id);
  if (at >= 0) return at;
  return blocks.findIndex(block => {
    let has = false;
    const look = (each: unknown) => { has ||= each === id; };
    visitBlocks([block], { block: inner => look(inner.id), nestedId: look });
    return has;
  });
}

/** One line for a block: its tag, its id and its first words. */
function outlineOf(block: JinshuBlock, registry: JinshuRegistry): string {
  const markup = toBlockMarkup(block, registry);
  const words = unescapeXml(markup.replace(/<[^>]*>/g, ' ')).replace(/^\s*`{3,}|`{3,}\s*$/g, '').replace(/\s+/g, ' ').trim();
  const [tag] = /^<[\w-]+/.exec(markup) ?? [`<${block.type}`];
  const shown = words === '' ? markup.slice(tag.length).split('>', 1)[0].replace(/\s*\bid="[^"]*"|\/$/g, '').trim() : words;
  return `- [${tag.slice(1)} id="${block.id}"] ${headOf(shown, OUTLINE_WORDS)}`.trimEnd();
}
const OUTLINE_WORDS = 80;

export interface AgentView {
  readonly markup: string;
  /** Where the rest begins, when not all of it fits. */
  readonly next?: string;
  /** What is in it in full: top-level blocks, or in an outline the headings alone. */
  readonly shown: readonly string[];
  readonly isOutline: boolean;
  /** The ends of `range` that are no top-level blocks: then nothing is in it. */
  readonly missing: readonly string[];
}

/** Whole blocks from the first on, as many as `maxChars` holds and one at the least: who writes a block anew from a part of it would delete the rest. */
export function agentView(doc: JinshuDocument, options: MarkupWriteOptions & { readonly only?: (block: JinshuBlock) => boolean } = {}): AgentView {
  const { registry = emptyRegistry, range, outline, only, maxChars = 32_000 } = options;
  const { blocks } = doc;
  const missing = [...new Set([range?.from, range?.to])].filter((id): id is string => id !== undefined && topIndexOf(blocks, id) < 0);
  if (missing.length > 0) return { markup: '', shown: [], isOutline: outline === true, missing };
  const from = range?.from === undefined ? 0 : topIndexOf(blocks, range.from);
  const to = range?.to === undefined ? blocks.length - 1 : topIndexOf(blocks, range.to);
  let places = Array.from({ length: Math.max(0, to + 1 - from) }, (_, i) => from + i);
  if (only) places = places.filter(at => only(blocks[at]));

  const texts: string[] = [];
  const textAt = (at: number) => (texts[at] ??= toBlockMarkup(blocks[at], registry, '', { includeLineNumbers: options.includeLineNumbers }));
  const headings = outline ? extractOutline({ ...doc, blocks: places.map(at => blocks[at]) }) : [];
  const found = new Set<number>();
  let lines: readonly { readonly id: string; readonly text: () => string }[];
  if (headings.length > 0) lines = headings.map(({ id, level, label }) => ({ id, text: () => `${'  '.repeat(level - 1)}- [h${level} id="${id}"] ${label}` }));
  else {
    const needle = outline ? undefined : options.search?.toLowerCase();
    if (needle) {
      for (const at of places) if (textAt(at).toLowerCase().includes(needle)) found.add(at);
      places = places.filter(at => found.has(at) || found.has(at - 1) || found.has(at + 1));
    }
    lines = places.map(at => ({ id: blocks[at].id, text: () => (outline ? outlineOf(blocks[at], registry) : textAt(at)) }));
  }

  const shown: string[] = [];
  for (let size = 0; shown.length < lines.length; ) {
    const text = lines[shown.length].text();
    size += text.length + 1;
    if (size > maxChars && shown.length > 0) break;
    shown.push(text);
  }
  // What stands below a place that was found is not read without it.
  if (shown.length > 1 && shown.length < lines.length && found.has(places[shown.length] - 1) && !found.has(places[shown.length])) shown.pop();
  const next = lines[shown.length]?.id;

  const wrapper = outline ? null : docWrapper(doc);
  const markup = [
    ...(next === undefined ? [] : [`<!-- A part: it ends before "${next}", in block ${topIndexOf(blocks, next) + 1} of ${blocks.length}. For the rest ask the same with range { from: "${next}"${range?.to === undefined ? '' : `, to: "${range.to}"`} }. -->`]),
    ...(outline && doc.title ? [`# ${doc.title}`] : []),
    ...(wrapper ? [wrapper.open, ...(wrapper.meta ? [wrapper.meta] : [])] : []),
    ...shown,
    ...(wrapper ? ['</doc>'] : []),
  ].join('\n');
  const isOutline = outline === true;
  return { markup, ...(next === undefined ? {} : { next }), shown: isOutline && headings.length === 0 ? [] : lines.slice(0, shown.length).map(({ id }) => id), isOutline, missing };
}

/** Writes a document as Jinshu Markup, with every id. All of it reads back the same with `markupToBlocks`; an `outline`, `range` or `search` is a part to read. */
export function documentToMarkup(doc: JinshuDocument, options?: MarkupWriteOptions): string {
  return agentView(doc, { ...options, maxChars: options?.maxChars ?? Infinity }).markup;
}

// ============================================================================
// Zero-dependency Recursive-Descent Jinshu Markup Parser
// ============================================================================

interface XmlNode {
  readonly kind: 'element' | 'text';
  readonly tag?: string;
  readonly attributes?: Record<string, string>;
  readonly children?: XmlNode[];
  readonly text?: string;
  readonly rawBody?: string;
}

// Deeper than any document Jinshu holds; the parser and the readers after it recurse once per level.
const MAX_MARKUP_DEPTH = 64;

class XmlParser {
  private pos = 0;
  private depth = 0;
  private tooDeep = false;
  private readonly src: string;
  readonly problems: Problem[] = [];
  // A closing tag was cut, or a code fence has no end yet: what follows may change where the element ends.
  private isUnsure = false;

  constructor(src: string) {
    this.src = src;
  }

  /** What stands at the top level from here: an element, or null for what makes none. Whole when nothing that may follow changes it. */
  nextRoot(): { readonly node: XmlNode | null; readonly end: number; readonly isWhole: boolean } | null {
    if (this.eof()) return null;
    const found = this.problems.length;
    this.isUnsure = false;
    let node: XmlNode | null = null;
    // A comment about to open.
    if ('<!--'.startsWith(this.src.slice(this.pos, this.pos + 4)) && this.src.length - this.pos < 4) {
      this.pos = this.src.length;
      this.problems.push({ code: 'PARSE', severity: 'error', message: 'The markup is cut off in the middle of a tag.' });
      return { node, end: this.pos, isWhole: false };
    }
    if (this.src.startsWith('<!--', this.pos)) {
      const end = this.src.indexOf('-->', this.pos + 4);
      if (end < 0) this.problems.push({ code: 'PARSE', severity: 'error', message: 'Unclosed XML comment.' });
      this.pos = end < 0 ? this.src.length : end + 3;
      return { node, end: this.pos, isWhole: end >= 0 };
    }
    if (this.src.startsWith('</', this.pos)) {
      const end = this.src.indexOf('>', this.pos);
      const tag = this.src.slice(this.pos + 2, end < 0 ? undefined : end).trim();
      this.pos = end < 0 ? this.src.length : end + 1;
      this.problems.push({ code: 'PARSE', severity: 'error', message: `Unexpected closing tag </${tag}>.` });
      return { node, end: this.pos, isWhole: end >= 0 };
    }
    if (this.peek() === '<') node = this.parseElement();
    else {
      // Words between blocks belong to none.
      const next = this.src.indexOf('<', this.pos);
      this.pos = next < 0 ? this.src.length : next;
      return { node, end: this.pos, isWhole: true };
    }
    const isEnded = !this.eof() || (this.problems.length === found && this.src[this.pos - 1] === '>');
    return { node, end: this.pos, isWhole: isEnded && !this.isUnsure };
  }

  private eof(): boolean {
    return this.pos >= this.src.length;
  }

  private peek(): string {
    return this.src[this.pos] ?? '';
  }

  /** Whether a tag, not a less-than sign, stands here. */
  private opensTag(at: number): boolean {
    return this.src[at] === '<' && /[a-z/!]/i.test(this.src[at + 1] ?? '/');
  }

  private skipWs(): void {
    while (!this.eof() && /\s/.test(this.src[this.pos])) this.pos += 1;
  }

  parseNodes(stopTag?: string): XmlNode[] {
    const nodes: XmlNode[] = [];
    while (!this.eof()) {
      if (this.src.startsWith('<!--', this.pos)) {
        const end = this.src.indexOf('-->', this.pos + 4);
        if (end < 0) {
          this.problems.push({ code: 'PARSE', severity: 'error', message: 'Unclosed XML comment.' });
          this.pos = this.src.length;
          break;
        }
        this.pos = end + 3;
        continue;
      }
      if (this.src.startsWith('</', this.pos)) {
        if (!stopTag) {
          const closeEnd = this.src.indexOf('>', this.pos);
          const found = closeEnd >= 0 ? this.src.slice(this.pos + 2, closeEnd).trim() : '';
          this.problems.push({ code: 'PARSE', severity: 'error', message: `Unexpected closing tag </${found}>.` });
          this.pos = closeEnd >= 0 ? closeEnd + 1 : this.src.length;
          continue;
        }
        const closeStart = this.pos;
        this.pos += 2;
        const name = this.readTagName();
        this.skipWs();
        if (this.peek() === '>') this.pos += 1;
        else if (this.eof()) {
          this.isUnsure = true;
          this.problems.push({ code: 'PARSE', severity: 'error', message: `The closing tag </${name} is cut off.` });
          return nodes;
        }
        if (name !== stopTag) {
          this.problems.push({
            code: 'PARSE',
            severity: 'error',
            message: `Mismatched closing tag </${name}>; expected </${stopTag}>.`,
          });
          this.pos = closeStart;
        }
        return nodes;
      }
      if (this.opensTag(this.pos)) {
        const el = this.parseElement();
        if (el) nodes.push(el);
      } else {
        let end = this.src.indexOf('<', this.pos + 1);
        while (end >= 0 && !this.opensTag(end)) end = this.src.indexOf('<', end + 1);
        if (end < 0) end = this.src.length;
        const raw = this.src.slice(this.pos, end);
        this.pos = end;
        nodes.push({ kind: 'text', text: unescapeXml(raw) });
      }
    }
    if (stopTag && !this.tooDeep) {
      this.problems.push({ code: 'PARSE', severity: 'error', message: `Unclosed tag <${stopTag}>.` });
    }
    return nodes;
  }

  private readTagName(): string {
    const start = this.pos;
    while (!this.eof() && /[a-zA-Z0-9_-]/.test(this.src[this.pos])) this.pos += 1;
    return this.src.slice(start, this.pos);
  }

  private parseElement(): XmlNode | null {
    this.pos += 1; // consume '<'
    const rawTag = this.readTagName();
    if (!rawTag) {
      this.problems.push({ code: 'PARSE', severity: 'error', message: `Expected tag name at offset ${this.pos}.` });
      return null;
    }
    const tag = rawTag.toLowerCase();
    const attributes: Record<string, string> = {};

    while (!this.eof()) {
      this.skipWs();
      if (this.src.startsWith('/>', this.pos)) {
        this.pos += 2;
        return { kind: 'element', tag, attributes, children: [] };
      }
      if (this.peek() === '>') {
        this.pos += 1;
        break;
      }
      const attributeName = this.readTagName();
      if (!attributeName) {
        this.problems.push({ code: 'PARSE', severity: 'error', message: `Malformed attribute in <${tag}>.` });
        const gt = this.src.indexOf('>', this.pos);
        this.pos = gt >= 0 ? gt + 1 : this.src.length;
        return null;
      }
      this.skipWs();
      if (this.peek() !== '=') {
        // A bare attribute is a flag, as in HTML: `<details defaultOpen>` reads as `defaultOpen="true"`.
        attributes[attributeName] = 'true';
        continue;
      }
      this.pos += 1;
      this.skipWs();
      const quote = this.peek();
      if (quote !== '"') {
        this.problems.push({ code: 'PARSE', severity: 'error', message: `Attribute "${attributeName}" in <${tag}> must be double-quoted.` });
        const gt = this.src.indexOf('>', this.pos);
        this.pos = gt >= 0 ? gt + 1 : this.src.length;
        return null;
      }
      this.pos += 1;
      const valStart = this.pos;
      const valEnd = this.src.indexOf('"', valStart);
      if (valEnd < 0) {
        this.problems.push({ code: 'PARSE', severity: 'error', message: `Unclosed attribute quote for "${attributeName}" in <${tag}>.` });
        this.pos = this.src.length;
        return null;
      }
      attributes[attributeName] = unescapeXml(this.src.slice(valStart, valEnd));
      this.pos = valEnd + 1;
    }

    // As in HTML, a line break has nothing in it, closed or not.
    if (tag === 'br') {
      if (this.src.startsWith('</br>', this.pos)) this.pos += 5;
      return { kind: 'element', tag, attributes, children: [] };
    }

    // Special raw-body parsing for fenced block `<code>` (distinguished by `lang` or `id` attribute or fenced body)
    if (tag === 'code' && (['id', 'language', 'filename', 'highlightLines'].some(k => k in attributes) || this.looksLikeFencedCode())) {
      const rawBody = this.readCodeBlockBody(attributes);
      return { kind: 'element', tag, attributes, rawBody };
    }

    if (this.depth >= MAX_MARKUP_DEPTH) {
      this.problems.push({ code: 'LIMIT', severity: 'error', message: `Markup nests deeper than ${MAX_MARKUP_DEPTH} elements.` });
      this.tooDeep = true;
      this.pos = this.src.length;
      return null;
    }
    this.depth += 1;
    const children = this.parseNodes(tag);
    this.depth -= 1;
    return { kind: 'element', tag, attributes, children };
  }

  private looksLikeFencedCode(): boolean {
    const slice = this.src.slice(this.pos, this.pos + 16);
    return /^\s*```/.test(slice);
  }

  private readCodeBlockBody(attributes: Record<string, string>): string {
    // A backtick fence: optional newline, the fence (>= 3 backticks, possibly indented), body, the same
    // fence, `</code>`. A language after the fence is the block's when it names none. An indented fence's indent is taken off each body line, as Markdown does.
    const save = this.pos;
    const open = /^\n?([ \t]*)(`{3,})([\w+#.-]*)[ \t]*\n/.exec(this.src.slice(this.pos));
    if (open) {
      const [opening, indent, fence, language] = open;
      const bodyStart = this.pos + opening.length;
      const close = new RegExp(`(^|\\n)[ \\t]*${fence}[ \\t]*\\n?[ \\t]*</code>`);
      const rest = this.src.slice(bodyStart);
      const found = close.exec(rest);
      if (found) {
        this.pos = bodyStart + found.index + found[0].length;
        if (language && !attributes.language) attributes.language = language;
        const body = rest.slice(0, found.index);
        if (!indent) return body;
        return body
          .split('\n')
          .map(line => {
            let cut = 0;
            while (cut < indent.length && line[cut] === indent[cut]) cut += 1;
            return line.slice(cut);
          })
          .join('\n');
      }
      this.isUnsure = true;
    }

    // Fallback: raw text until </code>
    this.pos = save;
    const closeIdx = this.src.indexOf('</code>', this.pos);
    if (closeIdx < 0) {
      this.problems.push({ code: 'PARSE', severity: 'error', message: 'Unclosed <code> block.' });
      const body = this.src.slice(this.pos);
      this.pos = this.src.length;
      return unescapeXml(body);
    }
    const raw = this.src.slice(this.pos, closeIdx);
    this.pos = closeIdx + '</code>'.length;
    return unescapeXml(raw);
  }
}


const BLOCK_TAGS = new Set([
  'p', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'quote', 'callout', 'details',
  'list', 'li', 'table', 'columns', 'col', 'divider', 'image', 'video', 'audio', 'file',
]);

/** A block-level element: a block tag, or `<code>`/`<math>` carrying block attributes. */
function isBlockNode(node: XmlNode): boolean {
  if (node.kind !== 'element' || !node.tag) return false;
  if (BLOCK_TAGS.has(node.tag)) return true;
  return (node.tag === 'code' && node.rawBody !== undefined) || (node.tag === 'math' && node.attributes?.id !== undefined);
}

interface ParseContext {
  readonly problems: Problem[];
  readonly registry: JinshuRegistry;
  readonly existingAtoms?: ExistingAtoms;
  /** The document's link and src rules, so an allowed `lx:` link is kept. */
  readonly check?: CheckOptions;
  /** The id of the next block, item, column, row or atom, given the one written. */
  readonly idOf?: (written: string | undefined, prefix: string, isAtom?: boolean) => string;
  /** Takes a link to an id no block can have, which a new block may have been written with; without it the link goes at once. */
  readonly holdLink?: () => void;
}

const idFor = (ctx: ParseContext, written: string | undefined, prefix: string) => ctx.idOf?.(written, prefix) ?? (written || newBlockId(prefix));

function textOf(nodes: readonly XmlNode[]): string {
  return nodes.map(c => (c.kind === 'text' ? c.text ?? '' : textOf(c.children ?? []))).join('');
}

function parseJsonChild(node: XmlNode, ctx: ParseContext, ownerId?: string): Rec | undefined {
  const text = textOf(node.children ?? []).trim();
  if (text === '') return {};
  try {
    const value = JSON.parse(text) as unknown;
    if (isRecord(value)) return value;
  } catch {
    // reported below
  }
  ctx.problems.push({ code: 'PARSE', severity: 'error', ...(ownerId ? { id: ownerId } : {}), message: `<${node.tag}> must hold a JSON object.` });
  return undefined;
}

function nodeToAtom(node: XmlNode, ctx: ParseContext): Inline {
  const attributes = node.attributes ?? {};
  const lookupId = attributes.id;
  const existing = lookupId !== undefined ? ctx.existingAtoms?.get(lookupId) : undefined;
  const fields: Rec = {};
  readFieldAttributes(attributes, INLINE_FIELDS.atom, fields);
  const attributesNode = (node.children ?? []).find(c => c.kind === 'element' && c.tag === 'attributes');
  const parsedAttributes = attributesNode ? parseJsonChild(attributesNode, ctx) : undefined;
  return {
    ...(lookupId !== undefined ? { id: ctx.idOf?.(lookupId, 'at', true) ?? lookupId } : {}),
    inline: node.tag as `x-${string}-${string}`,
    version: (fields.version as number | undefined) ?? (parsedAttributes ? undefined : existing?.version) ?? ctx.registry.inlines.get(node.tag ?? '')?.version ?? 1,
    attributes: parsedAttributes ?? existing?.attributes ?? {},
    fallback: (fields.fallback as string | undefined) ?? existing?.fallback ?? `[${node.tag}]`,
  } as InlineAtom;
}

function nodesToInlines(
  nodes: readonly XmlNode[],
  marks: InlineMarks,
  ctx: ParseContext,
  inHeading = false,
): Inline[] {
  const out: Inline[] = [];
  const nested = (children: readonly XmlNode[], next: InlineMarks) =>
    out.push(...nodesToInlines(children, next, ctx, inHeading));
  for (const node of nodes) {
    if (node.kind === 'text') {
      const text = (node.text ?? '').replace(/\n/g, ' ');
      if (text.length > 0) out.push({ text, ...marks });
      continue;
    }
    const tag = node.tag!;
    const attributes = node.attributes ?? {};
    const children = node.children ?? [];

    if (tag === 'br') {
      out.push({ break: true });
    } else if (tag === 'math') {
      out.push({ math: textOf(children) });
    } else if (tag === 'b' || tag === 'strong') {
      nested(children, { ...marks, bold: true });
    } else if (tag === 'i' || tag === 'em') {
      nested(children, { ...marks, italic: true });
    } else if (tag === 'u') {
      nested(children, { ...marks, underline: true });
    } else if (tag === 's' || tag === 'del') {
      nested(children, { ...marks, strike: true });
    } else if (tag === 'code' && node.rawBody === undefined) {
      const raw = textOf(children);
      if (raw.length > 0) out.push({ text: raw, ...marks, code: true });
    } else if (tag === 'sub') {
      nested(children, { ...marks, script: 'sub' });
    } else if (tag === 'sup') {
      nested(children, { ...marks, script: 'super' });
    } else if (tag === 'mark') {
      nested(children, { ...marks, highlight: (attributes.tone || 'accent') as InlineRun['highlight'] });
    } else if (tag === 'a') {
      const href = attributes.href;
      const linkError = href ? validateLink(href, ctx.check) : null;
      if (!href) {
        ctx.problems.push({ code: 'PARSE', severity: 'error', message: '<a> tag requires an href attribute.' });
      } else if (linkError && ctx.holdLink && isLinkHeld(href)) {
        ctx.holdLink();
        nested(children, { ...marks, link: href });
      } else if (linkError) {
        // Keep the words, drop the unsafe target: the text is still the author's.
        ctx.problems.push({ code: 'INVALID', severity: 'warning', message: `${linkError}; link removed, text kept.` });
        nested(children, marks);
      } else {
        nested(children, { ...marks, link: href });
      }
    } else if (tag.startsWith('x-')) {
      out.push(nodeToAtom(node, ctx));
    } else if (isBlockNode(node)) {
      ctx.problems.push({ code: 'PARSE', severity: 'error', message: `Block tag <${tag}> is not allowed inside inline content.` });
    } else {
      ctx.problems.push({ code: 'PARSE', severity: 'warning', message: `Unknown inline tag <${tag}> unwrapped.` });
      nested(children, marks);
    }
  }
  return normalizeInlines(out, { inHeading });
}

function elementNodes(nodes: readonly XmlNode[]): XmlNode[] {
  return nodes.filter(n => n.kind === 'element');
}

/** Words that stand in no block, and the tags of other markup, are told with what to write instead. */
const WORDS_LEFT_OUT = 'were left out: text belongs in a block, such as <p>…</p>.';
const EXPECTED_MARKUP = 'Expected Jinshu Markup, blocks such as <h2>…</h2><p>…</p>, and found none (exportAiSchema().markupGuide describes it to a model). For Markdown, call markdownToBlocks(text) and insert its blocks.';
const TAG_HINTS: Readonly<Record<string, string>> = {
  ul: '<list style="bullet"><li>…</li></list>', ol: '<list style="ordered"><li>…</li></list>', li: '<list><li>…</li></list>',
  div: '<p>…</p>', section: '<p>…</p>', article: '<p>…</p>', span: '<p>…</p>', br: '<br/> inside <p>…</p>',
  b: '<p><b>…</b></p>', strong: '<p><b>…</b></p>', i: '<p><i>…</i></p>', em: '<p><i>…</i></p>', a: '<p><a href="…">…</a></p>',
  blockquote: '<quote><p>…</p></quote>', pre: '<code language="…">…</code>', hr: '<divider/>', img: '<image src="…"/>', tr: '<table><tr>…</tr></table>',
};

/** `text` without the fence a model puts around its whole answer; empty when that is all there is. */
const strayWords = (text: string) => text.replace(/^[ \t]*```\w*[ \t]*$/gm, '').replace(/\s+/g, ' ').trim();
const textBetween = (nodes: readonly XmlNode[]) => nodes.map(node => (node.kind === 'text' ? node.text ?? '' : '')).join(' ');
const shortened = (text: string) => (text.length > 60 ? `${text.slice(0, 59).trimEnd()}…` : text);

const INLINE_TAGS = new Set(['b', 'strong', 'i', 'em', 'u', 's', 'del', 'sub', 'sup', 'mark', 'a', 'br', 'span', 'math', 'code']);
const hasWords = (node: XmlNode) => node.kind === 'text' && (node.text ?? '').trim() !== '';
/** Whether a node belongs in a line of text. */
const isInlineNode = (node: XmlNode, ctx: ParseContext) => node.kind === 'text' || (!isBlockNode(node) && (INLINE_TAGS.has(node.tag!) || ctx.registry.inlines.has(node.tag!)));

/** A line of text without the white space around it. */
function trimmedLine(nodes: readonly XmlNode[]): XmlNode[] {
  const line = [...nodes];
  const isBlank = (node: XmlNode | undefined) => node?.kind === 'text' && !hasWords(node);
  while (isBlank(line[0])) line.shift();
  while (isBlank(line[line.length - 1])) line.pop();
  if (line[0]?.kind === 'text') line[0] = { ...line[0], text: line[0].text!.trimStart() };
  const last = line[line.length - 1];
  if (last?.kind === 'text') line[line.length - 1] = { ...last, text: last.text!.trimEnd() };
  return line;
}

/** The blocks in a container; text written straight into it is a paragraph. */
function childBlocksOf(nodes: readonly XmlNode[], ctx: ParseContext): JinshuBlock[] {
  const out: JinshuBlock[] = [];
  const add = (node: XmlNode) => {
    const block = nodeToBlock(node, ctx);
    if (block) out.push(block);
  };
  let line: XmlNode[] = [];
  const endLine = () => {
    const words = trimmedLine(line);
    line = [];
    // A formula or code with no words beside it is a block.
    if (words.every(node => !hasWords(node) && (node.kind === 'text' || node.tag === 'math' || node.tag === 'code'))) elementNodes(words).forEach(add);
    else out.push({ id: idFor(ctx, undefined, 'p'), type: 'paragraph', runs: nodesToInlines(words, {}, ctx) });
  };
  for (const node of nodes) {
    if (isInlineNode(node, ctx)) line.push(node);
    else {
      endLine();
      add(node);
    }
  }
  endLine();
  return out;
}

/** Tells the words and tags that `parent` has no place for. */
function refuseOthers(nodes: readonly XmlNode[], parent: string, child: string, ctx: ParseContext, id: string): void {
  const words = strayWords(textBetween(nodes));
  if (words) ctx.problems.push({ code: 'PARSE', severity: 'error', id, message: `The words "${shortened(words)}" stand outside any <${child}> of a <${parent}>.` });
  for (const { tag } of elementNodes(nodes)) if (tag !== child) ctx.problems.push({ code: 'PARSE', severity: 'error', id, message: `Expected <${child}> inside <${parent}>, got <${tag}>.` });
}

function parseChapter(node: XmlNode): Rec {
  const out: Rec = {};
  readFieldAttributes(node.attributes ?? {}, CHAPTER_FIELDS, out);
  out.title = textOf(node.children ?? []);
  return out;
}

function parseTrack(node: XmlNode): Rec {
  const out: Rec = {};
  readFieldAttributes(node.attributes ?? {}, SUBTITLE_FIELDS, out);
  const vtt = textOf(node.children ?? []).replace(/\r\n?/g, '\n');
  if (vtt !== '') out.vtt = vtt;
  return out;
}

const TAG_TYPES: Readonly<Record<string, string>> = {
  p: 'paragraph', quote: 'quote', callout: 'callout', details: 'details', list: 'list', code: 'code',
  math: 'math', table: 'table', columns: 'columns', divider: 'divider', image: 'image', video: 'video',
  audio: 'audio', file: 'file',
};

function nodeToBlock(node: XmlNode, ctx: ParseContext): JinshuBlock | null {
  if (node.kind !== 'element' || !node.tag) return null;
  const tag = node.tag;
  const attributes = node.attributes ?? {};
  const children = node.children ?? [];
  const { problems } = ctx;
  const inlines = (nodes: readonly XmlNode[], inHeading = false) => nodesToInlines(nodes, {}, ctx, inHeading);

  const headingMatch = /^h([1-6])$/.exec(tag);
  const blockType = headingMatch ? 'heading' : (Object.keys(TAG_TYPES).includes(tag) ? TAG_TYPES[tag] : tag.startsWith('x-') ? tag : undefined);
  if (!blockType) {
    problems.push({ code: 'PARSE', severity: 'error', message: `Unsupported block tag <${tag}>.${Object.keys(TAG_HINTS).includes(tag) ? ` Write ${TAG_HINTS[tag]}` : ''}` });
    return null;
  }
  const id = idFor(ctx, attributes.id, tag.slice(0, 4));
  const out: Rec = { id, type: blockType };
  const fields = isBuiltinBlockType(blockType) ? BLOCK_FIELDS[blockType] : CUSTOM_BLOCK_FIELDS;
  readFieldAttributes(attributes, fields, out);
  out.id = id;

  switch (blockType) {
    case 'paragraph':
      out.runs = inlines(children);
      break;
    case 'heading': {
      let level = Number(headingMatch![1]);
      if (level > 4) {
        problems.push({ code: 'PARSE', severity: 'warning', id, message: `<${tag}> downgraded to <h4>.` });
        level = 4;
      }
      out.level = level as HeadingLevel;
      out.runs = inlines(children, true);
      break;
    }
    case 'quote':
      out.blocks = childBlocksOf(children, ctx);
      break;
    case 'callout':
    case 'details': {
      if (blockType === 'callout' && out.tone === undefined) out.tone = 'info';
      const name = blockType === 'callout' ? 'title' : 'summary';
      const line = elementNodes(children).find(child => child.tag === name);
      if (line) out[name] = inlines(line.children ?? []);
      else if (blockType === 'details') out.summary = [];
      out.blocks = childBlocksOf(children.filter(child => child !== line), ctx);
      break;
    }
    case 'list': {
      if (out.style === undefined) out.style = 'bullet';
      const items: Rec[] = [];
      refuseOthers(children, 'list', 'li', ctx, id);
      for (const child of elementNodes(children)) {
        if (child.tag !== 'li') continue;
        const item: Rec = {};
        readFieldAttributes(child.attributes ?? {}, LIST_ITEM_FIELDS, item);
        item.id = idFor(ctx, child.attributes?.id, 'li');
        const liChildren = child.children ?? [];
        if (!liChildren.some(isBlockNode)) {
          item.runs = inlines(liChildren);
        } else {
          // What comes before the first block, or a leading id-less <p>, is the item's own text; the rest are child blocks.
          let first = liChildren.findIndex(node => !isInlineNode(node, ctx));
          const own = trimmedLine(liChildren.slice(0, first));
          const lead = liChildren[first];
          item.runs = inlines(own);
          if (own.length === 0 && lead.tag === 'p' && !lead.attributes?.id) {
            item.runs = inlines(lead.children ?? []);
            first += 1;
          }
          const nestedBlocks = childBlocksOf(liChildren.slice(first), ctx);
          if (nestedBlocks.length > 0) item.blocks = nestedBlocks;
        }
        items.push(item);
      }
      out.items = items;
      break;
    }
    case 'code':
      if (out.language === undefined) out.language = 'text';
      out.code = (node.rawBody ?? textOf(children)).replace(/\r\n?/g, '\n');
      break;
    case 'math':
      out.latex = textOf(children).replace(/\r\n?/g, '\n');
      break;
    case 'table': {
      const rows: Rec[] = [];
      let headerFromMarkup = false;
      const readRow = (tr: XmlNode) => {
        const cellNodes = elementNodes(tr.children ?? []).filter(c => c.tag === 'td' || c.tag === 'th');
        if (rows.length === 0 && cellNodes.length > 0 && cellNodes.every(c => c.tag === 'th')) headerFromMarkup = true;
        rows.push({ id: idFor(ctx, tr.attributes?.id, 'r'), cells: cellNodes.map(c => ({ runs: inlines(c.children ?? []) })) });
      };
      refuseOthers(children.filter(child => child.tag !== 'thead' && child.tag !== 'tbody'), 'table', 'tr', ctx, id);
      for (const section of elementNodes(children)) {
        if (section.tag === 'tr') readRow(section);
        else if (section.tag === 'thead' || section.tag === 'tbody') {
          if (section.tag === 'thead' && rows.length === 0) headerFromMarkup = true;
          for (const tr of elementNodes(section.children ?? [])) if (tr.tag === 'tr') readRow(tr);
        }
      }
      if (out.headerRow === undefined && headerFromMarkup) out.headerRow = true;
      out.rows = rows;
      break;
    }
    case 'columns':
      refuseOthers(children, 'columns', 'col', ctx, id);
      out.columns = elementNodes(children)
        .filter(c => c.tag === 'col')
        .map(c => ({ id: idFor(ctx, c.attributes?.id, 'col'), blocks: childBlocksOf(c.children ?? [], ctx) }));
      break;
    case 'divider':
    case 'file':
      break;
    case 'image':
    case 'video':
    case 'audio': {
      const chapters: Rec[] = [];
      const subtitles: Rec[] = [];
      const transcript: JinshuBlock[] = [];
      for (const child of elementNodes(children)) {
        if (child.tag === 'caption' && blockType !== 'audio') out.caption = inlines(child.children ?? []);
        else if (child.tag === 'chapter' && blockType !== 'image') chapters.push(parseChapter(child));
        else if (child.tag === 'track' && blockType === 'video') subtitles.push(parseTrack(child));
        else if (blockType !== 'audio') {
          problems.push({ code: 'PARSE', severity: 'warning', id, message: `<${child.tag}> is not a child of <${tag}>; ignored.` });
        }
      }
      const others = children.filter(child => child.kind === 'text' || !['caption', 'chapter', 'track'].includes(child.tag!));
      if (blockType === 'audio') transcript.push(...childBlocksOf(others, ctx));
      else if (out.caption === undefined && others.some(hasWords)) out.caption = inlines(trimmedLine(others.filter(child => isInlineNode(child, ctx))));
      if (chapters.length > 0) out.chapters = chapters;
      if (subtitles.length > 0) out.subtitles = subtitles;
      if (transcript.length > 0) out.transcript = transcript;
      break;
    }
    default: {
      // A custom block: `<attributes>` JSON child, then inline or block content.
      const spec = ctx.registry.blocks.get(blockType);
      const attributesNode = elementNodes(children).find(c => c.tag === 'attributes');
      out.attributes = (attributesNode ? parseJsonChild(attributesNode, ctx, id) : undefined) ?? {};
      if (out.version === undefined) out.version = spec?.version ?? 1;
      if (out.fallback === undefined) out.fallback = `[${blockType}]`;
      const rest = children.filter(c => c !== attributesNode);
      const hasText = rest.some(c => c.kind === 'text' && (c.text ?? '').trim().length > 0);
      const elems = elementNodes(rest);
      const asBlocks = spec
        ? typeof spec.content === 'object'
        : !hasText && elems.length > 0 && elems.every(e => isBlockNode(e) || (e.tag?.startsWith('x-') && !ctx.registry.inlines.has(e.tag)));
      if (asBlocks) {
        const blocks = childBlocksOf(rest, ctx);
        if (blocks.length > 0) out.blocks = blocks;
      } else if (spec?.content !== 'none' && (hasText || elems.length > 0)) {
        out.runs = inlines(rest);
      }
      break;
    }
  }
  return out as unknown as JinshuBlock;
}

/** What `markupToBlocks` read. The fields besides `blocks` and `problems` are those of a `<doc>` around them. */
export interface MarkupReadResult {
  readonly blocks: readonly JinshuBlock[];
  readonly problems: readonly Problem[];
  readonly title?: string;
  readonly lang?: string;
  readonly id?: string;
  readonly version?: number;
  readonly template?: string;
  readonly meta?: Readonly<Record<string, unknown>>;
}

/** Text around blocks is dropped with a warning; text alone is no markup. */
const strayProblem = (words: string, hasBlocks: boolean): Problem =>
  hasBlocks ? { code: 'PARSE', severity: 'warning', message: `The words "${shortened(words)}" ${WORDS_LEFT_OUT}` } : { code: 'PARSE', severity: 'error', message: EXPECTED_MARKUP };

/**
 * Reads Jinshu Markup, blocks or a whole `<doc>`. Never throws: what cannot be read is left out, with a problem.
 * An `error` means the markup is not to be used. Blocks without an id get a new one.
 */
export function markupToBlocks(markup: string, options?: CheckOptions): MarkupReadResult {
  let hasHeld = false;
  const parsed = parseMarkupHolding(markup, { registry: options?.registry, check: options }, () => (hasHeld = true));
  if (!hasHeld) return parsed;
  // A link to a block written here stays with it: whoever puts the blocks in gives both the id they can have.
  const written = new Set<unknown>();
  visitBlocks(parsed.blocks, { block: ({ id }) => void written.add(id), nestedId: id => void written.add(id) });
  const { blocks, problems } = withoutHeldLinks(parsed.blocks, written);
  return { ...parsed, blocks: [...blocks], problems: [...parsed.problems, ...problems] };
}

/** {@link markupToBlocks}, where `holdLink` takes the links whose target may yet be found. */
export function parseMarkupHolding(
  markup: string,
  options: { readonly registry?: JinshuRegistry; readonly existingAtoms?: ExistingAtoms; readonly check?: CheckOptions } | undefined,
  holdLink: (() => void) | undefined,
): MarkupReadResult {
  const normalized = String(markup ?? '').replace(/\r\n?/g, '\n');
  const parser = new XmlParser(normalized);
  const nodes = parser.parseNodes();
  const problems: Problem[] = [...parser.problems];
  const ctx: ParseContext = { problems, registry: options?.registry ?? emptyRegistry, existingAtoms: options?.existingAtoms, check: options?.check, holdLink };

  let content: readonly XmlNode[] = nodes;
  let rootElements = elementNodes(nodes);
  const docFields: Rec = {};

  if (rootElements.length === 1 && rootElements[0].tag === 'doc') {
    readFieldAttributes(rootElements[0].attributes ?? {}, DOC_FIELDS, docFields);
    content = rootElements[0].children ?? [];
    rootElements = elementNodes(content);
    const metaNode = rootElements.find(n => n.tag === 'meta');
    if (metaNode) {
      const meta = parseJsonChild(metaNode, ctx);
      if (meta) docFields.meta = meta;
      rootElements = rootElements.filter(n => n !== metaNode);
    }
  }

  const blocks: JinshuBlock[] = [];
  for (const el of rootElements) {
    const b = nodeToBlock(el, ctx);
    if (b) blocks.push(b);
  }
  const words = strayWords(textBetween(content));
  if (words) problems.push(strayProblem(words, rootElements.length > 0));

  return {
    blocks,
    problems,
    ...(typeof docFields.title === 'string' ? { title: docFields.title } : {}),
    ...(typeof docFields.lang === 'string' ? { lang: docFields.lang } : {}),
    ...(typeof docFields.id === 'string' ? { id: docFields.id } : {}),
    ...(typeof docFields.version === 'number' ? { version: docFields.version } : {}),
    ...(typeof docFields.template === 'string' ? { template: docFields.template } : {}),
    ...(docFields.meta ? { meta: docFields.meta as Rec } : {}),
  };
}

/** Parses an inline Jinshu Markup fragment (used by `edit` op). Rejects block tags. */
export function parseInlineMarkup(
  markup: string,
  options?: {
    readonly existingAtoms?: ExistingAtoms;
    /** @default false */
    readonly inHeading?: boolean;
    readonly registry?: JinshuRegistry;
    readonly check?: CheckOptions;
  },
): { readonly runs: readonly Inline[]; readonly problems: readonly Problem[] } {
  return parseInlineHolding(markup, options);
}

/** {@link parseInlineMarkup}, as {@link parseMarkupHolding}. */
export function parseInlineHolding(
  markup: string,
  options: Parameters<typeof parseInlineMarkup>[1],
  holdLink?: () => void,
): { readonly runs: readonly Inline[]; readonly problems: readonly Problem[] } {
  const normalized = String(markup ?? '').replace(/\r\n?/g, '\n');
  const parser = new XmlParser(normalized);
  const nodes = parser.parseNodes();
  const problems: Problem[] = [...parser.problems];
  const ctx: ParseContext = { problems, registry: options?.registry ?? emptyRegistry, existingAtoms: options?.existingAtoms, check: options?.check, holdLink };
  const runs = nodesToInlines(nodes, {}, ctx, options?.inHeading);
  return { runs, problems };
}

/** Helper to fingerprint a block's textual content for `rewrite` ID alignment. */
export function blockFingerprint(block: JinshuBlock): string {
  switch (block.type) {
    case 'paragraph':
    case 'heading':
      return `${block.type}:${plainText(block.runs).trim().slice(0, 80)}`;
    case 'code':
      return `code:${block.language}:${String(block.code).trim().slice(0, 80)}`;
    case 'math':
      return `math:${String(block.latex).trim().slice(0, 80)}`;
    case 'image':
    case 'video':
    case 'audio':
    case 'file':
      return `${block.type}:${block.src}`;
    default:
      return `${block.type}:${JSON.stringify(block).slice(0, 80)}`;
  }
}

const DOC_OPEN_RE = /^\s*<doc(?:\s+[\w-]+(?:\s*=\s*"[^"]*")?)*\s*>/i;
/** A document's opening tag that may still go on. */
const DOC_OPENING_RE = /^\s*<(?:d(?:oc?)?)?$|^\s*<doc\s(?:[^">]|"[^"]*")*(?:"[^"]*)?$/i;

interface MadeId {
  readonly from: string;
  readonly id: string;
}

/** The document a stream goes into: its ids are not for new blocks. */
export interface StreamDocument {
  isTaken(id: string): boolean;
  readonly atoms?: ExistingAtoms;
}
const NO_DOCUMENT: StreamDocument = { isTaken: () => false };

/**
 * Reads markup as it arrives. A block is done at its closing tag and never read again; only the text after
 * the last one is, so a long answer costs what its text does.
 */
export class MarkupReader {
  /** The blocks that are done, each the same object from then on. */
  readonly done: JinshuBlock[] = [];
  /** The blocks still being written, as far as they came. */
  open: readonly JinshuBlock[] = [];
  private readonly found: Problem[] = [];
  private readonly registry: JinshuRegistry;
  private rest = '';
  private isInDoc: boolean | undefined;
  /** The words that stood in no block. */
  private strays = '';
  private readonly target: StreamDocument;
  /** The ids of what is done. */
  private readonly names = new Set<string>();
  /** What was written with an id it could not have. */
  readonly renamed: NewId[] = [];
  /** The ids made for each block still open, by their order in it, so reading it again as it grows keeps its rows. */
  private made: readonly MadeId[][] = [];
  private hasHeldLinks = false;

  constructor(registry: JinshuRegistry, target: StreamDocument = NO_DOCUMENT) {
    this.registry = registry;
    this.target = target;
  }

  /** Whether something written so far has this id. */
  has(id: string): boolean {
    return this.names.has(id);
  }

  /** What was written, for the document: links to a block that has another id than was written go to it. */
  blocks(): readonly JinshuBlock[] {
    const moved = withMovedLinks([...this.done, ...this.open], this.renamed);
    return this.hasHeldLinks ? withoutHeldLinks(moved).blocks : moved;
  }

  /** Takes the next piece in; the problems are those of what is done. */
  push(piece: string): readonly Problem[] {
    this.rest += piece;
    // The other half of a line break may be in the next piece.
    const isCut = this.rest.endsWith('\r');
    this.read((isCut ? this.rest.slice(0, -1) : this.rest).replace(/\r\n?/g, '\n'), false);
    if (isCut) this.rest += '\r';
    return this.found;
  }

  /** The end: what is open is read as it stands. */
  finish(): readonly Problem[] {
    this.read(this.rest.replace(/\r\n?/g, '\n'), true);
    this.open = [];
    this.found.push(...renamedProblem(this.renamed));
    if (this.hasHeldLinks) this.found.push(...withoutHeldLinks(withMovedLinks(this.done, this.renamed)).problems);
    const words = strayWords(this.strays);
    if (words || this.done.length === 0) this.found.push(strayProblem(words, this.done.length > 0));
    return this.found;
  }

  private read(text: string, isLast: boolean): void {
    const was = this.made;
    const made: MadeId[][] = [];
    // The ids of the blocks still open, which are read again.
    const now = new Set<string>();
    this.rest = text;
    if (this.isInDoc === undefined) {
      // A model may put its whole answer in a code fence.
      if (!isLast && /^\s*(?:`{1,2}|```\w*[ \t]*)$/.test(text)) return;
      text = text.replace(/^\s*```\w*[ \t]*\n/, '');
      this.rest = text;
      if (!isLast && (text.trim() === '' || DOC_OPENING_RE.test(text))) return;
      const doc = DOC_OPEN_RE.exec(text);
      this.isInDoc = doc !== null;
      if (doc) this.rest = text.slice(doc[0].length);
    }
    let seen = 0;
    const take = (node: XmlNode | null, problems: Problem[], isDone: boolean): JinshuBlock[] => {
      if (!node || (this.isInDoc && node.tag === 'meta')) return [];
      const own = [...(was[seen] ?? [])];
      let count = 0;
      const isFree = (id: string) => isId(id) && !this.names.has(id) && !now.has(id) && !this.target.isTaken(id);
      const idOf = (written: string | undefined, prefix: string, isAtom = false) => {
        const at = count++;
        let id = written || '';
        if (!id || !isFree(id)) {
          const from = id || prefix;
          if (own[at]?.from !== from || !isFree(own[at].id)) own[at] = { from, id: newBlockId(from) };
          while (!isFree(own[at].id)) own[at] = { from, id: newBlockId(from) };
          id = own[at].id;
          if (written && isDone && !isAtom) this.renamed.push({ from: written, to: id, ...(this.names.has(written) ? { isRepeat: true as const } : {}) });
        }
        (isDone ? this.names : now).add(id);
        return id;
      };
      const block = nodeToBlock(node, { problems, registry: this.registry, existingAtoms: this.target.atoms, idOf, holdLink: () => (this.hasHeldLinks = true) });
      if (!block) return [];
      seen += 1;
      if (!isDone) made.push(own);
      return [block];
    };
    const parser = new XmlParser(this.rest);
    let end = 0;
    for (let root = parser.nextRoot(); root && (root.isWhole || isLast); root = parser.nextRoot()) {
      const problems = parser.problems.splice(0);
      const isDocEnd = this.isInDoc && /^<\/doc\s*>$/i.test(this.rest.slice(end, root.end));
      this.done.push(...take(root.node, problems, true));
      if (!isDocEnd) this.found.push(...problems);
      if (!root.node && this.rest[end] !== '<') this.strays += this.rest.slice(end, root.end);
      end = root.end;
    }
    this.rest = this.rest.slice(end);
    // A paragraph shows as it is written: closed for now where it stands.
    const cut = /<(p|h1|h2|h3|h4|math)\b[^>]*>([^<]*)$/.exec(this.rest);
    const preview = new XmlParser(cut ? `${this.rest}</${cut[1]}>` : this.rest);
    const open: JinshuBlock[] = [];
    for (let root = preview.nextRoot(); root; root = preview.nextRoot()) open.push(...take(root.node, [], false));
    this.open = open;
    this.made = made;
  }
}

/**
 * Field specs: the single table of every field of every block, inline and nested record.
 * Validation, canonical form, `update` op checks, markup attributes and the AI schema
 * export all read it; nothing else keeps its own list of keys.
 */
import type { BuiltinBlockType, InlineKind } from './types.ts';

export type FieldType =
  | 'id'
  | 'string'
  | 'integer'
  | 'number'
  | 'boolean'
  /** A flag that is either `true` or absent (inline marks, `headerRow`). */
  | 'true'
  | 'object'
  | 'number-list'
  | 'integer-list'
  | 'enum-list'
  | 'inlines'
  | 'blocks'
  | 'items'
  | 'columns'
  | 'rows'
  | 'cells'
  | 'chapters'
  | 'subtitles';

/** Text a person reads or wrote, which goes along wherever a copy goes; the address of what the block is about; or neither. */
export type FieldHolds = 'words' | 'address' | 'data';

/** Text of any kind says what it holds, so that no new field goes missing from a copy without a word. */
export type FieldSpec = FieldShape &
  (
    | { readonly type: 'string' | 'object'; readonly holds: FieldHolds; readonly enum?: undefined }
    | { readonly type: 'string'; readonly enum: readonly string[]; readonly holds?: undefined }
    | { readonly type: Exclude<FieldType, 'string' | 'object'>; readonly enum?: readonly (string | number)[]; readonly holds?: undefined }
  );

interface FieldShape {
  readonly name: string;
  readonly type: FieldType;
  /** Allowed values (for `enum-list`: allowed element values). */
  readonly enum?: readonly (string | number)[];
  /** @default false */
  readonly required?: boolean;
  /** Canonical form omits an optional field equal to its default. */
  readonly default?: unknown;
  /** Lower bound for numbers and list elements (inclusive). */
  readonly min?: number;
  /** Numbers (and list elements) must be > 0. @default false */
  readonly positive?: boolean;
  /** @default false */
  readonly nonEmpty?: boolean;
  /** Optional strings normally drop `''`; this keeps it (alt="" marks a decorative image). @default false */
  readonly keepEmpty?: boolean;
  /** A BCP 47 language tag, stored in its canonical case (`en-US`). @default false */
  readonly languageTag?: boolean;
  /** URL-like string checked by `validateSrc` or `validateLink`. */
  readonly url?: 'src' | 'link';
  /** Content or identity: cannot be set through `update` (use replace / text ops). @default false */
  readonly structural?: boolean;
  /** Where markup carries it when not an attribute: in the tag name, or as the element's text content. */
  readonly markup?: 'tag' | 'content';
  readonly description?: string;
}

const id: FieldSpec = { name: 'id', type: 'id', required: true, structural: true };
const type: FieldSpec = { name: 'type', type: 'string', holds: 'data', required: true, structural: true, markup: 'tag' };
const runs: FieldSpec = { name: 'runs', type: 'inlines', required: true, structural: true };
const blocks: FieldSpec = { name: 'blocks', type: 'blocks', required: true, structural: true };
const src: FieldSpec = { name: 'src', type: 'string', holds: 'address', required: true, nonEmpty: true, url: 'src' };
const caption: FieldSpec = { name: 'caption', type: 'inlines' };
const durationMs: FieldSpec = { name: 'durationMs', type: 'integer', min: 0 };
const chapters: FieldSpec = { name: 'chapters', type: 'chapters' };

export const BLOCK_FIELDS: Readonly<Record<BuiltinBlockType, readonly FieldSpec[]>> = {
  paragraph: [id, type, runs],
  heading: [id, type, { name: 'level', type: 'integer', enum: [1, 2, 3, 4], required: true, markup: 'tag' }, runs],
  quote: [id, type, blocks],
  callout: [
    id,
    type,
    { name: 'tone', type: 'string', enum: ['info', 'tip', 'warning', 'danger'], required: true, default: 'info' },
    { name: 'title', type: 'inlines' },
    blocks,
  ],
  details: [
    id,
    type,
    { name: 'summary', type: 'inlines', required: true },
    { name: 'defaultOpen', type: 'boolean', default: false },
    blocks,
  ],
  list: [
    id,
    type,
    { name: 'style', type: 'string', enum: ['bullet', 'ordered', 'task'], required: true, default: 'bullet' },
    { name: 'start', type: 'integer', min: 0, default: 1 },
    { name: 'items', type: 'items', required: true, structural: true },
  ],
  code: [
    id,
    type,
    { name: 'language', type: 'string', holds: 'data', required: true, default: 'text' },
    { name: 'code', type: 'string', holds: 'words', required: true, markup: 'content' },
    { name: 'filename', type: 'string', holds: 'words' },
    { name: 'highlightLines', type: 'integer-list', min: 1 },
  ],
  math: [id, type, { name: 'latex', type: 'string', holds: 'words', required: true, markup: 'content' }],
  table: [
    id,
    type,
    { name: 'align', type: 'enum-list', enum: ['start', 'center', 'end'] },
    { name: 'widths', type: 'number-list', positive: true },
    { name: 'headerRow', type: 'true' },
    { name: 'rows', type: 'rows', required: true, structural: true },
  ],
  columns: [
    id,
    type,
    { name: 'widths', type: 'number-list', positive: true },
    { name: 'columns', type: 'columns', required: true, structural: true },
  ],
  divider: [id, type],
  image: [
    id,
    type,
    src,
    { name: 'alt', type: 'string', holds: 'words', keepEmpty: true },
    { name: 'width', type: 'integer', min: 1 },
    { name: 'height', type: 'integer', min: 1 },
    caption,
    { name: 'size', type: 'string', enum: ['sm', 'md', 'full'], default: 'full' },
  ],
  video: [
    id,
    type,
    src,
    { name: 'poster', type: 'string', holds: 'data', url: 'src' },
    durationMs,
    caption,
    chapters,
    { name: 'subtitles', type: 'subtitles' },
    { name: 'seek', type: 'string', enum: ['played-only', 'none'] },
    { name: 'maxRate', type: 'number', positive: true },
  ],
  audio: [
    id,
    type,
    src,
    { name: 'title', type: 'string', holds: 'words' },
    { name: 'cover', type: 'string', holds: 'data', url: 'src' },
    durationMs,
    chapters,
    { name: 'transcript', type: 'blocks', structural: true },
  ],
  file: [
    id,
    type,
    { name: 'display', type: 'string', enum: ['attachment', 'inline'] },
    src,
    { name: 'name', type: 'string', holds: 'words', required: true, nonEmpty: true },
    { name: 'mimeType', type: 'string', holds: 'data' },
    { name: 'sizeBytes', type: 'integer', min: 0 },
    { name: 'pageCount', type: 'integer', min: 0 },
    { name: 'description', type: 'string', holds: 'words' },
  ],
};

export const CUSTOM_BLOCK_FIELDS: readonly FieldSpec[] = [
  id,
  type,
  { name: 'version', type: 'integer', min: 1, required: true, default: 1, structural: true },
  // What of it a person reads is in `fallback`.
  { name: 'attributes', type: 'object', holds: 'data', required: true },
  { name: 'fallback', type: 'string', holds: 'words' },
  { name: 'runs', type: 'inlines', structural: true },
  { name: 'blocks', type: 'blocks', structural: true },
];

export const LIST_ITEM_FIELDS: readonly FieldSpec[] = [
  id,
  { name: 'checked', type: 'boolean', default: false },
  runs,
  { name: 'blocks', type: 'blocks', structural: true },
];

export const COLUMN_FIELDS: readonly FieldSpec[] = [id, blocks];

export const TABLE_ROW_FIELDS: readonly FieldSpec[] = [id, { name: 'cells', type: 'cells', required: true, structural: true }];

export const TABLE_CELL_FIELDS: readonly FieldSpec[] = [runs];

export const CHAPTER_FIELDS: readonly FieldSpec[] = [
  { name: 'atMs', type: 'integer', min: 0, required: true },
  { name: 'title', type: 'string', holds: 'words', required: true, markup: 'content' },
];

export const SUBTITLE_FIELDS: readonly FieldSpec[] = [
  { name: 'src', type: 'string', holds: 'address', nonEmpty: true, url: 'src' },
  { name: 'lang', type: 'string', holds: 'data', required: true, nonEmpty: true, languageTag: true },
  { name: 'label', type: 'string', holds: 'words', required: true },
  { name: 'vtt', type: 'string', holds: 'words', nonEmpty: true, markup: 'content' },
];

export const DOC_FIELDS: readonly FieldSpec[] = [
  { name: 'version', type: 'integer', min: 1, required: true, default: 1 },
  { name: 'id', type: 'string', holds: 'data' },
  { name: 'title', type: 'string', holds: 'words' },
  { name: 'lang', type: 'string', holds: 'data', languageTag: true },
  { name: 'template', type: 'string', holds: 'data' },
  { name: 'meta', type: 'object', holds: 'data' },
  { name: 'blocks', type: 'blocks', required: true, structural: true },
];

/** Inline run marks in canonical order; every mark is optional and omitted when off. */
export const RUN_MARK_FIELDS: readonly FieldSpec[] = [
  { name: 'bold', type: 'true' },
  { name: 'italic', type: 'true' },
  { name: 'underline', type: 'true' },
  { name: 'strike', type: 'true' },
  { name: 'code', type: 'true' },
  { name: 'script', type: 'string', enum: ['sub', 'super'] },
  { name: 'highlight', type: 'string', enum: ['accent', 'warning', 'success', 'danger'] },
  { name: 'link', type: 'string', holds: 'address', url: 'link' },
];

export const INLINE_FIELDS: Readonly<Record<InlineKind, readonly FieldSpec[]>> = {
  text: [{ name: 'text', type: 'string', holds: 'words', required: true }, ...RUN_MARK_FIELDS],
  break: [{ name: 'break', type: 'true', required: true }],
  math: [{ name: 'math', type: 'string', holds: 'words', required: true }],
  atom: [
    { name: 'id', type: 'id', required: true },
    { name: 'inline', type: 'string', holds: 'data', required: true, markup: 'tag' },
    { name: 'version', type: 'integer', min: 1, required: true, default: 1 },
    { name: 'attributes', type: 'object', holds: 'data', required: true },
    { name: 'fallback', type: 'string', holds: 'words', required: true },
  ],
};

/** Field types written as one markup attribute (`name="value"`) unless `markup` says otherwise. */
export const ATTR_FIELD_TYPES: ReadonlySet<FieldType> = new Set<FieldType>([
  'id',
  'string',
  'integer',
  'number',
  'boolean',
  'true',
  'number-list',
  'integer-list',
  'enum-list',
]);

/** Fields written as markup attributes, in table order. */
export function attributeFields(fields: readonly FieldSpec[]): FieldSpec[] {
  return fields.filter(f => ATTR_FIELD_TYPES.has(f.type) && f.markup === undefined);
}

export function isBuiltinBlockType(value: unknown): value is BuiltinBlockType {
  return typeof value === 'string' && Object.prototype.hasOwnProperty.call(BLOCK_FIELDS, value);
}

/** Field table for a block type: built-in table, one table for all `x-…`, or `undefined`. */
export function blockFields(blockType: unknown): readonly FieldSpec[] | undefined {
  if (isBuiltinBlockType(blockType)) return BLOCK_FIELDS[blockType];
  if (typeof blockType === 'string' && blockType.startsWith('x-')) return CUSTOM_BLOCK_FIELDS;
  return undefined;
}

const namesOf = new WeakMap<readonly FieldSpec[], ReadonlySet<string>>();

export function fieldNames(fields: readonly FieldSpec[]): ReadonlySet<string> {
  let names = namesOf.get(fields);
  if (!names) namesOf.set(fields, (names = new Set(fields.map(f => f.name))));
  return names;
}

/** Fields `update` may set on a block of this type. */
export function updatableFields(fields: readonly FieldSpec[]): FieldSpec[] {
  return fields.filter(f => !f.structural);
}

/** How deep blocks that hold blocks nest, lists included: past 18, no host draws the editor. */
/** The name of a custom block or inline. */
export const EXT_TYPE_RE = /^x-[a-z0-9]+-[a-z0-9-]+$/;

export const MAX_NESTING = 16;
export const MAX_LIST_DEPTH = 6;
/** How deep a reader of Markdown or HTML nests quotes, which leaves room for lists in the innermost; the text of a deeper one goes on in that. */
export const MAX_QUOTE_DEPTH = MAX_NESTING - MAX_LIST_DEPTH;

/** The fields of what a field of such a type is a list of. */
export const PARTS: Readonly<Partial<Record<FieldType, readonly FieldSpec[]>>> = {
  items: LIST_ITEM_FIELDS,
  columns: COLUMN_FIELDS,
  rows: TABLE_ROW_FIELDS,
  cells: TABLE_CELL_FIELDS,
  chapters: CHAPTER_FIELDS,
  subtitles: SUBTITLE_FIELDS,
};

export function isRecord(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}

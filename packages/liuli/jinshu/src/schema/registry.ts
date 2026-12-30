import { BLOCK_FIELDS, EXT_TYPE_RE, INLINE_FIELDS, LIST_ITEM_FIELDS, TABLE_CELL_FIELDS, TABLE_ROW_FIELDS, attributeFields, updatableFields, type FieldSpec } from './fields.ts';
import { formatAllows, MARKDOWN_MARKS, MARKDOWN_ITEM_FIELDS, MARKDOWN_ROW_FIELDS, MARKDOWN_CELL_FIELDS } from './profile.ts';
import type {
  JinshuFormat,
  BuiltinBlockType,
  BlockSpec,
  FilePolicy,
  InlineSpec,
  JinshuRegistry,
  JsonSchema,
} from './types.ts';

const wrongSpec = (what: string, why: string) => new TypeError(`Jinshu: ${what} ${why}`);

/** Throws for a slip in `spec` that would otherwise show only when a document uses it. */
function checkSpec(spec: BlockSpec<any> | InlineSpec<any>, key: 'type' | 'inline'): void {
  const given: Readonly<Record<string, unknown>> = typeof spec === 'object' && spec !== null ? { ...spec } : {};
  const { [key]: name, version, upgrade, attributesSchema, content, aiDescription, fallbackText } = given;
  const kind = key === 'type' ? 'a custom block' : 'a custom inline';
  if (typeof name !== 'string' || !EXT_TYPE_RE.test(name)) throw wrongSpec(kind, `is named by \`${key}\` as 'x-<app>-<name>', in lowercase letters, digits and "-", such as '${key === 'type' ? 'x-school-quiz' : 'x-school-due'}'; it was ${JSON.stringify(name)}.`);
  if (!Number.isInteger(version) || (version as number) < 1) throw wrongSpec(`"${name}"`, 'needs a `version`, a whole number from 1.');
  if (upgrade !== undefined ? typeof upgrade !== 'function' : (version as number) > 1) throw wrongSpec(`"${name}"`, `is at version ${String(version)}, so it needs an \`upgrade\`, a function from the attributes an older version wrote to those of today: documents still hold blocks of version ${(version as number) - 1}.`);
  if (typeof attributesSchema !== 'object' || attributesSchema === null) throw wrongSpec(`"${name}"`, "needs an `attributesSchema`, such as { type: 'object', properties: { … } }.");
  if (key === 'type' && content !== 'none' && content !== 'inline' && !(typeof content === 'object' && content !== null)) throw wrongSpec(`"${name}"`, "needs its `content`: 'none', 'inline' or { blocks }.");
  if (typeof aiDescription !== 'string' || aiDescription.trim() === '') throw wrongSpec(`"${name}"`, 'needs an `aiDescription`: it is what tells a model when to use it.');
  if (typeof fallbackText !== 'function') throw wrongSpec(`"${name}"`, 'needs a `fallbackText`, a function from its attributes to the text that stands for it elsewhere.');
}

/** A custom block type, checked at once: a slip in `spec` throws here. Its attributes are typed from here on, in `BlockProps<typeof …>`. */
export function defineBlock<TAttrs extends Record<string, unknown>>(spec: BlockSpec<TAttrs>): BlockSpec<TAttrs> {
  checkSpec(spec, 'type');
  return Object.freeze({ ...spec });
}

/** A custom inline, checked at once: a slip in `spec` throws here. */
export function defineInline<TAttrs extends Record<string, unknown>>(spec: InlineSpec<TAttrs>): InlineSpec<TAttrs> {
  checkSpec(spec, 'inline');
  return Object.freeze({ ...spec });
}

/** Custom blocks and inlines, for the source and for every function here that takes `registry`. Throws when two share a name. */
export function createRegistry(specs?: {
  readonly blocks?: readonly BlockSpec<any>[];
  readonly inlines?: readonly InlineSpec<any>[];
}): JinshuRegistry {
  const blocks = new Map<string, BlockSpec<any>>();
  const inlines = new Map<string, InlineSpec<any>>();
  const add = <T extends BlockSpec<any> | InlineSpec<any>>(to: Map<string, T>, spec: T, key: 'type' | 'inline', name: string) => {
    checkSpec(spec, key);
    if (to.has(name)) throw wrongSpec('a registry', `has "${name}" twice; each name stands for one.`);
    to.set(name, spec);
  };
  for (const b of specs?.blocks ?? []) add(blocks, b, 'type', b?.type);
  for (const i of specs?.inlines ?? []) add(inlines, i, 'inline', i?.inline);
  return { blocks, inlines };
}

export const emptyRegistry: JinshuRegistry = createRegistry();

/** Validates a runtime value against a `JsonSchema` subset, returning error messages. */
export function validateJsonSchema(value: unknown, schema: JsonSchema<unknown>, path = 'attributes'): string[] {
  const errors: string[] = [];
  if (schema.enum !== undefined) {
    if (!schema.enum.some(item => Object.is(item, value))) {
      errors.push(`${path}: must be one of ${JSON.stringify(schema.enum)}`);
      return errors;
    }
  }
  if (schema.type !== undefined) {
    switch (schema.type) {
      case 'null':
        if (value !== null) errors.push(`${path}: expected null`);
        return errors;
      case 'boolean':
        if (typeof value !== 'boolean') errors.push(`${path}: expected boolean`);
        return errors;
      case 'string':
        if (typeof value !== 'string') {
          errors.push(`${path}: expected string`);
          return errors;
        }
        if (schema.minLength !== undefined && value.length < schema.minLength) {
          errors.push(`${path}: string length must be >= ${schema.minLength}`);
        }
        if (schema.maxLength !== undefined && value.length > schema.maxLength) {
          errors.push(`${path}: string length must be <= ${schema.maxLength}`);
        }
        return errors;
      case 'number':
      case 'integer':
        if (typeof value !== 'number' || !Number.isFinite(value)) {
          errors.push(`${path}: expected ${schema.type}`);
          return errors;
        }
        if (schema.type === 'integer' && !Number.isInteger(value)) {
          errors.push(`${path}: expected integer`);
        }
        if (schema.minimum !== undefined && value < schema.minimum) {
          errors.push(`${path}: must be >= ${schema.minimum}`);
        }
        if (schema.maximum !== undefined && value > schema.maximum) {
          errors.push(`${path}: must be <= ${schema.maximum}`);
        }
        return errors;
      case 'array':
        if (!Array.isArray(value)) {
          errors.push(`${path}: expected array`);
          return errors;
        }
        if (schema.items) {
          for (let i = 0; i < value.length; i++) {
            errors.push(...validateJsonSchema(value[i], schema.items, `${path}[${i}]`));
          }
        }
        return errors;
      case 'object':
        if (typeof value !== 'object' || value === null || Array.isArray(value)) {
          errors.push(`${path}: expected object`);
          return errors;
        }
        const record = value as Record<string, unknown>;
        // Own keys only: `in` would find `constructor` or `toString` on any object.
        const has = (owner: object | undefined, key: string) => owner !== undefined && Object.prototype.hasOwnProperty.call(owner, key);
        if (schema.required) {
          for (const key of schema.required) {
            if (!has(record, key) || record[key] === undefined) {
              errors.push(`${path}.${key}: required property is missing`);
            }
          }
        }
        if (schema.properties) {
          for (const [key, propSchema] of Object.entries(schema.properties)) {
            if (has(record, key) && record[key] !== undefined) {
              errors.push(...validateJsonSchema(record[key], propSchema, `${path}.${key}`));
            }
          }
        }
        const extra = schema.additionalProperties;
        if (extra !== undefined && extra !== true) {
          for (const key of Object.keys(record)) {
            if (has(schema.properties, key)) continue;
            if (extra === false) errors.push(`${path}.${key}: unexpected property`);
            else errors.push(...validateJsonSchema(record[key], extra, `${path}.${key}`));
          }
        }
        return errors;
    }
  }
  return errors;
}

/** What `exportAiSchema` gives a host that writes its own tools: `markupGuide` for the prompt, `operationsSchema` for the parameters. */
export interface ExportedAiSchema {
  readonly markupGuide: string;
  readonly customBlocks: readonly {
    readonly type: string;
    readonly version: number;
    readonly content: BlockSpec['content'];
    readonly description: string;
    readonly attributesSchema: JsonSchema<unknown>;
    readonly example?: Readonly<Record<string, unknown>>;
  }[];
  readonly customInlines: readonly {
    readonly inline: string;
    readonly version: number;
    readonly description: string;
    readonly attributesSchema: JsonSchema<unknown>;
    readonly example?: Readonly<Record<string, unknown>>;
  }[];
  readonly operationsSchema: Readonly<Record<string, unknown>>;
}

/** A guide to Jinshu Markup for the document's `format` (JSON by default), the available custom types and the JSON Schema for edits. */
export function exportAiSchema(
  options: { readonly registry?: JinshuRegistry; readonly filePolicy?: FilePolicy; readonly format?: JinshuFormat } = {},
): ExportedAiSchema {
  const { format = 'json', filePolicy } = options;
  const markdown = format === 'markdown';
  const registry = markdown ? emptyRegistry : options.registry ?? emptyRegistry;
  const allowInlineFile = filePolicy?.inline !== 'never';
  const customBlocks = Array.from(registry.blocks.values()).map(spec => ({
    type: spec.type,
    version: spec.version,
    content: spec.content,
    description: spec.aiDescription,
    attributesSchema: spec.attributesSchema,
    ...(spec.aiExample ? { example: spec.aiExample } : {}),
  }));
  const customInlines = Array.from(registry.inlines.values()).map(spec => ({
    inline: spec.inline,
    version: spec.version,
    description: spec.aiDescription,
    attributesSchema: spec.attributesSchema,
    ...(spec.aiExample ? { example: spec.aiExample } : {}),
  }));

  const markupLines = markdown ? [
    'Write Jinshu Markup for a Markdown document. Use only the tags and attributes below. One unsupported feature can cause the entire edit to fail.',
    'Use lowercase tags, double quotes around values and explicit closing tags. Write &lt; &gt; &amp; for < > & in text.',
    'Keep existing ids when rewriting blocks. Leave ids out of new blocks, items and rows.',
    'Use a leading <h1> for the document name. Brackets indicate optional attributes. Separate table alignments with commas, as in align="start,end".',
    ...BLOCK_MARKUP_ORDER.filter(block => formatAllows(format, { block })).map(type => `  ${blockMarkupLine(type, allowInlineFile, format)}`),
    'Start each table with a header row of <th> cells. Use <td> for the remaining rows. Keep each cell on one line.',
    'Nest inline tags in this order, outermost first. Use <a href="...">, <b>, <i>, <s> and <code>. Use <br/> outside headings and tables. Keep <math>...</math> on one line without $ or spaces at either end.',
    'For edit, match find against plain text and write replace as inline markup.',
  ] : [
    'Jinshu Markup (strict XML subset, lowercase tags, double-quoted attribute values, explicit closing tags; a bare flag such as defaultOpen means true).',
    'An attribute has the same name and unit as the JSON field (durationMs="125400", width="480"); a list has commas, and for a table or columns one entry per column (align="start,end", widths="2,1").',
    'There are no other tags than these: a list is <list>, not <ul> or <ol>; a picture <image>, a quotation <quote>, a highlight <mark>.',
    'Leave id out of what is new: every block, item, row and column gets one. Write an id only to keep one the document has, as in rewrite; an id of your own is 1 to 32 of a-z, 0-9, _ and -, and used once.',
    'Blocks (attributes in brackets are optional):',
    ...BLOCK_MARKUP_ORDER.map(type => `  ${blockMarkupLine(type, allowInlineFile)}`),
    '  <x-scope-name [id] [version] [fallback]><attributes>{JSON}</attributes>inline or block content</x-scope-name> for custom blocks.',
    'Inline: <b>, <i>, <u>, <s>, <code>, <mark [tone="warning|success|danger"]>, <sub>, <sup>, <a href="...">, <br/>, <math>...</math>,',
    '  <x-scope-name [id] [version] [fallback]><attributes>{JSON}</attributes></x-scope-name> for an inline atom; to keep one the document has, write its tag and id alone.',
    'Canonical nesting order: a > mark > b > i > u > s > sub/sup > code. In text write &lt; &gt; &amp; for < > &.',
    'edit matches `find` against the plain text of the field; `replace` is inline markup (plain text keeps the marks at the match).',
    'Use replace to change runs, items, blocks, rows or columns. On a custom block, update sets keys of attributes directly. `fallback` is written for you.',
    ...ownMarkup(customBlocks, customInlines),
  ];

  const operationsSchema = buildOperationsSchema(format);

  return {
    markupGuide: markupLines.join('\n'),
    customBlocks,
    customInlines,
    operationsSchema,
  };
}

/** What a model reads of custom blocks and inlines. */
function ownMarkup(blocks: ExportedAiSchema['customBlocks'], inlines: ExportedAiSchema['customInlines']): string[] {
  const line = (tag: string, about: string, schema: JsonSchema<unknown>, example: Readonly<Record<string, unknown>> | undefined) =>
    `  <${tag}>: ${about} attributes: ${JSON.stringify(schema)}${example ? `; such as <${tag}><attributes>${JSON.stringify(example).replace(/&/g, '&amp;').replace(/</g, '&lt;')}</attributes></${tag}>` : ''}`;
  const holds = (content: BlockSpec['content']) => (content === 'none' ? '' : content === 'inline' ? ' It holds inline text.' : ` It holds blocks: ${content.blocks}.`);
  return [
    ...(blocks.length > 0 ? ["Custom blocks:", ...blocks.map(own => line(own.type, `${own.description}${holds(own.content)}`, own.attributesSchema, own.example))] : []),
    ...(inlines.length > 0 ? ["Custom inlines:", ...inlines.map(own => line(own.inline, own.description, own.attributesSchema, own.example))] : []),
  ];
}

const BLOCK_MARKUP_ORDER: readonly BuiltinBlockType[] = [
  'paragraph', 'heading', 'quote', 'callout', 'details', 'list', 'code', 'math', 'table', 'columns',
  'divider', 'image', 'video', 'audio', 'file',
];

const BLOCK_TAG: Readonly<Record<BuiltinBlockType, string>> = {
  paragraph: 'p', heading: 'h1..h4', quote: 'quote', callout: 'callout', details: 'details', list: 'list',
  code: 'code', math: 'math', table: 'table', columns: 'columns', divider: 'divider', image: 'image',
  video: 'video', audio: 'audio', file: 'file',
};

const BLOCK_BODY: Partial<Record<BuiltinBlockType, string>> = {
  paragraph: 'inline',
  heading: 'inline',
  quote: 'blocks',
  callout: '<title>inline</title> blocks',
  details: '<summary>inline</summary> blocks',
  list: '<li [id] [checked]>inline, or <p>inline</p> + child blocks</li>',
  code: 'a ``` fence line, the code, the same fence line (longer fence if the code has ```)',
  math: 'LaTeX',
  table: '<tr [id]><th|td>inline</th|td></tr> (headerRow: the first row is the header)',
  columns: '<col [id]>blocks</col>',
  image: '<caption>inline</caption>',
  video: '<caption>inline</caption> <chapter atMs>title</chapter> <track [src] lang label>[WebVTT text]</track>',
  audio: '<chapter atMs>title</chapter> transcript paragraphs',
};

function attributeText(f: FieldSpec): string {
  const value = f.enum ? `"${f.enum.join('|')}${f.type === 'enum-list' ? ',…' : ''}"` : '';
  const text = `${f.name}${value ? `=${value}` : ''}`;
  return f.required && f.default === undefined && f.type !== 'id' ? text : `[${text}]`;
}

/** One markup quick-reference line per block type, generated from the field table. */
function blockMarkupLine(type: BuiltinBlockType, allowInlineFile: boolean, format: JinshuFormat = 'json'): string {
  const fields = attributeFields(BLOCK_FIELDS[type]).filter(f => formatAllows(format, { block: type, field: f.name }) && !(type === 'file' && f.name === 'display' && !allowInlineFile));
  const attributes = fields.map(attributeText).join(' ');
  const tag = BLOCK_TAG[type];
  const body = format === 'markdown' && type === 'callout' ? 'blocks'
    : format === 'markdown' && type === 'image' ? undefined
    : BLOCK_BODY[type];
  const note = type === 'file' && !allowInlineFile ? ' (inline display disabled by host policy)' : '';
  return body ? `<${tag} ${attributes}>${body}</${tag}>${note}` : `<${tag} ${attributes}/>${note}`;
}

function fieldJsonSchema(f: FieldSpec): Record<string, unknown> {
  const base: Record<string, unknown> = {};
  switch (f.type) {
    case 'id':
    case 'string': base.type = 'string'; break;
    case 'integer': base.type = 'integer'; break;
    case 'number': base.type = 'number'; break;
    case 'boolean': base.type = 'boolean'; break;
    case 'true': base.const = true; break;
    case 'object': base.type = 'object'; break;
    case 'number-list':
    case 'integer-list': base.type = 'array'; base.items = { type: f.type === 'integer-list' ? 'integer' : 'number' }; break;
    case 'enum-list': base.type = 'array'; base.items = { enum: f.enum }; break;
    case 'inlines': base.type = 'array'; base.description = 'Inline JSON, such as [{ "text": "Words" }].'; break;
    default: base.type = 'array'; break;
  }
  if (f.enum && f.type !== 'enum-list') base.enum = f.enum;
  if (f.min !== undefined) base.minimum = f.min;
  return base;
}

const positionFor = (markdown: boolean) => ({
  type: 'object',
  description: 'Exactly one of { before: id } | { after: id } | { start: containerId | "doc" } | { end: containerId | "doc" }. ' + (markdown ? 'A container is a quote, callout, list or list item.' : 'A container is a quote, callout, details, list, list item or column.'),
  minProperties: 1,
  maxProperties: 1,
  properties: { before: { type: 'string' }, after: { type: 'string' }, start: { type: 'string' }, end: { type: 'string' } },
});

/** JSON alternatives to markup use the same fields, also inside lists, quotes and tables. */
function markdownShapes(blocks: readonly [string, readonly FieldSpec[]][]) {
  const record = (fields: readonly FieldSpec[], type?: string) => ({
    type: 'object', additionalProperties: false,
    required: fields.filter(f => f.name !== 'id' && (f.required || f.name === 'headerRow')).map(f => f.name),
    properties: Object.fromEntries(fields.map(f => [f.name, f.name === 'type' ? { const: type }
      : ['blocks', 'items', 'inlines', 'rows', 'cells'].includes(f.type) ? { type: 'array', items: { $ref: '#/$defs/' + f.type } }
      : fieldJsonSchema(f)])),
  });
  return {
    blocks: { oneOf: blocks.map(([name, fields]) => record(fields, name)) },
    items: record(LIST_ITEM_FIELDS.filter(f => MARKDOWN_ITEM_FIELDS.includes(f.name))),
    rows: record(TABLE_ROW_FIELDS.filter(f => MARKDOWN_ROW_FIELDS.includes(f.name))),
    cells: record(TABLE_CELL_FIELDS.filter(f => MARKDOWN_CELL_FIELDS.includes(f.name))),
    inlines: { oneOf: [record(INLINE_FIELDS.text.filter(f => f.name === 'text' || f.name in MARKDOWN_MARKS)), record(INLINE_FIELDS.break), record(INLINE_FIELDS.math)] },
  };
}

/** Per-op JSON Schema (`oneOf`), with `update` attributes described from the field table. */
function buildOperationsSchema(format: JinshuFormat): Record<string, unknown> {
  const markdown = format === 'markdown';
  const position = positionFor(markdown);
  const blocks = BLOCK_MARKUP_ORDER.filter(block => formatAllows(format, { block })).map(block =>
    [block, BLOCK_FIELDS[block].filter(f => formatAllows(format, { block, field: f.name }))] as [string, FieldSpec[]]);
  const arrayOf = (name: string) => ({ type: 'array', ...(markdown ? { items: { $ref: '#/$defs/' + name } } : {}) });
  const blockInputs = { ...arrayOf('blocks'), minItems: 1, description: 'The same as JSON blocks, for a program; a model writes markup.' };
  const opSchema = (op: string, required: readonly string[], properties: Record<string, unknown>, description: string) => ({
    type: 'object',
    description,
    required: ['op', ...required],
    additionalProperties: false,
    properties: { op: { const: op }, ...properties },
  });
  const content = (required: readonly string[], props: Record<string, unknown>, op: string, description: string) => ({
    oneOf: [
      opSchema(op, [...required, 'markup'], { ...props, markup: { type: 'string', description: 'Jinshu Markup fragment.' } }, description),
      opSchema(op, [...required, 'blocks'], { ...props, blocks: blockInputs }, description),
    ],
  });
  const updatable: Record<string, unknown> = {};
  const targets = [...blocks, ['list item', LIST_ITEM_FIELDS] as const];
  for (const [type, fields] of targets) {
    const names = updatableFields(fields).map(f => f.name);
    if (names.length > 0) updatable[type] = names.join(', ');
  }
  // One name may mean different types on different blocks (callout title is inlines, audio title a
  // string): each name takes every type it has, and null where it is optional anywhere.
  const variants = new Map<string, { schemas: Map<string, Record<string, unknown>>; nullable: boolean }>();
  for (const [, fields] of targets) {
    for (const f of updatableFields(fields)) {
      const entry = variants.get(f.name) ?? { schemas: new Map(), nullable: false };
      const schema = fieldJsonSchema(f);
      entry.schemas.set(JSON.stringify(schema), schema);
      if (!f.required && !(markdown && f.name === 'headerRow')) entry.nullable = true;
      variants.set(f.name, entry);
    }
  }
  const attributeProps: Record<string, unknown> = {};
  for (const [name, { schemas, nullable }] of variants) {
    const options = [...schemas.values(), ...(nullable ? [{ type: 'null' }] : [])];
    attributeProps[name] = options.length === 1 ? options[0] : { anyOf: options };
  }
  return {
    type: 'array',
    ...(markdown ? { $defs: markdownShapes(blocks) } : {}),
    description: 'Atomic list of JinshuOp operations applied in order; any failure leaves the document unchanged.',
    items: {
      oneOf: [
        content(['at'], { at: position }, 'insert', 'Insert new blocks at a position.'),
        content(['id'], { id: { type: 'string' } }, 'replace', 'Replace a block; the first new block keeps its id.'),
        opSchema('edit', ['id', 'find', 'replace'], {
          id: { type: 'string', description: 'Block or list-item id.' },
          field: markdown ? { oneOf: [{ enum: ['runs', 'code'] }, { type: 'object', required: ['cell'], properties: { cell: { type: 'array', minItems: 2, maxItems: 2 } }, additionalProperties: false }] } : { description: 'runs | code | title | summary | caption | { cell: [rowId, col] }. Defaults to the text or code of the block.' },
          lineRange: { type: 'array', items: { type: 'integer' }, minItems: 2, maxItems: 2, description: '1-based inclusive [start, end] lines (code only), as the operations before it leave the code.' },
          find: { type: 'string', minLength: 1, description: 'Exact plain text to find in the field (not markup).' },
          replace: { anyOf: [{ type: 'string' }, arrayOf('inlines')], description: 'Inline markup, where < and & are written &lt; and &amp;; plain text keeps the marks at the match. Or runs, such as [{ "text": "a < b" }], in which nothing is escaped.' },
          all: { type: 'boolean', description: 'Replace every occurrence instead of requiring one.' },
        }, 'Find-and-replace inside one field of one block.'),
        opSchema('update', ['id', 'attributes'], {
          id: { type: 'string' },
          attributes: {
            type: 'object',
            minProperties: 1,
            properties: attributeProps,
            ...(markdown ? { additionalProperties: false } : {}),
            description: `Fields to set (null removes an optional one). Updatable per type: ${Object.entries(updatable).map(([t, n]) => `${t}: ${n}`).join('; ')}.` + (markdown ? '' : ' On custom blocks, set keys of attributes directly. `fallback` is written for you.'),
          },
        }, 'Set non-structural fields of a block or list item.'),
        opSchema('table-row', ['id', 'action'], {
          id: { type: 'string', description: 'Table block id.' },
          action: { enum: ['insert', 'delete', 'move'] },
          rowId: { type: 'string', description: 'Row to delete or move. For insert, optionally give the new row an id.' },
          before: { type: 'string', description: 'Row it goes before; insert and move only, and not with `after`.' },
          after: { type: 'string', description: 'Row it goes after.' },
          cells: { type: 'array', items: { type: 'object', properties: { runs: arrayOf('inlines') }, ...(markdown ? { additionalProperties: false } : {}), required: ['runs'] }, description: 'One { runs: Inline[] } per cell for insert.' },
        }, 'Insert, delete or move a table row by row id.'),
        opSchema('table-column', ['id', 'action', 'index'], {
          id: { type: 'string' },
          action: { enum: ['insert', 'delete', 'move'] },
          index: { type: 'integer', minimum: 0, description: 'From 0, as the operations before it in this call leave the table.' },
          toIndex: { type: 'integer', minimum: 0, description: 'For move: where it goes, counted without it.' },
          header: { ...arrayOf('inlines'), description: 'Header cell Inline[] for insert.' },
          align: { enum: ['start', 'center', 'end'] },
          ...(markdown ? {} : { width: { type: 'number', exclusiveMinimum: 0 } }),
        }, 'Insert, delete or move a table column by index.'),
        opSchema('delete', ['id'], { id: { type: 'string' } }, 'Delete a block or list item.'),
        opSchema('move', ['id', 'to'], { id: { type: 'string' }, to: position }, 'Move a block.'),
        markdown ? opSchema('set-meta', ['meta'], { meta: { type: 'object', properties: { frontMatter: { type: ['string', 'null'] } }, additionalProperties: false } }, 'Set or clear the front matter.')
          : opSchema('set-meta', [], { title: { type: ['string', 'null'] }, lang: { type: ['string', 'null'] }, meta: { type: 'object' } }, 'Set the title, the language or keys of the metadata; null clears one.'),
        content([], {}, 'rewrite', 'Replace the whole document; write the ids of the blocks that stay.'),
      ],
    },
  };
}

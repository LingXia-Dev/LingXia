// Writes docs/format.md from the schema itself: the field tables, the markup guide agents get, and
// one sample document with its markup. `--check` writes nothing and fails on drift.
// Run: node --import ./scripts/ts-resolve.mjs scripts/format-doc.mjs [--check]
import { readFileSync, writeFileSync, mkdirSync, existsSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  BLOCK_FIELDS,
  CHAPTER_FIELDS,
  COLUMN_FIELDS,
  DOC_FIELDS,
  CUSTOM_BLOCK_FIELDS,
  INLINE_FIELDS,
  LIST_ITEM_FIELDS,
  SUBTITLE_FIELDS,
  TABLE_CELL_FIELDS,
  TABLE_ROW_FIELDS,
  RUN_MARK_FIELDS,
} from '../src/schema/fields.ts';
import { MARKDOWN_BLOCKS, MARKDOWN_DOC_FIELDS, MARKDOWN_MARKS } from '../src/schema/profile.ts';
import { OP_FIELDS } from '../src/schema/ops.ts';
import { applyOps, exportAiSchema, documentToMarkup, checkDocument } from '../src/schema/index.ts';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const out = join(root, 'docs', 'format.md');
const check = process.argv.includes('--check');

const typeNames = {
  id: 'id',
  string: 'string',
  integer: 'integer',
  number: 'number',
  boolean: 'boolean',
  true: '`true`',
  object: 'object',
  'number-list': 'number[]',
  'integer-list': 'integer[]',
  'enum-list': 'list',
  inlines: 'Inline[]',
  blocks: 'Block[]',
  items: 'ListItem[]',
  columns: 'Column[]',
  rows: 'TableRow[]',
  cells: 'TableCell[]',
  chapters: 'Chapter[]',
  subtitles: 'Subtitle[]',
};

function rule(f) {
  const parts = [];
  if (f.enum) parts.push(f.enum.map(v => `\`${v}\``).join(' · '));
  if (f.min !== undefined) parts.push(`≥ ${f.min}`);
  if (f.positive) parts.push('> 0');
  if (f.nonEmpty) parts.push('not empty');
  if (f.languageTag) parts.push('BCP 47 tag');
  if (f.url === 'src') parts.push('media URL');
  if (f.url === 'link') parts.push('URL or `#block-id`');
  if (f.keepEmpty) parts.push('`""` kept');
  return parts.join('; ');
}

function table(fields, { updatable = true, updateNotes } = {}) {
  const head = updatable ? '| Field | Type | Required | Default | Allowed | `update` |\n| --- | --- | --- | --- | --- | --- |' : '| Field | Type | Required | Default | Allowed |\n| --- | --- | --- | --- | --- |';
  const rows = fields.map(f => {
    const cells = [`\`${f.name}\``, typeNames[f.type], f.required ? 'yes' : '', f.default === undefined || f.required ? '' : `\`${JSON.stringify(f.default)}\``, rule(f)];
    if (updatable) cells.push(updateNotes ? updateNotes[f.name] ?? '' : f.structural ? '' : 'yes');
    return `| ${cells.join(' | ')} |`;
  });
  return [head, ...rows].join('\n');
}

const sample = {
  version: 1,
  title: 'Week 3: Limits',
  blocks: [
    { id: 'h-intro', type: 'heading', level: 2, runs: [{ text: 'What a limit is' }] },
    {
      id: 'p-def',
      type: 'paragraph',
      runs: [{ text: 'A limit describes where ' }, { math: 'f(x)' }, { text: ' is heading', bold: true }, { text: ', not where it is.' }],
    },
    {
      id: 'c-note',
      type: 'callout',
      tone: 'tip',
      title: [{ text: 'Remember' }],
      blocks: [{ id: 'p-note', type: 'paragraph', runs: [{ text: 'The function need not be defined at the point.' }] }],
    },
    {
      id: 'l-tasks',
      type: 'list',
      style: 'task',
      items: [
        { id: 'i-read', checked: true, runs: [{ text: 'Read section 3.1' }] },
        { id: 'i-try', runs: [{ text: 'Try the exercises' }] },
      ],
    },
    {
      id: 't-values',
      type: 'table',
      headerRow: true,
      rows: [
        { id: 'r-head', cells: [{ runs: [{ text: 'x' }] }, { runs: [{ text: 'f(x)' }] }] },
        { id: 'r-1', cells: [{ runs: [{ text: '0.9' }] }, { runs: [{ text: '1.9' }] }] },
      ],
    },
    { id: 'img-graph', type: 'image', src: 'https://example.com/graph.png', alt: 'Graph of f near 1', width: 480, height: 360 },
  ],
};

const problems = checkDocument(sample).filter(p => p.severity === 'error');
if (problems.length) {
  console.error('format-doc: the sample document is invalid:', problems);
  process.exit(1);
}

// Run each example independently on the document below. The validator determines which rows are required.
const edits = {
  insert: ['Add blocks at a position.', { at: { after: 'p-def' }, markup: '<p>Try it.</p>' }],
  replace: ['Replace a block. The first replacement keeps its id.', { id: 'c-note', markup: '<p>Check the graph.</p>' }],
  edit: ['Replace an exact match in a field. Refused when it matches more than once without `all: true`.', { id: 'p-def', find: 'describes', replace: 'shows' }],
  update: ['Set fields or clear an optional one with `null`. On a custom block, set keys of `attributes` directly. `fallbackText` writes `fallback`.', { id: 'i-try', attributes: { checked: true } }],
  'table-row': ['Insert, delete or move a row by id.', { id: 't-values', action: 'insert', after: 'r-1', cells: [{ runs: [{ text: '1' }] }, { runs: [{ text: '2' }] }] }],
  'table-column': ['Insert, delete or move a column by index, starting at zero.', { id: 't-values', action: 'move', index: 1, toIndex: 0 }],
  delete: ['Remove a block or list item.', { id: 'i-read' }],
  move: ['Move a block to a new position.', { id: 'img-graph', to: { before: 't-values' } }],
  'set-meta': ['Set the title, language or individual metadata keys. Use `null` to clear one.', { title: 'Limits', lang: 'en' }],
  rewrite: ['Replace all blocks. Include the ids of blocks you keep.', { markup: '<h2 id="h-intro">Limits</h2><p>Start here.</p>' }],
  text: ['Replace a range with inlines.', { target: { blockId: 'p-def' }, from: 0, to: 1, insert: [{ text: 'The' }] }],
  mark: ['Add or remove marks over a range.', { target: { blockId: 'p-def' }, from: 2, to: 7, add: { bold: true } }],
  split: ['Split a text block and give the second part a new id.', { id: 'p-def', at: 7, newId: 'p-rest' }],
  merge: ['Join a paragraph or heading to the preceding paragraph or heading.', { id: 'p-def', into: 'h-intro' }],
  'set-type': ['Change the block type while keeping its text and id.', { id: 'p-def', type: 'quote' }],
};
const editRows = Object.keys(OP_FIELDS).map(op => {
  if (!edits[op]) throw new Error(`Add an example for "${op}" to format-doc.mjs.`);
  const [description, fields] = edits[op];
  const example = { op, ...fields };
  const result = applyOps(sample, [example]);
  if (result.status === 'refused') throw new Error(`${op}: ${JSON.stringify(result.problems)}`);
  return `| \`${op}\` | ${description} | \`${JSON.stringify(example)}\` |`;
});

// `id` and `type` are on every block; the intro says so once.
const own = fields => fields.filter(f => f.name !== 'id' && f.name !== 'type');
const blockNotes = {
  list: '`start` belongs to an ordered list and an item\'s `checked` to a task list; elsewhere they are left out.',
  code: '`highlightLines` is stored in order, each line once.',
  image: '`width` and `height` come together or not at all.',
  video: '`seek` and `maxRate` are this video\'s own rules: the stricter of them and the reader\'s `mediaPolicy` applies, so a document can tighten what the app allows, never loosen it. Chapters are stored in time order, no two at the same `atMs`, and no two subtitles share both `lang` and `label`.',
  audio: 'Chapters are stored in time order, no two at the same `atMs`.',
};
const blockSections = Object.entries(BLOCK_FIELDS).map(([type, fields]) =>
  own(fields).length ? `### \`${type}\`\n\n${blockNotes[type] ? `${blockNotes[type]}\n\n` : ''}${table(own(fields))}` : `### \`${type}\`\n\nNo fields beyond \`id\` and \`type\`.`);

// The Markdown profile, from the same table formatAllows and checkDocument read.
const markdownBlocks = Object.entries(MARKDOWN_BLOCKS).map(([type, spec]) => {
  const lost = own(BLOCK_FIELDS[type]).map(f => f.name).filter(name => !spec.fields.includes(name));
  return `| \`${type}\` | ${spec.syntax} | ${lost.map(n => `\`${n}\``).join(', ')} |`;
});
const notBlocks = Object.keys(BLOCK_FIELDS).filter(type => !MARKDOWN_BLOCKS[type]).map(t => `\`${t}\``);
const markdownMarks = Object.entries(MARKDOWN_MARKS).map(([mark, syntax]) => `| \`${mark}\` | ${syntax} |`);
const notMarks = RUN_MARK_FIELDS.map(f => f.name).filter(name => !MARKDOWN_MARKS[name]).map(n => `\`${n}\``);
const markdownDoc = Object.entries(MARKDOWN_DOC_FIELDS).map(([field, syntax]) => `| \`${field}\` | ${syntax} |`);
const notDoc = DOC_FIELDS.map(f => f.name).filter(name => !['version', 'blocks'].includes(name) && !MARKDOWN_DOC_FIELDS[name]).map(n => `\`${n}\``);

const doc = `<!-- Generated by scripts/format-doc.mjs from src/schema; do not edit. -->
# Jinshu document format

A document is JSON: a \`version\`, optional metadata, and a list of blocks. Every block has a
\`type\` and an \`id\`; list items, table rows, columns and inline atoms have an \`id\` too. Ids
are unique in the document, \`doc\` is not one, and edits address content by id. Agents read and write the same document as
Jinshu Markup, an XML subset that converts both ways without loss.

Rules that hold for every field below:

- An optional field equal to its default is left out, and a \`true\`-only flag is left out when off.
- A key the tables below do not list is an error (problem \`UNKNOWN_FIELD\`).
- \`version\` is the lowest version of this format that can read all of the document, so a new kind of
  content raises it only in the documents that have it. One newer than this package reads is an error
  (problem \`VERSION\`), and so is a custom block or inline atom newer than its registered spec.
- A minor version may add block types, inlines, fields and problem codes: give a \`switch\` over them a default.
- \`template\` is the \`id\` of the template the document was made from. Its slots bind agents in the documents that name it.
- The \`update\` column shows which fields you can set. For content changes, see [Edits](#edits).

## Document

${table(DOC_FIELDS, { updatable: false })}

## Blocks

${blockSections.join('\n\n')}

### Custom blocks (\`x-<scope>-<name>\`)

Register a [custom block](blocks.md) with \`defineBlock\`. Its schema checks \`attributes\`.
A missing \`version\` defaults to \`1\`. Older blocks keep their stored version until their attributes change.

On a custom block, \`update\` sets keys of \`attributes\` directly. For example, use \`attributes: { closed: true }\`.
The definition's \`fallbackText\` writes \`fallback\`.

${table(own(CUSTOM_BLOCK_FIELDS), { updateNotes: { attributes: 'Set individual keys', fallback: 'Written by `fallbackText`' } })}

## Nested records

### ListItem

${table(LIST_ITEM_FIELDS)}

### TableRow

When the table has \`headerRow\`, \`rows[0]\` is the header.

${table(TABLE_ROW_FIELDS, { updatable: false })}

### TableCell

${table(TABLE_CELL_FIELDS, { updatable: false })}

### Column

${table(COLUMN_FIELDS, { updatable: false })}

### Chapter

${table(CHAPTER_FIELDS, { updatable: false })}

### Subtitle

A track needs \`src\` or \`vtt\`. The reader shows \`vtt\`, the WebVTT text, starting \`WEBVTT\`; a page
cannot load \`src\`, so a track with only a file shows nothing there.

${table(SUBTITLE_FIELDS, { updatable: false })}

## Inline content

\`runs\` (a table cell's too), captions and titles hold a list of inlines. Which kind an inline is follows from the
one key it carries: \`text\`, \`break\`, \`math\` or \`inline\`.

### Text run

Marks are flat keys on the run, never nested.

${table(INLINE_FIELDS.text, { updatable: false })}

### Line break

${table(INLINE_FIELDS.break, { updatable: false })}

### Inline math

${table(INLINE_FIELDS.math, { updatable: false })}

### Inline atom (\`x-<scope>-<name>\`)

Registered with \`defineInline\`.

${table(INLINE_FIELDS.atom, { updatable: false })}

## Edits

Pass an array of operations to [apply](source.md#apply) or \`applyOps\`. They run in order and succeed or fail together.
Each example below starts from the [sample document](#example). For \`insert\`, \`replace\` and \`rewrite\`, you can supply
a JSON array in \`blocks\` in place of \`markup\`.

Ranges include \`from\` and exclude \`to\`. Count from zero in UTF-16 code units, with one unit per line break, inline atom or formula.
Offsets, column indexes and \`lineRange\` count in the revision you read, after the operations before them in the same array. The \`jinshu_edit\` tool accepts the operations from \`insert\` through \`rewrite\`.
A model can use \`edit\` to match words without counting offsets.

| Operation | What it does | Example |
| --- | --- | --- |
${editRows.join('\n')}

## Markdown

A document can be stored as a Markdown file instead of JSON. The model stays the same; the file holds
the subset ordinary Markdown can say (CommonMark, GFM tables, task lists, strikethrough and autolinks,
\`$math$\` and \`$$\` blocks, and the alert syntax for callouts), with no syntax of Jinshu's own. An amount such as \`$20\` is text, not the start of math. With
\`format: 'markdown'\`, \`checkDocument\` and \`applyOps\` refuse anything outside it with problem
\`FORMAT\`. Markdown has no ids: reading derives them from content and keeps those of a previous version
for blocks that did not change or stand in the same place.

| Block | Markdown | Not kept |
| --- | --- | --- |
${markdownBlocks.join('\n')}

Not in Markdown: ${notBlocks.join(', ')} and custom blocks.

\`documentToMarkdown\` writes them all the same, every word as text: a caption, a file name or a transcript stands
beside its link. Its \`problems\` name the blocks, and what is not in the file: a cover, a length, a size.

| Mark | Markdown |
| --- | --- |
${markdownMarks.join('\n')}

Not in Markdown: ${notMarks.join(', ')}, and inline atoms. A line break is a backslash at the end of the
line.

| Document | Markdown |
| --- | --- |
${markdownDoc.join('\n')}

Not in Markdown: ${notDoc.join(', ')}.

## Markup

The [agent tools](agents.md#tools-for-a-model) return this guide for a JSON document without custom types.

\`\`\`text
${exportAiSchema().markupGuide}
\`\`\`

## Example

\`\`\`json
${JSON.stringify(sample, null, 2)}
\`\`\`

The same document as markup:

\`\`\`xml
${documentToMarkup(sample)}
\`\`\`
`;

if (check) {
  if (!existsSync(out) || readFileSync(out, 'utf8') !== doc) {
    console.error('docs/format.md is out of date; run npm run generate');
    process.exit(1);
  }
} else {
  mkdirSync(dirname(out), { recursive: true });
  writeFileSync(out, doc);
}

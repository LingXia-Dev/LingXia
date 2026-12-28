import {
  BLOCK_FIELDS,
  CHAPTER_FIELDS,
  COLUMN_FIELDS,
  DOC_FIELDS,
  CUSTOM_BLOCK_FIELDS,
  INLINE_FIELDS,
  LIST_ITEM_FIELDS,
  MAX_LIST_DEPTH,
  MAX_NESTING,
  SUBTITLE_FIELDS,
  TABLE_CELL_FIELDS,
  TABLE_ROW_FIELDS,
  blockFields,
  fieldNames,
  isBuiltinBlockType,
  type FieldSpec,
} from './fields.ts';
import { isAlike } from './same.ts';
import { hashString, walkBlocks, inlineKind, newBlockId, paragraph } from './helpers.ts';
import { checkMarkdownProfile } from './profile.ts';
import { emptyRegistry, validateJsonSchema } from './registry.ts';
import { upgraded } from './upgrade.ts';
import type {
  BlockSpec,
  CheckOptions,
  CustomBlock,
  Inline,
  InlineAtom,
  InlineSpec,
  JinshuBlock,
  JinshuDocument,
  JinshuRegistry,
  ListBlock,
  Problem,
  ProblemLimit,
} from './types.ts';
import { JINSHU_DOC_VERSION } from './types.ts';
import { followIndex, holdingsOf, indexOf, spanOf } from './holdings.ts';
import { EXT_TYPE_RE, isRecord } from './fields.ts';
import { ID_RE, isId, moveLinks } from './newIds.ts';
import { remintedIds, untouchedTops } from './sidecar.ts';
import { visitBlocks } from './visit.ts';

const FORBIDDEN_KEYS = new Set(['__proto__', 'constructor', 'prototype']);
export const MAX_BLOCKS = 5000;
const MAX_DOC_BYTES = 2 * 1024 * 1024;
/** The text one paragraph, item, cell or code block holds. */
export const MAX_BLOCK_CHARS = 50_000;

type Rec = Record<string, unknown>;

function deepEqual(a: unknown, b: unknown): boolean {
  return a === b || JSON.stringify(a) === JSON.stringify(b);
}

function own(obj: Rec, key: string): boolean {
  return Object.prototype.hasOwnProperty.call(obj, key);
}

// ============================================================================
// Field values
// ============================================================================

/** The tag in canonical case (`en-us` → `en-US`), or `undefined` when it is not a BCP 47 tag. */
export function canonicalLanguageTag(tag: string): string | undefined {
  try {
    return Intl.getCanonicalLocales(tag)[0];
  } catch {
    return undefined;
  }
}

/** The path of the first value JSON cannot carry as it is (a bigint, a function, a non-finite number, a class instance, a cycle). */
function notJsonAt(value: unknown, path: string, seen: Set<object> = new Set()): string | undefined {
  switch (typeof value) {
    case 'string':
    case 'boolean':
    case 'undefined':
      return undefined;
    case 'number':
      return Number.isFinite(value) ? undefined : path;
    case 'object': {
      if (value === null) return undefined;
      if (seen.has(value)) return path;
      // Plain in any realm: a document can arrive from another JS context with its own Object.prototype.
      const proto = Object.getPrototypeOf(value);
      if (!Array.isArray(value) && proto !== null && Object.getPrototypeOf(proto) !== null) return path;
      seen.add(value);
      for (const [key, child] of Object.entries(value)) {
        const at = notJsonAt(child, Array.isArray(value) ? `${path}[${key}]` : `${path}.${key}`, seen);
        if (at) return at;
      }
      seen.delete(value);
      return undefined;
    }
    default:
      return path;
  }
}

/**
 * Checks one field value against its spec (type, enum, bounds, URL). Returns an error message or `null`.
 * Structured fields (inlines, blocks, rows, …) only get their array shape checked here.
 */
export function checkFieldValue(value: unknown, spec: FieldSpec, options?: CheckOptions): string | null {
  const name = spec.name;
  const inEnum = (v: unknown) => !spec.enum || spec.enum.includes(v as string | number);
  const enumText = () => (spec.enum ?? []).map(v => JSON.stringify(v)).join(' | ');
  switch (spec.type) {
    case 'id':
      return isId(value) ? null : `${name} "${String(value)}" must match [a-z0-9_-]{1,32}, and not be "doc"`;
    case 'string': {
      if (typeof value !== 'string') return `${name} must be a string`;
      if (spec.nonEmpty && value.trim().length === 0) return `${name} must be a non-empty string`;
      if (!inEnum(value)) return `${name} "${value}" must be one of ${enumText()}`;
      if (spec.languageTag && canonicalLanguageTag(value) === undefined) return `${name} "${value}" must be a BCP 47 language tag such as "en" or "zh-CN"`;
      if (spec.url === 'src') {
        const err = validateSrc(value, options);
        return err ? `${name}: ${err}` : null;
      }
      if (spec.url === 'link') return validateLink(value, options);
      return null;
    }
    case 'integer':
    case 'number': {
      if (typeof value !== 'number' || !Number.isFinite(value)) return `${name} must be a ${spec.type}`;
      if (spec.type === 'integer' && !Number.isInteger(value)) return `${name} must be an integer`;
      if (!inEnum(value)) return `${name} ${value} must be one of ${enumText()}`;
      if (spec.min !== undefined && value < spec.min) return `${name} must be >= ${spec.min}`;
      if (spec.positive && value <= 0) return `${name} must be > 0`;
      return null;
    }
    case 'boolean':
      return typeof value === 'boolean' ? null : `${name} must be a boolean`;
    case 'true':
      return value === true ? null : `${name} must be true or omitted`;
    case 'object': {
      if (!isRecord(value)) return `${name} must be an object`;
      const at = notJsonAt(value, name);
      return at ? `${at} is not a JSON value` : null;
    }
    case 'number-list':
    case 'integer-list':
    case 'enum-list': {
      if (!Array.isArray(value)) return `${name} must be an array`;
      for (const v of value) {
        if (spec.type === 'enum-list') {
          if (!inEnum(v)) return `${name} entries must be one of ${enumText()}`;
          continue;
        }
        if (typeof v !== 'number' || !Number.isFinite(v)) return `${name} entries must be numbers`;
        if (spec.type === 'integer-list' && !Number.isInteger(v)) return `${name} entries must be integers`;
        if (spec.min !== undefined && v < spec.min) return `${name} entries must be >= ${spec.min}`;
        if (spec.positive && v <= 0) return `${name} entries must be > 0`;
      }
      return null;
    }
    case 'inlines':
      return Array.isArray(value) ? null : `${name} must be an Inline[] array`;
    default:
      return Array.isArray(value) ? null : `${name} must be an array`;
  }
}

// ============================================================================
// Canonical form
// ============================================================================

type Recurse = (spec: FieldSpec, value: unknown) => unknown;

/** Copies known fields in table order (canonicalised, defaults omitted), then any unknown keys untouched for validation to report. */
function normalizeRecord(raw: Rec, fields: readonly FieldSpec[], recurse: Recurse): Rec {
  const out: Rec = {};
  for (const f of fields) {
    if (!own(raw, f.name)) continue;
    let v = raw[f.name];
    if (v === undefined) continue;
    v = recurse(f, v);
    // No page draws these in a name or a field; the length stays, for places counted in it.
    if (f.type === 'string' && typeof v === 'string' && /[\0\ud800-\udfff]/.test(v)) v = v.replace(/[\0\ud800-\udfff]/gu, '\ufffd');
    if (f.languageTag && typeof v === 'string') v = canonicalLanguageTag(v) ?? v;
    if (!f.required) {
      if (f.default !== undefined && deepEqual(v, f.default)) continue;
      if (f.type === 'true' && v === false) continue;
      if (Array.isArray(v) && v.length === 0) continue;
      if (f.type === 'string' && v === '' && !f.keepEmpty) continue;
      if (f.type === 'object' && isRecord(v) && Object.keys(v).length === 0) continue;
    }
    out[f.name] = v;
  }
  const known = fieldNames(fields);
  for (const key of Object.keys(raw)) {
    if (!known.has(key) && !FORBIDDEN_KEYS.has(key) && raw[key] !== undefined) out[key] = raw[key];
  }
  return out;
}

const copyArray: Recurse = (_spec, v) => (Array.isArray(v) ? [...v] : v);

function normalizeText(v: unknown): unknown {
  return typeof v === 'string' ? v.replace(/\r\n?/g, '\n') : v;
}

function runMarksKey(run: Rec): string {
  const rest: Rec = {};
  for (const key of Object.keys(run).sort()) if (key !== 'text') rest[key] = run[key];
  return JSON.stringify(rest);
}

/**
 * A heading's inlines: one line, so a break is a space. Bold and sub/superscript show as nothing there and stay
 * in what a document already has, as whoever wrote it may read them.
 */
export function normalizeHeading(inlines: readonly Inline[]): Inline[] {
  if (!Array.isArray(inlines)) return inlines as Inline[];
  const line: Inline[] = [];
  let hasBreak = false;
  const endsOpen = (text: unknown) => typeof text !== 'string' || !/\s$/.test(text);
  for (const item of inlines) {
    if (inlineKind(item) === 'break') {
      hasBreak = line.length > 0;
      continue;
    }
    const last = line[line.length - 1] as { readonly text?: unknown } | undefined;
    if (hasBreak && endsOpen(last?.text) && !/^\s/.test(String((item as { readonly text?: unknown }).text ?? ''))) line.push({ text: ' ' });
    hasBreak = false;
    line.push(item);
  }
  return normalizeInlines(line);
}

/** What of `inlines` goes into a heading: none of the marks it has no look for. */
export const headingInlines = (inlines: readonly Inline[]): Inline[] => normalizeInlines(inlines, { inHeading: true });

/** Canonicalizes an `Inline[]` list. Unknown shapes are kept for validation to report. */
export function normalizeInlines(inlines: readonly Inline[], options?: {
  /** For what is written into a heading: breaks become spaces, bold and sub/superscript go. @default false */
  inHeading?: boolean;
}): Inline[] {
  if (!Array.isArray(inlines)) return inlines as Inline[];
  const inHeading = options?.inHeading === true;
  const out: Inline[] = [];

  for (const item of inHeading ? normalizeHeading(inlines) : inlines) {
    const kind = inlineKind(item);
    if (!kind) {
      out.push(item);
      continue;
    }
    const raw = item as unknown as Rec;
    if (kind === 'break') {
      out.push(normalizeRecord(raw, INLINE_FIELDS.break, copyArray) as unknown as Inline);
      continue;
    }
    if (kind === 'math') {
      out.push(normalizeRecord({ ...raw, math: normalizeText(raw.math) }, INLINE_FIELDS.math, copyArray) as unknown as Inline);
      continue;
    }
    if (kind === 'atom') {
      const src: Rec = { ...raw };
      if (src.version === undefined) src.version = 1;
      out.push(normalizeRecord(src, INLINE_FIELDS.atom, copyArray) as unknown as Inline);
      continue;
    }
    // text run
    const text = normalizeText(raw.text);
    if (text === '') continue;
    const src: Rec = { ...raw, text };
    // Mark rules
    if (inHeading) {
      delete src.bold;
      delete src.script;
    }
    if (src.code === true) {
      delete src.highlight;
      delete src.script;
    }
    const run = normalizeRecord(src, INLINE_FIELDS.text, copyArray);
    const prev = out[out.length - 1] as unknown as Rec | undefined;
    if (
      prev &&
      inlineKind(prev) === 'text' &&
      typeof prev.text === 'string' &&
      typeof run.text === 'string' &&
      runMarksKey(prev) === runMarksKey(run)
    ) {
      out[out.length - 1] = { ...prev, text: prev.text + run.text } as unknown as Inline;
    } else {
      out.push(run as unknown as Inline);
    }
  }
  return out;
}

export function safeFallback(spec: BlockSpec<any> | InlineSpec<any>, attributes: unknown, current: unknown): string | undefined {
  try {
    const text = spec.fallbackText(attributes as Rec);
    if (typeof text === 'string') return text;
  } catch {
    // An app's fallbackText throwing on malformed attributes must not break normalize; validation reports the attributes.
  }
  return typeof current === 'string' ? current : undefined;
}

// Top-level blocks normalizeDocument made, with their registry: documents are never changed in place, so
// one an edit left alone is reused as it is.
const normalizedTops = new WeakMap<object, JinshuRegistry>();
// Documents whose every top-level block is one.
const normalizedDocs = new WeakMap<object, JinshuRegistry>();

type CheckList = (block: ListBlock) => void;

function normalizeBlock(block: JinshuBlock, registry: JinshuRegistry, checkList?: CheckList): JinshuBlock {
  if (!isRecord(block)) return block;
  let raw = block as unknown as Rec;
  const blockType = raw.type;
  let fields: readonly FieldSpec[];
  if (isBuiltinBlockType(blockType)) {
    fields = BLOCK_FIELDS[blockType];
    if (blockType === 'code') raw = { ...raw, code: normalizeText(raw.code), highlightLines: sortedUnique(raw.highlightLines) };
    if (blockType === 'math') raw = { ...raw, latex: normalizeText(raw.latex) };
    if (blockType === 'list') {
      checkList?.(block as ListBlock);
      raw = normalizeListStyle(raw);
    }
    if ((blockType === 'video' || blockType === 'audio') && Array.isArray(raw.chapters)) {
      raw = { ...raw, chapters: [...raw.chapters].sort((a, b) => chapterAt(a) - chapterAt(b)) };
    }
  } else if (typeof blockType === 'string' && blockType.startsWith('x-')) {
    fields = CUSTOM_BLOCK_FIELDS;
    raw = { ...raw };
    if (raw.version === undefined) raw.version = 1;
    const spec = registry.blocks.get(blockType);
    const fallback = spec?.version === raw.version && spec ? safeFallback(spec, raw.attributes, raw.fallback) : raw.fallback;
    raw.fallback = typeof fallback === 'string' ? fallback : `[${blockType}]`;
  } else {
    return { ...raw } as unknown as JinshuBlock;
  }
  const inHeading = blockType === 'heading';
  return normalizeRecord(raw, fields, (spec, v) => normalizeField(spec, v, registry, checkList, inHeading)) as unknown as JinshuBlock;
}

function sortedUnique(v: unknown): unknown {
  if (!Array.isArray(v) || !v.every(n => typeof n === 'number')) return v;
  return [...new Set(v as number[])].sort((a, b) => a - b);
}

const chapterAt = (c: unknown): number => (isRecord(c) && typeof c.atMs === 'number' ? c.atMs : 0);

/** `checked` means something only in a task list and `start` only in an ordered one; elsewhere they go. */
function normalizeListStyle(raw: Rec): Rec {
  const out = { ...raw };
  if (raw.style !== 'ordered') delete out.start;
  if (raw.style !== 'task' && Array.isArray(raw.items)) {
    out.items = raw.items.map(item => {
      if (!isRecord(item) || !own(item, 'checked')) return item;
      const { checked: _checked, ...rest } = item;
      return rest;
    });
  }
  return out;
}

function normalizeField(spec: FieldSpec, v: unknown, registry: JinshuRegistry, checkList?: CheckList, inHeading = false): unknown {
  if (!Array.isArray(v)) return v;
  const sub = (fields: readonly FieldSpec[]) => (item: unknown) =>
    isRecord(item) ? normalizeRecord(item, fields, (s, x) => normalizeField(s, x, registry, checkList)) : item;
  switch (spec.type) {
    case 'inlines':
      return inHeading && spec.name === 'runs' ? normalizeHeading(v as Inline[]) : normalizeInlines(v as Inline[]);
    case 'blocks':
      return v.map(b => normalizeBlock(b as JinshuBlock, registry, checkList));
    case 'items':
      return v.map(sub(LIST_ITEM_FIELDS));
    case 'columns':
      return v.map(sub(COLUMN_FIELDS));
    case 'rows':
      return v.map(sub(TABLE_ROW_FIELDS));
    case 'cells':
      return v.map(sub(TABLE_CELL_FIELDS));
    case 'chapters':
      return v.map(sub(CHAPTER_FIELDS));
    case 'subtitles':
      return v.map(sub(SUBTITLE_FIELDS));
    default:
      return [...v];
  }
}

/** Gives every inline atom a document-unique id; the `reused` (shared) blocks keep theirs unless that clashes, then they are copied. */
function assignAtomIds(blocks: JinshuBlock[], reused: Set<number>, registry: JinshuRegistry): void {
  const taken = new Set<string>();
  for (const i of reused) {
    const { ids, rows } = holdingsOf(blocks[i]);
    for (const id of ids) taken.add(id);
    for (const id of rows) taken.add(id);
  }
  visitBlocks(blocks.filter((_, i) => !reused.has(i)), {
    block: b => { if (typeof b.id === 'string') taken.add(b.id); },
    nestedId: id => { if (typeof id === 'string') taken.add(id); },
  });
  for (const i of reused) {
    const atoms = holdingsOf(blocks[i]).atoms.map(atom => atom.id);
    const clash = atoms.some(id => taken.has(id));
    if (clash) {
      reused.delete(i);
      blocks[i] = normalizeBlock(blocks[i], registry);
    } else for (const id of atoms) taken.add(id);
  }
  visitBlocks(blocks.filter((_, i) => !reused.has(i)), {
    inlines: list => {
      for (const item of list) {
        if (inlineKind(item) !== 'atom') continue;
        const atom = item as Rec;
        if (!isId(atom.id) || taken.has(atom.id)) {
          let next = newBlockId('at');
          while (taken.has(next)) next = newBlockId('at');
          atom.id = next;
        }
        taken.add(atom.id as string);
      }
    },
  });
}

/** Whether every id in the `fresh` blocks is well formed and names nothing else, there or in what `known` still shares with them. */
function hasOwnIds(blocks: readonly JinshuBlock[], fresh: readonly number[], known: JinshuDocument, isKept: (top: JinshuBlock) => boolean): boolean {
  const index = indexOf(known);
  const seen = new Set<string>();
  let isOwn = true;
  const name = (id: unknown) => {
    if (!isOwn) return;
    const holder = isId(id) && !seen.has(id) ? index.blockOf(id) : null;
    isOwn = holder === undefined || (holder !== null && !isKept(holder));
    seen.add(id as string);
  };
  visitBlocks(fresh.map(i => blocks[i]), {
    block: b => name(b.id),
    nestedId: name,
    inlines: list => { for (const item of list) if (inlineKind(item) === 'atom') name((item as Rec).id); },
  });
  return isOwn;
}

/**
 * A document in its one form: runs with equal marks joined, fields that say the default left out. Do this to one
 * made by hand before comparing or storing it. Never throws; what is wrong, a missing id too, is left for `checkDocument`.
 */
export function normalizeDocument(doc: JinshuDocument, options?: { readonly registry?: JinshuRegistry }): JinshuDocument {
  return normalizeNext(doc, undefined, options);
}

/** {@link normalizeDocument} of the next version of `known`: only the blocks between the first and last that differ are looked at. */
export function normalizeNext(doc: JinshuDocument, known: JinshuDocument | undefined, { registry = emptyRegistry }: { readonly registry?: JinshuRegistry } = {}, checkList?: CheckList): JinshuDocument {
  if (!isRecord(doc)) return doc;
  const raw = doc as unknown as Rec;
  const given = Array.isArray(raw.blocks) && raw.blocks.length > 0 ? (raw.blocks as JinshuBlock[]) : [paragraph()];
  const base = known && normalizedDocs.get(known) === registry ? known : undefined;
  const span = base ? spanOf(base.blocks, given) : { from: 0, a: 0, b: given.length };
  const blocks = [...given];
  const fresh: number[] = [];
  for (let i = span.from; i < span.b; i++) {
    if (isRecord(given[i]) && normalizedTops.get(given[i]) === registry) continue;
    fresh.push(i);
    blocks[i] = normalizeBlock(given[i], registry, checkList);
  }
  let hasAtoms = false;
  visitBlocks(fresh.map(i => blocks[i]), {
    inlines: list => { hasAtoms ||= list.some(item => inlineKind(item) === 'atom'); },
  });
  // Atoms of reused blocks already have ids unique in the document they came from; a duplicate validation reports.
  if (hasAtoms || fresh.length === blocks.length) {
    const kept = base && new Set(given.slice(span.from, span.b));
    const inSpan = base && new Set(base.blocks.slice(span.from, span.a));
    if (!base || !hasOwnIds(blocks, fresh, base, top => !inSpan!.has(top) || kept!.has(top))) {
      const isFresh = new Set(fresh);
      const reused = new Set(blocks.flatMap((_, i) => (isFresh.has(i) ? [] : [i])));
      assignAtomIds(blocks, reused, registry);
      blocks.forEach((b, i) => { if (!reused.has(i) && isRecord(b)) normalizedTops.set(b, registry); });
    }
  }
  for (const i of fresh) if (isRecord(blocks[i])) normalizedTops.set(blocks[i], registry);
  const out = normalizeRecord({ ...raw, version: raw.version ?? JINSHU_DOC_VERSION, blocks }, DOC_FIELDS, (_s, v) => v);
  if (!own(out, 'version')) out.version = JINSHU_DOC_VERSION;
  const made = out as unknown as JinshuDocument;
  normalizedDocs.set(made, registry);
  if (known) followIndex(known, made);
  return made;
}

/**
 * Re-ids, in place, every block, item, column and row whose id breaks the pattern or repeats an earlier one,
 * and moves `#id` links with a broken id; a repeated id's links stay with its first holder.
 */
function remintIds(doc: JinshuDocument): Map<string, string> {
  const renamed = new Map<string, string>();
  const bad: { rec: Rec; prefix: string; repeat?: true }[] = [];
  const taken = new Set<string>();
  const note = (rec: Rec, prefix: string) => {
    if (!isId(rec.id)) bad.push({ rec, prefix });
    else if (taken.has(rec.id)) bad.push({ rec, prefix, repeat: true });
    else taken.add(rec.id);
  };
  visitBlocks(doc.blocks, { block: b => note(b, typeof b.type === 'string' ? b.type.replace(/^x-/, '').slice(0, 4) : 'b'), nested: item => note(item, 'i') });
  if (bad.length === 0) return renamed;
  bad.forEach(({ rec, prefix, repeat }, at) => {
    const fitted = typeof rec.id === 'string' && !repeat ? rec.id.toLowerCase().replace(/[^a-z0-9_-]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 32) : '';
    // Derived from the old id and its place, so loading the same file twice gives the same ids.
    const derived = (salt: number) => `${prefix}-${hashString(`${String(rec.id ?? '')}\u0000${at}\u0000${salt}`)}`;
    let salt = 0;
    let next = isId(fitted) && !taken.has(fitted) ? fitted : derived(salt);
    while (taken.has(next)) next = derived(++salt);
    taken.add(next);
    if (typeof rec.id === 'string' && !repeat && !renamed.has(rec.id)) renamed.set(rec.id, next);
    rec.id = next;
  });
  moveLinks(doc.blocks, renamed);
  return renamed;
}

/**
 * Normalizes a document read from storage; an id that breaks the id pattern or repeats an earlier one gets a
 * new one, the same on every load. Never throws.
 */
export function loadDocument(doc: JinshuDocument, options?: { readonly registry?: JinshuRegistry }): JinshuDocument {
  if (!isRecord(doc) || !Array.isArray(doc.blocks)) return normalizeDocument(doc, options);
  // Fresh top-level copies, so the ids fixed in place below never touch blocks shared with another document.
  const out = normalizeDocument({ ...doc, blocks: doc.blocks.map(b => (isRecord(b) ? { ...b } : b)) as JinshuBlock[] }, options);
  const renamed = remintIds(out);
  if (renamed.size > 0) remintedIds.set(out, renamed);
  return out;
}

// ============================================================================
// URLs
// ============================================================================

/** Validates a URL scheme for `src`. */
export function validateSrc(src: string, options?: CheckOptions): string | null {
  if (typeof src !== 'string' || src.trim().length === 0) {
    return 'src must be a non-empty string';
  }
  // As a browser reads it: control characters around it and line breaks and tabs in it are not there.
  const trimmed = src.replace(/[\t\n\r]/g, '').replace(/^[\0- ]+/, '').trim();
  // `//host/x` (or with backslashes, which browsers read as slashes) takes the page's scheme and another host.
  if (/^[\\/]{2}/.test(trimmed) && options?.allowedSrcSchemes) {
    return `protocol-relative src "${src}" names no scheme; give one of allowedSrcSchemes`;
  }
  const schemeMatch = /^([a-zA-Z][a-zA-Z0-9+.-]*):/.exec(trimmed);
  if (schemeMatch) {
    const scheme = schemeMatch[1].toLowerCase();
    if (scheme === 'javascript' || scheme === 'data' || scheme === 'file' || scheme === 'vbscript') {
      return `forbidden src scheme "${scheme}:"`;
    }
    if (options?.allowedSrcSchemes && !options.allowedSrcSchemes.includes(scheme)) {
      return `src scheme "${scheme}:" is not in allowedSrcSchemes`;
    }
    return null;
  }
  // Relative path traversal check: normalize segments and reject escaping root
  const path = trimmed.replace(/[?#][^]*$/, '').replace(/%2e/gi, '.').replace(/%2f|%5c|\\/gi, '/');
  const segments = path.split('/');
  let depth = 0;
  for (const seg of segments) {
    if (seg === '' || seg === '.') continue;
    if (seg === '..') {
      depth -= 1;
      if (depth < 0) return `relative src "${src}" escapes root directory via ".."`;
    } else {
      depth += 1;
    }
  }
  return null;
}

/** Validates a URL scheme for inline `link`. */
export function validateLink(href: string, options?: CheckOptions): string | null {
  if (typeof href !== 'string' || href.trim().length === 0) {
    return 'link must be a non-empty string';
  }
  const trimmed = href.trim();
  if (trimmed.startsWith('#')) {
    const targetId = trimmed.slice(1);
    if (!ID_RE.test(targetId)) return `in-page link "${href}" has invalid target id`;
    return null;
  }
  const schemeMatch = /^([a-zA-Z][a-zA-Z0-9+.-]*):/.exec(trimmed);
  if (!schemeMatch) {
    return `link "${href}" must use https:, http:, mailto:, tel:, or #<id>`;
  }
  const scheme = schemeMatch[1].toLowerCase();
  if (scheme === 'https' || scheme === 'http' || scheme === 'mailto' || scheme === 'tel') {
    return null;
  }
  if (scheme === 'lx') {
    if (!options?.allowedLxApps || options.allowedLxApps.length === 0) {
      return 'lx: cross-app link requires explicit allowedLxApps whitelist';
    }
    const appMatch = /^lx:\/\/([^/?#]+)/i.exec(trimmed);
    if (!appMatch || !options.allowedLxApps.includes(appMatch[1])) {
      return `lx: target "${appMatch?.[1] ?? trimmed}" is not in allowedLxApps`;
    }
    return null;
  }
  return `forbidden link scheme "${scheme}:"`;
}

// ============================================================================
// Validation
// ============================================================================

interface BlockContext {
  readonly inQuote?: boolean;
  readonly inCallout?: boolean;
  readonly inDetails?: boolean;
  readonly inColumns?: boolean;
  readonly inListItem?: boolean;
  readonly inTranscript?: boolean;
  readonly listDepth: number;
  /** Blocks around it that hold blocks. */
  readonly nesting: number;
}

/** What checking one top-level block found, in order; what depends on the rest of the document is settled when merged. */
type CheckEntry =
  | { readonly p: Problem; readonly unreadable?: CustomBlock | InlineAtom; readonly unregistered?: boolean }
  | { readonly id: string }
  | { readonly heading: number; readonly at: string | undefined }
  | { readonly link: string; readonly owner: string | undefined }
  | { readonly block: true };

interface TopCheck {
  readonly registry: JinshuRegistry;
  readonly src: CheckOptions['allowedSrcSchemes'];
  readonly apps: CheckOptions['allowedLxApps'];
  readonly entries: readonly CheckEntry[];
  /** Set when all it found is what a sound block has: the rest of the document is then settled from these alone. */
  readonly sound?: { readonly blocks: number; readonly asides: readonly CheckEntry[] };
  readonly bytes: number;
}

// Per top-level block: a document edited one block at a time re-checks only the blocks that changed.
const topChecks = new WeakMap<object, TopCheck>();

/** What is wrong with a document; an empty list when nothing is. Never throws. Blocks that did not change since the last check are not looked at again. */
export function checkDocument(
  doc: JinshuDocument,
  options?: CheckOptions,
): Problem[] {
  return checkAfter(doc, options);
}

type EditChecks = CheckOptions & { readonly isAgent?: boolean; readonly keepsUnreadable?: boolean };

export function checkAfter(doc: JinshuDocument, options?: EditChecks, before?: JinshuDocument): Problem[] {
  try {
    return checkDocumentUnsafe(doc, options?.registry ?? emptyRegistry, options, before);
  } catch (err) {
    return [{ code: 'INVALID', severity: 'error', message: `Document could not be checked: ${String(err)}` }];
  }
}

function checkDocumentUnsafe(doc: JinshuDocument, registry: JinshuRegistry, options?: EditChecks, before?: JinshuDocument): Problem[] {
  const problems: Problem[] = [];
  const inPageLinks: { target: string; owner?: string }[] = [];
  // Where a top-level block's findings go while it is checked; the document's own go straight to `problems`.
  let sink: CheckEntry[] | null = null;

  const emit = (p: Problem) => (sink ? sink.push({ p }) : problems.push(p));
  const error = (message: string, id?: string, code: Problem['code'] = 'INVALID') =>
    emit({ code, severity: 'error', ...(id !== undefined ? { id } : {}), message });
  const over = (limit: ProblemLimit, message: string, id?: string) => emit({ code: 'LIMIT', severity: 'error', ...(id !== undefined ? { id } : {}), message, subject: { limit } });
  const warn = (message: string, id?: string, code: Problem['code'] = 'INVALID') =>
    emit({ code, severity: 'warning', ...(id !== undefined ? { id } : {}), message });

  if (!isRecord(doc)) {
    return [{ code: 'INVALID', severity: 'error', message: 'Document must be an object.' }];
  }
  if (typeof doc.version === 'number' && doc.version > JINSHU_DOC_VERSION) {
    error(`Document version ${doc.version} is newer than this package reads (${JINSHU_DOC_VERSION}).`, undefined, 'VERSION');
  }
  if (!Array.isArray(doc.blocks) || doc.blocks.length === 0) {
    error('Document must contain at least 1 block (empty document = one empty paragraph).');
    return problems;
  }
  checkFields(doc as unknown as Rec, DOC_FIELDS, 'document', undefined);
  if (problems.length > 0 && isRecord(doc.meta) && notJsonAt(doc.meta, 'meta')) return problems;

  function registerId(id: unknown, label: string): void {
    if (!isId(id)) {
      error(`${label} id "${String(id)}" must match [a-z0-9_-]{1,32}, and not be "doc".`, typeof id === 'string' ? id : undefined);
      return;
    }
    sink?.push({ id });
  }

  /** Type/enum/URL/required checks from the field table; a key the table does not list is an error. */
  function checkFields(raw: Rec, fields: readonly FieldSpec[], label: string, ownerId: string | undefined): void {
    const known = fieldNames(fields);
    for (const f of fields) {
      if (f.name === 'id' || f.name === 'type') continue;
      const v = raw[f.name];
      if (v === undefined) {
        if (f.required) error(`${label}: required field "${f.name}" is missing.`, ownerId);
        continue;
      }
      const err = checkFieldValue(v, f, options);
      if (err) error(`${label}: ${err}.`, ownerId);
      else if (f.url === 'link' && typeof v === 'string' && v.trim().startsWith('#')) {
        if (sink) sink.push({ link: v.trim().slice(1), owner: ownerId });
        else inPageLinks.push({ target: v.trim().slice(1), owner: ownerId });
      }
    }
    for (const key of Object.keys(raw)) {
      if (!known.has(key) && !FORBIDDEN_KEYS.has(key)) {
        error(`Unknown field "${key}" on ${label}; its fields are ${[...known].join(', ')}.`, ownerId, 'UNKNOWN_FIELD');
      }
    }
  }

  function checkInlines(inlines: unknown, blockId: string | undefined, inHeading = false): void {
    if (!Array.isArray(inlines)) {
      error('Inline list must be an array.', blockId);
      return;
    }
    let charCount = 0;
    for (const item of inlines) {
      const kind = inlineKind(item);
      if (!kind) {
        const keys = isRecord(item) ? ['text', 'break', 'math', 'inline'].filter(k => item[k] !== undefined) : [];
        error(
          keys.length > 1
            ? `Inline item has conflicting keys ${keys.map(k => `"${k}"`).join(' and ')}; exactly one of text / break / math / inline is allowed.`
            : 'Unknown inline item shape; expected one of text / break / math / inline.',
          blockId,
        );
        continue;
      }
      const raw = item as Rec;
      checkFields(raw, INLINE_FIELDS[kind], `inline ${kind}`, blockId);
      if (kind === 'break') {
        if (inHeading) error('HardBreak is not allowed inside heading.', blockId);
        charCount += 1;
      } else if (kind === 'math') {
        charCount += typeof raw.math === 'string' ? raw.math.length : 0;
      } else if (kind === 'atom') {
        if (typeof raw.inline === 'string' && !EXT_TYPE_RE.test(raw.inline)) {
          error(`Inline atom type "${raw.inline}" must match x-<scope>-<name>.`, blockId);
        }
        registerId(raw.id, `Inline atom (${String(raw.inline)})`);
        const spec = typeof raw.inline === 'string' ? registry.inlines.get(raw.inline) : undefined;
        checkOwn(item as InlineAtom, spec, `Inline ${raw.inline}`, blockId);
        charCount += 1;
      } else {
        if (typeof raw.text === 'string') {
          if (raw.text.includes('\n')) error('InlineRun.text must not contain "\\n"; use HardBreak ({ break: true }) instead.', blockId);
          charCount += raw.text.length;
        }
      }
    }
    if (charCount > MAX_BLOCK_CHARS) {
      over('block-text', `Block text exceeds ${MAX_BLOCK_CHARS} UTF-16 code units.`, blockId);
    }
  }

  function checkChildBlocks(blocks: unknown, context: BlockContext, ownerId: string, label: string, minOne: boolean): void {
    if (!Array.isArray(blocks)) return; // shape error already reported by checkFields
    if (minOne && blocks.length === 0) {
      error(`${label} must contain at least 1 child block.`, ownerId);
      return;
    }
    for (const child of blocks) checkBlock(child, context);
  }

  function checkBlock(blockValue: unknown, context: BlockContext): void {
    sink?.push({ block: true });
    if (!isRecord(blockValue)) {
      error('Block must be an object.');
      return;
    }
    const block = blockValue;
    const type = block.type;
    const id = typeof block.id === 'string' ? block.id : undefined;
    registerId(block.id, `Block (${String(type)})`);

    const fields = blockFields(type);
    if (!fields || (typeof type === 'string' && type.startsWith('x-') && !EXT_TYPE_RE.test(type))) {
      error(`Unknown block type "${String(type)}". Custom blocks must use x-<scope>-<name>.`, id);
      return;
    }
    const label = `"${String(type)}" block`;
    checkFields(block, fields, label, id);

    // Context restrictions
    if (context.inTranscript && type !== 'paragraph') {
      error(`Audio transcript only allows paragraph blocks, got "${String(type)}".`, id);
    }
    if (context.inQuote && (type === 'heading' || type === 'columns')) {
      error(`"${type}" is not allowed inside quote.`, id);
    }
    if ((context.inCallout || context.inDetails) && (type === 'columns' || type === 'details')) {
      error(`"${type}" is not allowed inside callout/details.`, id);
    }
    if (context.inColumns && type === 'columns') {
      error('Nested columns are not allowed.', id);
    }
    if (context.inListItem && !['paragraph', 'list', 'code', 'image'].includes(type as string)) {
      error(`List item child blocks only allow paragraph, list, code, or image; got "${String(type)}".`, id);
    }

    if (['quote', 'callout', 'details', 'columns', 'list'].includes(type as string)) {
      if (context.nesting >= MAX_NESTING) {
        over('nesting', `"${String(type)}" is inside ${MAX_NESTING} other blocks, which is as deep as blocks nest. Put it further out.`, id);
        return;
      }
      context = { ...context, nesting: context.nesting + 1 };
    }

    switch (type) {
      case 'paragraph':
        checkInlines(block.runs, id);
        break;
      case 'heading': {
        const level = block.level as number;
        if (typeof level === 'number' && [1, 2, 3, 4].includes(level)) sink?.push({ heading: level, at: id });
        checkInlines(block.runs, id, true);
        break;
      }
      case 'quote':
        checkChildBlocks(block.blocks, { ...context, inQuote: true }, id ?? '', 'Quote', true);
        break;
      case 'callout':
        if (Array.isArray(block.title)) checkInlines(block.title, id);
        checkChildBlocks(block.blocks, { ...context, inCallout: true }, id ?? '', 'Callout', true);
        break;
      case 'details':
        if (Array.isArray(block.summary)) checkInlines(block.summary, id);
        checkChildBlocks(block.blocks, { ...context, inDetails: true }, id ?? '', 'Details', true);
        break;
      case 'list': {
        const nextDepth = context.listDepth + 1;
        if (nextDepth > MAX_LIST_DEPTH) {
          over('list-depth', `List nesting depth exceeds maximum of ${MAX_LIST_DEPTH}.`, id);
        }
        if (!Array.isArray(block.items)) break;
        if (block.items.length === 0) {
          error('List must contain at least 1 item.', id);
          break;
        }
        for (const item of block.items) {
          if (!isRecord(item)) {
            error('List item must be an object.', id);
            continue;
          }
          registerId(item.id, 'List item');
          const itemId = typeof item.id === 'string' ? item.id : id;
          checkFields(item, LIST_ITEM_FIELDS, 'list item', itemId);
          if (Array.isArray(item.runs)) checkInlines(item.runs, itemId);
          if (Array.isArray(item.blocks)) {
            for (const child of item.blocks) checkBlock(child, { ...context, inListItem: true, listDepth: nextDepth });
          }
        }
        break;
      }
      case 'code':
        if (typeof block.code === 'string' && block.code.length > MAX_BLOCK_CHARS) {
          over('block-text', `Code block exceeds ${MAX_BLOCK_CHARS} characters.`, id);
        }
        if (typeof block.code === 'string' && Array.isArray(block.highlightLines)) {
          const lines = block.code.split('\n').length;
          if (block.highlightLines.some(n => typeof n === 'number' && n > lines)) {
            warn(`highlightLines points past the last line (${lines}).`, id);
          }
        }
        break;
      case 'math':
      case 'divider':
        break;
      case 'table': {
        if (!Array.isArray(block.rows)) break;
        if (block.rows.length === 0) {
          error('Table must have at least 1 row.', id);
          break;
        }
        let cols = -1;
        block.rows.forEach((row, r) => {
          if (!isRecord(row)) {
            error(`Table row ${r} must be an object { id, cells }.`, id);
            return;
          }
          registerId(row.id, 'Table row');
          checkFields(row, TABLE_ROW_FIELDS, 'table row', id);
          if (!Array.isArray(row.cells)) return;
          if (cols < 0) {
            cols = row.cells.length;
            if (cols === 0) error('Table must have at least 1 column.', id);
          } else if (row.cells.length !== cols) {
            error(`Table row "${String(row.id)}" has ${row.cells.length} cells, expected ${cols}.`, id);
          }
          for (const cell of row.cells) {
            if (!isRecord(cell)) {
              error(`Table row "${String(row.id)}": a cell must be an object { runs }.`, id);
              continue;
            }
            checkFields(cell, TABLE_CELL_FIELDS, 'table cell', id);
            if (Array.isArray(cell.runs)) checkInlines(cell.runs, id);
          }
        });
        if (cols > 0) {
          if (Array.isArray(block.widths) && block.widths.length !== cols) error('Table widths length must match column count.', id);
          if (Array.isArray(block.align) && block.align.length !== cols) error('Table align length must match column count.', id);
        }
        break;
      }
      case 'columns': {
        if (!Array.isArray(block.columns)) break;
        if (block.columns.length < 2 || block.columns.length > 3) {
          error('Columns block must have 2 or 3 columns.', id);
          break;
        }
        if (Array.isArray(block.widths) && block.widths.length !== block.columns.length) {
          error('Columns widths length must match column count.', id);
        }
        for (const col of block.columns) {
          if (!isRecord(col)) {
            error('Column must be an object.', id);
            continue;
          }
          registerId(col.id, 'Column');
          const colId = typeof col.id === 'string' ? col.id : id;
          checkFields(col, COLUMN_FIELDS, 'column', colId);
          checkChildBlocks(col.blocks, { ...context, inColumns: true }, colId ?? '', 'Each column', true);
        }
        break;
      }
      case 'image':
        if (block.alt === undefined) {
          warn('Image is missing alt text for accessibility (use alt="" for decorative images).', id);
        }
        if ((block.width === undefined) !== (block.height === undefined)) {
          error('Image width and height go together: they reserve the image\'s shape before it loads.', id);
        }
        if (Array.isArray(block.caption)) checkInlines(block.caption, id);
        break;
      case 'video': {
        if (Array.isArray(block.caption)) checkInlines(block.caption, id);
        checkChapters(block, 'video', id);
        checkNested(block.subtitles, SUBTITLE_FIELDS, 'video subtitle', id);
        const tracks = new Set<string>();
        for (const track of Array.isArray(block.subtitles) ? block.subtitles : []) {
          if (!isRecord(track)) continue;
          if (track.src === undefined && track.vtt === undefined) error('A video subtitle needs src or vtt.', id);
          if (typeof track.vtt === 'string' && !/^\uFEFF?WEBVTT(?:[ \t\n]|$)/.test(track.vtt)) error('A video subtitle\'s vtt must be WebVTT text, starting "WEBVTT".', id);
          const key = `${String(canonicalLanguageTag(String(track.lang)) ?? track.lang)}\u0000${String(track.label)}`;
          if (tracks.has(key)) error(`Two video subtitles have lang "${String(track.lang)}" and label "${String(track.label)}"; a person could not tell them apart.`, id);
          tracks.add(key);
        }
        break;
      }
      case 'audio':
        checkChapters(block, 'audio', id);
        if (Array.isArray(block.transcript)) {
          for (const child of block.transcript) checkBlock(child, { ...context, inTranscript: true });
        }
        break;
      case 'file':
        break;
      default:
        checkCustomBlock(block as unknown as CustomBlock, id, context);
        break;
    }
  }

  function checkChapters(block: Rec, kind: 'video' | 'audio', id: string | undefined): void {
    checkNested(block.chapters, CHAPTER_FIELDS, `${kind} chapter`, id);
    if (!Array.isArray(block.chapters)) return;
    const times = block.chapters.map(c => (isRecord(c) && typeof c.atMs === 'number' ? c.atMs : undefined)).filter((t): t is number => t !== undefined);
    if (new Set(times).size !== times.length) error(`Two ${kind} chapters start at the same atMs.`, id);
    const duration = block.durationMs;
    if (typeof duration === 'number' && times.some(t => t >= duration)) {
      warn(`A ${kind} chapter starts at or after durationMs (${duration}).`, id);
    }
  }

  function checkNested(list: unknown, fields: readonly FieldSpec[], label: string, ownerId: string | undefined): void {
    if (!Array.isArray(list)) return;
    for (const entry of list) {
      if (!isRecord(entry)) error(`${label} must be an object.`, ownerId);
      else checkFields(entry, fields, label, ownerId);
    }
  }

  /** Its attributes as today's code reads them; of a newer version nothing is known but that. */
  function checkOwn(own: CustomBlock | InlineAtom, spec: BlockSpec<any> | InlineSpec<any> | undefined, label: string, id: string | undefined): boolean {
    if (!spec) {
      sink!.push({ unreadable: own, unregistered: true, p: { code: 'INVALID', severity: 'error', id, message: `${label} is not registered. Use a type from the document schema.` } });
      return false;
    }
    const { own: now, why } = upgraded(own, registry);
    if (own.version > spec.version || why !== undefined) {
      const message = why === undefined ? `${label} version ${own.version} is newer than the registered ${spec.version}.`
        : `${label} of version ${own.version} could not be made into one of version ${spec.version}: ${why}.`;
      sink!.push({ unreadable: own, p: { code: why === undefined ? 'VERSION' : 'INVALID', severity: 'error', id, message } });
      return false;
    }
    if (isRecord(now.attributes)) for (const err of validateJsonSchema(now.attributes, spec.attributesSchema)) error(`${label}: ${err}`, id);
    return true;
  }

  function checkCustomBlock(ext: CustomBlock, id: string | undefined, context: BlockContext): void {
    const raw = ext as unknown as Rec;
    const spec = registry.blocks.get(ext.type);
    const hasRuns = Array.isArray(raw.runs) && raw.runs.length > 0;
    const hasBlocks = Array.isArray(raw.blocks) && raw.blocks.length > 0;
    if (checkOwn(ext, spec, ext.type, id) && spec) {
      if (spec.content === 'none' && (hasRuns || hasBlocks)) {
        error(`${ext.type} has content "none" and must not carry runs or blocks.`, id);
      } else if (spec.content === 'inline' && hasBlocks) {
        error(`${ext.type} has inline content and must not carry child blocks.`, id);
      } else if (typeof spec.content === 'object' && hasRuns) {
        error(`${ext.type} holds child blocks and must not carry runs.`, id);
      }
    }
    if (hasRuns && hasBlocks) error(`${ext.type} must not carry both runs and blocks.`, id);
    if (Array.isArray(raw.runs)) checkInlines(raw.runs, id);
    if (Array.isArray(raw.blocks)) for (const child of raw.blocks) checkBlock(child, context);
  }

  const topCheck = (block: unknown): TopCheck => {
    const cached = isRecord(block) ? topChecks.get(block) : undefined;
    if (cached && cached.registry === registry && cached.src === options?.allowedSrcSchemes && cached.apps === options?.allowedLxApps) return cached;
    const entries: CheckEntry[] = [];
    sink = entries;
    try {
      checkBlock(block, { listDepth: 0, nesting: 0 });
    } finally {
      sink = null;
    }
    let bytes = 0;
    try {
      bytes = JSON.stringify(block)?.length ?? 0;
    } catch {
      // Not JSON: the field checks above already name the value.
    }
    const made: TopCheck = {
      registry,
      src: options?.allowedSrcSchemes,
      apps: options?.allowedLxApps,
      entries,
      bytes,
      ...(entries.some(entry => 'p' in entry && !entry.unregistered) ? {} : {
        sound: { blocks: entries.filter(entry => 'block' in entry).length, asides: entries.filter(entry => 'heading' in entry || 'link' in entry || 'p' in entry) },
      }),
    };
    if (isRecord(block)) topChecks.set(block, made);
    return made;
  };

  // A batch's result: what was already wrong in blocks it did not touch is reported, not held against it.
  const untouched = untouchedTops.get(doc);
  const quiet = (p: Problem, top: number, also = top): Problem =>
    p.severity === 'error' && untouched?.has(top) && untouched.has(also) ? { ...p, severity: 'warning' } : p;
  // A person can paste from another document. An agent can only move what was here.
  const preserved = (own: CustomBlock | InlineAtom) => {
    if (!before) return !!options?.keepsUnreadable;
    const top = indexOf(before).blockOf(own.id);
    if (!top && (options?.keepsUnreadable || options?.isAgent)) return !!options.keepsUnreadable;
    const matches = (other: InlineAtom | JinshuBlock) =>
      (!top || other.id === own.id) && isAlike({ ...other, id: own.id }, { ...own });
    const blocks = top ? [top] : before.blocks;
    if ('inline' in own) return blocks.some(b => holdingsOf(b).atoms.some(matches));
    let found = false;
    walkBlocks(blocks, b => { if (b.type === own.type && matches(b)) found = true; });
    return found;
  };
  const checks = doc.blocks.map(topCheck);
  // With sound blocks and no id twice, only the headings and links are left to look at.
  const isSound = indexOf(doc).isReady && checks.every(checked => checked.sound) && checks.reduce((sum, checked) => sum + checked.sound!.blocks, 0) <= MAX_BLOCKS && !indexOf(doc).hasRepeats;
  const seenIds = new Map<string, number>();
  let totalBlocks = 0;
  let lastHeadingLevel = 0;
  let bytes = JSON.stringify({ ...doc, blocks: [] }).length + Math.max(0, doc.blocks.length - 1);
  checks.forEach((checked, top) => {
    bytes += checked.bytes;
    for (const entry of isSound ? checked.sound!.asides : checked.entries) {
      if (totalBlocks > MAX_BLOCKS) break;
      if ('block' in entry) {
        totalBlocks += 1;
        if (totalBlocks > MAX_BLOCKS) problems.push({ code: 'LIMIT', severity: 'error', message: `Document exceeds maximum limit of ${MAX_BLOCKS} blocks.`, subject: { limit: 'blocks' } });
      } else if ('p' in entry) {
        if (entry.unregistered && (!options?.isAgent || untouched?.has(top))) continue;
        const p = quiet(entry.p, top);
        problems.push(p.severity === 'error' && entry.unreadable && preserved(entry.unreadable) ? { ...p, severity: 'warning' } : p);
      } else if ('id' in entry) {
        const first = seenIds.get(entry.id);
        if (first === undefined) seenIds.set(entry.id, top);
        else {
          problems.push(quiet({
            code: 'INVALID',
            severity: 'error',
            id: entry.id,
            message: `Duplicate id "${entry.id}" found in document; every block, list item, column, table row and inline atom id must be unique.`,
          }, top, first));
        }
      } else if ('heading' in entry) {
        if (lastHeadingLevel > 0 && entry.heading > lastHeadingLevel + 1) {
          problems.push({ code: 'INVALID', severity: 'warning', ...(entry.at !== undefined ? { id: entry.at } : {}), message: `Heading skips level from h${lastHeadingLevel} to h${entry.heading}.` });
        }
        lastHeadingLevel = entry.heading;
      } else {
        inPageLinks.push({ target: entry.link, owner: entry.owner });
      }
    }
  });

  for (const link of inPageLinks) {
    if (isSound ? !indexOf(doc).blockOf(link.target) : !seenIds.has(link.target)) {
      warn(`In-page link "#${link.target}" points to no block in this document.`, link.owner, 'NOT_FOUND');
    }
  }

  if (options?.format === 'markdown') problems.push(...checkMarkdownProfile(doc));

  // Approximate canonical JSON byte size limit: the document's JSON length, its blocks' counted once each.
  if (bytes > MAX_DOC_BYTES) {
    over('size', `Document size (${bytes} chars) exceeds 2 MB limit.`);
  }

  return problems;
}

/** What an agent may change of a document made from a template: the content of its slots. */
import { COLUMN_FIELDS, LIST_ITEM_FIELDS, TABLE_ROW_FIELDS, blockFields, type FieldSpec } from '../schema/fields.ts';
import { loadDocument } from '../schema/internal.ts';
import { remintedIds } from '../schema/sidecar.ts';
import type { JinshuDocument, JinshuRegistry, JinshuTemplate, Problem, TemplateSlot } from '../schema/types.ts';
import { visitBlocks } from '../schema/visit.ts';
import type { OpenSlot } from './types.ts';

type Rec = Readonly<Record<string, unknown>>;
const isRecord = (value: unknown): value is Rec => typeof value === 'object' && value !== null && !Array.isArray(value);

const WORDS: ReadonlySet<string> = new Set(['runs', 'code', 'latex', 'summary', 'title', 'caption', 'cells']);
const TEXT: readonly string[] = ['runs', 'code', 'latex', 'cells'];
const HELD: readonly string[] = ['blocks', 'items', 'columns', 'rows', 'transcript'];
/** Whether a slot of `kind` leaves this field of its block to the template. */
const isKept = (kind: TemplateSlot['kind'], field: string): boolean =>
  field === 'id' || field === 'type' || (kind === 'inline' ? !WORDS.has(field) : kind === 'blocks' ? !HELD.includes(field) : HELD.includes(field) || TEXT.includes(field));

type Slots = ReadonlyMap<string, readonly TemplateSlot[]>;

/** `value` without what the slots leave open, its fields in one order. */
function fixedPart(value: unknown, slots: Slots): unknown {
  if (Array.isArray(value)) return value.map(entry => fixedPart(entry, slots));
  if (!isRecord(value)) return value;
  const open = typeof value.id === 'string' ? slots.get(value.id) : undefined;
  return Object.fromEntries(Object.keys(value).sort().filter(field => !open || open.every(({ kind }) => isKept(kind, field))).map(field => [field, fixedPart(value[field], slots)]));
}

/** The innermost block, or `holder`, in which `a` and `b` differ; undefined when they do not. */
function differenceIn(a: unknown, b: unknown, holder: string): string | undefined {
  if (JSON.stringify(a) === JSON.stringify(b)) return undefined;
  if (Array.isArray(a) && Array.isArray(b) && a.length === b.length) {
    for (const [i, entry] of a.entries()) {
      const found = differenceIn(entry, b[i], holder);
      if (found !== undefined) return found;
    }
  }
  if (isRecord(a) && isRecord(b) && a.id === b.id) {
    const id = typeof a.id === 'string' ? a.id : holder;
    for (const field of Object.keys(a)) {
      const found = differenceIn(a[field], b[field], id);
      if (found !== undefined) return found;
    }
    return id;
  }
  return holder;
}

/** How many blocks, items, columns or rows the block `id` holds, and which of them. */
function heldBy(doc: JinshuDocument, id: string): { readonly count: number; readonly what: string } {
  let held = { count: 0, what: 'blocks' };
  const look = (named: Rec) => {
    if (named.id !== id) return;
    const field = HELD.find(name => Array.isArray(named[name]));
    if (field) held = { count: (named[field] as readonly unknown[]).length, what: field === 'transcript' ? 'blocks' : field };
  };
  visitBlocks(doc.blocks, { block: look, nested: look });
  return held;
}

const OPEN: Readonly<Record<TemplateSlot['kind'], string>> = { inline: 'its text', blocks: 'what it holds', attributes: 'its fields' };

/** Why an agent may not turn `before` into `after`; `slots` by the id their block has in the document. */
export function templateProblems(before: JinshuDocument, after: JinshuDocument, slots: Slots): Problem[] {
  const refuse = (id: string, message: string): Problem[] => [{ code: 'REJECTED', severity: 'error', id, message }];
  // The document's own id is no block's.
  const outside = differenceIn(fixedPart({ ...before, id: undefined }, slots), fixedPart({ ...after, id: undefined }, slots), 'doc');
  if (outside !== undefined) {
    const open = [...slots].filter(([id]) => hasId(before, id)).flatMap(([id, all]) => all.map(slot => `"${id}" (${OPEN[slot.kind]}: ${slot.description})`));
    return refuse(outside, `This document follows a template, and the edit changes "${outside}" outside its slots. What may change: ${open.length > 0 ? open.join(', ') : 'nothing, as the blocks of its slots are gone'}.`);
  }
  for (const [id, { kind, maxBlocks }] of [...slots].flatMap(([block, all]) => all.map(slot => [block, slot] as const))) {
    if (kind !== 'blocks' || maxBlocks === undefined) continue;
    const { count, what } = heldBy(after, id);
    if (count > maxBlocks && count > heldBy(before, id).count) return refuse(id, `Template slot "${id}" holds ${maxBlocks} ${what} at most; with this edit it would hold ${count}.`);
  }
  return [];
}

const hasId = (doc: JinshuDocument, id: string): boolean => {
  let isThere = false;
  const look = (named: Rec) => { isThere ||= named.id === id; };
  visitBlocks(doc.blocks, { block: look, nested: look });
  return isThere;
};

export interface OpenTemplate {
  readonly id: string;
  /** The document a new one starts as. */
  readonly doc: JinshuDocument;
  /** By the id their block has in the document, which differs where the template's was malformed. */
  readonly slots: Slots;
  /** The slots whose block is in `doc`, as an agent reads them. */
  openIn(doc: JinshuDocument): readonly OpenSlot[];
}

const KINDS = ['inline', 'blocks', 'attributes'] as const;
const listed = (all: readonly string[], last: string) => (all.length < 2 ? all.join('') : `${all.slice(0, -1).join(', ')} ${last} ${all[all.length - 1]}`);

/** The slot kinds that leave something open in `named`, a block, list item, column or table row. */
function kindsFor(named: Rec, registry: JinshuRegistry): readonly TemplateSlot['kind'][] {
  const content = typeof named.type === 'string' ? registry.blocks.get(named.type)?.content : undefined;
  const isCustom = typeof named.type === 'string' && named.type.startsWith('x-');
  const fields: readonly FieldSpec[] = blockFields(named.type) ?? ('runs' in named ? LIST_ITEM_FIELDS : 'cells' in named ? TABLE_ROW_FIELDS : COLUMN_FIELDS);
  const has = (field: FieldSpec): boolean => !isCustom || !['runs', 'blocks'].includes(field.name) || field.name in named || (field.name === 'runs' ? content === 'inline' : typeof content === 'object');
  const names = fields.filter(has);
  return KINDS.filter(kind => names.some(({ name, type }) => !isKept(kind, name) && (kind !== 'inline' || type === 'inlines' || TEXT.includes(name))));
}

/** Reads a source's `template`; throws for a slot that could never be filled, saying what fits. */
export function openTemplate(template: JinshuTemplate, registry: JinshuRegistry): OpenTemplate {
  const wrong = (why: string) => new TypeError(`Jinshu: \`template\` ${why}`);
  if (!isRecord(template) || !isRecord(template.doc) || !Array.isArray(template.doc.blocks) || !isRecord(template.slots)) {
    throw wrong('is { id, doc, slots }, with `slots` naming blocks of `doc`: { goal: { blockId, kind, description } }.');
  }
  const { id: ownId } = template;
  if (typeof ownId !== 'string' || ownId === '') throw wrong('needs an `id`: each document made from it records it, and the slots hold in those alone.');
  const doc = loadDocument({ ...template.doc, template: ownId }, { registry });
  const moved = remintedIds.get(doc);
  const all = new Map<string, Rec>();
  const note = (named: Rec) => void all.set(named.id as string, named);
  visitBlocks(doc.blocks, { block: note, nested: note });
  const slots = new Map<string, TemplateSlot[]>();
  const names: { readonly name: string; readonly id: string; readonly slot: TemplateSlot }[] = [];
  for (const [name, slot] of Object.entries(template.slots)) {
    const at = `slot "${name}"`;
    const id = moved?.get(slot.blockId) ?? slot.blockId;
    const block = all.get(id);
    if (!block) throw wrong(`${at} names the block "${slot.blockId}", which its document has not. Those there are: ${listed([...all.keys()].slice(0, 20).map(each => `"${each}"`), 'and')}.`);
    const fitting = kindsFor(block, registry);
    if (!fitting.includes(slot.kind)) {
      const what = typeof block.type === 'string' ? `block "${slot.blockId}" is of type ${block.type}, which` : `"${slot.blockId}" is no block of its own; it`;
      throw wrong(`${at} is of kind ${JSON.stringify(slot.kind)}, but ${what} takes ${fitting.length > 0 ? listed(fitting.map(kind => `'${kind}' (${OPEN[kind]})`), 'or') : 'no slot'}.`);
    }
    if (typeof slot.description !== 'string' || slot.description.trim() === '') throw wrong(`${at} needs a \`description\`: it is what tells an agent how to fill it.`);
    if (slot.maxBlocks !== undefined && (slot.kind !== 'blocks' || !Number.isInteger(slot.maxBlocks) || slot.maxBlocks < 1)) {
      throw wrong(`${at} has \`maxBlocks\`, which is a whole number from 1 for a slot of kind 'blocks'.`);
    }
    slots.set(id, [...(slots.get(id) ?? []), slot]);
    names.push({ name, id, slot });
  }
  return {
    id: ownId,
    doc,
    slots,
    openIn: now => names.filter(({ id }) => hasId(now, id)).map(({ name, id, slot }) => ({ name, ...slot, blockId: id })),
  };
}

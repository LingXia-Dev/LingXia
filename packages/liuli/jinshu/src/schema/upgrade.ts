/** Custom blocks and inlines of an older `version`, as today's code reads them. */
import { isRecord } from './fields.ts';
import { emptyRegistry, validateJsonSchema } from './registry.ts';
import { inlineKind } from './helpers.ts';
import type { BlockSpec, CustomBlock, Inline, InlineAtom, InlineSpec, JinshuBlock, JinshuDocument, JinshuRegistry } from './types.ts';

type Own = CustomBlock | InlineAtom;
type Spec = BlockSpec<any> | InlineSpec<any>;
export function safeFallback(spec: Spec, attributes: unknown, current: unknown): string | undefined {
  try {
    const text = spec.fallbackText(attributes);
    if (typeof text === 'string') return text;
  } catch {
    // An app's fallbackText throwing on malformed attributes must not break normalize; validation reports the attributes.
  }
  return typeof current === 'string' ? current : undefined;
}

const made = new WeakMap<Own, { readonly spec: Spec; readonly own?: Own; readonly why?: string }>();

const specOf = (own: Own, registry: JinshuRegistry): Spec | undefined => ('inline' in own ? registry.inlines.get(own.inline) : registry.blocks.get(own.type));

/** `own` with the attributes and the version of today; `why` where its `upgrade` could not make them. One of an unknown type or a newer version is given back as it is. */
export function upgraded<T extends Own>(own: T, registry: JinshuRegistry): { readonly own: T; readonly why?: string } {
  return upgradeWith(own, specOf(own, registry));
}

function upgradeWith<T extends Own>(own: T, spec: Spec | undefined): { readonly own: T; readonly why?: string } {
  const version = typeof own.version === 'number' ? own.version : 1;
  if (!spec?.upgrade || version >= spec.version) return { own };
  let known = made.get(own);
  if (known?.spec !== spec) {
    try {
      const attributes: unknown = spec.upgrade(own.attributes, version);
      const why = isRecord(attributes) ? validateJsonSchema(attributes, spec.attributesSchema).join(', ') : '`upgrade` gave back no attributes';
      known = why ? { spec, why } : { spec, own: { ...own, version: spec.version, attributes, fallback: safeFallback(spec, attributes, own.fallback) } as Own };
    } catch (error) {
      known = { spec, why: error instanceof Error ? error.message : String(error) };
    }
    made.set(own, known);
  }
  return known.own ? { own: known.own as T } : { own, why: known.why };
}

/** Reads a custom block or inline with the current spec. Returns null for a different type, a newer version or unreadable attributes. */
export function attributesOf<T>(spec: BlockSpec<T>, block: JinshuBlock): T | null;
export function attributesOf<T>(spec: InlineSpec<T>, inline: Inline): T | null;
export function attributesOf(spec: Spec, value: JinshuBlock | Inline): unknown {
  if (!('attributes' in value)) return null;
  if ('type' in spec) {
    if (!('type' in value) || value.type !== spec.type) return null;
  } else if (!('inline' in value) || value.inline !== spec.inline) return null;
  const { own, why } = upgradeWith(value, spec);
  if (why !== undefined || (own.version ?? 1) !== spec.version || !isRecord(own.attributes)) return null;
  // upgradeWith has already checked the attributes it produced.
  if (own === value && validateJsonSchema(own.attributes, spec.attributesSchema).length > 0) return null;
  return own.attributes;
}

/** The fields a writer saw, also when history holds the rest of the block separately. */
export function currentFields(raw: Readonly<Record<string, unknown>>, registry: JinshuRegistry) {
  return typeof raw.type === 'string' && raw.type.startsWith('x-')
    ? upgraded(raw as unknown as CustomBlock, registry).own as unknown as Readonly<Record<string, unknown>>
    : raw;
}

/** Whether today's code can read the attributes of `own`. */
const isReadable = (own: Own, registry: JinshuRegistry): boolean => {
  const spec = specOf(own, registry);
  return !!spec && (own.version ?? 1) <= spec.version && upgraded(own, registry).why === undefined;
};

interface Read {
  readonly registry: JinshuRegistry;
  readonly block: JinshuBlock;
  /** Custom blocks and inlines in it that today's code cannot read. */
  readonly unreadable: readonly string[];
}
const tops = new WeakMap<JinshuBlock, Read>();
const NONE: readonly string[] = [];

/** A top-level block as today's code reads it: the same object where nothing in it is of an older version. */
function readBlock(block: JinshuBlock, registry: JinshuRegistry): Read {
  const known = tops.get(block);
  if (known?.registry === registry) return known;
  const unreadable: string[] = [];
  const visit = (value: unknown): unknown => {
    if (Array.isArray(value)) {
      const next = value.map(visit);
      return next.some((item, i) => item !== value[i]) ? next : value;
    }
    if (!isRecord(value)) return value;
    let next: Record<string, unknown> = value;
    for (const [name, inner] of Object.entries(value)) {
      if (name === 'attributes' || typeof inner !== 'object') continue;
      const now = visit(inner);
      if (now !== inner) next = { ...next, [name]: now };
    }
    if (inlineKind(next) !== 'atom' && !(typeof next.type === 'string' && next.type.startsWith('x-'))) return next;
    const own = next as unknown as Own;
    if (!isReadable(own, registry)) unreadable.push(own.id);
    return upgraded(own, registry).own;
  };
  const read: Read = { registry, block: visit(block) as JinshuBlock, unreadable: unreadable.length > 0 ? unreadable : NONE };
  tops.set(block, read);
  return read;
}

const readings = new WeakMap<JinshuDocument, { registry: JinshuRegistry; doc: JinshuDocument; unreadable: readonly string[] }>();

/** What a page or source shows, separate from what it stores. */
export function readingOf(doc: JinshuDocument, registry: JinshuRegistry) {
  const known = readings.get(doc);
  if (known?.registry === registry) return known;
  const blocks = doc.blocks.map(block => readBlock(block, registry));
  const ids = blocks.flatMap(b => b.unreadable);
  const read = {
    registry,
    doc: blocks.some((b, i) => b.block !== doc.blocks[i]) ? { ...doc, blocks: blocks.map(b => b.block) } : doc,
    unreadable: ids.length ? ids : NONE,
  };
  readings.set(doc, read);
  return read;
}

export function upgradeDocument(doc: JinshuDocument, registry: JinshuRegistry): JinshuDocument {
  if (registry === emptyRegistry) return doc;
  return readingOf(doc, registry).doc;
}

/** With no registry, only new or changed blocks can add unreadable ids to a fully readable document. */
export function unreadableIn(doc: JinshuDocument, registry: JinshuRegistry, before?: JinshuDocument, changed?: readonly JinshuBlock[]): readonly string[] {
  const previous = before && readings.get(before);
  if (registry === emptyRegistry && changed && previous?.registry === registry && !previous.unreadable.length) {
    const unreadable = changed.flatMap(block => readBlock(block, registry).unreadable);
    readings.set(doc, { registry, doc, unreadable });
    return unreadable;
  }
  return readingOf(doc, registry).unreadable;
}

/** What is inside each block and document, read once: neither is changed in place once it is part of a document. */
import { isRecord, BLOCK_FIELDS, CUSTOM_BLOCK_FIELDS, isBuiltinBlockType } from './fields.ts';
import { inlineKind, walkBlocks } from './helpers.ts';
import type { InlineAtom, JinshuBlock, JinshuDocument } from './types.ts';

/** Every inline atom in the blocks, by id. */
function collectAtoms(blocks: readonly JinshuBlock[]): Map<string, InlineAtom> {
  const out = new Map<string, InlineAtom>();
  const visitInlines = (list: unknown) => {
    if (!Array.isArray(list)) return;
    for (const item of list) {
      if (inlineKind(item) === 'atom' && typeof (item as InlineAtom).id === 'string') out.set((item as InlineAtom).id, item as InlineAtom);
    }
  };
  const visit = (list: unknown) => {
    if (!Array.isArray(list)) return;
    for (const b of list) {
      if (!isRecord(b)) continue;
      const fields = isBuiltinBlockType(b.type) ? BLOCK_FIELDS[b.type] : CUSTOM_BLOCK_FIELDS;
      for (const f of fields) {
        const v = b[f.name];
        if (f.type === 'inlines') visitInlines(v);
        else if (f.type === 'blocks') visit(v);
        else if (Array.isArray(v) && (f.type === 'items' || f.type === 'columns' || f.type === 'rows')) {
          for (const entry of v) {
            if (!isRecord(entry)) continue;
            visitInlines(entry.runs);
            visit(entry.blocks);
            if (Array.isArray(entry.cells)) for (const cell of entry.cells) if (isRecord(cell)) visitInlines(cell.runs);
          }
        }
      }
    }
  };
  visit(blocks);
  return out;
}

export interface BlockHoldings {
  /** Its own id and those of the blocks, list items and columns in it. */
  readonly ids: readonly string[];
  /** The block, item or column directly around each of those but itself. */
  readonly parents: ReadonlyMap<string, string>;
  readonly rows: readonly string[];
  /** Read when first asked for: they are in the text, all the rest is not. */
  readonly atoms: readonly InlineAtom[];
}

const none: ReadonlyMap<string, string> = new Map();

/** What `top` holds, for a block still being changed; {@link holdingsOf} remembers it. */
export function readHoldings(top: JinshuBlock): BlockHoldings {
  const ids: string[] = [];
  const rows: string[] = [];
  let parents: Map<string, string> | undefined;
  const add = (id: unknown, parent?: string) => {
    if (typeof id !== 'string') return;
    ids.push(id);
    if (parent !== undefined) (parents ??= new Map()).set(id, parent);
  };
  walkBlocks([top], (block, parentId) => {
    add(block.id, parentId === 'doc' ? undefined : parentId);
    if (block.type === 'list') for (const item of block.items) add(item.id, block.id);
    else if (block.type === 'columns') for (const col of block.columns) add(col.id, block.id);
    else if (block.type === 'table') for (const row of block.rows) if (typeof row.id === 'string') rows.push(row.id);
  });
  let atoms: readonly InlineAtom[] | undefined;
  return {
    ids,
    parents: parents ?? none,
    rows,
    get atoms() {
      return (atoms ??= [...collectAtoms([top]).values()]);
    },
  };
}

const ofBlock = new WeakMap<JinshuBlock, BlockHoldings>();

export function holdingsOf(top: JinshuBlock): BlockHoldings {
  let held = ofBlock.get(top);
  if (!held) ofBlock.set(top, (held = readHoldings(top)));
  return held;
}

/** Where two lists that share most of their objects differ: `from` up to `a` in one and `b` in the other. */
export function spanOf<T>(before: readonly T[], after: readonly T[]): { readonly from: number; readonly a: number; readonly b: number } {
  let from = 0;
  let a = before.length;
  let b = after.length;
  while (from < a && from < b && before[from] === after[from]) from += 1;
  while (a > from && b > from && before[a - 1] === after[b - 1]) {
    a -= 1;
    b -= 1;
  }
  return { from, a, b };
}

/** The top-level blocks that changed, leaving out shared blocks even when they moved. */
export function unshared(was: JinshuDocument, now: JinshuDocument): [JinshuBlock[], JinshuBlock[]] {
  const { from, a, b } = spanOf(was.blocks, now.blocks);
  const before = was.blocks.slice(from, a);
  const after = now.blocks.slice(from, b);
  if (before.length <= 1 && after.length <= 1) return [before, after];
  const old = new Set(before);
  const kept = new Set(after);
  return [before.filter(block => !kept.has(block)), after.filter(block => !old.has(block))];
}

function* blockNames(top: JinshuBlock): Iterable<string> {
  const { ids, rows } = holdingsOf(top);
  yield* ids;
  yield* rows;
}
function* atomNames(top: JinshuBlock): Iterable<string> {
  for (const atom of holdingsOf(top).atoms) yield atom.id;
}

type Holders = Map<string, JinshuBlock | undefined>;

/**
 * Which top-level block holds each name `namesIn` gives. The next version of a document names only what
 * changed, over the names of an earlier one, so an edit costs what it touches.
 */
class NameIndex {
  private readonly blocks: readonly JinshuBlock[];
  private readonly namesIn: (top: JinshuBlock) => Iterable<string>;
  /** Names of another kind, which count as repeats here. */
  private readonly others: NameIndex | undefined;
  private earlier: NameIndex | undefined;
  private names: Holders | undefined;
  private changed: Holders = new Map();
  private isRepeated = false;

  constructor(blocks: readonly JinshuBlock[], namesIn: (top: JinshuBlock) => Iterable<string>, earlier?: NameIndex, others?: NameIndex) {
    this.blocks = blocks;
    this.namesIn = namesIn;
    this.others = others;
    this.earlier = earlier;
    // Of the versions nothing was asked of, only the last is kept.
    while (earlier?.earlier && !earlier.names && !earlier.earlier.names) earlier.earlier = earlier.earlier.earlier;
  }

  private peek(id: string): JinshuBlock | undefined {
    return this.changed.has(id) ? this.changed.get(id) : this.names!.get(id);
  }

  private build(): void {
    const { earlier } = this;
    this.earlier = undefined;
    if (this.names) return;
    // Named there, the next version made from that one has it too.
    earlier?.build();
    if (earlier && this.buildOver(earlier)) return;
    this.changed = new Map();
    const names: Holders = (this.names = new Map());
    for (const block of this.blocks) {
      for (const id of this.namesIn(block)) {
        if (names.has(id) || this.others?.find(id)) this.isRepeated = true;
        if (!names.has(id)) names.set(id, block);
      }
    }
  }

  /** False when naming all of it again is the better way. */
  private buildOver(earlier: NameIndex): boolean {
    if (earlier.isRepeated) return false;
    const { from, a, b } = spanOf(earlier.blocks, this.blocks);
    const [gone, come] = [new Set(earlier.blocks.slice(from, a)), new Set(this.blocks.slice(from, b))];
    const limit = Math.max(256, earlier.names!.size >> 4);
    if (come.size < b - from) return false;
    this.names = earlier.names;
    this.changed = new Map(earlier.changed);
    const isOver = () => {
      if (this.changed.size <= limit) return false;
      this.names = undefined;
      return true;
    };
    for (const block of gone) {
      if (come.has(block)) continue;
      for (const id of this.namesIn(block)) this.changed.set(id, undefined);
      if (isOver()) return false;
    }
    for (const block of come) {
      if (gone.has(block)) continue;
      for (const id of this.namesIn(block)) {
        if (this.peek(id) || this.others?.find(id)) {
          this.names = undefined;
          return false;
        }
        this.changed.set(id, block);
      }
      // One of the others may be new here and named as something that was here before.
      if (this.others) for (const id of this.others.namesIn(block)) if (this.peek(id)) this.isRepeated = true;
      if (isOver()) return false;
    }
    return true;
  }

  find(id: string): JinshuBlock | undefined {
    this.build();
    return this.peek(id);
  }

  /** Whether asking costs less than reading the document. */
  get isReady(): boolean {
    return this.names !== undefined || this.earlier?.isReady === true;
  }

  get hasRepeats(): boolean {
    this.build();
    return this.isRepeated;
  }
}

/** Where each id of a document is. Atoms are in the text, so they are named only once one is asked for, or an id no block has. */
export class DocumentIndex {
  private readonly blocks: readonly JinshuBlock[];
  private readonly structure: NameIndex;
  private readonly atoms: NameIndex;
  private places: Map<JinshuBlock, number> | undefined;
  /** The top-level blocks found before all is named. */
  private readonly tops = new Map<string, JinshuBlock>();
  private placed = 0;

  constructor(doc: JinshuDocument, earlier?: DocumentIndex) {
    this.blocks = doc.blocks;
    this.structure = new NameIndex(doc.blocks, blockNames, earlier?.structure);
    this.atoms = new NameIndex(doc.blocks, atomNames, earlier?.atoms, this.structure);
  }

  /** The top-level block that is or holds the block, item, column or row `id`. */
  private structureOf(id: string): JinshuBlock | undefined {
    // Naming everything is not worth it for a few top-level blocks, each asked for again and again.
    if (!this.structure.isReady) {
      const top = this.tops.get(id) ?? (this.tops.size < 8 ? this.blocks.find(block => block.id === id) : undefined);
      if (top) {
        this.tops.set(id, top);
        return top;
      }
    }
    return this.structure.find(id);
  }

  /** The top-level block that is or holds the block, item, column, row or atom `id`. */
  blockOf(id: string): JinshuBlock | undefined {
    return this.structureOf(id) ?? this.atoms.find(id);
  }

  /** Whether `block` is at the top level. */
  isTop(block: JinshuBlock): boolean {
    return this.structureOf(block.id) === block;
  }

  /** The place of the top-level block that is or holds `id`. */
  topOf(id: string): number | undefined {
    const block = this.blockOf(id);
    if (!block) return undefined;
    if (!this.places && this.placed++ < 16) return this.blocks.indexOf(block);
    this.places ??= new Map(this.blocks.map((top, at) => [top, at]));
    return this.places.get(block);
  }

  parentOf(id: string): string | undefined {
    const top = this.structureOf(id);
    return top && holdingsOf(top).parents.get(id);
  }

  atomOf(id: string): InlineAtom | undefined {
    if (this.structureOf(id)) return undefined;
    const top = this.atoms.find(id);
    return top && holdingsOf(top).atoms.find(atom => atom.id === id);
  }

  /** Whether asking it costs less than reading the document. */
  get isReady(): boolean {
    return this.structure.isReady;
  }

  /** Whether an id names two things. */
  get hasRepeats(): boolean {
    return this.structure.hasRepeats || this.atoms.hasRepeats;
  }
}

const ofDocument = new WeakMap<JinshuDocument, DocumentIndex>();

export function indexOf(doc: JinshuDocument): DocumentIndex {
  let index = ofDocument.get(doc);
  if (!index) ofDocument.set(doc, (index = new DocumentIndex(doc)));
  return index;
}

/** Notes that `next` is `doc` with some blocks changed, so its index starts from that one's. */
export function followIndex(doc: JinshuDocument, next: JinshuDocument): void {
  const index = ofDocument.get(doc);
  if (index && next !== doc && !ofDocument.has(next)) ofDocument.set(next, new DocumentIndex(next, index));
}

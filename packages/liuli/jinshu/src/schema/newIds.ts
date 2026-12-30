/** The ids of new blocks: what their writer gave them where it can be used, else another. */
import { isRecord } from './fields.ts';
import { newBlockId } from './helpers.ts';
import type { JinshuBlock, Problem } from './types.ts';
import { visitBlocks } from './visit.ts';

export const ID_RE = /^[a-z0-9_-]{1,32}$/;
/** Whether a block, item, row or atom can have it: `doc` is the document's name in a `Position`. */
export const isId = (id: unknown): id is string => typeof id === 'string' && id !== 'doc' && ID_RE.test(id);

/** An id that could not be used, and what the block has instead. */
export interface NewId {
  readonly from: string;
  readonly to: string;
  /** An earlier block of the same writing keeps it. */
  readonly isRepeat?: true;
}

/** The id a link inside the document names; undefined for any other link. */
function targetOf(item: unknown): string | undefined {
  const link = isRecord(item) && typeof item.link === 'string' ? item.link.trim() : '';
  return link.startsWith('#') ? link.slice(1) : undefined;
}

function moveIn(list: readonly unknown[], renamed: ReadonlyMap<string, string>): void {
  for (const item of list) {
    const target = targetOf(item);
    const to = target === undefined ? undefined : renamed.get(target);
    if (to !== undefined) (item as Record<string, unknown>).link = `#${to}`;
  }
}

/** Points the `#id` links in `blocks` at the ids that took the place of theirs, in place. */
export function moveLinks(blocks: readonly JinshuBlock[], renamed: ReadonlyMap<string, string>): void {
  visitBlocks(blocks, { inlines: list => moveIn(list, renamed) });
}

/** Whether a link names an id no block can have: it goes nowhere, unless a new block was written with that id. */
export const isLinkHeld = (href: string): boolean => /^\s*#/.test(href) && !ID_RE.test(href.trim().slice(1));

/** Takes the links that go nowhere out of `list`, in place. */
function dropIn(list: readonly unknown[], isWritten?: ReadonlySet<unknown>): Problem[] {
  const problems: Problem[] = [];
  for (const item of list) {
    if (!isRecord(item) || typeof item.link !== 'string' || !isLinkHeld(item.link) || isWritten?.has(targetOf(item))) continue;
    problems.push({ code: 'INVALID', severity: 'warning', message: `in-page link "${item.link}" has invalid target id; link removed, text kept.` });
    delete item.link;
  }
  return problems;
}

/** `list` as {@link withoutHeldLinks} has blocks. */
export function inlinesWithoutHeldLinks<T>(list: readonly T[]): { readonly list: readonly T[]; readonly problems: readonly Problem[] } {
  const out = JSON.parse(JSON.stringify(list)) as T[];
  return { list: out, problems: dropIn(out) };
}

/** `blocks` without the links that go nowhere, `isWritten` having the ids some do go to; their words stay. */
export function withoutHeldLinks(blocks: readonly JinshuBlock[], isWritten?: ReadonlySet<unknown>): { readonly blocks: readonly JinshuBlock[]; readonly problems: readonly Problem[] } {
  const out = copyOf(blocks);
  const problems: Problem[] = [];
  visitBlocks(out, { inlines: list => void problems.push(...dropIn(list, isWritten)) });
  return { blocks: out, problems };
}

const copyOf = (blocks: readonly JinshuBlock[]) => JSON.parse(JSON.stringify(blocks)) as JinshuBlock[];

/** `blocks` with their links on the new ids; those a repeat got are not what a link means. */
export function withMovedLinks(blocks: readonly JinshuBlock[], renamed: readonly NewId[]): readonly JinshuBlock[] {
  const moved = new Map<string, string>();
  for (const { from, to, isRepeat } of renamed) if (!isRepeat && !moved.has(from)) moved.set(from, to);
  if (moved.size === 0) return blocks;
  const out = copyOf(blocks);
  moveLinks(out, moved);
  return out;
}

/** `blocks` where every block, item, column and row has an id that is well formed, its own and not taken. */
export function withOwnIds(blocks: readonly JinshuBlock[], isTaken: (id: string) => boolean, mint: (from: string) => string = newBlockId): { readonly blocks: readonly JinshuBlock[]; readonly renamed: readonly NewId[] } {
  let seen = new Set<string>();
  const canKeep = (id: unknown): id is string => isId(id) && !seen.has(id) && !isTaken(id);
  let isOwn = true;
  const look = (named: Record<string, unknown>) => {
    isOwn &&= canKeep(named.id);
    seen.add(named.id as string);
  };
  visitBlocks(blocks, { block: look, nested: look });
  if (isOwn) return { blocks, renamed: [] };
  const out = copyOf(blocks);
  const renamed: NewId[] = [];
  const written = new Set<string>();
  seen = new Set();
  const give = (named: Record<string, unknown>) => {
    if (!canKeep(named.id)) {
      const from = String(named.id);
      let to = mint(from);
      while (!canKeep(to)) to = newBlockId(from);
      named.id = to;
      renamed.push({ from, to, ...(written.has(from) ? { isRepeat: true as const } : {}) });
      written.add(from);
    } else written.add(named.id);
    seen.add(named.id as string);
  };
  visitBlocks(out, { block: give, nested: give });
  return { blocks: withMovedLinks(out, renamed), renamed };
}

const ID_RULE = 'an id is 1 to 32 of a-z, 0-9, _ and -, and names one thing in the document';
const quoted = (id: string) => `"${id.length > 40 ? `${id.slice(0, 40)}…` : id}"`;

/** Tells the writer which of its ids are others now. */
export function renamedProblem(renamed: readonly NewId[]): Problem[] {
  if (renamed.length === 0) return [];
  const told = renamed.slice(0, 20).map(({ from, to }) => `${quoted(from)} is now "${to}"`).join(', ');
  const rest = renamed.length > 20 ? `, and ${renamed.length - 20} more, which a read shows` : '';
  return [{ code: 'INVALID', severity: 'warning', message: `Some new blocks have other ids than were written, as ${ID_RULE}: ${told}${rest}. Leave \`id\` out of new blocks.` }];
}

/** An op of the batch that names a new block by an id the block could not have. */
export function renamedTarget(id: string, opIndex: number): Problem {
  return { code: 'AMBIGUOUS_MATCH', severity: 'error', opIndex, id, message: `This op names ${quoted(id)}, which the batch also gave to a new block that cannot have it: ${ID_RULE}. Nothing was changed; give the new block an id of its own.` };
}

/**
 * The new blocks of a batch and what they are called. A link may name a block that a later op writes, so a batch
 * with such a link is read twice, the second time with what the first found.
 */
export class NewNames {
  readonly renamed: NewId[] = [];
  readonly isTaken: (id: string) => boolean;
  private readonly before: NewNames | undefined;
  /** What the ids an op wrote became, by op; and by the first op that wrote each. */
  private readonly byOp = new Map<number, Map<string, string>>();
  private readonly all = new Map<string, string>();
  private readonly links: { readonly opIndex: number; readonly target: string }[] = [];

  constructor(isTaken: (id: string) => boolean, before?: NewNames) {
    this.isTaken = isTaken;
    this.before = before;
  }

  /** Whether an op links to what another op wrote under an id it could not have. */
  get isLinkedAcross(): boolean {
    return this.links.some(({ opIndex, target }) => !this.byOp.get(opIndex)?.has(target) && (this.all.get(target) ?? target) !== target);
  }

  /** Another id for what was written as `from`: the same in both readings. */
  mint(from: string, nth = 0): string {
    return this.before?.renamed[this.renamed.length + nth]?.to ?? newBlockId(from);
  }

  wrote(opIndex: number, from: string, to: string): void {
    const own = this.byOp.get(opIndex) ?? new Map<string, string>();
    this.byOp.set(opIndex, own);
    if (!own.has(from)) own.set(from, to);
    if (!this.all.has(from)) this.all.set(from, to);
  }

  /** `blocks` that op `opIndex` writes, under ids they can have and with their links on them. `given` are ids the op itself changed. */
  blocks(opIndex: number, blocks: readonly JinshuBlock[], isTaken: (id: string) => boolean, given: readonly NewId[]): readonly JinshuBlock[] {
    let nth = 0;
    const own = withOwnIds(withMovedLinks(blocks, given), isTaken, from => this.mint(from, nth++));
    this.renamed.push(...own.renamed);
    for (const { from, to, isRepeat } of [...given, ...own.renamed]) if (!isRepeat) this.wrote(opIndex, from, to);
    const keep = ({ id }: Record<string, unknown>) => this.wrote(opIndex, String(id), String(id));
    visitBlocks(own.blocks, { block: keep, nested: keep });
    let hasMoves = false;
    visitBlocks(own.blocks, { inlines: list => void (hasMoves = this.note(opIndex, list) || hasMoves) });
    if (!hasMoves) return own.blocks;
    const out = copyOf(own.blocks);
    visitBlocks(out, { inlines: list => moveIn(list, this.movesOf(opIndex)) });
    return out;
  }

  /** `list`, which op `opIndex` writes, with its links on the blocks of the other ops. */
  inlines<T>(opIndex: number, list: readonly T[]): readonly T[] {
    if (!this.note(opIndex, list)) return list;
    const out = JSON.parse(JSON.stringify(list)) as T[];
    moveIn(out, this.movesOf(opIndex));
    return out;
  }

  /** `op` with the links in what it writes besides whole blocks and markup on the blocks of the other ops. */
  op<T extends object>(opIndex: number, op: T): T {
    const { insert, cells, attributes, add } = op as { readonly [key in 'insert' | 'cells' | 'attributes' | 'add']?: unknown };
    const moved: Record<string, unknown> = {};
    if (Array.isArray(insert)) moved.insert = this.inlines(opIndex, insert);
    if (isRecord(add)) [moved.add] = this.inlines(opIndex, [add]);
    if (Array.isArray(cells)) moved.cells = cells.map(cell => (isRecord(cell) && Array.isArray(cell.runs) ? { ...cell, runs: this.inlines(opIndex, cell.runs) } : cell));
    if (isRecord(attributes)) moved.attributes = Object.fromEntries(Object.entries(attributes).map(([key, value]) => [key, Array.isArray(value) ? this.inlines(opIndex, value) : value]));
    return { ...op, ...moved };
  }

  private note(opIndex: number, list: readonly unknown[]): boolean {
    let hasMoves = false;
    for (const item of list) {
      const target = targetOf(item);
      if (target === undefined) continue;
      this.links.push({ opIndex, target });
      hasMoves ||= this.movesOf(opIndex).has(target);
    }
    return hasMoves;
  }

  private movesOf(opIndex: number): ReadonlyMap<string, string> {
    const own = this.byOp.get(opIndex);
    return new Map([...(this.before?.all ?? [])].filter(([from, to]) => from !== to && !own?.has(from)));
  }
}

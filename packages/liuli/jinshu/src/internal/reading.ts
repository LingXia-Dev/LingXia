import type { JinshuBlock, JinshuDocument } from '../schema/types';

/** One top-level block on screen: `ratio` its share shown, `top` its start from the viewport's, in points. */
export interface SeenBlock {
  readonly id: string;
  readonly ratio: number;
  readonly top: number;
}

interface OpenDwell {
  since: number;
  /** The shown-time tick it opened on, when the caller counts them. */
  tick: number | undefined;
  seen: number;
  idle: number;
}

/** What a reader remembers between two visibility reports. */
export interface ReadingState {
  at: number | null;
  /** Blocks being read: at least half shown, or filling half the screen. */
  readonly open: Map<string, OpenDwell>;
  /** Blocks with any part on screen. */
  readonly onScreen: Set<string>;
  position: string;
}

export const newReadingState = (): ReadingState => ({ at: null, open: new Map(), onScreen: new Set(), position: '' });

export type ReadingFact =
  | { readonly kind: 'dwell'; readonly blockId: string; readonly dwellMs: number; readonly seenRatio: number; readonly idleMs: number }
  | { readonly kind: 'position'; readonly blockId: string; readonly offset: number };

// A block still on screen reports what it gathered once this much has; a block leaving always does.
const DWELL_FLUSH_MS = 1000;

/** How often the reader counts the page's shown time; dwell is capped by the ticks it spans. */
export const SHOWN_TICK_MS = 1000;

export interface ReadingClock {
  /** The scroll's height in points: a block taller than the screen counts while it fills half of it. */
  readonly viewportHeight?: number;
  /**
   * Ticks of the page's shown time so far, every `SHOWN_TICK_MS`. Event times are wall time and run on
   * while the page is hidden; the ticks do not, so they cap a dwell that spans a hidden stretch.
   */
  readonly shownTicks?: number;
}

/**
 * Which blocks are being read: at least half of the block shown, or the block filling at least half the
 * screen. A block's shown extent is known up to the next block's top; the last one's from the viewport.
 */
function readBlocks(shown: readonly SeenBlock[], viewportHeight: number | undefined): Map<string, SeenBlock> {
  const visible = shown.filter(s => s.ratio > 0);
  const read = new Map<string, SeenBlock>();
  visible.forEach((s, i) => {
    const next = visible[i + 1];
    const start = Math.max(0, s.top);
    const extent = next ? next.top - start : viewportHeight !== undefined ? viewportHeight - start : undefined;
    const fills = extent !== undefined && viewportHeight !== undefined ? extent >= viewportHeight / 2 : visible.length === 1;
    if (s.ratio >= 0.5 || fills) read.set(s.id, s);
  });
  return read;
}

/**
 * Folds one visibility report into `state`: dwell for blocks that stopped being read or gathered a
 * second, the reading position when it moved, which blocks left the screen and the heading being read.
 * The View sees only scrolling, so `idleMs` is the longest stretch without a report.
 */
export function readVisibility(
  state: ReadingState,
  doc: JinshuDocument,
  at: number,
  shown: readonly SeenBlock[],
  clock: ReadingClock = {},
): { readonly facts: ReadingFact[]; readonly left: string[]; readonly headingId: string | null | undefined } {
  const gap = state.at === null ? 0 : Math.max(0, at - state.at);
  state.at = at;
  const onScreen = new Map(shown.filter(s => s.ratio > 0).map(s => [s.id, s]));
  const reading = readBlocks(shown, clock.viewportHeight);
  const ticks = clock.shownTicks;
  const facts: ReadingFact[] = [];

  for (const [id, open] of state.open) {
    let dwell = at - open.since;
    // The ticks bound the shown time from above: one more may be under way.
    if (ticks !== undefined && open.tick !== undefined) dwell = Math.min(dwell, (ticks - open.tick + 1) * SHOWN_TICK_MS);
    const idle = Math.max(open.idle, gap);
    const still = reading.get(id);
    if (still) open.seen = Math.max(open.seen, still.ratio);
    if (!still || dwell >= DWELL_FLUSH_MS) {
      if (dwell > 0) facts.push({ kind: 'dwell', blockId: id, dwellMs: Math.round(dwell), seenRatio: round2(open.seen), idleMs: Math.round(Math.min(idle, dwell)) });
      if (still) state.open.set(id, { since: at, tick: ticks, seen: still.ratio, idle: 0 });
      else state.open.delete(id);
    } else {
      open.idle = idle;
    }
  }
  for (const [id, s] of reading) if (!state.open.has(id)) state.open.set(id, { since: at, tick: ticks, seen: s.ratio, idle: 0 });

  const left = [...state.onScreen].filter(id => !onScreen.has(id));
  state.onScreen.clear();
  for (const id of onScreen.keys()) state.onScreen.add(id);

  // The block being read: the last one at or past the top, else the first on screen.
  const ordered = [...onScreen.values()];
  let current: SeenBlock | undefined;
  for (const s of ordered) if (s.top <= 0) current = s;
  current ??= ordered[0];
  let headingId: string | null | undefined;
  if (current) {
    const offset = Math.max(0, Math.round(-current.top));
    const key = `${current.id}\u0000${offset}`;
    if (key !== state.position) {
      state.position = key;
      facts.push({ kind: 'position', blockId: current.id, offset });
    }
    headingId = headingAtOrBefore(doc.blocks, current.id);
  }
  return { facts, left, headingId };
}

function headingAtOrBefore(blocks: readonly JinshuBlock[], id: string): string | null {
  let heading: string | null = null;
  for (const block of blocks) {
    if (block.type === 'heading') heading = block.id;
    if (block.id === id) return heading;
  }
  return null;
}

const round2 = (n: number) => Math.round(Math.min(1, Math.max(0, n)) * 100) / 100;

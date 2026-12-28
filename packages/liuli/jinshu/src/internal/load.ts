/**
 * The last resort of a dense page. How high a row stands is a guess until it is built, so a list can ask for more than was
 * planned: what each list holds is counted, and a row that no longer fits is left empty until the page made room.
 */
import { useLocal, useRef, type Local } from '@lingxia/view';
import type { Screen } from './cost';
import type { Plan } from './plan';

/** What the heights are taken times on the screen named; with each `turn` every list asks for its rows anew. */
interface Strain {
  readonly on: string;
  readonly scale: number;
  readonly turn: number;
}
export interface Load {
  readonly strain: Local<Strain | null>;
  readonly count: Count;
}
type Span = readonly [from: number, to: number];
interface Count {
  on: string;
  /** The most nodes; none for a page that fits however low its rows are. */
  limit: number;
  /** Those the page holds, but for lists in rows that are gone since it was rendered. */
  used: number;
  /** Those of rows that found no room. */
  missed: number;
  /** By list, the nodes of the rows it asked for since its span moved, which makes it ask for all it holds. */
  readonly lists: Map<object, { readonly span: Span | null; readonly rows: Map<number, number> }>;
  /** A row found no room. */
  isShort: boolean;
  /** The page has counted anew since it last scrolled. */
  isAgain: boolean;
}

/** The nodes of an empty row. */
export const EMPTY = 3;
/** Lower than this no guess is: what is left then stays empty. */
const LEAST_SCALE = 0.2;

/** The lists of one page are given the same one. */
export function useLoad(): Load {
  const strain = useLocal<Strain | null>(null);
  const held = useRef<Load | null>(null);
  held.current ??= { strain, count: { on: '', limit: Infinity, used: 0, missed: 0, lists: new Map(), isShort: false, isAgain: false } };
  return held.current;
}

/** What the heights are to be taken times on `screen`. */
export const scaleOf = ({ strain }: Load, screen: Screen): number => (strain.value?.on === screen.key ? strain.value.scale : 1);

/** For each render of the page: what it has planned, and the nodes built beside its lists. */
export function startLoad({ count }: Load, screen: Screen, { isAtRisk, most }: Plan, base = 0): void {
  Object.assign(count, { on: screen.key, limit: isAtRisk ? most + 50 : Infinity, used: base, missed: 0, isShort: false });
  count.lists.clear();
}
export const isCounting = (load: Load | undefined): load is Load => load !== undefined && load.count.limit !== Infinity;

/** A row a list is about to build. */
interface Asked {
  readonly list: object;
  /** The rows it builds; the others are empty, but for those kept. */
  readonly span: Span | null;
  readonly index: number;
  readonly nodes: number;
  /** Built whether there is room or not. */
  readonly isKept: boolean;
}

/** Whether a row still fits. */
export function take({ count }: Load, { list, span, index, nodes, isKept }: Asked): boolean {
  let own = count.lists.get(list);
  if (!own || own.span !== span) {
    for (const held of own?.rows.values() ?? []) count.used -= held;
    count.lists.set(list, (own = { span, rows: new Map() }));
  }
  const others = count.used - (own.rows.get(index) ?? 0);
  const fits = isKept || others + nodes <= count.limit;
  const taken = fits ? nodes : EMPTY;
  own.rows.set(index, taken);
  count.used = others + taken;
  if (!fits) {
    count.missed += nodes;
    count.isShort = true;
  }
  return fits;
}

/** A list shows other rows than before. */
export const scrolled = ({ count }: Load): void => { count.isAgain = false; };

/** From the laid-out box of a row that did not fit: the page counts anew what it holds, and if one still finds no room, takes heights for less. */
export function relieve({ strain, count }: Load): void {
  const { on, limit, used, missed, isShort, isAgain } = count;
  if (!isShort) return;
  Object.assign(count, { isShort: false, isAgain: true });
  const last = strain.value?.on === on ? strain.value : { scale: 1, turn: 0 };
  const scale = isAgain ? Math.max(LEAST_SCALE, last.scale * Math.min(0.9, limit / (used + missed))) : last.scale;
  // At the least there is nothing more to gain.
  if (isAgain && scale === last.scale) return;
  strain.set({ on, scale, turn: last.turn + 1 });
}

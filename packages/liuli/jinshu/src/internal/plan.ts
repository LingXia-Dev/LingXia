/**
 * Which parts of a page are drawn in their small form. It follows from the document and the size of the screen alone,
 * never from what is on screen: wherever two screens hold more nodes than a page may draw, the parts that take most
 * beyond their share are small, so any place in it can be shown, at any depth, and scrolling changes no part.
 */
import { LONG, MANY, MOST_DEEP, ROOM, shape, type Screen, type Shape, type Size } from './cost';

/** The parts of one row that are small, by id, and those a press has opened. */
export interface SmallParts {
  readonly has: (id: string) => boolean;
  readonly opened?: ReadonlySet<string>;
}
/** Every part small, for a row kept off the screen. */
export const ALL_SMALL: SmallParts = { has: () => true };

/** The heights and nodes of rows one below the other, as far as known before they are built. */
export interface RowSizes {
  readonly heightOf: (index: number) => number;
  /** Those built with the row: of a list in it the first row alone, since the others come by what shows of it. */
  readonly nodesOf: (index: number) => number;
  /** All of them. */
  readonly allOf: (index: number) => number;
  /** Those built with the row but in no list in it. */
  readonly bareOf: (index: number) => number;
  /** The same with all in it small. */
  readonly leastOf: (index: number) => number;
  /** The most nodes a list of them builds. */
  readonly room: number;
  /** The most that all lists of the page build together. */
  readonly most: number;
  /** What a list asks for at once can be more than that. */
  readonly isCrowded: boolean;
}

export interface Plan extends RowSizes {
  /** The nodes of all of it, with what a press shows. */
  readonly nodes: number;
  /** Were the blocks a third as high as they are thought to be, a page could be asked for more than it draws: only rows near the screen are built. */
  readonly isAtRisk: boolean;
  /** One page holds all of it: every block is built, in no list of its own unless it has many rows. */
  readonly isWhole: boolean;
  /** The nodes that are in no list inside a row. */
  readonly alwaysBuilt: number;
  /** The small parts of row `index`; the same set for as long as they are the same. */
  readonly smallIn: (index: number) => SmallParts | undefined;
}

/** A part laid down the page: `from` and `to` are those of all that is built with it. */
interface Piece {
  readonly row: number;
  readonly shape: Shape;
  /** Built with the row itself, in no list in it. */
  isTop?: boolean;
  from: number;
  to: number;
}

/** A small form that saves no more than this is not worth it. */
const LEAST_SAVED = 6;
/** The rows a list may ask for at once, at the least: it takes those not measured yet for as high as the first. */
const ASKED = 60;

const canBeSmall = ({ id, whole, small }: Shape, held: SmallParts | undefined): boolean => id !== undefined && whole.nodes - small.nodes > LEAST_SAVED && !held?.has(id);

/** Lays `shape` down from `y`, its small parts as high as they then are; gives its height. */
function lay(shape: Shape, row: number, y: number, small: SmallParts | undefined, { opened, isWhole }: Laying, out: Piece[]): number {
  const at = shape.id !== undefined && small?.has(shape.id) ? shape.small : shape.whole;
  if (at.nodes > 0) out.push({ row, shape, from: NaN, to: NaN });
  let [px, tallest] = [at.px, 0];
  for (const inner of shape.rows ?? []) {
    const first = out.length;
    const height = lay(inner, row, y + px, small, { opened, isWhole }, out);
    if (shape.isList && (!isWhole || shape.rows!.length >= MANY)) hold(out, first, y + px, y + px + height);
    if (shape.isBeside) tallest = Math.max(tallest, height);
    else px += height;
  }
  if (isOpened(shape, opened)) px += lay(shape.pressed!, row, y + px + tallest, small, { opened, isWhole }, out);
  return px + tallest;
}
interface Laying {
  readonly opened: ReadonlySet<string> | undefined;
  readonly isWhole: boolean;
}
const isOpened = ({ id, pressed }: Shape, opened: ReadonlySet<string> | undefined) => pressed !== undefined && id !== undefined && opened?.has(id) === true;
/** What is not in rows of its own is built together. */
function hold(out: Piece[], first: number, from: number, to: number, isTop?: boolean): void {
  for (let i = first; i < out.length; i++) if (Number.isNaN(out[i].from)) Object.assign(out[i], { from, to, isTop });
}

export interface PlanOptions {
  readonly room?: number;
  /** The nodes around each row's block, once the rows are in a list. */
  readonly frame?: number;
  /** For three screens, which a list is given that is not told what shows of it. */
  readonly most?: number;
  /** The rows scroll by themselves, so their list knows which of them show. */
  readonly isTold?: boolean;
  /** Every row is built, wherever the screen is. */
  readonly isAllBuilt?: boolean;
  /** Parts that stay whole, as one being edited, while the others make room. */
  readonly held?: SmallParts;
  /** What the guessed heights are taken times, once they proved too high. */
  readonly scale?: number;
  /** What presses have opened. */
  readonly opened?: ReadonlySet<string>;
  /** The plan before, whose sets of parts are kept where they are the same. */
  readonly last?: Plan | null;
}

const setsOf = new WeakMap<Plan, ReadonlyMap<string, SmallParts>>();

/** `rows` one below the other, on a page that has `room` for them. */
export function planRows(rows: readonly Shape[], screen: Screen, { room = ROOM, frame = 0, most = 1.06 * room, isTold = false, isAllBuilt = false, held, scale = 1, opened, last }: PlanOptions = {}): Plan {
  const total = rows.reduce((sum, { all, hidden }) => sum + all.nodes + hidden, 0);
  const isWhole = total <= ROOM;
  const small = new Map<number, Set<string>>();
  rows.forEach((row, index) => { if (row.deep > MOST_DEEP) small.set(index, new Set(tooDeep(row, 0))); });
  const around = isWhole ? 0 : frame;
  const aroundShape = shape({ nodes: around, px: 0 });
  const sizeAt = (index: number): Taken => {
    const [row, own] = [rows[index], small.get(index)];
    const size = own || (row.hidden > 0 && opened?.size) ? sizeWith(row, own, opened) : wholeSizeOf(row);
    return around === 0 ? size : { nodes: size.nodes + around, own: size.own + around, bare: size.bare + around, px: size.px };
  };
  const sizes = rows.map((_, index) => sizeAt(index));
  const heights = sizes.map(({ px }) => px);
  const nodes = sizes.map(size => size.nodes);
  const own = sizes.map(size => size.own);
  const bare = sizes.map(size => size.bare);
  const low = scale * screen.textScale;
  const height = screen.height / low;
  // A list inside another scroll is given up to three screens of rows, and cannot tell which of them show.
  const limits: readonly Limit[] = [{ span: 2 * height, room }, { span: 3 * height, room: most, less: isTold ? height / 2 : 0 }];
  const piecesOf = (from: number, to: number) => {
    const pieces: Piece[] = [];
    let y = 0;
    for (let row = from; row < to; row++) {
      const first = pieces.length;
      if (around > 0) pieces.push({ row, shape: aroundShape, from: NaN, to: NaN });
      const height = lay(rows[row], row, y, small.get(row), { opened, isWhole }, pieces);
      if (isAllBuilt) hold(pieces, first, -Infinity, Infinity);
      else hold(pieces, first, y, y + height, true);
      y += height;
    }
    return pieces;
  };
  // Small parts are lower, so more comes on the same screens: again until all fits.
  for (let isMore = total > room; isMore;) {
    isMore = false;
    for (const [from, to] of isAllBuilt ? [[0, rows.length] as const] : crowded(heights, nodes, limits)) {
      if (!thin(piecesOf(from, to), small, limits, held)) continue;
      isMore = true;
      for (let row = from; row < to; row++) if (small.has(row)) ({ nodes: nodes[row], own: own[row], bare: bare[row], px: heights[row] } = sizeAt(row));
    }
  }
  const before = last ? setsOf.get(last) : undefined;
  const sets = new Map<string, SmallParts>();
  const kept = new Map<number, SmallParts>();
  rows.forEach((row, index) => {
    const ids = small.get(index);
    const own = opened && opened.size > 0 && row.hidden > 0 ? openedIn(row, opened) : [];
    if (!ids && own.length === 0) return;
    const key = `${[...(ids ?? [])].sort().join('\n')}\n\n${own.join('\n')}`;
    const set = sets.get(key) ?? before?.get(key) ?? { has: (id: string) => ids?.has(id) === true, opened: own.length > 0 ? new Set(own) : undefined };
    sets.set(key, set);
    kept.set(index, set);
  });
  const plan: Plan = {
    nodes: total,
    room,
    most,
    isAtRisk: total > room && mostAsked(heights, nodes, 9 * height, ASKED) + nodes.reduce((a, b) => Math.max(a, b), 0) > room,
    isWhole,
    alwaysBuilt: bare.reduce((sum, each) => sum + each, 0),
    smallIn: index => kept.get(index),
    heightOf: index => heights[index] * low,
    nodesOf: index => own[index],
    allOf: index => nodes[index],
    bareOf: index => bare[index],
    leastOf: index => sizeWith(rows[index], ALL_SMALL, undefined).bare + around,
    isCrowded: total > room && mostAsked(heights, own, 3 * height, ASKED) > room,
  };
  setsOf.set(plan, sets);
  return plan;
}

/** The sizes of the rows from `first` on, for a list that holds only those. */
export const rowsFrom = (sizes: RowSizes, first: number): RowSizes => ({
  ...sizes,
  heightOf: index => sizes.heightOf(index + first),
  nodesOf: index => sizes.nodesOf(index + first),
  allOf: index => sizes.allOf(index + first),
  bareOf: index => sizes.bareOf(index + first),
  leastOf: index => sizes.leastOf(index + first),
});

/** The formulas that lie too deep in `shape`, itself in `around` blocks. */
function tooDeep(shape: Shape, around: number): readonly string[] {
  const inner = [...(shape.rows ?? []), ...(shape.pressed ? [shape.pressed] : [])];
  if (inner.length === 0) return shape.deep + around > MOST_DEEP && shape.id !== undefined ? [shape.id] : [];
  return inner.flatMap(row => (row.deep > 0 ? tooDeep(row, around + (shape.isAround ? 1 : 0)) : []));
}

/** The parts of `shape` that a press has opened. */
function openedIn(shape: Shape, opened: ReadonlySet<string>): readonly string[] {
  const own = isOpened(shape, opened);
  return [...(own ? [shape.id!] : []), ...[...(shape.rows ?? []), ...(own ? [shape.pressed!] : [])].flatMap(row => (row.hidden > 0 ? openedIn(row, opened) : []))];
}

interface Taken extends Size {
  /** Its nodes, with only the first row of each list in it. */
  readonly own: number;
  /** With none of them. */
  readonly bare: number;
}
/** What `shape` takes with these of its parts small, and these opened. */
function sizeWith(shape: Shape, small: SmallParts | undefined, opened: ReadonlySet<string> | undefined): Taken {
  if (!small && !shape.rows && !shape.pressed) return { ...shape.whole, own: shape.whole.nodes, bare: shape.whole.nodes };
  let { nodes, px } = shape.id !== undefined && small?.has(shape.id) ? shape.small : shape.whole;
  let [own, bare, tallest, isFirst] = [nodes, nodes, 0, true];
  for (const row of [...(shape.rows ?? []), ...(isOpened(shape, opened) ? [shape.pressed!] : [])]) {
    const inner = sizeWith(row, small, opened);
    nodes += inner.nodes;
    if (!shape.isList || row === shape.pressed) bare += inner.bare;
    if (!shape.isList || isFirst) own += inner.own;
    isFirst = false;
    if (shape.isBeside) tallest = Math.max(tallest, inner.px);
    else px += inner.px;
  }
  return { nodes, own, bare, px: px + tallest };
}

const wholeSizes = new WeakMap<Shape, Taken>();
/** The size of a row with nothing in it small or opened, worked out once. */
function wholeSizeOf(row: Shape): Taken {
  let size = wholeSizes.get(row);
  if (!size) wholeSizes.set(row, (size = sizeWith(row, undefined, undefined)));
  return size;
}

/** How far below a part of height `px` another one may begin and still be built with it: a list keeps high rows longer. */
const reachOf = (px: number, span: number) => (px > span / 4 ? 1.25 : 1) * span;

/** The most nodes in any stretch of a page; `less` of it at either end for what is in no list in a row. */
interface Limit {
  readonly span: number;
  readonly room: number;
  readonly less?: number;
}

/** The runs of rows in which some stretch holds more than its limit, counting each row in it as a whole. */
function crowded(heights: readonly number[], nodes: readonly number[], limits: readonly Limit[]): readonly (readonly [from: number, to: number])[] {
  const all = limits.flatMap(limit => runsPast(heights, nodes, limit)).sort((a, b) => a[0] - b[0]);
  const runs: [number, number][] = [];
  for (const [from, to] of all) {
    const last = runs[runs.length - 1];
    if (last && last[1] >= from) last[1] = Math.max(last[1], to);
    else runs.push([from, to]);
  }
  return runs;
}
function runsPast(heights: readonly number[], nodes: readonly number[], { span, room }: Limit): readonly [from: number, to: number][] {
  const runs: [number, number][] = [];
  let [from, y, sum] = [0, 0, 0];
  for (let row = 0; row < heights.length; row++) {
    // `y` is how far below the end of row `from` this one begins.
    sum += nodes[row];
    while (from < row && y - heights[from] >= reachOf(heights[from], span)) {
      y -= heights[from];
      sum -= nodes[from++];
    }
    y += heights[row];
    if (sum <= room) continue;
    const run = runs[runs.length - 1];
    if (run && run[1] >= from) run[1] = row + 1;
    else runs.push([from, row + 1]);
  }
  return runs;
}

const isSmall = ({ row, shape: { id } }: Piece, small: ReadonlyMap<number, SmallParts>) => id !== undefined && small.get(row)?.has(id) === true;
const taken = (piece: Piece, small: ReadonlyMap<number, SmallParts>) => (isSmall(piece, small) ? piece.shape.small : piece.shape.whole).nodes;

/** Makes parts small until no stretch takes more than its limit; whether it made any. */
function thin(pieces: Piece[], small: Map<number, Set<string>>, limits: readonly Limit[], held: SmallParts | undefined): boolean {
  return limits.map(limit => thinFor(pieces, small, limit, held)).includes(true);
}
function thinFor(all: readonly Piece[], small: Map<number, Set<string>>, { span, room, less = 0 }: Limit, held: SmallParts | undefined): boolean {
  const share = room / span;
  const pieces = all.map(piece => {
    // `end`: what begins there is not built with it.
    const end = piece.to + reachOf(piece.to - piece.from, span) - (piece.isTop ? less : 0);
    return { ...piece, from: piece.from + (piece.isTop ? less : 0), end };
  }).sort((a, b) => a.from - b.from);
  let isMore = false;
  const near: typeof pieces = [];
  let sum = 0;
  for (const piece of pieces) {
    let left = 0;
    for (let i = 0; i < near.length; i++) {
      if (near[i].end > piece.from) near[left++] = near[i];
      else sum -= taken(near[i], small);
    }
    near.length = left;
    near.push(piece);
    sum += taken(piece, small);
    while (sum > room) {
      let [most, first] = [-Infinity, undefined as Piece | undefined];
      for (const each of near) {
        const { shape } = each;
        if (isSmall(each, small) || !canBeSmall(shape, held)) continue;
        // What it takes beyond the share of its height; of two alike, the lower.
        const over = shape.whole.nodes - shape.small.nodes - share * (shape.whole.px - shape.small.px);
        if (over >= most) [most, first] = [over, each];
      }
      if (!first) break;
      const ids = small.get(first.row) ?? new Set<string>();
      small.set(first.row, ids.add(first.shape.id!));
      isMore = true;
      sum = near.reduce((all, each) => all + taken(each, small), 0);
    }
  }
  return isMore;
}

/** The most nodes of rows that a list may ask for at once: `px` of them, or `count` where it takes them for lower than they are. */
function mostAsked(heights: readonly number[], nodes: readonly number[], px: number, count: number): number {
  let [from, y, sum, most] = [0, 0, 0, 0];
  for (let row = 0; row < heights.length; row++) {
    sum += nodes[row];
    y += heights[row];
    while (from < row && row - from >= count && y - heights[from] > px) {
      y -= heights[from];
      sum -= nodes[from++];
    }
    most = Math.max(most, sum);
  }
  return most;
}

const known = new WeakMap<readonly object[], { readonly screen: Screen; readonly small: SmallParts | undefined; readonly sizes: RowSizes }>();
/** The sizes of rows inside a block, whose parts the page has planned; worked out once for each array. */
export function sizesOf<T extends object>(rows: readonly T[], screen: Screen, shapeOf: (row: T, screen: Screen) => Shape, small?: SmallParts): RowSizes {
  let own = known.get(rows);
  if (own?.screen !== screen || own.small !== small) {
    const all = rows.map(row => sizeWith(shapeOf(row, screen), small, small?.opened));
    const heights = all.map(({ px }) => px * screen.textScale);
    const nodes = all.map(({ own }) => own);
    known.set(rows, (own = { screen, small, sizes: {
      heightOf: index => heights[index],
      nodesOf: index => nodes[index],
      allOf: index => all[index].nodes,
      bareOf: index => all[index].bare,
      leastOf: index => sizeWith(shapeOf(rows[index], screen), ALL_SMALL, undefined).bare,
      room: ROOM,
      most: ROOM,
      isCrowded: mostAsked(heights, nodes, 3 * screen.height, ASKED) > LONG,
    } }));
  }
  return own.sizes;
}

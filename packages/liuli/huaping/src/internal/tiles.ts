import type { Around } from '../draw/around.ts';
import { isTiny } from '../draw/paint.ts';
import type { Piece, ShapeCache } from '../draw/shape.ts';
import { paintedBox } from '../draw/svg.ts';
import { aroundOf } from '../draw/around.ts';
import { type Box, isLinear } from '../geometry/box.ts';
import type { DrawingElement } from '../schema/types.ts';
import { bytesOf } from './messages.ts';

export const TILE = 512;
/** Numbers one canvas may be asked to draw, under View's 262,144; a fuller tile is several canvases deep. */
const MOST_NUMBERS = 120_000;
/** Steps of painting one canvas may record, under View's 65,536: every command of a path is one. */
const MOST_STEPS = 50_000;
/** Bytes of words one canvas may hold, under View's 65,536. */
const MOST_WORDS = 60_000;
/** One line longer than this is cut: it runs far past any screen. */
const LONGEST_LINE = 10_000;

export interface Placed {
  readonly element: DrawingElement;
  readonly around: Around;
  /** The share of its opacity it is shown with; unset is all of it. */
  readonly dim?: number;
}

const FADED = 0.2;

export interface Tile {
  readonly key: string;
  readonly col: number;
  readonly row: number;
  /** The same array as long as nothing in it changed. */
  readonly placed: readonly Placed[];
}

export interface TileInput {
  readonly elements: readonly DrawingElement[];
  readonly hidden: ReadonlySet<string>;
  readonly faded: ReadonlySet<string>;
  readonly zoom: number;
  /** What shows, on the drawing. */
  readonly view: Box;
}

const isAlike = (a: readonly Placed[], b: readonly Placed[]) =>
  a.length === b.length && a.every((item, i) => item.element === b[i].element && item.dim === b[i].dim && item.around.frame === b[i].around.frame && item.around.label === b[i].around.label);

/** Which elements stand on which tile, telling apart the tiles a change left as they were. */
export class TileBook {
  private last: { readonly input: TileInput; readonly range: string; readonly tiles: readonly Tile[] } | null = null;

  tilesFor(input: TileInput): readonly Tile[] {
    const { elements, hidden, faded, zoom, view } = input;
    const side = TILE / zoom;
    const [left, top] = [Math.floor(view.x / side), Math.floor(view.y / side)];
    const [right, bottom] = [Math.floor((view.x + view.width) / side), Math.floor((view.y + view.height) / side)];
    const range = `${left},${top},${right},${bottom}`;
    const { last } = this;
    if (last && last.range === range && last.input.elements === elements && last.input.hidden === hidden && last.input.faded === faded && last.input.zoom === zoom) return last.tiles;

    const around = aroundOf(elements);
    const found = new Map<string, Placed[]>();
    const [least, most, highest, lowest] = [left * side, (right + 1) * side, top * side, (bottom + 1) * side];
    for (const element of elements) {
      if (element.isDeleted) continue;
      const box = paintedBox(element);
      // Most of a large drawing is not in sight.
      if (box.x >= most || box.y >= lowest || box.x + box.width < least || box.y + box.height < highest || hidden.has(element.id)) continue;
      const [from, to] = [Math.max(left, Math.floor(box.x / side)), Math.min(right, Math.floor((box.x + box.width) / side))];
      const [above, below] = [Math.max(top, Math.floor(box.y / side)), Math.min(bottom, Math.floor((box.y + box.height) / side))];
      const placed: Placed = { element, around: around(element), ...(faded.has(element.id) ? { dim: FADED } : {}) };
      for (let row = above; row <= below; row++)
        for (let col = from; col <= to; col++) {
          const key = `${col},${row}`;
          const on = found.get(key);
          if (on) on.push(placed);
          else found.set(key, [placed]);
        }
    }
    const before = new Map(last?.input.zoom === zoom ? last.tiles.map(tile => [tile.key, tile]) : []);
    const tiles = [...found].map(([key, placed]): Tile => {
      const old = before.get(key);
      if (old && isAlike(old.placed, placed)) return old;
      const [col, row] = key.split(',').map(Number);
      return { key, col, row, placed };
    });
    this.last = { input, range, tiles };
    return tiles;
  }
}

/** A text too long for one canvas as several, each with some of its lines and the others left empty. */
function inLines(item: Placed): { item: Placed; words: number }[] {
  const { element } = item;
  if (element.type !== 'text') return [{ item, words: 0 }];
  const words = bytesOf(element.text);
  if (words <= MOST_WORDS) return [{ item, words }];
  const lines = element.text.split('\n').map(line => line.slice(0, LONGEST_LINE));
  const runs: { from: number; to: number; words: number }[] = [];
  lines.forEach((line, i) => {
    const bytes = bytesOf(line);
    const last = runs[runs.length - 1];
    if (last && last.words + bytes <= MOST_WORDS) Object.assign(last, { to: i, words: last.words + bytes });
    else runs.push({ from: i, to: i, words: bytes });
  });
  return runs.map(({ from, to, words: size }) => ({ item: { ...item, element: { ...element, text: lines.map((line, i) => (i >= from && i <= to ? line : '')).join('\n') } }, words: size }));
}

interface PathSize {
  /** `M`, `L`, `C`. */
  readonly commands: number;
  readonly numbers: number;
}

const sizes = new WeakMap<readonly Piece[], PathSize>();

/** What an element's paths take on a canvas. */
function pathSizeOf(element: DrawingElement, cache: ShapeCache): PathSize {
  const pieces = cache.piecesOf(element);
  let size = sizes.get(pieces);
  if (!size) {
    let [commands, numbers] = [0, 0];
    for (const { path } of pieces) {
      commands += typeof path === 'string' ? (path.match(/[a-z]/gi)?.length ?? 0) : path.length;
      // Path data runs at three characters or more for each number it holds.
      numbers += typeof path === 'string' ? path.length / 3 : path.reduce((sum, { data }) => sum + data.length + 1, 0);
    }
    sizes.set(pieces, (size = { commands, numbers }));
  }
  return size;
}

/** The commands of an element painted from far away: its plain outline, or a bar for each line of words. */
function commandsFromAfar(element: DrawingElement): number {
  if (element.type === 'text') return Math.max(1, Math.round(element.height / (element.fontSize * element.lineHeight)));
  if (isLinear(element) || element.type === 'freedraw') return Math.min(18, element.points.length) + 6;
  // A slice of a circle is the only one with more corners than a rounded rectangle has steps.
  return element.type === 'ellipse' ? 68 : 14;
}

/** What goes around an element's own paths: its place, its color, its clips. */
const AROUND = 40;

/** A tile's elements in as many canvases as their size asks for, in drawing order. */
export function layersOf(placed: readonly Placed[], zoom: number, cache: ShapeCache): Placed[][] {
  const layers: Placed[][] = [];
  let room = 0;
  let wordRoom = 0;
  let stepRoom = 0;
  for (const { item, words } of placed.flatMap(each => (isTiny(each.element, zoom) ? [{ item: each, words: 0 }] : inLines(each)))) {
    const { element } = item;
    const isFar = isTiny(element, zoom);
    const numbers = element.type === 'text' ? 60 + element.text.split('\n').length * 10 : isFar ? 60 + commandsFromAfar(element) * 2 : 60 + (element.type === 'image' ? 0 : pathSizeOf(element, cache).numbers);
    const steps = AROUND + (isFar ? commandsFromAfar(element) : element.type === 'text' ? element.text.split('\n').length * 4 : element.type === 'image' ? 0 : pathSizeOf(element, cache).commands);
    if (!layers.length || numbers > room || words > wordRoom || steps > stepRoom) {
      layers.push([]);
      room = MOST_NUMBERS;
      wordRoom = MOST_WORDS;
      stepRoom = MOST_STEPS;
    }
    layers[layers.length - 1].push(item);
    room -= numbers;
    wordRoom -= words;
    stepRoom -= steps;
  }
  return layers;
}

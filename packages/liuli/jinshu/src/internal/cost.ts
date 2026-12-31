/**
 * What blocks take to draw, whole and in their small form, and how high they stand: a render takes 4,096 nodes. Heights
 * are low guesses: a row lower than thought brings more of them on the screen than was planned.
 */
import type { Env } from '@lingxia/view';
import type { CodeBlock, ImageSize, Inline, JinshuBlock, ListItem, MediaChapter, TableBlock, TableRow } from '../schema/types';
import { codeParts, MANY_PARTS, mostRuns } from './codeParts';
import { runPieces, TEXT_BYTES } from './longText';
import { mathWeight } from './mathParse';

/** The nodes that blocks may take on any two screens of a page: what the bars, panels and an open field take is left. */
export const ROOM = 3_400;
/** Those on any three screens of a page that only shows them. */
export const MOST_SHOWN = 3_850;
/** From this many rows on, only those near the screen are built. */
export const MANY = 60;
/** Rows of more nodes than this together are built only near the screen, on a page that cannot hold all its blocks. */
export const LONG = 600;
/** Columns a table draws at first when it is too large to draw them all. */
export const MANY_COLUMNS = 12;
/** Columns that come and go together as a wide table scrolls sideways. */
export const COLUMN_STEP = 4;
/** The height of a line of text, of one in a table and of one of code, and about the width of a letter, in px. */
const LINE_PX = 22;
const CELL_LINE_PX = 18;
const CODE_LINE_PX = 19.5;
const CHAR_PX = 7.5;
/** What is around the lines in a table's row. */
const ROW_FRAME_PX = 17;
/** About how wide the column is for text of the usual size; it is counted in characters, so it grows with them. */
const COLUMN_PX = 540;

/**
 * A screen as blocks are measured on it. Its width counts in steps, so that a window's edge can be dragged a long way on
 * what was measured; a step gives more nodes or lower blocks than there are, never less.
 */
export interface Screen {
  readonly key: string;
  readonly height: number;
  /** What text smaller than usual makes of the heights. */
  readonly textScale: number;
  /** Columns stand one below the other. */
  readonly isStacked: boolean;
  /** Letters to a line of text; a Chinese character is as wide as two. */
  readonly line: number;
  /** The heights of a line of text, of one of code and of a table's row of one line, in px; of smaller text `textScale` lowers them with all else. */
  readonly linePx: number;
  readonly codeLinePx: number;
  readonly rowPx: number;
  /** The width of a picture as wide as the text, in px. */
  readonly picture: number;
  /** The most columns built of a table side by side. */
  readonly across: number;
  /** The most of them that rows on two screens have room for. */
  readonly fitting: number;
  /** What was measured, also on other screens where it comes to the same. */
  readonly shapes: WeakMap<object, Shape>;
  /** Maximum node count for each custom block type that declares one. */
  readonly customNodes?: ReadonlyMap<string, number>;
}
const LINE_STEP = 8;
const screens = new Map<string, Screen>();
export function screenOf(env: Env, isFullWidth = false, customNodes?: ReadonlyMap<string, number>): Screen {
  const { width, height } = env.viewport;
  const isStacked = env.sizeClass === 'compact' || env.textScale >= 1.35;
  const steps = Math.ceil((isFullWidth ? width - 32 : Math.min(width - 32, COLUMN_PX * env.textScale)) / (CHAR_PX * env.textScale) / LINE_STEP);
  const large = Math.max(1, env.textScale);
  const rowPx = ROW_FRAME_PX + CELL_LINE_PX * large;
  const across = COLUMN_STEP * Math.ceil(width / 64 / COLUMN_STEP) + 3 * COLUMN_STEP;
  // Of columns that do not fit, how many does not matter.
  const fitting = Math.min(across, COLUMN_STEP * Math.floor(((ROOM * rowPx) / (2 * height) - 4) / 2 / COLUMN_STEP));
  const weights = `${isStacked} ${env.textScale} ${steps} ${across} ${fitting}${customNodes ? ` ${JSON.stringify([...customNodes].sort())}` : ''}`;
  const key = `${height} ${weights}`;
  const screen = screens.get(key) ?? {
    key, height, isStacked, across, fitting, customNodes,
    textScale: Math.min(1, env.textScale),
    line: Math.max(24, LINE_STEP * steps),
    linePx: LINE_PX * large,
    codeLinePx: CODE_LINE_PX * large,
    rowPx,
    picture: 0.92 * CHAR_PX * env.textScale * Math.max(24, LINE_STEP * (steps - 1)),
    shapes: [...screens.values()].find(each => each.key.endsWith(` ${weights}`))?.shapes ?? new WeakMap<object, Shape>(),
  };
  // The last used last; the first goes when there are many.
  screens.delete(key);
  screens.set(key, screen);
  if (screens.size > 16) screens.delete(screens.keys().next().value!);
  return screen;
}

/** The nodes and height, in px, of one form. */
export interface Size {
  readonly nodes: number;
  readonly px: number;
}

/** A part of a page: what it takes itself, and the parts in it. */
export interface Shape {
  /** Names it among the parts drawn in their small form; without one it has no other form. */
  readonly id?: string;
  readonly whole: Size;
  readonly small: Size;
  readonly rows?: readonly Shape[];
  /** The rows stand side by side. */
  readonly isBeside?: boolean;
  /** Only the rows near the screen are built. */
  readonly isList?: boolean;
  /** All it takes with what is in it, whole. */
  readonly all: Size;
  /** What a press shows below the rest, while the page has `id` as opened. */
  readonly pressed?: Shape;
  /** The nodes of all that presses show in it. */
  readonly hidden: number;
  /** A block that holds blocks. */
  readonly isAround?: boolean;
  /** How deep the deepest formula lies in it: a level for each block around it, and part of one for each of its own. */
  readonly deep: number;
}
/** Past this, a formula comes to more elements in one another than a page takes. */
export const MOST_DEEP = 11;
const LEVELS_TO_BLOCK = 2.5;

/** The shape of `whole`, which is `small` when there is no room, around `rows`. */
export function shape(whole: Size, { id, small = whole, rows, isBeside, isList, pressed, hidden = 0, isAround, deep = 0 }: Partial<Omit<Shape, 'whole' | 'all'>> = {}): Shape {
  if (!rows && !pressed) return { id, whole, small, rows, isBeside, isList, pressed, all: whole, hidden, isAround, deep };
  let { nodes, px } = whole;
  let tallest = 0;
  if (pressed) {
    hidden += pressed.all.nodes + pressed.hidden;
    deep = Math.max(deep, pressed.deep);
  }
  for (const { all, hidden: inside, deep: below } of rows ?? []) {
    deep = Math.max(deep, below);
    nodes += all.nodes;
    hidden += inside;
    if (isBeside) tallest = Math.max(tallest, all.px);
    else px += all.px;
  }
  return { id, whole, small, rows, isBeside, isList, pressed, all: { nodes, px: px + tallest }, hidden, isAround, deep: isAround && deep > 0 ? deep + 1 : deep };
}

type Part = JinshuBlock | ListItem | TableRow;

/** What a block, a list item or a table row takes on `screen`, with all it holds: measured once for each version of it. */
export function shapeOf(part: Part, screen: Screen): Shape {
  let own = screen.shapes.get(part);
  if (!own) screen.shapes.set(part, (own = measure(part, screen)));
  return own;
}

const wide = /[\u1100-\u115f\u2e80-\ua4cf\uac00-\ud7a3\uf900-\ufaff\ufe30-\ufe6f\uff00-\uff60\uffe0-\uffe6]/;
const narrow = new RegExp(wide.source.replace('[', '[^'), 'g');
/** How wide `text` runs, in letters: a Chinese, Japanese or Korean character is as wide as two. */
export const lettersOf = (text: string): number => (wide.test(text) ? text.length + text.replace(narrow, '').length : text.length);

/** The nodes in the `<text>` of `runs`, none for plain words; how many texts it is drawn as, and its lines. */
function read(runs: readonly Inline[], line: number): { readonly nodes: number; readonly pieces: number; readonly lines: number } {
  let nodes = 0;
  let lines = 1;
  let length = 0;
  let bytes = 0;
  // Every block of a document comes by here before the first is drawn, on devices without a compiler.
  for (let i = 0; i < runs.length; i++) {
    const run = runs[i];
    if ('text' in run) {
      length += lettersOf(run.text);
      bytes += 3 * run.text.length;
      nodes += run.link === undefined ? 1 : 2;
    } else if ('break' in run) {
      nodes++;
      lines += Math.floor(Math.max(0, length - 1) / line) + 1;
      length = 0;
    } else {
      nodes += 'inline' in run ? 3 : 1;
      length += 6;
      bytes += 3_000;
    }
  }
  if (nodes === 1 && Object.keys(runs[0]).length === 1) nodes = 0;
  const pieces = runs.length > 200 || bytes > TEXT_BYTES ? runPieces(runs).length : 1;
  return { nodes: pieces > 1 && nodes > 0 ? nodes + 2 * pieces : nodes, pieces, lines: lines + Math.floor(Math.max(0, length - 1) / line) };
}

/** Text in a frame of `nodes` and `px`, its lines `less` characters shorter than others; small, its marks and links are left out. */
function text(id: string, runs: readonly Inline[], { nodes, px }: Size, screen: Screen, inside: Partial<Pick<Shape, 'rows' | 'isList' | 'pressed' | 'isAround'>> = {}, less = 0): Shape {
  const { nodes: inner, pieces, lines } = read(runs, screen.line - less);
  const height = px + screen.linePx * lines;
  const whole = { nodes: nodes + inner, px: height };
  return shape(whole, { id, small: inner === 0 ? whole : { nodes: nodes + (pieces > 1 ? pieces : 0), px: height }, ...inside });
}

/** `blocks` one below the other, inside another block. */
const stacked = (blocks: readonly Part[], screen: Screen) => ({ rows: blocks.map(block => shapeOf(block, screen)), isList: isMany(blocks, screen) });

/** `blocks` that a press shows. */
const folded = (blocks: readonly Part[] | undefined, screen: Screen) => (blocks && blocks.length > 0 ? shape({ nodes: 2, px: 8 }, stacked(blocks, screen)) : undefined);

/** Whether only the rows near the screen are built: there are many, or they take many nodes on a page that cannot hold all its blocks. */
export function isMany(rows: readonly Part[], screen: Screen, isWhole = false): boolean {
  if (rows.length >= MANY) return true;
  return !isWhole && isLong(rows, row => shapeOf(row, screen));
}
/** Whether rows take many nodes together. */
export function isLong<T>(rows: readonly T[], of: (row: T) => Shape): boolean {
  let total = 0;
  if (rows.length > 1) for (const row of rows) if ((total += of(row).all.nodes) > LONG) return true;
  return false;
}

/** Whether only some of a table's columns are drawn. */
export function isWide({ rows }: TableBlock, columns: number, screen: Screen, isWhole = false): boolean {
  if (isWhole || columns <= MANY_COLUMNS) return false;
  let nodes = 0;
  return rows.some(row => {
    const { all, hidden } = shapeOf(row, screen);
    return (nodes += all.nodes + hidden) > LONG;
  });
}

/** The height of a table's row: its words over its whole width, at least one line. */
function rowHeight(row: TableRow, { line, linePx, rowPx }: Screen): number {
  const length = row.cells.reduce((sum, cell) => cell.runs.reduce((total, run) => total + ('text' in run ? lettersOf(run.text) : 6), sum), 0);
  return rowPx + (CELL_LINE_PX / LINE_PX) * linePx * Math.max(0, Math.floor(length / Math.max(1.15 * line, 20 * row.cells.length)) - 1);
}

/** A row of a table: of the cells side by side on a screen, those of the most nodes. */
function rowShape(row: TableRow, screen: Screen): Shape {
  const across = Math.min(row.cells.length, screen.across);
  const cells = row.cells.map(cell => 2 + read(cell.runs, screen.line).nodes);
  let now = 0;
  let most = 0;
  cells.forEach((nodes, i) => {
    now += nodes - (i >= across ? cells[i - across] : 0);
    most = Math.max(most, now);
  });
  // On a page that is whole they are all drawn.
  const hidden = cells.reduce((sum, nodes) => sum + nodes, 0) - most;
  const px = rowHeight(row, screen);
  return shape({ nodes: 4 + most, px }, { id: row.id, hidden, small: { nodes: 4 + 2 * across, px } });
}

/** The height, in px, a table scrolls in when it has more cells to a screen than one page draws; most have none. */
export function tallestTable(table: TableBlock, screen: Screen): number | undefined {
  const columns = table.rows.reduce((most, row) => Math.max(most, row.cells.length), 0);
  const across = Math.min(columns, screen.across);
  if (across <= screen.fitting || !isMany(table.rows, screen)) return undefined;
  const px = Math.floor((0.9 * ROOM * screen.rowPx) / (2 * (4 + 2 * across)));
  return table.rows.length * screen.rowPx > px ? px : undefined;
}

function measure(part: Part, screen: Screen): Shape {
  if ('cells' in part) return rowShape(part, screen);
  if (!('type' in part)) {
    const frame = { nodes: 6, px: 6 };
    return part.blocks ? text(part.id, part.runs, frame, screen, stacked(part.blocks, screen), 4) : text(part.id, part.runs, frame, screen, {}, 4);
  }
  switch (part.type) {
    case 'paragraph':
      return text(part.id, part.runs, { nodes: 3, px: 8 }, screen);
    case 'heading':
      return text(part.id, part.runs, { nodes: 3, px: part.level === 1 ? 38 : part.level === 2 ? 18 : 14 }, screen);
    case 'list':
      return shape({ nodes: 2, px: 8 }, { ...stacked(part.items, screen), isAround: true });
    case 'table': {
      const px = tallestTable(part, screen);
      const rows = part.rows.map(row => shapeOf(row, screen));
      if (px === undefined) return shape({ nodes: 13, px: 18 }, { rows, isList: isMany(part.rows, screen) });
      // It scrolls in its own height, with half of that built above and below.
      const built = Math.ceil((2 * px) / screen.rowPx) + 2;
      const of = (form: 'whole' | 'small') => 12 + built * rows.reduce((most, row) => Math.max(most, row[form].nodes), 0);
      return shape({ nodes: of('whole'), px }, { id: part.id, small: { nodes: of('small'), px } });
    }
    case 'quote':
      return shape({ nodes: 4, px: 16 }, { ...stacked(part.blocks, screen), isAround: true });
    case 'callout':
      return text(part.id, part.title ?? [], { nodes: 8, px: 46 }, screen, { ...stacked(part.blocks, screen), isAround: true });
    case 'details': {
      const frame = { nodes: 12, px: 40 };
      return text(part.id, part.summary, frame, screen, { ...(part.defaultOpen ? stacked(part.blocks, screen) : { pressed: folded(part.blocks, screen) }), isAround: true });
    }
    case 'columns': {
      const inner = part.columns.map(column => shape({ nodes: 1, px: 0 }, stacked(column.blocks, screen)));
      return shape({ nodes: 6, px: 16 }, { rows: inner, isBeside: !screen.isStacked, isAround: true });
    }
    case 'math': {
      const { nodes, px, isWritten, levels = 0 } = mathWeight(part.latex);
      const small = { nodes: 11, px: 48 };
      return isWritten ? shape(small) : shape({ nodes: 11 + nodes, px: px + 32 }, { id: part.id, small, deep: levels / LEVELS_TO_BLOCK });
    }
    case 'code':
      return codeShape(part, screen);
    case 'image': {
      return withCaption(part, { nodes: 11, px: PICTURE[part.size ?? 'full'] * screen.picture * (part.height && part.width ? part.height / part.width : 0.75) + 16 }, screen);
    }
    case 'video':
      return withChapters(withCaption(part, { nodes: 56, px: (screen.picture * 9) / 16 + 16 }, screen), part.chapters);
    case 'audio':
      return withChapters(shape({ nodes: 32, px: 110 }, { id: part.id, pressed: folded(part.transcript, screen) }), part.chapters);
    case 'divider':
      return shape({ nodes: 4, px: 20 });
    default:
      // One that says nothing of what it draws counts as more than most take.
      return shape({ nodes: screen.customNodes?.get((part as JinshuBlock).type) ?? 48, px: 60 });
  }
}

const withCaption = ({ id, caption }: { readonly id: string; readonly caption?: readonly Inline[] }, size: Size, screen: Screen): Shape => (caption && caption.length > 0 ? text(id, caption, size, screen) : shape(size, { id }));

/** How much of the width a picture takes. */
const PICTURE: Readonly<Record<ImageSize, number>> = { sm: 0.35, md: 0.6, full: 1 };

/** A player with its chapters under it: a button for each, or one line of text. */
function withChapters({ id, whole, small, pressed }: Shape, chapters: readonly MediaChapter[] | undefined): Shape {
  if (!chapters || chapters.length === 0) return shape(whole, { id, small, pressed });
  return shape({ nodes: whole.nodes + 2 + 3 * chapters.length, px: whole.px + 40 }, { id, small: { nodes: small.nodes + 3, px: small.px + 30 }, pressed });
}

/** A code block: each part of it is one text of colored runs, or of plain lines. */
function codeShape(block: CodeBlock, screen: Screen): Shape {
  const { parts } = codeParts(block);
  const marks = block.highlightLines && block.highlightLines.length > 0;
  const rows = parts.map(part => {
    const px = screen.codeLinePx * part.lines.length;
    return shape({ nodes: 4 + mostRuns(part, block.language) + (marks ? 1 + part.lines.length : 0), px }, { id: block.id, small: { nodes: 4, px } });
  });
  return shape({ nodes: 14, px: 72 }, { rows, isList: parts.length >= MANY_PARTS });
}

/** The nodes around a block of the reader, once its blocks are in a list. */
export const READER_FRAME = 2;
/** What is around the blocks of a change: its frame, badges and buttons. */
export const CHANGE_FRAME: Size = { nodes: 22, px: 40 };

/** The part of a block that has room, and what the whole has. */
export interface Clipped {
  readonly block: JinshuBlock;
  readonly count: number;
  readonly unit: 'row' | 'item' | 'block';
}

/** As many of `rows` as have `room`, at least one. */
export function firstOf<T>(rows: readonly T[], room: number, cost: (row: T) => number): readonly T[] {
  let [left, count] = [room, 0];
  while (count < rows.length && (count === 0 || cost(rows[count]) <= left)) left -= cost(rows[count++]);
  return count < rows.length ? rows.slice(0, count) : rows;
}

const clips = new WeakMap<JinshuBlock, { readonly room: number; readonly shapes: Screen['shapes']; readonly clipped: Clipped | null }>();
/** The first rows, items or blocks of a block that takes more than `room`; null for one that has it, or is of one piece. */
export function clip(block: JinshuBlock, room: number, screen: Screen): Clipped | null {
  let known = clips.get(block);
  if (known?.room !== room || known.shapes !== screen.shapes) clips.set(block, (known = { room, shapes: screen.shapes, clipped: cut(block, room, screen) }));
  return known.clipped;
}

function cut(block: JinshuBlock, room: number, screen: Screen): Clipped | null {
  const cost = (part: Part) => shapeOf(part, screen).all.nodes;
  const cutAll = (blocks: readonly JinshuBlock[], most: number): readonly JinshuBlock[] => {
    const first = firstOf(blocks, most, cost);
    return first.length === 1 ? [clip(first[0], most, screen)?.block ?? first[0]] : first;
  };
  if (cost(block) <= room) return null;
  switch (block.type) {
    case 'table': {
      const head = block.headerRow === true ? 1 : 0;
      const body = block.rows.slice(head);
      const rows = firstOf(body, room, cost);
      return rows === body ? null : { block: { ...block, rows: [...block.rows.slice(0, head), ...rows] }, count: body.length, unit: 'row' };
    }
    case 'list': {
      const items = firstOf(block.items, room, cost);
      if (items.length > 1 || !items[0]?.blocks) return items === block.items ? null : { block: { ...block, items }, count: block.items.length, unit: 'item' };
      return { block: { ...block, items: [{ ...items[0], blocks: cutAll(items[0].blocks, room) }] }, count: block.items.length, unit: 'item' };
    }
    case 'quote':
    case 'callout':
    case 'details':
      return { block: { ...block, blocks: cutAll(block.blocks, room) }, count: block.blocks.length, unit: 'block' };
    case 'columns':
      return {
        block: { ...block, columns: block.columns.map(column => ({ ...column, blocks: cutAll(column.blocks, room / block.columns.length) })) },
        count: block.columns.reduce((total, column) => total + column.blocks.length, 0),
        unit: 'block',
      };
    default:
      return null;
  }
}

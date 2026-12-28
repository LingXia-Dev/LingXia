/** A table's columns: how wide each is, and which of a wide table are drawn. */
import { cx, useElement, useId, useLocal, type Child, type JSX } from '@lingxia/view';
import { plainText, tableColumnCount } from '../schema/helpers';
import type { TableBlock, TableRow } from '../schema/types';
import { COLUMN_STEP as STEP, isMany, isWide as isWideTable, MANY_COLUMNS, shapeOf, tallestTable } from './cost';
import { sizesOf } from './plan';
import { drawRows } from './Rows';
import type { BlockRenderContext } from './Blocks';
import { jinshuViewRecipe as r } from '../JinshuView/JinshuView.recipe';

// A wide character (CJK, fullwidth) is about two `ch`; everything else about one.
const WIDE = /[\u1100-\u115f\u2e80-\ua4cf\uac00-\ud7a3\uf900-\ufaff\ufe30-\ufe4f\uff00-\uff60\uffe0-\uffe6]/u;
const chWidth = (text: string) => {
  let n = 0;
  for (const c of text) n += WIDE.test(c) ? 2 : 1;
  return n;
};
/** The widest piece that cannot break: a word, where a wide character is a piece of its own. */
const longestPiece = (text: string) => {
  let most = 0;
  for (const word of text.split(/\s+/)) {
    if (WIDE.test(word)) most = Math.max(most, 2);
    for (const run of word.split(new RegExp(WIDE.source, 'gu'))) most = Math.max(most, chWidth(run));
  }
  return most;
};

const CELL_PAD_CH = 3;
const MIN_COL_CH = 6;
const MAX_MIN_CH = 16;
const MAX_IDEAL_CH = 48;
interface ColumnSizes {
  readonly min: readonly number[];
  readonly ideal: readonly number[];
}
const columnSizes = new WeakMap<TableBlock, ColumnSizes>();

/**
 * Column sizes from content, in `ch`, as an auto table layout does: `ideal` is a column's longest cell
 * on one line, `min` its widest unbreakable piece. Counted once per table object.
 */
function tableColumnSizes(block: TableBlock): ColumnSizes {
  const hit = columnSizes.get(block);
  if (hit) return hit;
  const n = tableColumnCount(block);
  const min = Array.from({ length: n }, () => MIN_COL_CH);
  const ideal = Array.from({ length: n }, () => MIN_COL_CH);
  for (const row of block.rows) {
    row.cells.forEach((cell, c) => {
      if (c >= n) return;
      const text = plainText(cell.runs);
      ideal[c] = Math.max(ideal[c], Math.min(MAX_IDEAL_CH, chWidth(text)));
      min[c] = Math.max(min[c], Math.min(MAX_MIN_CH, longestPiece(text)));
    });
  }
  const sizes = { min: min.map(m => m + CELL_PAD_CH), ideal: ideal.map((w, c) => Math.max(w, min[c]) + CELL_PAD_CH) };
  columnSizes.set(block, sizes);
  return sizes;
}

/**
 * The share of the row that columns `from` to `to` take, the same in every row: space goes by content (or the
 * table's own `widths`), and no column goes below its widest word, so a cell is never clipped while others have room.
 */
function columnsFlex(block: TableBlock, from: number, to: number) {
  const sizes = tableColumnSizes(block);
  let [grow, min] = [0, 0];
  for (let column = from; column < to; column++) {
    grow += block.widths?.[column] ?? sizes.ideal[column] ?? 1;
    min += sizes.min[column] ?? MIN_COL_CH;
  }
  return { flexGrow: grow, flexBasis: 0, flexShrink: 0, minWidth: `${min}ch` as const };
}
export const tableColumnFlex = (block: TableBlock, column: number) => columnsFlex(block, column, column + 1);

/** The columns drawn, from the first to before the last. */
export type ColumnSpan = readonly [from: number, to: number];

/**
 * The cells of one row, `draw`n for the columns in `span` and for those `kept`, open or found; room is left for
 * the others, so every column stands where it does with all of them drawn.
 */
export function drawColumns(table: TableBlock, count: number, [from, to]: ColumnSpan, draw: (column: number) => Child, ...kept: readonly number[]): Child[] {
  const out: Child[] = [];
  let gap = 0;
  for (let column = 0; column <= count; column++) {
    const isDrawn = column < count && ((column >= from && column < to) || kept.includes(column));
    if (!isDrawn && column < count) continue;
    if (gap < column) out.push(<view key={`gap-${gap}`} aria-hidden style={columnsFlex(table, gap, column)} />);
    if (isDrawn) out.push(draw(column));
    gap = column + 1;
  }
  return out;
}

const bodies = new WeakMap<TableBlock, readonly TableRow[]>();
/** The rows under the header row; the same array each time. */
function bodyOf(table: TableBlock): readonly TableRow[] {
  if (!table.headerRow) return table.rows;
  let body = bodies.get(table);
  if (!body) bodies.set(table, (body = table.rows.slice(1)));
  return body;
}

/** A table's frame, shared by the reader and the editor: wider than the frame, the grid scrolls sideways and fades at each edge it runs under. */
export function TableFrame({ table, id, testId, ctx, isKept, role, renderRow }: {
  readonly table: TableBlock;
  /** `grid` where the rows are the reader's, each with its role. */
  readonly role?: 'grid';
  readonly ctx: Pick<BlockRenderContext, 'aim' | 'screen' | 'isWhole' | 'small' | 'load'>;
  /** A row that is built wherever it is, as one with an open cell. */
  readonly isKept?: (row: TableRow) => boolean;
  readonly id?: string;
  readonly testId?: string;
  readonly renderRow: (row: TableRow, index: number, columns: ColumnSpan) => JSX.Element;
}) {
  const { aim, screen, isWhole, small, load } = ctx;
  const frame = useElement();
  const grid = useElement();
  const marks = useId();
  const edges = useLocal({ start: true, end: false });
  const count = tableColumnCount(table);
  const body = bodyOf(table);
  const isWide = isWideTable(table, count, screen, isWhole);
  const isLong = isMany(body, screen, isWhole);
  // At first the columns a screen shows, and one step more.
  const near = useLocal<ColumnSpan>([0, screen.across - 2 * STEP]);
  const width = frame.box?.width;
  const need = grid.box?.width;
  const overflows = width !== undefined && need !== undefined && need > width + 0.5;
  const under = !edges.value.start && !edges.value.end ? 'both' : !edges.value.start ? 'start' : !edges.value.end ? 'end' : undefined;
  const columns: ColumnSpan = isWide ? [Math.min(near.value[0], count - MANY_COLUMNS), Math.min(Math.max(near.value[1], MANY_COLUMNS), count)] : [0, count];
  return (
    <view id={id} data-testid={testId} ref={frame} className={r.table.frame}>
      <scroll
        data-testid={testId && `${testId}-scroll`}
        className={cx(r.table.scroll, overflows && under && r.table.more[under])}
        scrollEdgeAction={({ edge, at }) => edges.set({ ...edges.value, [edge]: at })}
        onVisibleChange={isWide ? ({ items }) => {
          const shown = items.filter(item => item.id.startsWith(`${marks}-`)).map(item => Number(item.id.slice(marks.length + 1)));
          if (shown.length === 0) return;
          const [from, to] = [Math.min(...shown) * STEP, Math.min(count, (Math.max(...shown) + 1) * STEP)];
          const [first, last] = near.value;
          // Built one step ahead of the edge.
          if ((first === 0 || first < from) && (last >= count || last > to)) return;
          near.set([Math.max(0, from - STEP), Math.min(count, to + STEP)]);
        } : undefined}
      >
        <view ref={grid} role={role} className={r.table.grid} style={{ minWidth: columnsFlex(table, 0, count).minWidth }}>
          {isWide && (
            <view aria-hidden className={r.table.marks}>
              {Array.from({ length: Math.ceil(count / STEP) }, (_, i) => (
                <view key={i} id={`${marks}-${i}`} style={columnsFlex(table, i * STEP, Math.min(count, (i + 1) * STEP))} />
              ))}
            </view>
          )}
          {/* The header row stays out of the long part, since a pinned one is always there. */}
          {table.headerRow && table.rows[0] && renderRow(table.rows[0], 0, columns)}
          {drawRows({
            aim,
            isLong,
            maxHeight: isLong ? tallestTable(table, screen) : undefined,
            sizes: isLong ? sizesOf(body, screen, shapeOf, small) : undefined,
            load,
            isKept,
            items: body,
            keyOf: row => row.id,
            renderRow: (row, index) => renderRow(row, table.headerRow ? index + 1 : index, columns),
          })}
        </view>
      </scroll>
    </view>
  );
}

import { cx, errorText, isLxError, List, useElement, useEnv, useLocal, useAbortSignal, useRef, type AdjustEvent, type Child, type Local, type LxError, type PointerInputEvent, type ReorderEvent, type TimeStamped } from '@lingxia/view';
import { Button } from '../Button/Button';
import { Checkbox } from '../Checkbox/Checkbox';
import { checkboxRecipe } from '../Checkbox/Checkbox.recipe';
import { useLargeText } from '../internal/largeText';
import { Menu, type MenuEntry } from '../Menu/Menu';
import { useSteadyEntries } from '../internal/menu';
import { IconButton } from '../IconButton/IconButton';
import { Skeleton, SkeletonGroup } from '../Skeleton/Skeleton';
import { liuliText } from '../i18n/text';
import { Glyph } from '../internal/Glyph';
import { SpinnerMark } from '../internal/spinner';
import { useDensity, type Density } from '../density';
import { tableRecipe as r } from './Table.recipe';
import { commitChoice } from '../internal/commitChoice';
import { dataOf } from '../internal/data';
import { runAction } from '../internal/action';
import { reportFailure } from '../internal/report';
import { useBoxes } from '../internal/boxes';
import { dataDirection } from '../internal/direction';
import { ReorderGrip, useReorder } from '../internal/reorder';
import { warnOnce } from '../internal/warn';
import type { IconRef } from '../Icon/Icon';

export type TableValue = string | number | null | undefined;
/** One record: its fields by name. */
export type TableRow = Readonly<Record<string, TableValue>>;
/** An app's own record type, interfaces included; only the fields a column names must hold values. */
export type TableRecord<Row> = { readonly [K in keyof Row]: unknown };
/** A field of `Row` that holds a value, by name, so a misspelt column, or one holding a date or a list, fails to compile. */
export type TableField<Row> = [Row] extends [never]
  // No rows to read, as `rows={[]}`: any name will do.
  ? string
  : { [K in keyof Row]-?: Row[K] extends TableValue ? K : never }[keyof Row] & string;
export type TableAlign = 'start' | 'end';
/**
 * `columns` keeps every field in its column; `stacked` gives each record a block: its first field
 * and its number on one line, the other fields under them. `auto` stacks when a text column
 * would be too narrow to read. `scroll` keeps the columns and scrolls them sideways where they
 * would be too narrow, the first column held in place: for tables compared across many columns.
 */
export type TableLayout = 'auto' | 'columns' | 'stacked' | 'scroll';
export type TableSortDirection = 'ascending' | 'descending';
/** Why an open row's rows could not load: drawn under it, with `onRetry` as a button. Built in `rowChildren` from the error the app keeps. */
export interface TableRowsFailure { readonly error: string; readonly onRetry?: () => void }
/** What `rowChildren` gives a row: its rows, `'loading'`, a failure, or `undefined` for a leaf. */
export type TableRowChildren<Row> = readonly Row[] | 'loading' | TableRowsFailure | undefined;
/** The column the rows are ordered by, and which way. */
export interface TableSort<Row = TableRow> {
  field: TableField<Row>;
  direction: TableSortDirection;
}

/** A column's width, in px, after the person resized it. */
export interface TableColumnWidth { readonly field: string; readonly width: number }

export interface TableColumn<Row = TableRow> {
  /** The row field this column shows. */
  field: TableField<Row>;
  /** The column's heading, and what each of its cells is read with: "Amount". */
  header: string;
  /** `end` for numbers, so their digits line up. @default 'start' */
  align?: TableAlign;
  /** The column's width in px, or its share of what is left: `'2fr'`. @default '1fr' */
  width?: number | `${number}fr`;
  /** With `layout="scroll"`, the narrowest an `fr` column gets before the table scrolls; by default its text's, or its widest figure. Set it for a column drawn by `renderCell`. */
  minWidth?: number;
  /** Turns the field's value into the text shown and read. By default the value as written. */
  format?: (value: TableValue, row: Row) => string;
  /** Draws the cell in place of its text: a Badge, an Avatar. The text is still what is read. */
  renderCell?: (row: Row) => Child;
  /** Its heading orders the rows by it, ascending, then descending on a second press. @default false */
  sortable?: boolean;
  /**
   * Orders two rows for this column, ascending; by default numbers by value and text as the reader's
   * language sorts it, numbers inside text by value, with empty values last either way.
   */
  compare?: (a: Row, b: Row) => number;
  /** A line for the whole column under its heading, staying with it: a total, an average. Runs with every row. */
  summary?: (rows: readonly Row[]) => string;
  /** Listed in the Columns menu over the headings, which shows or hides it. @default false */
  hideable?: boolean;
  /** Its heading's end edge is dragged, or stepped with the arrow keys, to widen or narrow it; a share becomes px. Not stacked. @default false */
  resizable?: boolean;
}

export type TableBulkActionVariant = 'default' | 'destructive';

/** An action on the checked rows, in the bar that shows while any are checked. */
export interface TableBulkAction {
  /** The button's words and name: "Archive". */
  label: string;
  icon?: IconRef;
  /** `destructive` for an action that loses data. @default 'default' */
  variant?: TableBulkActionVariant;
  /** Runs with the keys checked, in the rows' order. */
  onClick: (keys: readonly string[]) => void;
  /** @default false */
  disabled?: boolean;
}

export type TableBinding =
  | {
      /** A View-local cell the control reads and writes. */
      bind: Local<string> | Local<string | null>;
      value?: never;
      onChange?: (key: string) => void;
    }
  | {
      bind?: never;
      /** The row drawn and read as selected. */
      value?: string | null;
      /** Makes each row one button; runs with its key. */
      onChange?: (key: string) => void;
    };

/** Asks for the next rows; `signal` aborts when the order changes or the table goes away, and the table then ignores the result. */
export interface LoadMoreEvent extends TimeStamped { readonly signal: AbortSignal }

/** Rows loaded as the reader reaches the end. Needs `maxHeight`: without it, page with Pagination. */
export type TableLoadMore =
  | {
      /**
       * Loads the next rows; a row at the end says it is loading, or that it failed with a retry. A rejection,
       * or a resolved `{ ok: false, error }` as `useAction`'s `run` gives, is a failure; `E_ABORT` is not.
       */
      loadMoreAction: (event: LoadMoreEvent) => void | Promise<unknown>;
      /** There are rows still to load, as Pagination's. @default false */
      hasMore: boolean;
      /** Caps the rows' height in px, so the end can be reached by scrolling: the rows scroll under a heading that stays. */
      maxHeight: number;
    }
  | {
      loadMoreAction?: never; hasMore?: never;
      /** Caps the rows' height in px: the rows scroll under a heading that stays. */
      maxHeight?: number;
    };

/** How a row expands: its details under it, or its own rows, never both. */
export type TableExpansion<Row> =
  | {
      /**
       * A row's details, drawn under it while it is expanded; a disclosure at the row's start shows and hides them.
       * A row given `null` has none.
       */
      renderRowDetail?: (row: Row) => Child | null;
      rowChildren?: never;
      onLoadRowChildren?: never;
    }
  | {
      renderRowDetail?: never;
      /**
       * A row's own rows: a row given any value but `undefined` is a branch with a disclosure at its start, its rows under it
       * while expanded, set in a level; `[]` is a branch with none. `'loading'` stands for rows on their way and an
       * `{ error, onRetry }` for rows that failed: open, a line under the row says so. Sorting orders each level. Not with
       * `onReorder`.
       */
      rowChildren: (row: Row) => TableRowChildren<Row>;
      /** Runs once each time an open row's loading line appears, to fetch its rows. */
      onLoadRowChildren?: (row: Row) => void;
    };

export type TableProps<Row = TableRow> = TableBinding & TableLoadMore & TableExpansion<Row> & {
  /** The table's accessible name: "Invoices". */
  label: string;
  columns: readonly TableColumn<Row>[];
  rows: readonly Row[];
  /** The field that identifies a row across updates: in `value`, `onChange`, `checkedRows` and `openRows`. Its values must differ between rows. */
  keyField: TableField<Row>;
  /** @default 'auto' */
  layout?: TableLayout;
  /** `compact` is for long tables read with a mouse: rows 36 px tall. By default the screen's density. */
  density?: Density;
  /** Shown in place of the rows when there are none: "No invoices yet". */
  emptyLabel?: string;
  /** A second, quieter line under `emptyLabel`: what to do next. */
  emptyHint?: string;
  /** Why the rows could not be shown; drawn in their place with an error mark, and announced. */
  error?: string;
  /** With `error`: tries again. */
  onRetry?: () => void;
  /** The words on the retry button. Defaults to "Try again" in the page's language. */
  retryLabel?: string;
  /** Draws placeholder rows under the headings, in place of `rows`, while they load. @default false */
  loading?: boolean;
  /**
   * The order the rows are shown in, `null` for `rows` as given; the table sorts `rows` by it unless `presorted`.
   * Leave it out to let the headings own it, starting from `defaultSort`.
   */
  sort?: NoInfer<TableSort<Row>> | null;
  /** The order the headings start from while they own it. @default null */
  defaultSort?: NoInfer<TableSort<Row>> | null;
  /** Runs when a heading asks for another order: ascending, descending, then `null`, as given. */
  onSortChange?: (sort: NoInfer<TableSort<Row>> | null) => void;
  /** `rows` arrive already in `sort`'s order (a server sorted them): the headings show the order and the table keeps the rows as given. @default false */
  presorted?: boolean;
  /** The rows checked, by key. @default [] */
  checkedRows?: readonly string[];
  /**
   * Puts a checkbox at each row's start and one for all shown rows above them; runs with the keys checked: keys
   * of rows not shown (another page) kept first, then the shown rows' in order. A row can still open its record with `onChange` or `bind`.
   */
  onCheckedRowsChange?: (keys: readonly string[]) => void;
  /**
   * A row's actions, from a button at each row's end; a long press or secondary click on the row opens the same menu.
   * A row given no entries has none.
   */
  rowMenu?: (row: Row) => readonly MenuEntry[];
  /**
   * Makes the rows reorderable by a grip at each row's end: a long press or a drag moves a row, and arrows
   * on the grip move it a place. `from` and `to` are places in `rows`; apply the move and pass the rows in
   * the new order. Only while nothing sorts the rows; with `maxHeight` a dragged row scrolls the rows on.
   */
  onReorder?: (event: ReorderEvent) => void;
  /** Names each row's grip for assistive input. Defaults to "Reorder item 2" in the page's language. */
  reorderLabel?: (index: number) => string;
  /** The rows open, by key: their details or their own rows show. Leave it out to let the disclosures own it. */
  openRows?: readonly string[];
  /** The rows open at first, when `openRows` is not given. @default [] */
  defaultOpenRows?: readonly string[];
  /** Runs with the keys open, in the rows' order, when a disclosure is pressed. */
  onOpenRowsChange?: (keys: readonly string[]) => void;
  /**
   * Puts the rows under group headings: the group a row is in, by its name. Groups keep the order of their first
   * row in `rows`; a sort orders the rows inside each. Not with `onReorder`.
   */
  groupBy?: (row: Row) => string;
  /** The fields of the columns not shown. Leave it out to let the Columns menu own it, starting with every column shown. */
  hiddenColumns?: readonly NoInfer<TableField<Row>>[];
  /** Runs with the hidden fields, in the columns' order, when the Columns menu shows or hides one. */
  onHiddenColumnsChange?: (fields: readonly NoInfer<TableField<Row>>[]) => void;
  /** With `onCheckedRowsChange`: what to do with the checked rows, in a bar over the headings that says how many there are, while any are. */
  bulkActions?: readonly TableBulkAction[];
  /** Runs with a resizable column's width in px when a drag or an arrow key on its edge ends: to keep it for the next visit. */
  onColumnResize?: (change: TableColumnWidth) => void;
  className?: string;
  /** On the table; a row is `<id>-<key>`. */
  'data-testid'?: string;
};

// A text column narrower than this many characters breaks words, unless its values are shorter; the table stacks instead.
const minText = 11;
// The row's side padding and the gap between columns, in px, as the recipe sets them.
const [inset, gap] = [16, 12];
// A row's checkbox and its cell take about this much of the row from the columns: 16 inset, a 16-point box, 12 to the first column, less the 16 the row's own inset no longer takes.
const selectWidth = 28;
// The room of the button at a row's end, with a mouse and with a finger.
const moreWidth = { fine: 36, coarse: 44 };
// A row's disclosure, and the gap to a checkbox after it.
const disclosureWidth = 24;
// How far each level of tree rows is set in.
const levelIndent = 20;
// A dragged column's narrowest, unless its own `minWidth` says otherwise; the widest when the table scrolls.
const [leastColumn, widestScrolled] = [48, 640];
const resizeStep = 16;
// Enough placeholder rows to read as a table without promising how many will come.
const loadingRows = 4;
// The bars' widths, in turn down the rows and across the columns.
const barWidths = ['long', 'half', 'most', 'short'] as const;
// Measured for a character's width at the reader's text size; taken as 8 points until it is.
const sample = 'abcdefghijklmnopqrstuvwxyz';
const share = (column: TableColumn) => (typeof column.width === 'number' ? 0 : parseFloat(column.width ?? '1fr'));

/**
 * Whether a column of a table `width` points wide is too narrow: a text column under 11 characters
 * of `char` points or under its longest value, or a number column, which never wraps, under its
 * widest value as measured.
 */
function isCramped(columns: readonly TableColumn[], width: number, char: number, longest: (column: TableColumn) => number, widest: (column: TableColumn) => number | undefined): boolean {
  const fixed = columns.reduce((sum, column) => sum + (typeof column.width === 'number' ? column.width : 0), 0);
  const unit = (width - inset * 2 - gap * (columns.length - 1) - fixed) / Math.max(1e-6, columns.reduce((sum, column) => sum + share(column), 0));
  return columns.some(column => {
    const room = typeof column.width === 'number' ? column.width : unit * share(column);
    if ((column.align ?? 'start') === 'end') return room < (widest(column) ?? 0);
    return share(column) > 0 && room < Math.min(minText, longest(column)) * char;
  });
}

const empty = (value: TableValue) => value === null || value === undefined || value === '';
// `useAction`'s `run` resolves its failure rather than rejecting.
const isFailedOutcome = (value: unknown): value is { ok: false; error: unknown } =>
  typeof value === 'object' && value !== null && (value as { ok?: unknown }).ok === false && 'error' in value;
// The page's language, not the engine's default, so every engine sorts alike.
const collators = new Map<string, Intl.Collator>();
const collator = (language: string) => {
  let found = collators.get(language);
  if (!found) collators.set(language, found = new Intl.Collator(language, { numeric: true, sensitivity: 'base' }));
  return found;
};
const compareValues = (a: TableValue, b: TableValue, language: string) => (typeof a === 'number' && typeof b === 'number'
  ? a - b
  : collator(language).compare(String(a), String(b)));

/** `rows` in `sort`'s order, stable, with empty values last both ways; as given while nothing sorts them. */
function sorted(rows: readonly TableRow[], columns: readonly TableColumn[], sort: TableSort | null | undefined, language: string): readonly TableRow[] {
  const column = sort ? columns.find(each => each.field === sort.field && each.sortable) : undefined;
  if (!sort || !column) return rows;
  const way = sort.direction === 'ascending' ? 1 : -1;
  const order = (a: TableRow, b: TableRow) => {
    if (column.compare) return way * column.compare(a, b);
    const [x, y] = [a[column.field], b[column.field]];
    if (empty(x) || empty(y)) return Number(empty(x)) - Number(empty(y));
    return way * compareValues(x, y, language);
  };
  return rows.map((row, at) => ({ row, at })).sort((a, b) => order(a.row, b.row) || a.at - b.at).map(each => each.row);
}

/** The next order a heading asks for: ascending first, then the other way, then as given. */
const nextSort = (field: string, sort: TableSort | null | undefined): TableSort | null => {
  if (!sort || sort.field !== field) return { field, direction: 'ascending' };
  return sort.direction === 'ascending' ? { field, direction: 'descending' } : null;
};

const textOf = (row: TableRow, column: TableColumn) => (column.format ? column.format(row[column.field], row) : String(row[column.field] ?? ''));
const track = (column: TableColumn) => (typeof column.width === 'number' ? `${column.width}px` : `minmax(0,${column.width ?? '1fr'})`);

/** One line of the body: a record at its level, a group's heading, or what stands for an open row's rows not here. */
type Line =
  | { kind: 'row'; row: TableRow; key: string; depth: number; isBranch: boolean; loading: boolean }
  | { kind: 'pending'; key: string; row: TableRow; rowKey: string; depth: number; failure: TableRowsFailure | undefined }
  | { kind: 'group'; key: string; name: string; count: number };

/** Records in rows and fields in columns, under headings that stay in view. Typed by the rows: a column names a field the rows have. */
export function Table<Row extends TableRecord<Row> = TableRow>(props: TableProps<Row>) {
  const {
  label, columns: allColumns, rows, keyField, layout = 'auto', density: ownDensity, maxHeight, bind, onChange: ownChange, value: own, emptyLabel, emptyHint, error, onRetry, retryLabel = liuliText('@liuli.tryAgain'), loading = false, sort: ownSort, defaultSort = null, onSortChange, presorted = false, checkedRows = [], onCheckedRowsChange, rowMenu, onReorder: ownReorder, reorderLabel = (index: number) => liuliText('@liuli.reorderItem', { number: index + 1 }), loadMoreAction, hasMore = false,
  renderRowDetail, rowChildren, onLoadRowChildren, openRows, defaultOpenRows = [], onOpenRowsChange, groupBy, hiddenColumns, onHiddenColumnsChange, bulkActions, onColumnResize, className, 'data-testid': testId, ...attributes
} = props as unknown as TableProps;
  // The types refuse both; an untyped caller is told once, and the table carries on.
  if (loadMoreAction && maxHeight === undefined) warnOnce(`Table "${label}": loadMoreAction needs maxHeight; without it the end is never reached, so page with Pagination`);
  if (renderRowDetail && rowChildren) warnOnce(`Table "${label}": renderRowDetail and rowChildren both expand a row; rowChildren wins`);
  const selectedKey = bind ? bind.value : own;
  const localSort = useLocal<TableSort | null>(defaultSort);
  const sort = ownSort !== undefined ? ownSort : localSort.value;
  // The columns shown, at the widths their edges were dragged to.
  const localHidden = useLocal<readonly string[]>([]);
  const hidden = new Set(hiddenColumns ?? localHidden.value);
  // A dragged width holds while the page still gives the width it had at the drag; a new `width` replaces it.
  const dragged = useLocal<Readonly<Record<string, { width: number; given: number | string | null }>>>({});
  const visible = allColumns.filter(column => !hidden.has(column.field));
  // Never none: the last column shown stays.
  const columns = (visible.length > 0 ? visible : allColumns.slice(0, 1))
    .map(column => {
      const drag = dragged.value[column.field];
      return drag && drag.given === (column.width ?? null) ? { ...column, width: drag.width } : column;
    });
  const localExpanded = useLocal<readonly string[]>(defaultOpenRows);
  const expanded = new Set(openRows ?? localExpanded.value);
  // Loading more: one request at a time; a new order or leaving the page aborts the one in flight.
  const more = useLocal<'idle' | 'loading' | 'failed'>('idle');
  const failure = useLocal<LxError | null>(null);
  const lifetime = useAbortSignal();
  const inFlight = useRef<AbortController | null>(null);
  const setSort = (next: TableSort | null) => {
    if (ownSort === undefined) localSort.set(next);
    // A new order starts the rows over: a load in flight or a failure belongs to the old one.
    inFlight.current?.abort();
    inFlight.current = null;
    if (more.value !== 'idle') { more.set('idle'); failure.set(null); }
    onSortChange?.(next);
  };
  const sortable = columns.some(column => column.sortable);
  const isMulti = onCheckedRowsChange !== undefined;
  const isTree = rowChildren !== undefined;
  const hasDisclosure = renderRowDetail !== undefined || isTree;
  // The cell before the row's grid: its disclosure, then its checkbox.
  const hasLead = isMulti || hasDisclosure;
  const env = useEnv();
  // The button is the menu's way in for a keyboard and a screen reader as much as for a finger.
  const hasMoreButton = rowMenu !== undefined;
  const pointer = env.pointer === 'fine' ? 'fine' : 'coarse';
  const moreSlot = cx(r.more.base, r.more.pointer[pointer]);
  // A sorted order is not the rows' own, and a group or a level is not a place in `rows`: none reorders.
  const isReorderable = ownReorder !== undefined && !isTree && groupBy === undefined
    && !allColumns.some(column => column.sortable && column.field === sort?.field);
  if (ownReorder && (isTree || groupBy !== undefined)) {
    warnOnce(`Table "${label}": onReorder draws no grips with rowChildren or groupBy`);
  }
  const gripWidth = isReorderable ? 40 : 0;
  const gripSlot = isReorderable && <view className={r.grip.slot} />;
  const isSplit = hasLead || hasMoreButton || isReorderable;
  const hasSummary = columns.some(column => column.summary !== undefined);
  const checked = new Set(checkedRows);
  // Bound, each row is a button that selects it.
  const onRowClick = bind ? (key: string) => commitChoice(bind, key, ownChange) : ownChange;
  const screenDensity = useDensity();
  const density = ownDensity ?? screenDensity;
  // At accessibility text sizes a record's figure goes under its name, so a name never breaks inside a word.
  const isLarge = useLargeText();
  const box = useElement();
  const measured = useElement();
  // The lead cell as drawn: its checkbox grows with the text and its target with a finger.
  const selectCell = useElement();
  const char = measured.box ? measured.box.width / sample.length : 8;
  // A number column's longest value or heading, set in the cells' type and measured.
  const figureBoxes = useBoxes();
  // A resizable column's heading as drawn: where a drag of a share starts from.
  const headingBoxes = useBoxes();
  const longest = (column: TableColumn) => rows.reduce((most, row) => Math.max(most, textOf(row, column).length), column.header.length);
  const longestText = (column: TableColumn) => rows.reduce((most, row) => (textOf(row, column).length > most.length ? textOf(row, column) : most), column.header);
  const isFigure = (column: TableColumn) => column.align === 'end' && column.renderCell === undefined;
  const widest = (column: TableColumn) => figureBoxes.of(column.field).value?.width;
  // The lead cell's share of the row, past the row's own inset it takes the place of.
  const leadWidth = hasLead ? (isMulti ? selectWidth : 0) + (hasDisclosure ? disclosureWidth + (isMulti ? 4 : gap) : 0) : 0;
  // Until the table is measured, a phone is taken to be 328 points wide inside its page's margins.
  const isStacked = layout === 'stacked'
    || (layout === 'auto' && isCramped(columns, (box.box?.width ?? (env.sizeClass === 'compact' ? 328 : 720)) - leadWidth - (hasMoreButton ? moreWidth[pointer] : 0) - gripWidth, char, longest, widest));
  // Stacked, the first field heads the record, the last number sits at the end of its line, the rest follow.
  const lead = columns[0];
  const figure = [...columns].reverse().find(column => column !== lead && column.align === 'end');
  const rest = columns.filter(column => column !== lead && column !== figure);
  // Every row is a grid of the same tracks, none sized by its content, so the columns line up.
  // Scrolling, an `fr` column shares what is left over its floor, and the table is as wide as the floors.
  const isScroll = layout === 'scroll';
  const boxWidth = box.box?.width ?? (env.sizeClass === 'compact' ? 328 : 720);
  const floorOf = (column: TableColumn, at: number) => {
    if (typeof column.width === 'number') return column.width;
    if (column.minWidth !== undefined) return Math.ceil(column.minWidth);
    const own = (isFigure(column) ? widest(column) : undefined) ?? Math.min(minText, longest(column)) * char;
    // The held column leaves most of the screen to the columns that scroll.
    return Math.ceil(at === 0 ? Math.min(own, boxWidth * 0.4) : own);
  };
  const tracks = { gridTemplateColumns: columns.map((column, at) => (isScroll && typeof column.width !== 'number' ? `minmax(${floorOf(column, at)}px,${column.width ?? '1fr'})` : track(column))).join(' ') };
  // Inside the root's hairline border; the row's checkbox grows with the text, about two characters wide.
  // A box is its content's; the cell's own start inset is outside it.
  const selectDrawn = selectCell.box ? selectCell.box.width + inset : undefined;
  const leadGuess = inset + (isMulti ? 2 * char : 0) + (hasDisclosure ? disclosureWidth : 0) + (isMulti && hasDisclosure ? 4 : 0);
  const scrollWidth = Math.max(boxWidth - 2, columns.reduce((sum, column, at) => sum + floorOf(column, at), 0) + gap * (columns.length - 1) + inset * 2
    + (hasLead ? (selectDrawn ?? leadGuess) + gap - inset : 0) + (hasMoreButton ? moreWidth[pointer] : 0) + gripWidth);
  // Held: the lead cell at the start, and the first column at its resting place beside it, opaque.
  // Held after the lead cell, at its measured width, so the first column does not move at all.
  const pin = isScroll ? { select: cx(r.pin.base, r.pin.select), first: cx(r.pin.base, r.pin.first[hasLead ? 'afterSelect' : 'full']), at: hasLead && selectDrawn !== undefined ? { insetInlineStart: selectDrawn } : undefined } : undefined;
  const firstHeld = pin && cx(pin.first, r.pin.rest);
  const selectHeld = pin && cx(pin.select, r.pin.rest);
  // The key comes from the first column given, shown or not, so hiding a column keeps every row's key.
  const keyOf = (row: TableRow, index: number) => String(row[keyField] ?? index);
  const sides = hasLead ? r.inset.afterSelect : r.inset.full;
  const line = cx(r.row.base, sides, r.row.density[density]);
  if (presorted && allColumns.some(column => column.compare)) warnOnce(`Table "${label}": presorted keeps the rows as given, so column.compare is not used`);
  const order = (list: readonly TableRow[]) => (presorted ? list : sorted(list, allColumns, sort, env.language));
  const ordered = order(rows);
  // Groups keep the order of their first row as given, whatever the sort; the sort orders the rows inside each.
  const groups = groupBy === undefined ? undefined : (() => {
    const named = new Map<string, TableRow[]>();
    for (const row of rows) if (!named.has(groupBy(row))) named.set(groupBy(row), []);
    for (const row of ordered) named.get(groupBy(row))?.push(row);
    return [...named];
  })();
  const tops = groups ? groups.flatMap(([, members]) => members) : ordered;
  // Every row in the order shown, collapsed levels included: what checking every row checks.
  const allKeys: string[] = [];
  const lines: Line[] = [];
  let counter = 0;
  const walk = (list: readonly TableRow[], depth: number, isShown: boolean) => {
    for (const row of list) {
      const key = keyOf(row, counter++);
      allKeys.push(key);
      const given = rowChildren?.(row);
      const children = Array.isArray(given) ? (given as readonly TableRow[]) : [];
      const open = isShown && expanded.has(key);
      const isWaiting = given !== undefined && !Array.isArray(given);
      if (isShown) lines.push({ kind: 'row', row, key, depth, isBranch: given !== undefined, loading: open && given === 'loading' });
      if (open && isWaiting) {
        const failure = given === 'loading' ? undefined : (given as TableRowsFailure);
        lines.push({ kind: 'pending', key: `lx-${failure ? 'failure' : 'loading'}-${key}`, row, rowKey: key, depth: depth + 1, failure });
      }
      // Levels deeper than a row reads are not walked.
      if (children.length > 0 && depth < 32) walk(order(children), depth + 1, open);
    }
  };
  if (groups) {
    for (const [name, members] of groups) {
      lines.push({ kind: 'group', key: `lx-group-${name}`, name, count: members.length });
      walk(members, 1, true);
    }
  } else walk(tops, 1, true);
  const rowKeys = lines.flatMap(each => (each.kind === 'row' ? [each.key] : []));
  // A loading line asks for its rows once while it stays up; shown again, it asks again.
  const asked = useRef(new Set<string>()).current;
  const loadingKeys = new Set(lines.flatMap(each => (each.kind === 'pending' && !each.failure ? [each.key] : [])));
  for (const key of asked) if (!loadingKeys.has(key)) asked.delete(key);
  // An inline rowMenu makes new handlers each render: steady, they leave the rows' menus reusable.
  const steadyEntries = useSteadyEntries(rowMenu ? rowKeys : []);
  // Checks on rows not shown (another page, a filter) stay: a row's box and select-all change only shown rows.
  const shownKeys = new Set(allKeys);
  const checkedElsewhere = checkedRows.filter(key => !shownKeys.has(key));
  const shownChecked = allKeys.filter(key => checked.has(key)).length;
  const toggle = (key: string, isOn: boolean) =>
    onCheckedRowsChange?.([...checkedElsewhere, ...allKeys.filter(each => (each === key ? isOn : checked.has(each)))]);
  // Open rows not shown stay open too, as checks do.
  const openElsewhere = [...expanded].filter(key => !shownKeys.has(key));
  const expand = (key: string) => {
    const next = [...openElsewhere, ...allKeys.filter(each => (each === key ? !expanded.has(key) : expanded.has(each)))];
    if (openRows === undefined) localExpanded.set(next);
    onOpenRowsChange?.(next);
  };
  const leadSpacer = hasDisclosure && <view className={r.disclosure.slot} />;
  const selectAll = hasLead && (
    <view ref={selectCell} className={cx(r.select.base, selectHeld)}>
      {leadSpacer}
      {isMulti && <Checkbox label={liuliText('@liuli.table.selectAll')} labelHidden size="sm" value={allKeys.length > 0 && shownChecked === allKeys.length}
        indeterminate={shownChecked > 0} disabled={loading || allKeys.length === 0} onChange={isOn => onCheckedRowsChange?.(isOn ? [...checkedElsewhere, ...allKeys] : checkedElsewhere)} data-testid={testId && `${testId}-select-all`} />}
    </view>
  );

  // Dragging a column's edge: a share becomes points, keeping the other columns readable beside it.
  const resizing = columns.some(column => column.resizable) && !isStacked;
  const fixedOthers = (field: string) => columns.reduce((sum, column) => sum + (column.field !== field && typeof column.width === 'number' ? column.width : 0), 0);
  const sharesOthers = (field: string) => columns.filter(column => column.field !== field && typeof column.width !== 'number').length;
  const boundsOf = (column: TableColumn) => {
    const min = Math.ceil(column.minWidth ?? leastColumn);
    const room = boxWidth - 2 - leadWidth - (hasMoreButton ? moreWidth[pointer] : 0) - gripWidth - inset * 2 - gap * (columns.length - 1) - fixedOthers(column.field) - leastColumn * sharesOthers(column.field);
    return { min, max: Math.max(min, Math.floor(isScroll ? widestScrolled : room)) };
  };
  const resize = (column: TableColumn, width: number, isDone: boolean) => {
    const given = allColumns.find(each => each.field === column.field)?.width ?? null;
    dragged.set({ ...dragged.value, [column.field]: { width, given } });
    if (isDone) onColumnResize?.({ field: column.field, width });
  };

  const directionOf = (column: TableColumn) => (sort && sort.field === column.field ? sort.direction : undefined);
  const heading = (column: TableColumn) => {
    const align = column.align ?? 'start';
    // Each cell is read with its heading, so a heading that only names its column is not read on its own.
    const direction = directionOf(column);
    let own = !column.sortable
      ? <text key={column.field} aria-hidden className={cx(r.heading.base, r.heading.align[align])}>{column.header}</text>
      : (
        <button key={column.field} role="columnheader" aria-label={column.header} aria-sort={direction} onClick={() => setSort(nextSort(column.field, sort))} data-testid={testId && `${testId}-sort-${column.field}`} className={cx(r.sortHeading.base, r.sortHeading.align[align])}>
          <text className={cx(r.heading.base, direction && r.heading.sorted)}>{column.header}</text>
          <Glyph name={direction === 'descending' ? 'arrow-down' : direction === 'ascending' ? 'arrow-up' : 'sort'} className={cx(r.sortMark.base, direction ? r.sortMark.on : r.sortMark.off)} />
        </button>
      );
    if (column.resizable && resizing) {
      const { min, max } = boundsOf(column);
      const width = typeof column.width === 'number' ? column.width : Math.round(headingBoxes.of(column.field).value?.width ?? min);
      own = (
        <view key={column.field} onLayout={headingBoxes.of(column.field).report} className={r.resize.heading}>
          {own}
          <ColumnEdge header={column.header} width={width} min={min} max={max} onResize={(next, isDone) => resize(column, next, isDone)} testId={testId && `${testId}-resize-${column.field}`} />
        </view>
      );
    }
    // Held in a box of its own: a text box cannot center itself in the height it stretches to, and a sort button's hover tint is not opaque.
    return column === columns[0] && firstHeld ? <view key={column.field} style={pin?.at} className={firstHeld}>{own}</view> : own;
  };
  // Without its own scroll the heading holds to the scroll around the table, if there is one.
  const isSticky = maxHeight === undefined;
  // The line under the headings: the headings' own, or the one around the bar, the summaries and them.
  const edge = cx(r.header.line, isSticky && r.header.sticky);

  // Over the headings: the checked rows' count and actions while any are checked, and the Columns menu.
  const hideable = allColumns.filter(column => column.hideable);
  const setHidden = (field: string, isShown: boolean) => {
    const next = allColumns.filter(column => (column.field === field ? !isShown : hidden.has(column.field))).map(column => column.field);
    if (hiddenColumns === undefined) localHidden.set(next);
    onHiddenColumnsChange?.(next);
  };
  const columnMenu = hideable.length > 0 && (
    <Menu label={liuliText('@liuli.table.columns')} items={hideable.map(column => ({
      type: 'checkbox' as const,
      id: column.field,
      label: column.header,
      value: !hidden.has(column.field),
      // The last column shown cannot go.
      disabled: !hidden.has(column.field) && visible.length === 1,
      onChange: (isShown: boolean) => setHidden(column.field, isShown),
      'data-testid': testId && `${testId}-column-${column.field}`,
    }))}>
      <Button variant="ghost" size="sm" startIcon="sliders" label={liuliText('@liuli.table.columns')} data-testid={testId && `${testId}-columns`} />
    </Menu>
  );
  const isBulk = isMulti && bulkActions !== undefined && bulkActions.length > 0 && checkedRows.length > 0 && !loading;
  const toolbar = (isBulk || columnMenu) && (
    <view className={cx(r.toolbar.base, r.inset.full)}>
      {isBulk && (
        <view role="toolbar" aria-label={liuliText('@liuli.table.bulkActions')} data-testid={testId && `${testId}-bulk`} className={r.toolbar.bulk}>
          <text role="status" className={r.toolbar.count}>{liuliText('@liuli.table.checkedCount', { count: checkedRows.length })}</text>
          {bulkActions.map(action => (
            <Button key={action.label} size="sm" variant={action.variant === 'destructive' ? 'destructive' : 'tonal'} startIcon={action.icon} label={action.label} disabled={action.disabled}
              onClick={() => action.onClick([...checkedRows])} data-testid={testId && `${testId}-bulk-${action.label}`} />
          ))}
          <IconButton size="sm" icon="close" label={liuliText('@liuli.table.clearChecked')} onClick={() => onCheckedRowsChange?.([])} data-testid={testId && `${testId}-bulk-clear`} />
        </view>
      )}
      {columnMenu && <view className={r.toolbar.end}>{columnMenu}</view>}
    </view>
  );
  const hasTop = hasSummary || Boolean(toolbar);
  const headings = (
    <view aria-hidden={(!sortable && !resizing) || undefined} style={tracks} className={cx(r.header.base, isSplit ? r.header.grow : !hasTop && edge, r.header.density[density], sides)}>
      {columns.map(heading)}
    </view>
  );
  const header = isSplit ? <view className={cx(!hasTop && edge, r.header.select)}>{selectAll}{headings}{hasMoreButton && <view className={moreSlot} />}{gripSlot}</view> : headings;
  const summaryText = (text: string, className?: string) => <text aria-hidden dir={dataDirection(text)} className={cx(r.summary.text, className)}>{text}</text>;
  // The summaries sit under the headings and go with them; each is read with its column's heading.
  const summaries = hasSummary && (
    isStacked
      ? (
        <view role="row" aria-label={liuliText('@liuli.table.summary')} className={cx(r.summary.stacked, r.inset.full)}>
          {columns.map(column => column.summary && (
            <view key={column.field} role="gridcell" aria-label={`${column.header}: ${column.summary(rows)}`} className={r.summary.pair}>
              <text aria-hidden className={r.pairHeading.base}>{column.header}</text>
              {summaryText(column.summary(rows))}
            </view>
          ))}
        </view>
      )
      : (
        <view role="row" aria-label={liuliText('@liuli.table.summary')} className={cx(isSplit && r.header.select)}>
          {hasLead && <view style={selectDrawn !== undefined ? { width: selectDrawn } : undefined} className={cx(r.select.base, selectHeld)}>{leadSpacer}{isMulti && <view className={checkboxRecipe.box.size.sm} />}</view>}
          <view style={tracks} className={cx(r.summary.base, isSplit && r.header.grow, r.header.density[density], sides)}>
            {columns.map(column => (
              <view key={column.field} {...(column.summary ? { role: 'gridcell' as const, 'aria-label': `${column.header}: ${column.summary(rows)}` } : {})} style={column === columns[0] ? pin?.at : undefined} className={cx(r.cell.base, r.cell.align[column.align ?? 'start'], column === columns[0] && firstHeld)}>
                {column.summary && summaryText(column.summary(rows), r.text.align[column.align ?? 'start'])}
              </view>
            ))}
          </view>
          {hasMoreButton && <view className={moreSlot} />}
          {gripSlot}
        </view>
      )
  );
  // Stacked there are no headings to press: a menu picks the column, a button beside it turns the order round.
  const sortableColumns = columns.filter(column => column.sortable);
  const active = sortableColumns.find(column => column.field === sort?.field);
  const sortBar = (sortable || isMulti) && (
    <view className={cx(r.sortBar.base, isMulti ? r.inset.select : r.inset.full)}>
      {isMulti && selectAll}
      {sortable && <view role="group" aria-label={liuliText('@liuli.sort')} className={r.sortGroup.base}>
      <Menu label={liuliText('@liuli.sort')} items={[{
        type: 'radio',
        value: active?.field ?? '',
        onChange: field => setSort(field ? { field, direction: sort?.direction ?? 'ascending' } : null),
        options: [{ value: '', label: liuliText('@liuli.sortNone') }, ...sortableColumns.map(column => ({ value: column.field, label: column.header }))],
      }]}>
        <Button variant="ghost" size="sm" edge="start" startIcon="sort" endIcon="chevron-down" label={active?.header ?? liuliText('@liuli.sort')} data-testid={testId && `${testId}-sort`} />
      </Menu>
      {active && sort && (
        <IconButton size="sm" icon={sort.direction === 'descending' ? 'arrow-down' : 'arrow-up'}
          label={liuliText(sort.direction === 'descending' ? '@liuli.sortAscending' : '@liuli.sortDescending')}
          onClick={() => setSort({ field: active.field, direction: sort.direction === 'descending' ? 'ascending' : 'descending' })}
          data-testid={testId && `${testId}-direction`} />
      )}
      </view>}
    </view>
  );

  // The rows' handlers as stand-ins for the newest: an inline handler leaves the rows reusable.
  const newest = useRef({ onRowClick, toggle, expand, onLoadRowChildren });
  newest.current = { onRowClick, toggle, expand, onLoadRowChildren };
  const rowHandlers = useRef({
    click: (key: string) => newest.current.onRowClick?.(key),
    check: (key: string, isOn: boolean) => newest.current.toggle(key, isOn),
    expand: (key: string) => newest.current.expand(key),
  }).current;
  const look: RowLook = {
    isStacked, tracks, pin, density, isSplit, isMulti, hasLead, hasDisclosure, isTree, isPressable: onRowClick !== undefined, pointer, testId,
    detailWidth: isScroll ? boxWidth - 2 : undefined,
  };
  const { onReorder, status: reorderStatus } = useReorder(rows.length, isReorderable ? ownReorder : undefined);
  const lineAt = (each: Line, index: number) => {
    if (each.kind === 'group') {
      return (
        <view key={each.key} role="row" data-testid={testId && `${testId}-group-${each.name}`} className={cx(r.group.base, r.inset.full)}>
          <view role="rowheader" aria-label={liuliText('@liuli.table.group', { group: each.name, count: each.count })} className={r.group.header}>
            <text aria-hidden className={r.group.label}>{each.name}</text>
            <text aria-hidden className={r.group.count}>{each.count}</text>
          </view>
        </view>
      );
    }
    if (each.kind === 'pending') {
      const { failure, row: parent, rowKey, depth } = each;
      const ask = () => {
        if (asked.has(each.key)) return;
        asked.add(each.key);
        newest.current.onLoadRowChildren?.(parent);
      };
      const id = testId && `${testId}-${rowKey}-${failure ? 'failure' : 'loading'}`;
      return (
        <view key={each.key} role="row" aria-level={depth} data-testid={id}>
          <view role="gridcell" onLayout={failure ? undefined : ask} style={{ paddingInlineStart: (depth - 1) * levelIndent }}
            className={cx(r.childLine.base, hasLead ? r.inset.afterSelect : r.inset.full)}>
            {failure
              ? <>
                  <text role="alert" className={r.childLine.text}>{failure.error}</text>
                  {failure.onRetry && <Button label={retryLabel} size="sm" width="content" onClick={failure.onRetry} data-testid={id && `${id}-retry`} />}
                </>
              : <>
                  <SpinnerMark className={r.moreRow.spinner} />
                  <text role="status" className={r.childLine.text}>{liuliText('@liuli.table.loadingRows')}</text>
                </>}
          </view>
        </view>
      );
    }
    const { row, key, depth, isBranch, loading } = each;
    const isExpanded = expanded.has(key);
    const detail = isTree ? null : renderRowDetail?.(row) ?? null;
    return (
      <TableRowView key={key} row={row} rowKey={key} columns={columns} look={look} selected={selectedKey === key} isChecked={isMulti && checked.has(key)}
        items={rowMenu ? steadyEntries(key, rowMenu(row)) : []} hasMoreButton={hasMoreButton} gripLabel={onReorder && reorderLabel(index)} handlers={rowHandlers}
        depth={depth} disclosure={isTree ? (isBranch ? 'children' : 'none') : detail !== null ? 'detail' : 'none'} isExpanded={isExpanded} loading={loading} detail={isExpanded ? detail : null} />
    );
  };

  // Settles when the load does, so the list holds its end report until then.
  const loadMore = (timeStamp: number): Promise<void> | undefined => {
    if (!loadMoreAction || more.value === 'loading') return;
    const order = new AbortController();
    inFlight.current = order;
    const signal = AbortSignal.any([lifetime, order.signal]);
    more.set('loading');
    const failed = (error: unknown) => {
      // A cancel is never a failure, whoever cancels; an abort of ours has already moved the table on.
      if (signal.aborted) return;
      if (isLxError(error, 'E_ABORT')) { more.set('idle'); return; }
      reportFailure('Table', label, error);
      // A cell holds JSON: a thrown LxError is kept as its code and message.
      failure.set(isLxError(error) ? { name: error.name, code: error.code, message: error.message } : null);
      more.set('failed');
    };
    const result = runAction(loadMoreAction, { signal, timeStamp });
    if (!result) { more.set('idle'); return; }
    return result.then(
      outcome => {
        if (isFailedOutcome(outcome)) failed(outcome.error);
        else if (!signal.aborted) more.set('idle');
      },
      failed,
    );
  };
  const hasEnd = loadMoreAction !== undefined && (hasMore || more.value === 'failed');
  const endKey = 'lx-table-more';
  const endRow = (
    <view className={cx(r.moreRow.base, sides)}>
      {more.value === 'failed'
        ? <>
            <text role="alert" className={r.moreRow.text}>{errorText(failure.value, liuliText('@liuli.table.loadMoreFailed'))}</text>
            <Button label={retryLabel} size="sm" width="content" onClick={event => loadMore(event.timeStamp)} data-testid={testId && `${testId}-more-retry`} />
          </>
        : <>
            <SpinnerMark className={r.moreRow.spinner} />
            <text role="status" className={r.moreRow.text}>{liuliText('@liuli.table.loadingMore')}</text>
          </>}
    </view>
  );

  // Placeholder rows keep the table's shape: a bar per column, varied in width, the number's at the end.
  const placeholders = Array.from({ length: loadingRows }, (_, row) => (
    <view key={String(row)} className={isSplit ? r.selectable.base : r.rowgroup.base}>
      {hasLead && <view className={r.select.base}>{leadSpacer}{isMulti && <Skeleton shape="block" className={cx(checkboxRecipe.box.size.sm, r.loading.box)} />}</view>}
      {isStacked
        ? (
          <view className={cx(r.block.base, sides, r.block.density[density], isSplit && r.selectable.rest)}>
            <view className={isLarge ? r.lead.large : r.lead.base}>
              <view className={r.leadCell.base}><Skeleton className={r.loading.width[barWidths[row % barWidths.length]]} /></view>
              {figure && <Skeleton className={isLarge ? r.loading.figureUnder : r.loading.figure} />}
            </view>
            {rest.length > 0 && <Skeleton textSize="footnote" className={r.loading.width[barWidths[(row + 1) % barWidths.length]]} />}
          </view>
        )
        : (
          <view style={tracks} className={cx(line, isSplit && r.selectable.rest)}>
            {columns.map((column, at) => (
              <view key={column.field} className={r.cell.base}>
                <Skeleton className={column.align === 'end' ? r.loading.end : r.loading.width[barWidths[(row + at) % barWidths.length]]} />
              </view>
            ))}
          </view>
        )}
      {hasMoreButton && <view className={moreSlot} />}
      {gripSlot}
    </view>
  ));

  const content = (
    <>
      {loading && <SkeletonGroup label={liuliText('@liuli.loadingNamed', { name: label })} className={cx(r.body.base, r.loading.group)}>{placeholders}</SkeletonGroup>}
      {!loading && error === undefined && rows.length > 0 && (maxHeight === undefined
        ? <view onReorder={onReorder} className={r.body.base}>{lines.map(lineAt)}</view>
        // Capped, only the rows near the screen are built, so a long table scrolls as lightly as a short one.
        : <List
            role="group"
            onReorder={onReorder}
            items={hasEnd ? [...lines, null] : lines}
            getKey={(each, index) => (index < lines.length ? lines[index].key : endKey)}
            renderItem={(each, index) => (each === null
              // Not a place in `rows`: it never moves, and no row goes after it.
              ? <view reorderFixed data-testid={testId && `${testId}-more`} className={r.body.row}>{endRow}</view>
              : <view className={cx(r.body.row, (index < lines.length - 1 || hasEnd) && r.body.divided)}>{lineAt(each, index)}</view>)}
            // At the end, and again after rows arrive while still there, asks for the next rows; a failure waits for its retry.
            scrollEdgeAction={loadMoreAction && (event => event.edge === 'end' && event.at && hasMore && more.value === 'idle' ? loadMore(event.timeStamp) : undefined)}
            style={{ maxHeight }}
            className={r.body.list}
          />)}
    </>
  );

  return (
    <view ref={box} role="grid" aria-label={label} aria-busy={loading || more.value === 'loading' || undefined} data-testid={testId} {...dataOf(attributes)} className={cx(r.root.base, className)}>
      {/* Stacked, every field is beside its own heading or needs none. */}
      {isScroll
        ? <>{toolbar}<scroll className={r.scroll.base}><view style={{ width: scrollWidth }} className={r.scroll.content}>{hasSummary ? <view className={edge}>{header}{summaries}</view> : header}{content}</view></scroll></>
        : <>{isStacked ? <>{toolbar}{sortBar}{summaries}</> : hasTop ? <view className={edge}>{toolbar}{header}{summaries}</view> : header}{content}</>}
      {reorderStatus}
      {!loading && error !== undefined && (
        // A mark and a way on, so a failure reads as a state the table is in, not as no rows.
        <view className={r.failure.base}>
          <Glyph name="error" side={20} className={r.failure.icon} />
          <text role="alert" className={r.failure.message}>{error}</text>
          {onRetry !== undefined && (
            <view className={r.failure.action}>
              <Button label={retryLabel} size="sm" width="content" onClick={onRetry} data-testid={testId && `${testId}-retry`} />
            </view>
          )}
        </view>
      )}
      {!loading && error === undefined && rows.length === 0 && emptyLabel !== undefined && (
        <view className={r.empty.base}>
          <text className={r.empty.label}>{emptyLabel}</text>
          {emptyHint !== undefined && <text className={r.empty.hint}>{emptyHint}</text>}
        </view>
      )}
      <view aria-hidden className={r.measure.base}>
        <text ref={measured} className={r.measure.sample}>{sample}</text>
        {columns.map(column => isFigure(column) && <text key={column.field} onLayout={figureBoxes.of(column.field).report} className={r.measure.sample}>{longestText(column)}</text>)}
      </view>
    </view>
  );
}

/** A resizable heading's end edge: a pointer drags it, the arrow keys step it, and a reader adjusts it. */
function ColumnEdge({ header, width, min, max, onResize, testId }: {
  header: string;
  width: number;
  min: number;
  max: number;
  /** With the width now, and whether the drag or step has ended. */
  onResize: (width: number, isDone: boolean) => void;
  testId: string | undefined;
}) {
  const env = useEnv();
  const grab = useLocal<{ x: number; width: number } | null>(null);
  const isOver = useLocal(false);
  const fitted = (next: number) => Math.round(Math.min(max, Math.max(min, next)));
  // The end edge moves toward the end as the column widens; in right-to-left the end is on the left.
  const outward = env.direction === 'rtl' ? -1 : 1;
  const onPointer = (event: PointerInputEvent) => {
    const { phase } = event;
    if (phase === 'hover') return isOver.value ? undefined : isOver.set(true);
    if (phase === 'leave') return isOver.set(false);
    if (phase === 'down') return grab.set({ x: event.pageX, width });
    const from = grab.value;
    if (!from) return;
    if (phase === 'move') return onResize(fitted(from.width + outward * (event.pageX - from.x)), false);
    grab.set(null);
    // A canceled drag puts the column back; a release keeps it where the pointer let go.
    if (phase === 'cancel') return onResize(from.width, false);
    if (phase === 'up') onResize(fitted(from.width + outward * (event.pageX - from.x)), true);
  };
  const onAdjust = ({ direction }: AdjustEvent) => onResize(fitted(width + (direction === 'increment' ? resizeStep : -resizeStep)), true);
  return (
    <view onPointer={onPointer} onAdjust={onAdjust} pointerAxis="x" aria-label={liuliText('@liuli.table.resizeColumn', { column: header })}
      aria-valuenow={width} aria-valuemin={min} aria-valuemax={max} data-testid={testId} className={r.resize.handle}>
      <view className={cx(r.resize.line, r.resize.state[grab.value ? 'held' : isOver.value ? 'hover' : 'rest'])} />
    </view>
  );
}

interface RowLook {
  isStacked: boolean;
  tracks: { gridTemplateColumns: string };
  /** Scrolling sideways: how the first column and the lead cell before it are held. */
  pin?: { select: string; first: string; at?: { insetInlineStart: number } };
  density: Density;
  isSplit: boolean;
  isMulti: boolean;
  /** A cell before the row's grid: its disclosure, its checkbox, or both. */
  hasLead: boolean;
  hasDisclosure: boolean;
  isTree: boolean;
  isPressable: boolean;
  pointer: 'fine' | 'coarse';
  testId: string | undefined;
  /** Scrolling sideways: the table's width, which an expanded row's details keep. */
  detailWidth: number | undefined;
}

/** One row: a component of its own, so a table that renders again reuses the rows whose data and state stand. */
function TableRowView({ row, rowKey: key, columns, look, selected, isChecked, items, hasMoreButton, gripLabel, handlers, depth, disclosure, isExpanded, loading, detail }: {
  row: TableRow;
  rowKey: string;
  columns: readonly TableColumn[];
  look: RowLook;
  selected: boolean;
  isChecked: boolean;
  items: readonly MenuEntry[];
  hasMoreButton: boolean;
  /** With `onReorder`: the row's grip, named so. */
  gripLabel: string | undefined;
  handlers: { click: (key: string) => void; check: (key: string, isOn: boolean) => void; expand: (key: string) => void };
  /** Its level, 1 at the top. */
  depth: number;
  /** What its disclosure shows: its details, its own rows, or nothing, keeping the room. */
  disclosure: 'detail' | 'children' | 'none';
  isExpanded: boolean;
  /** Open while its rows load. */
  loading: boolean;
  /** Drawn under the row while it is expanded. */
  detail: Child | null;
}) {
  const { isStacked, tracks, pin, density, isSplit, isMulti, hasLead, hasDisclosure, isTree, isPressable, pointer, testId, detailWidth } = look;
  // Held cells are opaque, so the columns scrolling under them do not show through.
  const heldTint = selected || isChecked ? r.pin.selected : r.pin.rest;
  const firstHeld = pin && cx(pin.first, heldTint);
  const lead = columns[0];
  const figure = [...columns].reverse().find(column => column !== lead && column.align === 'end');
  const rest = columns.filter(column => column !== lead && column !== figure);
  const sides = hasLead ? r.inset.afterSelect : r.inset.full;
  const line = cx(r.row.base, sides, r.row.density[density]);
  const moreSlot = cx(r.more.base, r.more.pointer[pointer]);
  // A level sets the first field in; the other columns keep their place.
  const indent = isTree && depth > 1 ? { paddingInlineStart: (depth - 1) * levelIndent } : undefined;
  const drawn = (column: TableColumn, isRead: boolean, className: string) => {
    // Stacked, the record's lines are set in instead.
    const style = column === lead && !isStacked ? indent : undefined;
    if (column.renderCell) {
      return <view aria-hidden={isRead || undefined} style={style} className={cx(r.custom.base, r.custom.align[column.align ?? 'start'])}>{column.renderCell(row)}</view>;
    }
    const text = textOf(row, column);
    const words = <text aria-hidden={isRead || undefined} dir={dataDirection(text)} className={className}>{text}</text>;
    // Around the text: its own start may be the page's end.
    return style ? <view style={style}>{words}</view> : words;
  };
  const read = (column: TableColumn, isRead: boolean) => (isRead ? { role: 'gridcell' as const, 'aria-label': `${column.header}: ${textOf(row, column)}` } : {});
  const cells = (isRead: boolean) => (!isStacked
    ? columns.map(column => (
      <view key={column.field} {...read(column, isRead)} style={column === columns[0] ? pin?.at : undefined} className={cx(r.cell.base, !column.renderCell && r.cell.align[column.align ?? 'start'], column === columns[0] && firstHeld)}>
        {drawn(column, isRead, cx(r.text.base, r.text.align[column.align ?? 'start']))}
      </view>
    ))
    : [
      <view key="lead" style={indent} className={r.lead.base}>
        {lead && <view {...read(lead, isRead)} className={r.leadCell.base}>{drawn(lead, isRead, cx(r.text.base, r.text.lead))}</view>}
        {figure && <view {...read(figure, isRead)} className={cx(r.figure.base, !figure.renderCell && r.cell.align.end)}>{drawn(figure, isRead, cx(r.text.base, r.text.align.end))}</view>}
      </view>,
      rest.length > 0 && (
        <view key="rest" style={indent} className={r.pairs.base}>
          {rest.map(column => (
            <view key={column.field} {...read(column, isRead)} className={cx(r.pair.base, column.renderCell ? r.pair.custom : r.pair.text)}>
              <text aria-hidden={isRead || undefined} className={r.pairHeading.base}>{column.header}</text>
              {drawn(column, isRead, r.pairValue.base)}
            </view>
          ))}
        </view>
      ),
    ]);
  const shape = isStacked ? { className: cx(r.block.base, sides, r.block.density[density]) } : { style: tracks, className: line };
  const rowId = testId === undefined ? undefined : `${testId}-${key}`;
  const name = lead ? textOf(row, lead) : key;
  const grows = isSplit && r.selectable.rest;
  const body = isPressable
    ? (
      // One cell spanning the row, read as its fields in order: a grid's row holds cells, not a bare button.
      <button role="gridcell" aria-label={columns.map(column => `${column.header}: ${textOf(row, column)}`).join(', ')} aria-selected={selected} onClick={() => handlers.click(key)} data-testid={rowId}
        {...shape} className={cx(shape.className, grows, r.row.pressable, selected ? r.row.selected : r.row.idle)}>
        {cells(false)}
      </button>
    )
    : <view data-testid={rowId} {...shape} className={cx(shape.className, grows)}>{cells(true)}</view>;
  if (!isSplit && items.length === 0) return isPressable ? <view role="row" className={r.rowgroup.base}>{body}</view> : <view role="row" data-testid={rowId} {...shape}>{cells(true)}</view>;
  const toggle = disclosure === 'none'
    ? <view className={r.disclosure.slot} />
    : (
      <button aria-expanded={isExpanded} aria-label={liuliText(disclosure === 'detail' ? '@liuli.table.rowDetails' : '@liuli.table.rowChildren', { row: name })}
        onClick={() => handlers.expand(key)} data-testid={rowId && `${rowId}-expand`} className={r.disclosure.base}>
        <Glyph name="chevron-down" className={cx(r.chevron.base, !isExpanded && r.chevron.closed)} />
      </button>
    );
  const own = (
    <view key={key} role="row" aria-level={isTree ? depth : undefined} aria-busy={loading || undefined} className={cx(isSplit ? r.selectable.base : r.rowgroup.base, isChecked && r.selectable.checked)}>
      {hasLead && (
        <view className={cx(r.select.base, pin && cx(pin.select, heldTint))}>
          {hasDisclosure && toggle}
          {isMulti && (
            <Checkbox label={liuliText('@liuli.selectRow', { row: name })} labelHidden size="sm" value={isChecked}
              onChange={isOn => handlers.check(key, isOn)} data-testid={rowId && `${rowId}-select`} />
          )}
        </view>
      )}
      {items.length > 0 ? <Menu openOn="context" label={name} items={items} className={cx(grows || r.rowgroup.base)} data-testid={rowId && `${rowId}-menu`}>{body}</Menu> : body}
      {hasMoreButton && (
        <view className={moreSlot}>
          {items.length > 0 && (
            <Menu label={name} size="sm" items={items}>
              <IconButton icon="more" size="sm" label={liuliText('@liuli.table.rowActions', { row: name })} data-testid={rowId && `${rowId}-more`} />
            </Menu>
          )}
        </view>
      )}
      {gripLabel !== undefined && <ReorderGrip label={gripLabel} data-testid={rowId && `${rowId}-grip`} />}
    </view>
  );
  if (detail === null) return own;
  // The details go with their row: under it, inside the same divider, set in to where the row's fields start.
  return (
    <view key={key} className={r.rowgroup.base}>
      {own}
      <view role="row" style={detailWidth === undefined ? undefined : { width: detailWidth }} className={cx(r.selectable.base, detailWidth !== undefined && cx(r.detail.held, pin && r.pin.rest))}>
        {hasLead && <view className={r.select.base}>{hasDisclosure && <view className={r.disclosure.slot} />}{isMulti && <view className={checkboxRecipe.box.size.sm} />}</view>}
        <view role="gridcell" data-testid={rowId && `${rowId}-detail`} className={cx(r.detail.base, sides, r.selectable.rest)}>
          {detail}
        </view>
      </view>
    </view>
  );
}

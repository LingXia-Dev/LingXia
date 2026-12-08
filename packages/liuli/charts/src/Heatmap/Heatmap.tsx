import { cx, useLocal, useView, type Local, type PointerInputEvent, type VectorPath } from '@lingxia/view';
import { liuliText } from '@liulidesign/core/internal/text';
import { Chart, ChartReadout, type ChartColor, type ChartLegendPosition, type ChartCategoryField, type ChartNumberField, type ChartRecord, type ChartRow, type ChartSize, type ChartSummarize } from '../Chart/Chart';
import { colorOf, numberIn, numberOf, roleOf, seriesFacts, textOf, type ChartNaming } from '../internal/data';
import { summarize as summarizeFacts } from '../summary';
import { heatmapRecipe as r } from './Heatmap.recipe';

export type HeatmapLayout<Row> =
  | {
      /** The field that names each column: an hour, a week. Columns run in the order their names first appear. */
      x: ChartCategoryField<Row>;
      /** The field that names each row of cells: a weekday, a team. Rows run in the order their names first appear. */
      y: ChartCategoryField<Row>;
      dateField?: never;
    }
  | {
      /**
       * Lays the cells out as a calendar of days: the field holds a day as `YYYY-MM-DD`; each column is a week starting on
       * the user's first weekday, each row a weekday, from the first day given to the last.
       */
      dateField: ChartCategoryField<Row>;
      x?: never;
      y?: never;
    };

/** `Row` is the app's own record type, so the fields named are its own and a typo fails to compile. */
export type HeatmapProps<Row extends ChartRecord<Row> = ChartRow> = ChartNaming & HeatmapLayout<Row> & {
  /** One row per cell; a cell without a row, or without a number, is drawn empty. */
  rows: readonly Row[];
  /** The field that holds each cell's number. */
  valueField: ChartNumberField<Row>;
  description?: string;
  /** Turns a number into the text shown and read. By default the number as the page's language writes it, grouped (`Intl.NumberFormat`). */
  formatValue?: (value: number) => string;
  /** Writes the summary a screen reader hears from the chart's facts. By default, sentences in the page's language (`@liulidesign/charts/summary`). */
  summarize?: ChartSummarize;
  /** How many shades the values are sorted into, from the lightest to the full colour. @default 5 */
  steps?: number;
  /** The colour whose shades the cells take. @default 1 */
  color?: ChartColor;
  /** Where the key "Less … More", naming each shade's range, goes. @default 'bottom' */
  legendPosition?: ChartLegendPosition;
  /** The chosen cell's key: `x|y` for a matrix, the day for a calendar. It is outlined and read out. */
  value?: string | null;
  /** Makes a tap on a cell choose it; runs with its key, or `null` when the chosen one is tapped again. */
  onChange?: (key: string | null) => void;
  /** Where the choice starts when the chart keeps it itself: give this instead of `value`; `onChange` still hears each choice. */
  defaultValue?: string | null;
  /** A View-local cell holding the chosen key, read and written instead of `value` with `onChange`; `onChange` still hears each choice. */
  bind?: Local<string | null>;
  /** @default 'md' */
  size?: ChartSize;
  /** @default false */
  isLoading?: boolean;
  error?: string;
  /** What to say when no cell has a number. Defaults to "No data" in the page's language. */
  emptyLabel?: string;
  /** A second, quieter line under `emptyLabel`: what to do next. */
  emptyHint?: string;
  /** With `error`: tries again. */
  onRetry?: () => void;
  /** The words on the retry button. Defaults to "Try again" in the page's language. */
  retryLabel?: string;
  className?: string;
  /** On the chart; the cells are `<id>-cells`. */
  'data-testid'?: string;
};

interface Cell { key: string; column: number; row: number; amount: number; name: string }

// Each cell is 10 units with a 1.6-unit gutter: the gaps read as a grid without lines.
const unit = 10;
const gutter = 1.6;
const day = 86400000;
// The shades' alphas, lightest first, by how many there are.
const alphaOf = (step: number, count: number) => Math.round(18 + (82 * step) / Math.max(1, count - 1));
const round = (value: number) => Math.round(value * 100) / 100;
const square = (cell: Cell) => `M${round(cell.column * unit + gutter / 2)} ${round(cell.row * unit + gutter / 2)}h${unit - gutter}v${unit - gutter}h${gutter - unit}Z`;
const dayOf = (text: string) => (/^\d{4}-\d{2}-\d{2}$/.test(text) ? Date.parse(`${text}T00:00:00Z`) : NaN);
// 1970-01-01 was a Thursday; 0 is Sunday, as JS counts.
const weekdayOf = (at: number) => (((Math.floor(at / day) + 4) % 7) + 7) % 7;
/** A UTC midnight's year, month and day, without a Date in render. */
function civil(at: number): [number, number, number] {
  const z = Math.floor(at / day) + 719468;
  const era = Math.floor(z / 146097);
  const doe = z - era * 146097;
  const yoe = Math.floor((doe - Math.floor(doe / 1460) + Math.floor(doe / 36524) - Math.floor(doe / 146096)) / 365);
  const doy = doe - (365 * yoe + Math.floor(yoe / 4) - Math.floor(yoe / 100));
  const mp = Math.floor((5 * doy + 2) / 153);
  const month = mp < 10 ? mp + 3 : mp - 9;
  return [yoe + era * 400 + (month <= 2 ? 1 : 0), month, doy - Math.floor((153 * mp + 2) / 5) + 1];
}
const isoOf = (at: number) => civil(at).map((part, index) => String(part).padStart(index === 0 ? 4 : 2, '0')).join('-');

/** A number for each pair of two categories, or for each day, as cells shaded by how large it is. */
export function Heatmap<Row extends ChartRecord<Row>>(props: HeatmapProps<Row>) {
  const {
    rows, valueField, label: ownLabel, title, description, formatValue: format, summarize, steps: stepCount = 5, color = 1, legendPosition = 'bottom',
    value, onChange, defaultValue, bind, size = 'md', isLoading = false, error, emptyLabel, emptyHint, onRetry, retryLabel, className, 'data-testid': testId,
  } = props;
  const label = (ownLabel ?? title) as string;
  const own = useLocal<string | null>(defaultValue ?? null);
  const isOwn = value === undefined && defaultValue !== undefined;
  const selectedKey = bind ? bind.value : isOwn ? own.value : value;
  const onSelect = bind ? (key: string | null) => { bind.set(key); onChange?.(key); } : isOwn ? (key: string | null) => { own.set(key); onChange?.(key); } : onChange;
  const { env } = useView();
  const formatValue = format ?? numberIn(env.language);
  const data = rows as readonly ChartRow[];
  const steps = Math.max(2, Math.min(9, Math.floor(stepCount)));

  // Where each cell sits, and the names along each edge; a calendar's from its days.
  const layout = (() => {
    if (props.dateField !== undefined) {
      const field = props.dateField as string;
      const days = data.map(row => ({ at: dayOf(textOf(row, field)), text: textOf(row, field), amount: numberOf(row, valueField) })).filter(each => Number.isFinite(each.at));
      if (days.length === 0) return { cells: [] as Cell[], columns: 0, rowNames: [] as string[], columnNames: [] as string[], all: [] as Cell[] };
      const first = Math.min(...days.map(each => each.at));
      const last = Math.max(...days.map(each => each.at));
      // 1 Monday … 7 Sunday, as the environment counts; a JS day is 0 for Sunday.
      const firstWeekday = (env.firstWeekday ?? 1) % 7;
      const lead = (weekdayOf(first) - firstWeekday + 7) % 7;
      const start = first - lead * day;
      const columns = Math.floor((last - start) / day / 7) + 1;
      const long = new Intl.DateTimeFormat(env.language, { dateStyle: 'medium', timeZone: 'UTC' });
      const month = new Intl.DateTimeFormat(env.language, { month: 'short', timeZone: 'UTC' });
      const weekday = new Intl.DateTimeFormat(env.language, { weekday: 'short', timeZone: 'UTC' });
      const amounts = new Map(days.map(each => [each.at, each]));
      const all: Cell[] = [];
      for (let at = first; at <= last; at += day) {
        const index = Math.round((at - start) / day);
        const given = amounts.get(at);
        const text = given?.text ?? isoOf(at);
        all.push({ key: text, column: Math.floor(index / 7), row: index % 7, amount: given?.amount ?? NaN, name: long.format(at) });
      }
      // A month's name over the first week holding its first day; every other weekday named, the first among them.
      const columnNames = Array.from({ length: columns }, (_, column) => {
        const days = Array.from({ length: 7 }, (__, row) => start + (column * 7 + row) * day).filter(at => at >= first && at <= last);
        const opens = days.find(at => civil(at)[2] === 1) ?? (column === 0 ? days[0] : undefined);
        return opens === undefined ? '' : month.format(opens);
      });
      const rowNames = Array.from({ length: 7 }, (_, row) => (row % 2 === 0 ? weekday.format(start + row * day) : '\u00a0'));
      return { cells: all.filter(cell => Number.isFinite(cell.amount)), all, columns, rowNames, columnNames };
    }
    const [x, y] = [props.x as string, props.y as string];
    const columnNames: string[] = [];
    const rowNames: string[] = [];
    const all = data.map(row => {
      const [across, down] = [textOf(row, x), textOf(row, y)];
      if (!columnNames.includes(across)) columnNames.push(across);
      if (!rowNames.includes(down)) rowNames.push(down);
      return { key: `${across}|${down}`, column: columnNames.indexOf(across), row: rowNames.indexOf(down), amount: numberOf(row, valueField), name: `${down}, ${across}` };
    });
    return { cells: all.filter(cell => Number.isFinite(cell.amount)), all, columns: columnNames.length, rowNames, columnNames };
  })();
  const { cells, columns, rowNames, columnNames } = layout;
  const rowCount = rowNames.length;

  // Shades split the range evenly, from zero when nothing is below it.
  const amounts = cells.map(cell => cell.amount);
  const low = Math.min(0, ...amounts);
  const high = Math.max(low, ...amounts);
  const stepOf = (amount: number) => (high === low ? steps - 1 : Math.min(steps - 1, Math.floor(((amount - low) / (high - low)) * steps)));
  const bounds = Array.from({ length: steps }, (_, step) => [low + ((high - low) * step) / steps, low + ((high - low) * (step + 1)) / steps] as const);
  const role = roleOf(color);
  const chosen = cells.find(cell => cell.key === selectedKey);
  const filled = new Set(cells.map(cell => cell.key));
  const paths: VectorPath[] = rowCount === 0 ? [] : [
    { key: 'empty', d: layout.all.filter(cell => !filled.has(cell.key)).map(square).join('') || 'M0 0', fill: 'text/5' },
    ...bounds.map((_, step): VectorPath => ({
      key: `step-${step}`, d: cells.filter(cell => stepOf(cell.amount) === step).map(square).join('') || 'M0 0', fill: `${role}/${alphaOf(step, steps)}`,
    })),
    ...(chosen ? [{ key: 'chosen', d: square(chosen), fill: 'none', stroke: 'text', strokeWidth: 2, vectorEffect: 'non-scaling-stroke' } satisfies VectorPath] : []),
  ];
  const cellAt = (event: PointerInputEvent) => {
    if (!(event.width > 0) || !(event.height > 0) || columns === 0) return undefined;
    const [column, row] = [Math.floor((event.x / event.width) * columns), Math.floor((event.y / event.height) * rowCount)];
    return cells.find(cell => cell.column === column && cell.row === row);
  };
  const pointer = onSelect ? {
    pointerAxis: 'x' as const,
    onPointer: (event: PointerInputEvent) => {
      if (event.phase !== 'up') return;
      const cell = cellAt(event);
      if (cell) onSelect(cell.key === selectedKey ? null : cell.key);
    },
  } : {};
  const facts = seriesFacts(cells.map(cell => ({ name: cell.name, amount: cell.amount })), 'name', { field: 'amount', label: '' }, formatValue);
  const isCalendar = props.dateField !== undefined;
  return (
    <Chart
      label={label}
      title={title}
      description={description}
      summary={(summarize ?? summarizeFacts)({ kind: 'heatmap', count: cells.length, series: facts ? [facts] : [] })}
      size={isLoading || error !== undefined ? size : 'fit'}
      isLoading={isLoading}
      plotShape="block"
      error={error}
      onRetry={onRetry}
      retryLabel={retryLabel}
      emptyHint={emptyHint}
      isEmpty={cells.length === 0}
      emptyLabel={emptyLabel}
      className={className}
      data-testid={testId}
      readout={onSelect && <ChartReadout label={chosen?.name} values={chosen ? [{ text: formatValue(chosen.amount) }] : []} />}
      legendPosition={legendPosition}
      legend={(
        <view aria-hidden className={r.key.base}>
          <text className={r.keyLabel.base}>{liuliText('@liuli.chart.less')}</text>
          {bounds.map((_, step) => <view key={`step-${step}`} className={r.keySwatch.base} style={{ backgroundColor: `${role}/${alphaOf(step, steps)}` }} />)}
          <text className={r.keyLabel.base}>{liuliText('@liuli.chart.more')}</text>
        </view>
      )}
    >
      <view aria-hidden className={r.grid.base}>
        <view className={r.rowNames.base}>
          {rowNames.map((name, index) => <text key={`row-${index}`} className={r.rowName.base}>{name}</text>)}
        </view>
        <view className={cx(r.body.base, r.body.size[size])}>
          <view className={r.columnNames.base}>
            {columnNames.map((name, index) => <text key={`column-${index}`} className={cx(r.columnName.base, !isCalendar && r.columnName.centred)}>{name}</text>)}
          </view>
          <view className={r.cells.base} style={{ aspectRatio: Math.max(1, columns) / Math.max(1, rowCount) }}>
            <vector {...pointer} paths={paths} viewBox={[0, 0, Math.max(1, columns) * unit, Math.max(1, rowCount) * unit]} className={r.drawing.base}
              data-testid={testId === undefined ? undefined : `${testId}-cells`} />
          </view>
        </view>
      </view>
      {/* Every cell with a number, read row by row; the shades' ranges after them. */}
      <view role="list" aria-label={label} className={r.reading.base}>
        {cells.map(cell => {
          const words = `${cell.name}: ${formatValue(cell.amount)}`;
          if (!onSelect) return <text key={cell.key} role="listitem">{words}</text>;
          return (
            <view key={cell.key} role="listitem">
              <button aria-pressed={cell.key === selectedKey} onClick={() => onSelect(cell.key === selectedKey ? null : cell.key)}
                data-testid={testId === undefined ? undefined : `${testId}-cell-${cell.key}`}>{words}</button>
            </view>
          );
        })}
      </view>
    </Chart>
  );
}

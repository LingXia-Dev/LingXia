import { cx, useRef, type PointerInputEvent } from '@lingxia/view';
import { liuliText } from '@liulidesign/core/internal/text';
import { Slider } from '@liulidesign/core/Slider';
import type { ChartCategoryField, ChartNumberField, ChartRecord, ChartRow } from '../Chart/Chart';
import { numberOf, textOf } from '../data';
import { Sparkline } from '../Sparkline/Sparkline';
import { chartOverviewRecipe as r } from './ChartOverview.recipe';

/** `Row` is the app's own record type, so the fields named are its own and a typo fails to compile. */
export interface ChartOverviewProps<Row extends ChartRecord<Row> = ChartRow> {
  /** Every row, of which the chart beside it shows a window. */
  rows: readonly Row[];
  /** The field that names each row; the window's ends are read by it. */
  x: ChartCategoryField<Row>;
  /** The field drawn small. */
  y: ChartNumberField<Row>;
  /** Names the range for assistive tech: "Days shown". */
  label: string;
  /** The first and last row the chart shows, by index. */
  value: readonly [number, number];
  /** Runs as the window is dragged; the app shows `rows.slice(from, to + 1)`. */
  onChange: (value: readonly [number, number]) => void;
  /** The fewest rows the window keeps. @default 2 */
  minRows?: number;
  className?: string;
  /** On the range; its strip is `<id>-strip`. */
  'data-testid'?: string;
}

const percent = (share: number) => `${Math.round(share * 10000) / 100}%` as const;

/** A whole series small under a chart that shows part of it, with a range that sets the part: drag its ends to zoom, its middle to pan. */
export function ChartOverview<Row extends ChartRecord<Row>>({ rows, x, y, label, value, onChange, minRows = 2, className, 'data-testid': testId }: ChartOverviewProps<Row>) {
  const data = rows as readonly ChartRow[];
  const last = Math.max(0, data.length - 1);
  const [from, to] = [Math.max(0, Math.min(value[0], last)), Math.max(0, Math.min(value[1], last))];
  // Each row sits at its share of the strip, the first at its start and the last at its end.
  const share = (index: number) => (last > 0 ? index / last : 0);
  // A press on the strip and the window it found: dragging moves that window whole, keeping its span.
  const grab = useRef<{ x: number; from: number; to: number } | null>(null);
  const pan = (event: PointerInputEvent) => {
    if (event.phase === 'down') grab.current = event.width > 0 && last > 0 ? { x: event.x, from, to } : null;
    else if (event.phase === 'move' && grab.current) {
      const start = grab.current;
      const span = start.to - start.from;
      const next = Math.max(0, Math.min(last - span, start.from + Math.round(((event.x - start.x) / event.width) * last)));
      if (next !== from) onChange([next, next + span]);
    } else if (event.phase === 'up' || event.phase === 'cancel') grab.current = null;
  };
  const words = data.length ? liuliText('@liuli.chart.span', { from: textOf(data[from], x), to: textOf(data[to], x) }) : '';
  return (
    <view className={cx(r.root.base, className)}>
      <view aria-hidden onPointer={pan} pointerAxis="x" data-testid={testId === undefined ? undefined : `${testId}-strip`} className={r.strip.base}>
        <Sparkline values={data.map(row => numberOf(row, y))} label={label} variant="area" size="lg" />
        <view className={r.outside.base} style={{ left: 0, width: percent(share(from)) }} />
        <view className={r.outside.base} style={{ left: percent(share(to)), right: 0 }} />
        <view className={r.frame.base} style={{ left: percent(share(from)), width: percent(share(to) - share(from)) }} />
      </view>
      <Slider
        label={label}
        labelHidden
        valueLabel={words}
        min={0}
        max={last}
        step={1}
        minStepsBetweenThumbs={Math.max(1, minRows - 1)}
        value={[from, to]}
        onChange={onChange}
        thumbLabels={[liuliText('@liuli.chart.overviewStart'), liuliText('@liuli.chart.overviewEnd')]}
        data-testid={testId}
      />
    </view>
  );
}

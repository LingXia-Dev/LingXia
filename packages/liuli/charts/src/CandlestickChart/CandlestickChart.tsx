import { useLocal, useView, type Local, type PointerInputEvent, type VectorPath } from '@lingxia/view';
import { liuliText } from '@liulidesign/core/internal/text';
import { Chart, ChartReadout, type ChartCategoryField, type ChartNumberField, type ChartRecord, type ChartRow, type ChartSize, type ChartSummarize } from '../Chart/Chart';
import { CartesianPlot, CartesianXAxis, cartesianAxis, type CartesianAxis, type CartesianLabel } from '../internal/Cartesian';
import { keysOf, numberIn, numberOf, risingRoles, scaleFormat, seriesFacts, textOf, type ChartRisingTone, type ChartNaming } from '../internal/data';
import { box } from '../internal/geometry';
import { summarize as summarizeFacts } from '../summary';
import { candlestickChartRecipe as r } from './CandlestickChart.recipe';

/** Which colour a rising period takes: green, as in most markets, or red, as in China, Japan and Korea. */
export type CandlestickRisingTone = ChartRisingTone;

/** `Row` is the app's own record type, so the fields named are its own and a typo fails to compile. */
export type CandlestickChartProps<Row extends ChartRecord<Row> = ChartRow> = ChartNaming & {
  /** One row per period, oldest first. */
  rows: readonly Row[];
  /** The field that names each period, along the bottom: a date. */
  x: ChartCategoryField<Row>;
  openField: ChartNumberField<Row>;
  highField: ChartNumberField<Row>;
  lowField: ChartNumberField<Row>;
  closeField: ChartNumberField<Row>;
  /** The field of each period's volume, drawn as bars along the bottom on their own scale. */
  volumeField?: ChartNumberField<Row>;
  /** The key field for `value`. By default `x`. */
  keyField?: ChartCategoryField<Row>;
  description?: string;
  /** Turns a price into words: a currency, say. By default the number as the page's language writes it. */
  formatValue?: (value: number) => string;
  /** Turns a volume into words. By default the number, compact. */
  formatVolume?: (value: number) => string;
  summarize?: ChartSummarize;
  /** By default red in Chinese, Japanese and Korean pages, green elsewhere; a falling period takes the other. */
  risingTone?: CandlestickRisingTone;
  /** The chosen period's key: its open, high, low and close are read out. */
  value?: string | null;
  /** Makes a tap choose the period under it; runs with its key, or `null` when the chosen one is tapped again. */
  onChange?: (key: string | null) => void;
  defaultValue?: string | null;
  bind?: Local<string | null>;
  /** @default 'md' */
  size?: ChartSize;
  /** @default false */
  isLoading?: boolean;
  error?: string;
  emptyLabel?: string;
  emptyHint?: string;
  onRetry?: () => void;
  retryLabel?: string;
  className?: string;
  /** On the chart; the plot is `<id>-plot`, a period's reading `<id>-period-<key>`. */
  'data-testid'?: string;
};

// Categories labelled one by one up to this many; past it, every few.
const maxLabelled = 6;
// With volume, the prices keep the upper part of the plot and the volume bars this share at the foot.
const volumeShare = 0.2;
const round = (value: number) => Math.round(value * 100) / 100;

/** Each period's open, high, low and close as a candle: a body between open and close on a wick from low to high. */
export function CandlestickChart<Row extends ChartRecord<Row>>({
  rows, x, openField: open, highField: high, lowField: low, closeField: close, volumeField: volume, keyField, label: ownLabel, title, description, formatValue: givenFormat, formatVolume: givenVolume, summarize, risingTone,
  value, onChange, defaultValue, bind, size = 'md', isLoading = false, error, emptyLabel, emptyHint, onRetry, retryLabel, className, 'data-testid': testId,
}: CandlestickChartProps<Row>) {
  const label = (ownLabel ?? title) as string;
  const own = useLocal<string | null>(defaultValue ?? null);
  const isOwn = value === undefined && defaultValue !== undefined;
  const selectedKey = bind ? bind.value : isOwn ? own.value : value;
  const onSelect = bind ? (key: string | null) => { bind.set(key); onChange?.(key); } : isOwn ? (key: string | null) => { own.set(key); onChange?.(key); } : onChange;
  const { language } = useView().env;
  const data = rows as readonly ChartRow[];
  const keys = keysOf(data, keyField ?? x);
  const formatValue = givenFormat ?? numberIn(language);
  const [upRole, downRole] = risingRoles(language, risingTone);

  const candles = data.map(row => ({ open: numberOf(row, open), high: numberOf(row, high), low: numberOf(row, low), close: numberOf(row, close), volume: volume ? numberOf(row, volume) : NaN }));
  const whole = candles.map(candle => [candle.open, candle.high, candle.low, candle.close].every(Number.isFinite));
  const prices = candles.flatMap((candle, index) => (whole[index] ? [candle.low, candle.high] : []));
  const raw = cartesianAxis(prices, size === 'sm' || size === 'xs' ? 2 : 4, { pad: 0.04 });
  const lift = volume ? volumeShare : 0;
  // The price axis in the part of the plot above the volume.
  const price: CartesianAxis = { ...raw, share: (amount: number) => lift + (1 - lift) * raw.share(amount) };
  const volumes = candles.map(candle => candle.volume).filter(Number.isFinite);
  const largestVolume = Math.max(0, ...volumes);
  const scale = { axis: price, format: scaleFormat(language, price.ticks, undefined, givenFormat) };
  const count = data.length;
  const slot = count > 0 ? box / count : box;
  const centre = (index: number) => round((index + 0.5) * slot);
  const yOf = (amount: number) => round((1 - price.share(amount)) * box);
  const bodyHalf = Math.min(slot * 0.34, slot / 2 - 0.2);
  const chosen = keys.indexOf(selectedKey ?? '');

  const candle = (index: number) => {
    const { open: o, high: h, low: l, close: c } = candles[index];
    const [top, bottom] = [yOf(Math.max(o, c)), yOf(Math.min(o, c))];
    // A body never thinner than a hairline, so an unchanged period still shows its level.
    const flat = bottom - top < 0.4 ? 0.2 : 0;
    return {
      wick: `M${centre(index)} ${yOf(h)}V${yOf(l)}`,
      body: `M${round(centre(index) - bodyHalf)} ${round(top - flat)}H${round(centre(index) + bodyHalf)}V${round(bottom + flat)}H${round(centre(index) - bodyHalf)}Z`,
    };
  };
  const rising = data.map((_, index) => whole[index] && candles[index].close >= candles[index].open);
  const falling = data.map((_, index) => whole[index] && candles[index].close < candles[index].open);
  const group = (which: readonly boolean[], role: typeof upRole | typeof downRole, name: string): VectorPath[] => {
    const indices = which.flatMap((is, index) => (is ? [index] : []));
    if (!indices.length) return [];
    return [
      { key: `${name}-wicks`, d: indices.map(index => candle(index).wick).join(''), stroke: role, strokeWidth: 1.5, fill: 'none', vectorEffect: 'non-scaling-stroke' },
      { key: `${name}-bodies`, d: indices.map(index => candle(index).body).join(''), fill: role },
    ];
  };
  const volumePath: VectorPath[] = volume && largestVolume > 0 ? [{
    key: 'volume',
    d: candles.map((each, index) => {
      if (!Number.isFinite(each.volume)) return '';
      const top = round(box - (each.volume / largestVolume) * volumeShare * box * 0.9);
      return `M${round(centre(index) - bodyHalf)} ${box}V${top}H${round(centre(index) + bodyHalf)}V${box}Z`;
    }).join('') || 'M0 0',
    fill: 'text-muted/25',
  }] : [];
  const mark: VectorPath[] = chosen >= 0 ? [{ key: 'chosen', d: `M${centre(chosen)} 0V${box}`, stroke: 'text-muted', strokeWidth: 1, strokeDasharray: [3, 3], fill: 'none', vectorEffect: 'non-scaling-stroke' }] : [];
  const paths = [...volumePath, ...mark, ...group(rising, upRole, 'up'), ...group(falling, downRole, 'down')];

  const pointer = onSelect ? {
    pointerAxis: 'x' as const,
    onPointer: (event: PointerInputEvent) => {
      if (event.phase !== 'up' || !(event.width > 0) || count === 0) return;
      const index = Math.max(0, Math.min(count - 1, Math.floor((event.x / event.width) * count)));
      onSelect(keys[index] === selectedKey ? null : keys[index]);
    },
  } : {};
  const formatVolume = givenVolume ?? (volumes.length ? scaleFormat(language, [largestVolume], undefined, undefined) : numberIn(language));
  const words = (index: number) => {
    if (!whole[index]) return '–';
    const each = candles[index];
    return [
      liuliText('@liuli.chart.ohlc', { open: formatValue(each.open), high: formatValue(each.high), low: formatValue(each.low), close: formatValue(each.close) }),
      ...(Number.isFinite(each.volume) ? [liuliText('@liuli.chart.volume', { volume: formatVolume(each.volume) })] : []),
    ].join(', ');
  };
  const every = count > maxLabelled ? Math.ceil(count / maxLabelled) : 1;
  const labels: CartesianLabel[] = data.flatMap((row, index) => (index % every === 0 ? [{ share: (index + 0.5) / count, text: textOf(row, x), isCentred: true }] : []));
  const facts = seriesFacts(data, x, { field: close as string, label: '' }, formatValue);
  const picked = chosen >= 0 && whole[chosen] ? candles[chosen] : undefined;

  return (
    <Chart
      label={label}
      title={title}
      description={description}
      summary={(summarize ?? summarizeFacts)({ kind: 'line', count, series: facts ? [facts] : [] })}
      size={size}
      isLoading={isLoading}
      plotShape="bars"
      error={error}
      onRetry={onRetry}
      retryLabel={retryLabel}
      emptyHint={emptyHint}
      isEmpty={!whole.some(Boolean)}
      emptyLabel={emptyLabel}
      className={className}
      data-testid={testId}
      readout={onSelect && (
        <ChartReadout
          label={picked && textOf(data[chosen], x)}
          values={picked && [
            { label: liuliText('@liuli.chart.open'), text: formatValue(picked.open) },
            { label: liuliText('@liuli.chart.high'), text: formatValue(picked.high) },
            { label: liuliText('@liuli.chart.low'), text: formatValue(picked.low) },
            { label: liuliText('@liuli.chart.close'), text: formatValue(picked.close) },
          ]}
        />
      )}
      axis={size !== 'xs' ? <CartesianXAxis y={scale} labels={labels} /> : undefined}
    >
      <CartesianPlot y={scale} hasScales={size !== 'xs'}>
        {paths.length > 0 && <vector aria-hidden paths={paths} viewBox={[0, 0, box, box]} className={r.drawing.base} />}
        {onSelect && <view {...pointer} aria-hidden className={r.target.base} data-testid={testId === undefined ? undefined : `${testId}-plot`} />}
        <view role="list" aria-label={label} className={r.reading.base}>
          {data.map((row, index) => {
            const text = `${textOf(row, x)}: ${words(index)}`;
            if (!onSelect) return <text key={keys[index]} role="listitem">{text}</text>;
            return (
              <view key={keys[index]} role="listitem">
                <button aria-pressed={keys[index] === selectedKey} onClick={() => onSelect(keys[index] === selectedKey ? null : keys[index])}
                  data-testid={testId === undefined ? undefined : `${testId}-period-${keys[index]}`}>{text}</button>
              </view>
            );
          })}
        </view>
      </CartesianPlot>
    </Chart>
  );
}

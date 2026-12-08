import { useElement, useView, type PointerInputEvent, type VectorPath } from '@lingxia/view';
import { Chart, ChartLegend, ChartReadout, type ChartLegendPosition, type ChartRow, type ChartSeries, type ChartSize, type ChartSummarize } from '../Chart/Chart';
import { CartesianPlot, CartesianXAxis, cartesianAxis, type CartesianLabel } from './Cartesian';
import { colorOf, keysOf, numberIn, numberOf, referenceEnds, referenceTop, roleOf, scaleFormat, seriesFacts, seriesOf, textOf } from './data';
import type { ChartLevel } from './data';
import { box } from './geometry';
import { ReferenceLabels, ReferenceReading, referencePath, useReferences, zonePath } from './References';
import { summarize as summarizeFacts } from '../summary';
import { barChartRecipe } from '../BarChart/BarChart.recipe';

/** BarChart's props once `lines` is given, its choice and hidden series already resolved. */
export interface BarsAndLinesProps {
  rows: readonly ChartRow[];
  x: string;
  y: string | readonly ChartSeries[];
  lines: string | readonly ChartSeries[];
  barsLabel?: string;
  linesLabel?: string;
  linesScale?: 'own' | 'shared';
  keyField?: string;
  label: string;
  title?: string;
  description?: string;
  formatValue?: (value: number) => string;
  formatLines?: (value: number) => string;
  summarize?: ChartSummarize;
  legendPosition?: ChartLegendPosition;
  legendLabel?: string;
  references: readonly ChartLevel[];
  domainMin?: number;
  domainMax?: number;
  selectedKey: string | null | undefined;
  onSelect?: (key: string | null) => void;
  hiddenSeries: readonly string[];
  onHiddenSeriesChange?: (fields: readonly string[]) => void;
  size: ChartSize;
  isLoading: boolean;
  error?: string;
  emptyLabel?: string;
  emptyHint?: string;
  onRetry?: () => void;
  retryLabel?: string;
  className?: string;
  'data-testid'?: string;
}

const maxBars = 3;
const maxLines = 2;
// Categories labelled one by one up to this many; past it, every few.
const maxLabelled = 8;
const round = (value: number) => Math.round(value * 100) / 100;

/** BarChart with `lines`: amounts as bars, a rate or a second measure as a line, on its own scale or the bars'. */
export function BarsAndLines({
  rows: data, x, y, lines, barsLabel, linesLabel, linesScale = 'own', keyField, label, title, description, formatValue: givenBars, formatLines: givenLines, summarize,
  legendPosition = 'bottom', legendLabel, references, domainMin, domainMax, selectedKey, onSelect, hiddenSeries, onHiddenSeriesChange,
  size, isLoading, error, emptyLabel, emptyHint, onRetry, retryLabel, className, 'data-testid': testId,
}: BarsAndLinesProps) {
  const r = barChartRecipe.withLines;
  const { language } = useView().env;
  const plot = useElement();
  const keys = keysOf(data, keyField ?? x);
  const barSeries = seriesOf(y).slice(0, maxBars).map((series, index) => ({ ...series, color: colorOf(index, series.color) }));
  const lineSeries = seriesOf(lines).slice(0, maxLines).map((series, index) => ({ ...series, color: colorOf(barSeries.length + index, series.color) }));
  const shownBars = barSeries.filter(series => !hiddenSeries.includes(series.field));
  const shownLines = lineSeries.filter(series => !hiddenSeries.includes(series.field));
  const formatBars = givenBars ?? numberIn(language);
  const formatLines = givenLines ?? numberIn(language);
  const valuesOf = (list: readonly ChartSeries[]) => data.flatMap(row => list.map(series => numberOf(row, series.field))).filter(Number.isFinite);
  const isShared = linesScale === 'shared';
  const target = size === 'sm' || size === 'xs' ? 2 : 4;
  // The scales hold every series, hidden or not, so hiding one does not move the others; bars stand on zero.
  // References and the domain widen the bars' scale, which a shared scale gives the lines too.
  const widened = [...references.flatMap(referenceEnds), ...[domainMin, domainMax].filter((each): each is number => each !== undefined)];
  const barAxis = cartesianAxis([0, ...valuesOf(barSeries), ...(isShared ? valuesOf(lineSeries) : []), ...widened], target, { pad: 0 });
  const lineAxis = isShared ? barAxis : cartesianAxis(valuesOf(lineSeries), target, { pad: 0.06 });
  const start = { axis: barAxis, format: scaleFormat(language, barAxis.ticks, undefined, givenBars), title: barsLabel };
  const end = isShared ? undefined : { axis: lineAxis, format: scaleFormat(language, lineAxis.ticks, undefined, givenLines), title: linesLabel };
  const count = data.length;
  const slot = count > 0 ? box / count : box;
  const centre = (index: number) => (index + 0.5) * slot;
  const height = (share: number) => round((1 - share) * box);

  // Bars of a category side by side in the middle two thirds of its slot; the line's points at the slot's middle.
  const barWidth = (slot * 0.64) / Math.max(1, shownBars.length);
  const barPaths: VectorPath[] = shownBars.map((series, at) => ({
    key: `bar-${series.field}`,
    d: data.map((row, index) => {
      const amount = numberOf(row, series.field);
      if (!Number.isFinite(amount)) return '';
      const left = round(centre(index) - slot * 0.32 + at * barWidth + barWidth * 0.08);
      const [top, bottom] = [height(barAxis.share(Math.max(0, amount))), height(barAxis.share(Math.min(0, amount)))];
      return `M${left} ${bottom}V${top}H${round(left + barWidth * 0.84)}V${bottom}Z`;
    }).join('') || 'M0 0',
    fill: keys.indexOf(selectedKey ?? '') >= 0 ? `${roleOf(series.color)}/40` : roleOf(series.color),
  }));
  const chosen = keys.indexOf(selectedKey ?? '');
  // The chosen category's bars stay full; the rest step back.
  const chosenBars: VectorPath[] = chosen >= 0 ? shownBars.map((series, at) => {
    const amount = numberOf(data[chosen], series.field);
    if (!Number.isFinite(amount)) return { key: `chosen-${series.field}`, d: 'M0 0' };
    const left = round(centre(chosen) - slot * 0.32 + at * barWidth + barWidth * 0.08);
    const [top, bottom] = [height(barAxis.share(Math.max(0, amount))), height(barAxis.share(Math.min(0, amount)))];
    return { key: `chosen-${series.field}`, d: `M${left} ${bottom}V${top}H${round(left + barWidth * 0.84)}V${bottom}Z`, fill: roleOf(series.color) };
  }) : [];
  const refs = useReferences(references, formatBars, value => (1 - barAxis.share(value)) * (plot.box?.height ?? 0), plot.box);
  const zones = references.flatMap((each, index) => (referenceEnds(each).length > 1 ? [zonePath(index, height(barAxis.share(each.value)), height(barAxis.share(each.to!)), 0, box)] : []));
  const referenceLines = references.flatMap((each, index) => referenceEnds(each).map((end, at) => referencePath(at ? index + references.length : index, height(barAxis.share(end)), 0, box)));
  const linePaths: VectorPath[] = shownLines.flatMap(series => {
    const points = data.map((row, index) => [round(centre(index)), height(lineAxis.share(numberOf(row, series.field)))] as const);
    const finite = data.map(row => Number.isFinite(numberOf(row, series.field)));
    let path = '';
    points.forEach(([px, py], index) => { if (finite[index]) path += `${index > 0 && finite[index - 1] ? 'L' : 'M'}${px} ${py}`; });
    const role = roleOf(series.color);
    return [
      // A halo in the surface colour lifts the line off the bars it crosses.
      { key: `halo-${series.field}`, d: path || 'M0 0', stroke: 'surface', strokeWidth: 5, strokeLinejoin: 'round', strokeLinecap: 'round', fill: 'none', vectorEffect: 'non-scaling-stroke' },
      { key: `line-${series.field}`, d: path || 'M0 0', stroke: role, strokeWidth: 2, strokeLinejoin: 'round', strokeLinecap: 'round', fill: 'none', vectorEffect: 'non-scaling-stroke' },
      { key: `dots-${series.field}`, d: points.filter((_, index) => finite[index]).map(([px, py]) => `M${px} ${py}h0.01`).join('') || 'M0 0', stroke: role, strokeWidth: 6, strokeLinecap: 'round', fill: 'none', vectorEffect: 'non-scaling-stroke' },
    ] satisfies VectorPath[];
  });

  const pointer = onSelect ? {
    pointerAxis: 'x' as const,
    onPointer: (event: PointerInputEvent) => {
      if (event.phase !== 'up' || !(event.width > 0) || count === 0) return;
      const index = Math.max(0, Math.min(count - 1, Math.floor((event.x / event.width) * count)));
      onSelect(keys[index] === selectedKey ? null : keys[index]);
    },
  } : {};
  const all = [...barSeries.map(series => ({ ...series, format: formatBars, unit: barsLabel })), ...lineSeries.map(series => ({ ...series, format: formatLines, unit: linesLabel }))];
  const shown = all.filter(series => !hiddenSeries.includes(series.field));
  const reading = (row: ChartRow) => shown.flatMap(series => {
    const amount = numberOf(row, series.field);
    return Number.isFinite(amount) ? [`${series.label || series.unit || series.field} ${series.format(amount)}`] : [];
  }).join(', ');
  const facts = shown.flatMap(series => seriesFacts(data, x, series, series.format) ?? []);
  const every = count > maxLabelled ? Math.ceil(count / maxLabelled) : 1;
  const labels: CartesianLabel[] = data.flatMap((row, index) => (index % every === 0 ? [{ share: (index + 0.5) / count, text: textOf(row, x), isCentred: true }] : []));
  const picked = chosen >= 0 ? data[chosen] : undefined;

  return (
    <Chart
      label={label}
      title={title}
      description={description}
      summary={(summarize ?? summarizeFacts)({ kind: 'bar', count, series: facts })}
      size={size}
      isLoading={isLoading}
      plotShape="bars"
      error={error}
      onRetry={onRetry}
      retryLabel={retryLabel}
      emptyHint={emptyHint}
      isEmpty={!facts.length}
      emptyLabel={emptyLabel}
      className={className}
      data-testid={testId}
      readout={onSelect && (
        <ChartReadout
          label={picked && textOf(picked, x)}
          values={picked && shown.filter(series => Number.isFinite(numberOf(picked, series.field))).map(series => ({
            label: series.label, color: series.color, text: series.format(numberOf(picked, series.field)),
          }))}
        />
      )}
      legendPosition={legendPosition}
      legend={(
        <ChartLegend
          label={legendLabel ?? label}
          items={all.map(series => ({ key: series.field, label: series.label, color: series.color, isOff: hiddenSeries.includes(series.field) }))}
          pressedState="shown"
          onItemClick={onHiddenSeriesChange && (field => onHiddenSeriesChange(hiddenSeries.includes(field) ? hiddenSeries.filter(each => each !== field) : [...hiddenSeries, field]))}
          data-testid={testId === undefined ? undefined : `${testId}-legend`}
        />
      )}
      axis={size !== 'xs' ? <CartesianXAxis y={start} end={end} labels={labels} /> : undefined}
    >
      <CartesianPlot y={start} end={end} hasScales={size !== 'xs'}>
        <view ref={plot} aria-hidden className={r.target.base} />
        {zones.length > 0 && <vector aria-hidden paths={zones} viewBox={[0, 0, box, box]} className={r.drawing.base} />}
        {barPaths.length > 0 && <vector aria-hidden paths={[...barPaths, ...chosenBars]} viewBox={[0, 0, box, box]} className={r.drawing.base} />}
        {referenceLines.length > 0 && <vector aria-hidden paths={referenceLines} viewBox={[0, 0, box, box]} className={r.drawing.base} />}
        {linePaths.length > 0 && <vector aria-hidden paths={linePaths} viewBox={[0, 0, box, box]} className={r.drawing.base} />}
        {refs.ghost}
        <ReferenceLabels texts={refs.texts} places={refs.places} shares={references.map(each => (1 - barAxis.share(referenceTop(each))) * 100)} />
        {onSelect && <view {...pointer} aria-hidden className={r.target.base} data-testid={testId === undefined ? undefined : `${testId}-plot`} />}
        <view role="list" aria-label={label} className={r.reading.base}>
          {data.map((row, index) => {
            const words = `${textOf(row, x)}: ${reading(row)}`;
            if (!onSelect) return <text key={keys[index]} role="listitem">{words}</text>;
            return (
              <view key={keys[index]} role="listitem">
                <button aria-pressed={keys[index] === selectedKey} onClick={() => onSelect(keys[index] === selectedKey ? null : keys[index])}
                  data-testid={testId === undefined ? undefined : `${testId}-category-${keys[index]}`}>{words}</button>
              </view>
            );
          })}
        </view>
        <ReferenceReading texts={refs.texts} />
      </CartesianPlot>
    </Chart>
  );
}

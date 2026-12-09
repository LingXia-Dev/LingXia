import { cx, useElement, useEnv, useLocal, type Local, type PointerInputEvent, type VectorPath } from '@lingxia/view';
import { liuliText } from '@liulidesign/core/internal/text';
import { Chart, ChartReadout, type ChartColor, type ChartCategoryField, type ChartNumberField, type ChartRecord, type ChartRow, type ChartSize, type ChartSummarize } from '../Chart/Chart';
import { colorOf, numberIn, numberOf, roleOf, textOf, type ChartNaming } from '../data';
import { summarize as summarizeFacts } from '../summary';
import { sankeyChartRecipe as r } from './SankeyChart.recipe';

/** `Row` is the app's own record type, so the fields named are its own and a typo fails to compile. */
export type SankeyChartProps<Row extends ChartRecord<Row> = ChartRow> = ChartNaming & {
  /** One row per flow: where it comes from, where it goes, and how much. */
  rows: readonly Row[];
  sourceField: ChartCategoryField<Row>;
  targetField: ChartCategoryField<Row>;
  valueField: ChartNumberField<Row>;
  description?: string;
  /** Turns an amount into words: a currency, say. By default the number as the page's language writes it. */
  formatValue?: (value: number) => string;
  summarize?: ChartSummarize;
  /** A stage's color by its name; by default stages take the eight series colors in the order they first appear. */
  colorOf?: (name: string) => ChartColor | undefined;
  /** The chosen stage's name: its flows stay full while the rest step back, and they are read out. */
  value?: string | null;
  /** Makes a tap choose the stage under it; runs with its name, or `null` when the chosen one is tapped again. */
  onChange?: (name: string | null) => void;
  defaultValue?: string | null;
  bind?: Local<string | null>;
  /** @default 'md' */
  size?: ChartSize;
  /** @default false */
  loading?: boolean;
  error?: string;
  emptyLabel?: string;
  emptyHint?: string;
  onRetry?: () => void;
  retryLabel?: string;
  className?: string;
  /** On the chart; the plot is `<id>-plot`, a stage's reading `<id>-stage-<name>`. */
  'data-testid'?: string;
};

interface Stage {
  name: string;
  column: number;
  value: number;
  color: ChartColor;
  into: Flow[];
  out: Flow[];
  y0: number;
  y1: number;
}

interface Flow {
  from: Stage;
  to: Stage;
  value: number;
  // The band's edge at each end, from the top of its stage's bar.
  fromY: number;
  toY: number;
}

// A stage's bar width and the least gap between two stages in a column, in px.
const barWide = { xs: 6, sm: 8, md: 10, lg: 12 } satisfies Record<ChartSize, number>;
const stageGap = { xs: 4, sm: 8, md: 10, lg: 12 } satisfies Record<ChartSize, number>;
// A stage's name is written beside its bar when the stage and its gap are at least this tall.
const namedFrom = 14;
// From this tall, a stage's amount goes under its name; a shorter stage shows its name alone.
const stackedFrom = 32;
const labelGap = 6;
const round = (value: number) => Math.round(value * 100) / 100;

/** Whether some stage lies on a loop that nothing flows into from a source: what enters then cannot be totaled. */
function hasClosedLoop(stages: readonly Stage[]): boolean {
  const reached = new Set(stages.filter(stage => stage.into.length === 0));
  for (const stage of reached) for (const flow of stage.out) reached.add(flow.to);
  return reached.size < stages.length;
}

/** Stages in columns from the first sources to the last ends, every stage's columns found from its flows; a loop is broken. */
function layout(rows: readonly ChartRow[], source: string, target: string, amount: string, given?: (name: string) => ChartColor | undefined): Stage[] {
  const stages = new Map<string, Stage>();
  const stageOf = (name: string) => {
    let stage = stages.get(name);
    if (!stage) {
      stage = { name, column: 0, value: 0, color: given?.(name) ?? colorOf(stages.size), into: [], out: [], y0: 0, y1: 0 };
      stages.set(name, stage);
    }
    return stage;
  };
  for (const row of rows) {
    const [from, to, value] = [textOf(row, source), textOf(row, target), numberOf(row, amount)];
    if (!from || !to || from === to || !(value > 0)) continue;
    const flow: Flow = { from: stageOf(from), to: stageOf(to), value, fromY: 0, toY: 0 };
    flow.from.out.push(flow);
    flow.to.into.push(flow);
  }
  const all = [...stages.values()];
  // Each stage one column past its furthest source; a pass that still moves one after as many passes as stages is a loop.
  for (let pass = 0; pass <= all.length; pass += 1) {
    let moved = false;
    for (const stage of all) for (const flow of stage.out) if (flow.to.column <= stage.column && pass < all.length) { flow.to.column = stage.column + 1; moved = true; }
    if (!moved) break;
  }
  const last = Math.max(0, ...all.map(stage => stage.column));
  // Ends line up in the last column.
  for (const stage of all) {
    if (stage.out.length === 0 && stage.into.length > 0) stage.column = last;
    stage.value = Math.max(stage.into.reduce((sum, flow) => sum + flow.value, 0), stage.out.reduce((sum, flow) => sum + flow.value, 0));
  }
  return all;
}

/** Each column stacked down the plot at one scale, centered, a column after the first ordered by where its flows come from. */
function place(stages: readonly Stage[], tall: number, gap: number): void {
  const columns: Stage[][] = [];
  for (const stage of stages) (columns[stage.column] ??= []).push(stage);
  const filled = columns.filter(Boolean);
  const scale = Math.min(...filled.map(column => (tall - gap * (column.length - 1)) / Math.max(1e-9, column.reduce((sum, stage) => sum + stage.value, 0))));
  const middle = (stage: Stage) => (stage.y0 + stage.y1) / 2;
  filled.forEach((column, index) => {
    if (index > 0) {
      const weight = (stage: Stage) => {
        const total = stage.into.reduce((sum, flow) => sum + flow.value, 0);
        return total > 0 ? stage.into.reduce((sum, flow) => sum + middle(flow.from) * flow.value, 0) / total : Infinity;
      };
      column.sort((a, b) => weight(a) - weight(b));
    }
    const used = column.reduce((sum, stage) => sum + stage.value * scale, 0) + gap * (column.length - 1);
    let y = (tall - used) / 2;
    for (const stage of column) {
      stage.y0 = y;
      stage.y1 = y + stage.value * scale;
      y = stage.y1 + gap;
    }
  });
  // A stage's flows leave and arrive in the order of the stages at their other ends, so bands cross as little as they can.
  for (const stage of stages) {
    let [outY, intoY] = [stage.y0, stage.y0];
    for (const flow of [...stage.out].sort((a, b) => a.to.y0 - b.to.y0)) { flow.fromY = outY; outY += flow.value * scale; }
    for (const flow of [...stage.into].sort((a, b) => a.from.y0 - b.from.y0)) { flow.toY = intoY; intoY += flow.value * scale; }
  }
}

/** Amounts flowing between stages: each stage a bar as tall as what passes through it, each flow a band as wide as its amount. */
export function SankeyChart<Row extends ChartRecord<Row>>({
  rows, sourceField, targetField, valueField, label: ownLabel, title, description, formatValue: givenFormat, summarize, colorOf: givenColor,
  value, onChange, defaultValue, bind, size = 'md', loading = false, error, emptyLabel, emptyHint, onRetry, retryLabel, className, 'data-testid': testId,
}: SankeyChartProps<Row>) {
  const label = (ownLabel ?? title) as string;
  const own = useLocal<string | null>(defaultValue ?? null);
  const isOwn = value === undefined && defaultValue !== undefined;
  const selected = bind ? bind.value : isOwn ? own.value : value;
  const onSelect = bind ? (name: string | null) => { bind.set(name); onChange?.(name); } : isOwn ? (name: string | null) => { own.set(name); onChange?.(name); } : onChange;
  const { language } = useEnv();
  const formatValue = givenFormat ?? numberIn(language);
  const words = (stage: Stage) => `${stage.name} ${formatValue(stage.value)}`;
  const plot = useElement();
  const startName = useElement();
  const endName = useElement();
  const data = rows as readonly ChartRow[];
  const stages = layout(data, sourceField, targetField, valueField, givenColor);
  const flows = stages.flatMap(stage => stage.out);
  const columns = Math.max(0, ...stages.map(stage => stage.column)) + 1;
  const [wide, tall] = [plot.box?.width ?? 0, plot.box?.height ?? 0];
  const bar = barWide[size];
  if (tall > 0) place(stages, tall, stageGap[size]);
  const isNamed = size !== 'xs';
  // Names stay off the bands: the first column's in a gutter before its bars, the last column's in one after theirs, each as
  // wide as its longest name on one line; a middle column's after its bar, on a backing over the bands.
  const longest = (column: number) => (columns > 1 ? stages.filter(stage => stage.column === column) : [])
    .reduce<Stage | undefined>((best, stage) => (!best || words(stage).length > words(best).length ? stage : best), undefined);
  const [longestStart, longestEnd] = [longest(0), longest(columns - 1)];
  const startGutter = isNamed && longestStart ? Math.min(wide * 0.3, Math.ceil(startName.box?.width ?? 0) + labelGap) : 0;
  const gutter = isNamed && longestEnd ? Math.min(wide * 0.3, Math.ceil(endName.box?.width ?? 0) + labelGap) : 0;
  const span = wide - gutter;
  const run = span - startGutter - bar;
  const xOf = (stage: Stage) => startGutter + (columns > 1 ? (stage.column / (columns - 1)) * run : run / 2);
  const chosen = stages.find(stage => stage.name === selected);
  const touches = (flow: Flow) => !chosen || flow.from === chosen || flow.to === chosen;

  const band = (flow: Flow) => {
    const [x0, x1] = [xOf(flow.from) + bar, xOf(flow.to)];
    const xm = (x0 + x1) / 2;
    const thick = (flow.value / flow.from.value) * (flow.from.y1 - flow.from.y0);
    const [a, b] = [flow.fromY, flow.toY];
    return `M${round(x0)} ${round(a)}C${round(xm)} ${round(a)} ${round(xm)} ${round(b)} ${round(x1)} ${round(b)}`
      + `V${round(b + thick)}C${round(xm)} ${round(b + thick)} ${round(xm)} ${round(a + thick)} ${round(x0)} ${round(a + thick)}Z`;
  };
  const paths: VectorPath[] = tall > 0 && wide > 0 ? [
    // Bands one path per color and weight, under the bars.
    ...stages.flatMap(stage => {
      const [near, far] = [stage.out.filter(touches), stage.out.filter(flow => !touches(flow))];
      return [
        ...(near.length ? [{ key: `${stage.name}-flows`, d: near.map(band).join(''), fill: `${roleOf(stage.color)}/${chosen ? 50 : 35}` } satisfies VectorPath] : []),
        ...(far.length ? [{ key: `${stage.name}-flows-back`, d: far.map(band).join(''), fill: `${roleOf(stage.color)}/10` } satisfies VectorPath] : []),
      ];
    }),
    ...stages.map(stage => ({
      key: `${stage.name}-bar`,
      d: `M${round(xOf(stage))} ${round(stage.y0)}h${bar}V${round(stage.y1)}h${-bar}Z`,
      fill: chosen && chosen !== stage && !stage.into.concat(stage.out).some(flow => flow.from === chosen || flow.to === chosen) ? `${roleOf(stage.color)}/40` : roleOf(stage.color),
    }) satisfies VectorPath),
  ] : [];

  const pointer = onSelect ? {
    onPointer: (event: PointerInputEvent) => {
      if (event.phase !== 'up' || stages.length === 0 || !(event.width > 0)) return;
      // The nearest column, then the stage under the finger or the nearest to it.
      const column = Math.round((Math.max(0, Math.min(event.x, event.width - gutter) - startGutter) / Math.max(1, event.width - gutter - startGutter - bar)) * (columns - 1));
      const near = stages.filter(stage => stage.column === Math.max(0, Math.min(columns - 1, column)));
      const distance = (stage: Stage) => (event.y < stage.y0 ? stage.y0 - event.y : event.y > stage.y1 ? event.y - stage.y1 : 0);
      const hit = near.reduce<Stage | undefined>((best, stage) => (!best || distance(stage) < distance(best) ? stage : best), undefined);
      if (hit) onSelect(hit.name === selected ? null : hit.name);
    },
  } : {};

  const flowWords = (stage: Stage) => (stage.out.length
    ? stage.out.map(flow => liuliText('@liuli.chart.flowTo', { name: flow.to.name, value: formatValue(flow.value) }))
    : stage.into.map(flow => liuliText('@liuli.chart.flowFrom', { name: flow.from.name, value: formatValue(flow.value) }))).join(', ');
  const largest = flows.reduce<Flow | undefined>((best, flow) => (!best || flow.value > best.value ? flow : best), undefined);
  // All that enters: what leaves the stages nothing flows into. A loop fed by such a stage is counted once, at its source;
  // one that nothing feeds has no amount entering it, so there is no total to give.
  const total = hasClosedLoop(stages) ? undefined : stages.filter(stage => stage.into.length === 0).reduce((sum, stage) => sum + stage.value, 0);
  const reach = (stage: Stage) => (columns < 2 ? wide / 2 : stage.column === 0 ? startGutter - labelGap
    : stage.column === columns - 1 ? gutter - labelGap : run / (columns - 1) - bar - labelGap * 2);

  return (
    <Chart
      label={label}
      title={title}
      description={description}
      summary={(summarize ?? summarizeFacts)({
        kind: 'flow', count: stages.length, series: [],
        flows: largest && { links: flows.length, total: total === undefined ? undefined : formatValue(total), largest: { from: largest.from.name, to: largest.to.name, text: formatValue(largest.value) } },
      })}
      size={loading || error !== undefined || !flows.length ? size : 'content'}
      loading={loading}
      plotShape="block"
      error={error}
      onRetry={onRetry}
      retryLabel={retryLabel}
      emptyHint={emptyHint}
      empty={!flows.length}
      emptyLabel={emptyLabel}
      className={className}
      data-testid={testId}
      readout={onSelect && (
        <ChartReadout
          label={chosen?.name}
          values={chosen && (chosen.out.length ? chosen.out.map(flow => ({ label: flow.to.name, text: formatValue(flow.value), color: flow.to.color }))
            : chosen.into.map(flow => ({ label: flow.from.name, text: formatValue(flow.value), color: flow.from.color })))}
        />
      )}
    >
      <view ref={plot} className={cx(r.plot.base, r.plot.size[size])}>
        {paths.length > 0 && <vector aria-hidden paths={paths} viewBox={[0, 0, wide, tall]} className={r.drawing.base} />}
        {isNamed && tall > 0 && stages.filter(stage => stage.y1 - stage.y0 + stageGap[size] >= namedFrom).map(stage => {
          const isStacked = stage.y1 - stage.y0 + stageGap[size] >= stackedFrom;
          const isStart = columns > 1 && stage.column === 0;
          const isMiddle = columns > 1 && stage.column > 0 && stage.column < columns - 1;
          const across = isStart ? { right: round(wide - xOf(stage) + labelGap) } : { left: round(xOf(stage) + bar + labelGap) };
          return (
            <view key={stage.name} aria-hidden className={cx(r.name.base, isStart && r.name.start, isMiddle && r.name.backed)}
              style={{ ...across, top: round((stage.y0 + stage.y1) / 2), maxWidth: Math.max(0, round(reach(stage))), translate: [0, '-50%'] }}>
              <text className={cx(r.nameText.base, chosen === stage && r.nameText.selected)}>{stage.name}</text>
              {isStacked && <text className={r.nameValue.base}>{formatValue(stage.value)}</text>}
            </view>
          );
        })}
        {isNamed && ([[startName, longestStart], [endName, longestEnd]] as const).map(([ref, stage], at) => stage && (
          <view key={`ghost-${at}`} ref={ref} aria-hidden className={cx(r.name.base, r.name.row, r.name.ghost)}>
            <text className={r.nameText.base}>{stage.name}</text>
            <text className={r.nameValue.base}>{formatValue(stage.value)}</text>
          </view>
        ))}
        {onSelect && <view {...pointer} aria-hidden className={r.target.base} data-testid={testId === undefined ? undefined : `${testId}-plot`} />}
        <view role="list" aria-label={label} className={r.reading.base}>
          {stages.map(stage => {
            const text = `${stage.name}: ${formatValue(stage.value)}, ${flowWords(stage)}`;
            if (!onSelect) return <text key={stage.name} role="listitem">{text}</text>;
            return (
              <view key={stage.name} role="listitem">
                <button aria-pressed={stage === chosen} onClick={() => onSelect(stage === chosen ? null : stage.name)}
                  data-testid={testId === undefined ? undefined : `${testId}-stage-${stage.name}`}>{text}</button>
              </view>
            );
          })}
        </view>
      </view>
    </Chart>
  );
}

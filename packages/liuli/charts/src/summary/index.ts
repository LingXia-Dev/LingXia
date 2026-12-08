import { liuliText } from '@liulidesign/core/internal/text';
import type { ChartFacts, ChartSeriesFacts } from '../internal/data';

const percent = (share: number) => `${Math.round(share * 100)}%`;
const then = (before: string, after: string) => liuliText('@liuli.chart.summary.then', { before, after });

// Bars are categories, not a run in time: only a line has a trend, a first and a latest.
function series(facts: ChartSeriesFacts, isOrdered: boolean): string {
  let text = facts.count === 1
    ? liuliText('@liuli.chart.summary.single', { x: facts.first.x, value: facts.first.text })
    : liuliText('@liuli.chart.summary.range', {
      count: String(facts.count), first: facts.first.x, last: facts.last.x,
      min: facts.min.text, minAt: facts.min.x, max: facts.max.text, maxAt: facts.max.x,
    });
  if (isOrdered && facts.count > 1)
    text = then(text, liuliText('@liuli.chart.summary.trend', { trend: facts.trend, first: facts.first.text, last: facts.last.text }));
  return facts.label ? liuliText('@liuli.chart.summary.named', { label: facts.label, text }) : text;
}

/** A chart's facts as sentences in the page's language: what a chart reads to a screen reader by default. */
export function summarize(facts: ChartFacts): string {
  if (facts.kind === 'box') {
    if (!facts.medians) return liuliText('@liuli.chart.summary.none');
    const { high, low } = facts.medians;
    return liuliText('@liuli.chart.summary.boxes', { count: String(facts.count), high: high.text, highAt: high.x, low: low.text, lowAt: low.x });
  }
  if (facts.kind === 'gauge') return facts.readings?.length ? facts.readings.map(each => liuliText('@liuli.chart.summary.sentence', { text: each })).reduce(then) : liuliText('@liuli.chart.summary.none');
  if (facts.kind === 'waterfall') {
    if (!facts.steps) return liuliText('@liuli.chart.summary.none');
    const { end, rise, fall } = facts.steps;
    return [
      liuliText('@liuli.chart.summary.waterfall', { count: String(facts.count), end }),
      ...(rise ? [liuliText('@liuli.chart.summary.rise', { value: rise.text, x: rise.x })] : []),
      ...(fall ? [liuliText('@liuli.chart.summary.fall', { value: fall.text, x: fall.x })] : []),
    ].reduce(then);
  }
  if (facts.kind === 'funnel') {
    if (!facts.stages) return liuliText('@liuli.chart.summary.none');
    const { first, last, kept, drop } = facts.stages;
    const text = liuliText('@liuli.chart.summary.funnel', { count: String(facts.count), first, last, kept });
    return drop ? then(text, liuliText('@liuli.chart.summary.drop', { share: drop.share, after: drop.after })) : text;
  }
  if (facts.kind === 'flow') {
    if (!facts.flows) return liuliText('@liuli.chart.summary.none');
    const { links, total, largest } = facts.flows;
    const words = { stages: String(facts.count), links: String(links), value: largest.text, from: largest.from, to: largest.to };
    return total === undefined ? liuliText('@liuli.chart.summary.flowsLoop', words) : liuliText('@liuli.chart.summary.flows', { ...words, total });
  }
  if (facts.axes) {
    if (!facts.count) return liuliText('@liuli.chart.summary.none');
    const { x, y, trend } = facts.axes;
    return liuliText('@liuli.chart.summary.points', { count: String(facts.count), x: x.label, xMin: x.min, xMax: x.max, y: y.label, yMin: y.min, yMax: y.max, trend });
  }
  if (!facts.series.length) return liuliText('@liuli.chart.summary.none');
  if (facts.kind !== 'pie') return facts.series.map(each => series(each, facts.kind === 'line')).reduce(then);
  const [parts] = facts.series;
  const share = (point: { share?: number }) => (point.share === undefined ? '' : liuliText('@liuli.chart.summary.share', { share: percent(point.share) }));
  if (parts.count === 1) return liuliText('@liuli.chart.summary.onePart', { x: parts.first.x, value: parts.first.text });
  return liuliText('@liuli.chart.summary.parts', {
    count: String(parts.count), total: parts.totalText,
    max: parts.max.text, maxAt: parts.max.x, maxShare: share(parts.max),
    min: parts.min.text, minAt: parts.min.x, minShare: share(parts.min),
  });
}

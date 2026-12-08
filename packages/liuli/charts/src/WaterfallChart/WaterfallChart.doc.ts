import type { ComponentDoc } from '@liulidesign/core/internal/doc';

export const doc: ComponentDoc = {
  name: 'WaterfallChart',
  category: 'charts',
  status: 'preview',
  since: '2026-12-03',
  summary: 'A starting amount, the changes that move it, and the totals they reach',
  description:
    'WaterfallChart breaks a total into the steps that make it: revenue less costs down to profit, members won and lost by month. ' +
    'Each change is a bar floating from the total before it, up in one mark colour and down in the other; a dashed step joins it to the next bar at the total between them. ' +
    'Rows whose keys are in `totals` are drawn from zero in the totals\' colour: one with a number sets the running total, a starting amount; one without shows the total so far. ' +
    'Rises are green and falls red by default, the other way round in Chinese, Japanese and Korean pages; `risingTone` sets it. With `onChange` a tap chooses a step and reads its change and the total after it.',
  keywords: ['waterfall chart', 'bridge chart', 'profit and loss', 'breakdown', 'running total', 'variance', 'chart', 'graph'],
  propsType: 'WaterfallChartProps',
  recipe: { map: 'waterfallChartRecipe', parts: 'waterfallChartParts' },
  anatomy: [
    { part: 'drawing', required: true, description: 'The dashed steps, then the bars: one path each for totals, rises and falls, and a fainter one for those stepped back. Hidden from assistive tech, which reads the steps in a list.' },
    { part: 'target', required: false, description: 'With `onChange`: over the plot, it hears the tap that chooses a step.' },
    { part: 'reading', required: true, description: 'Every step with its change and the total after it, for assistive tech only; with `onChange` each is a button.' },
  ],
  accessibility: {
    pattern: null,
    name: 'label',
    description: [],
    states: [{ state: 'pressed', from: 'value' }, { state: 'busy', from: 'isLoading' }],
    keyboard: [
      { keys: 'Tab', effect: 'Moves through the steps in the reading list' },
      { keys: 'Enter or Space', effect: 'Chooses the step, or lets it go' },
    ],
    contrast: [
      { what: 'rises', pair: ['success-mark', 'surface'], minimum: '3:1' },
      { what: 'falls', pair: ['danger-mark', 'surface'], minimum: '3:1' },
      { what: 'scale labels', pair: ['text-muted', 'surface'], minimum: '4.5:1' },
    ],
    notes: [
      'Each change is read signed, with the total after it, so rising and falling do not rest on colour.',
      'The summary reads the steps, the end, and the largest rise and fall.',
    ],
  },
  guidance: {
    do: [
      'Use it to show how a total is built or lost step by step: a profit bridge, a budget against its actual.',
      'Mark the starting amount and the subtotals with `totals`.',
      'Pass `formatValue` with the currency.',
    ],
    dont: [
      'Use it for amounts that do not add up to one another; use a BarChart.',
      'Use it for a total over time; use a LineChart.',
    ],
  },
  examples: [
    { name: 'Profit', title: 'Revenue to net profit, a step chosen by a tap' },
    { name: 'Members', title: 'Members won and lost from a starting count' },
  ],
  gaps: [],
  limits: ['Up to six step names are written along the bottom; past that, every few.'],
  related: ['Chart', 'BarChart', 'CandlestickChart'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'Changes to a total',
    order: 14,
    page: {
      lead: 'Use a waterfall chart to show how a starting amount is moved, step by step, to a total.',
      hero: 'Profit',
      variants: [{ name: 'Members', title: 'Members won and lost from a starting count' }],
    },
  },
};

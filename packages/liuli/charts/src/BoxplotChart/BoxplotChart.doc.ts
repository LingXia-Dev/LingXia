import type { ComponentDoc } from '@liulidesign/core/internal/doc';

export const doc: ComponentDoc = {
  name: 'BoxplotChart',
  category: 'charts',
  status: 'preview',
  since: '2026-12-03',
  summary: 'How values spread within each group: median, middle half, range and outliers',
  description:
    'BoxplotChart compares how values spread across groups: response times by endpoint, days to deliver by courier. ' +
    'It takes the observations themselves, one row each, and works out each group\'s quartiles: the middle half is a box, the median a line across it, and whiskers reach the furthest values within one and a half boxes of it; anything further is an outlier, drawn as a dot. ' +
    'With `onChange` a tap chooses a group and reads its median, middle half and range.',
  keywords: ['box plot', 'boxplot', 'box and whisker', 'distribution', 'quartiles', 'median', 'outliers', 'latency', 'chart'],
  propsType: 'BoxplotChartProps',
  recipe: { map: 'boxplotChartRecipe', parts: 'boxplotChartParts' },
  anatomy: [
    { part: 'drawing', required: true, description: 'The boxes, whiskers, medians and outliers, and fainter ones for groups that stepped back. Hidden from assistive tech, which reads the groups in a list.' },
    { part: 'target', required: false, description: 'With `onChange`: over the plot, it hears the tap that chooses a group.' },
    { part: 'reading', required: true, description: 'Every group with its median, middle half, range and outliers, for assistive tech only; with `onChange` each is a button.' },
  ],
  accessibility: {
    pattern: null,
    name: 'label',
    description: [],
    states: [{ state: 'pressed', from: 'value' }, { state: 'busy', from: 'isLoading' }],
    keyboard: [
      { keys: 'Tab', effect: 'Moves through the groups in the reading list' },
      { keys: 'Enter or Space', effect: 'Chooses the group, or lets it go' },
    ],
    contrast: [
      { what: 'box outlines and medians', pair: ['chart-1', 'surface'], minimum: '3:1' },
      { what: 'scale labels', pair: ['text-muted', 'surface'], minimum: '4.5:1' },
    ],
    notes: [
      'Each group is read in words, "median, middle half, range", rather than as quartile names.',
      'The summary names the groups with the highest and lowest median.',
    ],
  },
  guidance: {
    do: [
      'Use it when the spread matters as much as the middle: response times, delivery days, test scores.',
      'Give it the observations, not averages; it needs at least five in a group to say much.',
    ],
    dont: [
      'Use it for one number per group; use a BarChart.',
      'Use it for a handful of values; show them as dots on a ScatterChart.',
    ],
  },
  examples: [
    { name: 'Latency', title: 'Response times by endpoint, a group chosen by a tap' },
    { name: 'Delivery', title: 'Days to deliver by courier, smaller' },
  ],
  gaps: [],
  limits: ['Quartiles are worked out between neighbouring values, as spreadsheets do.'],
  related: ['Chart', 'ScatterChart', 'BarChart'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'Spread by group',
    order: 16,
    page: {
      lead: 'Use a box plot to compare how values spread within groups, not only their middle.',
      hero: 'Latency',
      variants: [{ name: 'Delivery', title: 'Days to deliver by courier, smaller' }],
    },
  },
};

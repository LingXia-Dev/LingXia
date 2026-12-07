import type { ComponentDoc } from '@liulidesign/core/internal/doc';

export const doc: ComponentDoc = {
  name: 'ScatterChart',
  category: 'charts',
  status: 'preview',
  since: '2026-12-03',
  summary: 'Points placed by two numbers, to show how one goes with the other',
  description:
    'ScatterChart places one point per row by two numeric fields, on round-numbered scales across and up with a hairline at each. ' +
    'Give `groupField` to colour points by group (the legend shows and hides each), or `sizeField` to draw bubbles whose area follows a third number. ' +
    'With `onChange` a tap chooses the nearest point; it is ringed and its numbers read out.',
  keywords: ['scatter chart', 'scatter plot', 'bubble chart', 'xy chart', 'correlation', 'distribution', 'points', 'chart', 'graph'],
  propsType: 'ScatterChartProps',
  recipe: { map: 'scatterChartRecipe', parts: 'scatterChartParts' },
  anatomy: [
    { part: 'drawing', required: true, description: 'Every point, one path per group and bubble size; the chosen one ringed. Hidden from assistive tech, which reads the points in a list.' },
    { part: 'target', required: false, description: 'With `onChange`: over the plot, it hears the tap that chooses the nearest point.' },
    { part: 'reading', required: true, description: 'Every point as its name and numbers, for assistive tech only, up to 60; with `onChange` each is a button.' },
  ],
  accessibility: {
    pattern: null,
    name: 'label',
    description: [],
    states: [{ state: 'pressed', from: 'value' }, { state: 'busy', from: 'isLoading' }],
    keyboard: [
      { keys: 'Tab', effect: 'Moves through the points in the reading list, and the legend entries when they can be pressed' },
      { keys: 'Enter or Space', effect: 'Chooses the point, or lets it go; shows or hides a group' },
    ],
    contrast: [
      { what: 'first mark colour', pair: ['chart-1', 'surface'], minimum: '3:1' },
      { what: 'scale labels', pair: ['text-muted', 'surface'], minimum: '4.5:1' },
    ],
    notes: [
      'The summary gives the number of points, each axis\'s range and whether y tends to rise or fall with x.',
      'Groups are told apart by colour and named in the legend and in each point\'s reading.',
      'Points are drawn in one path per group (and per bubble size), so a thousand points cost a handful of paths.',
    ],
  },
  guidance: {
    do: [
      'Use it to show whether two measures go together, or how points spread and cluster.',
      'Name both axes with `xLabel` and `yLabel`, with their units.',
      'Give `keyField` a name for each point, so a reading says which it is.',
    ],
    dont: [
      'Use it for a measure over time; use a LineChart.',
      'Colour more than four or five groups; split them into charts side by side.',
    ],
  },
  examples: [
    { name: 'Groups', title: 'Three groups by colour, a point chosen by a tap' },
    { name: 'Bubbles', title: 'Bubbles sized by a third number' },
    { name: 'LogScale', title: 'A log scale for numbers that span powers of ten' },
    { name: 'TimeScale', title: 'A time scale on round days' },
  ],
  gaps: [],
  limits: [
    'Up to eight groups; rows in further groups are left out.',
    'Bubble sizes fall into five steps by the square root of the number, so a bubble\'s area follows it.',
  ],
  related: ['Chart', 'LineChart', 'Heatmap'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'Two measures',
    order: 9,
    page: {
      lead: 'Use a scatter chart to see whether two measures go together, and how points spread.',
      hero: 'Groups',
      variants: [
        { name: 'Bubbles', title: 'Bubbles sized by a third number' },
        { name: 'LogScale', title: 'A log scale for numbers that span powers of ten' },
        { name: 'TimeScale', title: 'A time scale on round days' },
      ],
    },
  },
};

import type { ComponentDoc } from '../../../core/src/doc';

export const doc: ComponentDoc = {
  name: 'TreemapChart',
  category: 'charts',
  status: 'preview',
  since: '2026-12-03',
  summary: 'Parts of a whole as tiles, each as large as its amount, in groups',
  description:
    'TreemapChart shows what makes up a whole when there are too many parts for a pie: what fills a disk, where a budget goes. ' +
    'Each part is a tile as large as its amount, laid out as near square as it can be, largest first. ' +
    'With `groupField` the parts gather in regions of their own color, each named in its corner. ' +
    'With `onChange` each tile is a button; the chosen one is firmer and the rest step back.',
  keywords: ['treemap', 'tree map', 'storage', 'budget', 'hierarchy', 'part of whole', 'chart'],
  propsType: 'TreemapChartProps',
  recipe: { map: 'treemapChartRecipe', parts: 'treemapChartParts' },
  anatomy: [
    { part: 'plot', required: true, description: 'The measured area the tiles fill.' },
    { part: 'group', required: false, description: 'With `groupField`: a region per group, its name in the corner. Hidden from assistive tech.' },
    { part: 'tile', required: true, description: 'A part, as large as its amount: read as its name, amount and share; with `onChange`, a button.' },
    { part: 'name', required: false, description: 'The part\'s name, once its tile is large enough.' },
    { part: 'amount', required: false, description: 'The part\'s amount under its name, once its tile is taller.' },
  ],
  accessibility: {
    pattern: null,
    name: 'label',
    description: [],
    states: [{ state: 'pressed', from: 'value' }, { state: 'busy', from: 'loading' }],
    keyboard: [
      { keys: 'Tab', effect: 'Moves through the tiles, largest first within each group' },
      { keys: 'Enter or Space', effect: 'Chooses the tile, or lets it go' },
    ],
    contrast: [
      { what: 'a tile\'s outline', pair: ['chart-1', 'surface'], minimum: '3:1' },
      { what: 'tile names', pair: ['text', 'surface'], minimum: '4.5:1' },
    ],
    notes: ['Every tile is read with its share of the whole, even when too small to name itself.', 'The summary names the largest part and its share.'],
  },
  guidance: {
    do: ['Use it for many parts of one whole, especially in groups.', 'Give amounts that add up: sizes, spend, counts.'],
    dont: ['Use it for a few parts; use a PieChart.', 'Use it to compare parts precisely; use a BarChart, since areas are hard to compare.'],
  },
  examples: [
    { name: 'Storage', title: 'What fills a disk, in groups, a tile chosen by a tap' },
    { name: 'Sales', title: 'Units sold by product, one color' },
  ],
  gaps: [],
  limits: ['Parts of zero or less are left out.', 'One level of groups.'],
  related: ['Chart', 'PieChart', 'BarChart'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'Parts as tiles',
    order: 17,
    page: {
      lead: 'Use a treemap to show what makes up a whole when there are many parts.',
      hero: 'Storage',
      variants: [{ name: 'Sales', title: 'Units sold by product, one color' }],
    },
  },
};

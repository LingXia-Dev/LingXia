import type { ComponentDoc } from '@liulidesign/core/internal/doc';

export const doc: ComponentDoc = {
  name: 'FunnelChart',
  category: 'charts',
  status: 'preview',
  since: '2026-12-03',
  summary: 'Stages that narrow in order, with the share kept from one to the next',
  description:
    'FunnelChart shows how many reach each stage of a process: views to purchases, applicants to hires. ' +
    'Each stage is a centred bar as wide as its count against the widest, its name and count above it; between two stages a faint neck narrows from one width to the next, with the share kept written on it. ' +
    'With `onChange` each stage is a button, and the others step back while one is chosen.',
  keywords: ['funnel chart', 'funnel', 'conversion', 'pipeline', 'stages', 'drop-off', 'chart', 'graph'],
  propsType: 'FunnelChartProps',
  recipe: { map: 'funnelChartRecipe', parts: 'funnelChartParts' },
  anatomy: [
    { part: 'stages', required: true, description: 'The stages from first to last; a list for assistive tech when they cannot be pressed.' },
    { part: 'stage', required: true, description: 'One stage: its head and its bar, and the neck to the next. With `onChange` it is a button.' },
    { part: 'head', required: false, description: 'The stage\'s name and count over its bar; the smallest size has none.' },
    { part: 'bar', required: true, description: 'A centred bar as wide as the stage\'s count against the widest.' },
    { part: 'step', required: false, description: 'Between two stages: the neck from one width to the next, and the share kept.' },
  ],
  accessibility: {
    pattern: null,
    name: 'label',
    description: [],
    states: [{ state: 'pressed', from: 'value' }, { state: 'busy', from: 'isLoading' }],
    keyboard: [
      { keys: 'Tab', effect: 'Moves through the stages when they are buttons' },
      { keys: 'Enter or Space', effect: 'Chooses the stage, or lets it go' },
    ],
    contrast: [
      { what: 'bars', pair: ['chart-1', 'surface'], minimum: '3:1' },
      { what: 'counts and shares', pair: ['text-muted', 'surface'], minimum: '4.5:1' },
    ],
    notes: [
      'Each stage is read with its count, its share of the stage before, and its share of the first.',
      'The summary reads the share of the first stage that reaches the last, and where the most is lost.',
    ],
  },
  guidance: {
    do: [
      'Use it for a process people move through in order, where each stage holds a part of the one before.',
      'Keep it to two to seven stages.',
    ],
    dont: [
      'Use it for categories with no order; use a BarChart.',
      'Use it when people branch between stages; use a SankeyChart.',
    ],
  },
  examples: [
    { name: 'Checkout', title: 'A checkout, a stage chosen by a press' },
    { name: 'Hiring', title: 'A hiring round, smaller, in the second colour' },
  ],
  gaps: [],
  limits: ['A stage with a negative count is left out; a missing one (`NaN`) keeps its place as a gap, read by its name alone.'],
  related: ['Chart', 'BarChart', 'SankeyChart'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'Stages that narrow',
    order: 13,
    page: {
      lead: 'Use a funnel chart for a process people move through in order, and where they drop out.',
      hero: 'Checkout',
      variants: [{ name: 'Hiring', title: 'A hiring round, smaller, in the second colour' }],
    },
  },
};

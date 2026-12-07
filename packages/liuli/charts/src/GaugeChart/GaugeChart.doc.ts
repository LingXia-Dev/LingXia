import type { ComponentDoc } from '@liulidesign/core/internal/doc';

export const doc: ComponentDoc = {
  name: 'GaugeChart',
  category: 'charts',
  status: 'preview',
  since: '2026-12-03',
  summary: 'How far a measure has come against its scale: a dial, rings or bullet bars',
  description:
    'GaugeChart shows progress against a scale: a score out of 100, goals for the day, sales against a target. ' +
    'The `gauge` variant is a half dial for one measure with its figure in the middle; `rings` draws up to four measures round one centre with a key beside them; `bullet` gives each measure a bar on shaded ranges. ' +
    'Each measure is read against its own top of scale (`maxField`) or `max`; a `targetField` draws a tick, and `ranges` split the scale into bands from faint to firm.',
  keywords: ['gauge chart', 'gauge', 'dial', 'meter', 'progress ring', 'activity rings', 'bullet chart', 'target', 'kpi', 'chart'],
  propsType: 'GaugeChartProps',
  recipe: { map: 'gaugeChartRecipe', parts: 'gaugeChartParts' },
  anatomy: [
    { part: 'dial', required: false, description: 'The `gauge` variant: the half dial, its figure in the bowl and the scale\'s ends under it.' },
    { part: 'drawing', required: false, description: 'The dial\'s or rings\' track, ranges, value and target. Hidden from assistive tech.' },
    { part: 'rings', required: false, description: 'The `rings` variant: the rings and a key with each measure\'s value against its top.' },
    { part: 'bullet', required: false, description: 'The `bullet` variant: one measure\'s name and value over its track of ranges, its bar and its target tick.' },
    { part: 'reading', required: true, description: 'Each measure with its value, top and target, for assistive tech only.' },
  ],
  accessibility: {
    pattern: null,
    name: 'label',
    description: [],
    states: [{ state: 'busy', from: 'isLoading' }],
    keyboard: [],
    contrast: [
      { what: 'values', pair: ['chart-1', 'surface'], minimum: '3:1' },
      { what: 'figures and ends', pair: ['text-muted', 'surface'], minimum: '4.5:1' },
    ],
    notes: [
      'Each measure is read with its value against its top and its target, so no part rests on colour.',
      'Ranges step from faint to firm, so they read in grey as well as in colour.',
    ],
  },
  guidance: {
    do: [
      'Use `gauge` for one headline measure, `rings` for a few goals of a day, `bullet` for several measures each against a target.',
      'Give every measure a top of scale that means something: a goal, a limit, a hundred percent.',
    ],
    dont: [
      'Use it to compare amounts with no shared top; use a BarChart.',
      'Draw more than four rings; use `bullet`.',
    ],
  },
  examples: [
    { name: 'Score', title: 'A score on a dial over its ranges, with a target' },
    { name: 'Rings', title: 'Three goals as rings' },
    { name: 'Bullets', title: 'Sales by region on shaded ranges, each against its goal' },
  ],
  gaps: [],
  limits: ['A gauge draws the first measure; rings the first four.', 'A value beyond its scale is drawn at the end of it and read as it is.'],
  related: ['Chart', 'Stat', 'PieChart'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'Progress on a scale',
    order: 15,
    page: {
      lead: 'Use a gauge chart to show how far a measure has come against its scale.',
      hero: 'Score',
      variants: [{ name: 'Rings', title: 'Three goals as rings' }, { name: 'Bullets', title: 'Sales by region on shaded ranges, each against its goal' }],
    },
  },
};

import type { ComponentDoc } from '../../../core/src/doc';

export const doc: ComponentDoc = {
  name: 'SankeyChart',
  category: 'charts',
  status: 'preview',
  since: '2026-12-03',
  summary: 'Amounts flowing between stages, each flow a band as wide as its amount',
  description:
    'SankeyChart draws where an amount goes: visits from their sources to sign-up, a budget from income to spending. ' +
    'Each row is one flow, its source, its target and its amount; stages fall into columns by their flows, the first sources at the start and the final ends together at the end. ' +
    'Each stage is a bar as tall as what passes through it, in its own color, and each flow a band in its source\'s color; a flow that would loop back is left out. ' +
    'With `onChange` a tap chooses a stage: its flows stay full while the rest step back, and they are read out.',
  keywords: ['sankey chart', 'sankey', 'flow chart', 'flows', 'funnel', 'budget', 'alluvial', 'chart', 'graph'],
  propsType: 'SankeyChartProps',
  recipe: { map: 'sankeyChartRecipe', parts: 'sankeyChartParts' },
  anatomy: [
    { part: 'plot', required: true, description: 'The box the drawing and the names share, taller than other charts\' plots.' },
    { part: 'drawing', required: true, description: 'The bands, one path per stage and weight, then the bars. Hidden from assistive tech, which reads the stages in a list.' },
    { part: 'name', required: false, description: 'A stage\'s name, and its amount when the stage is tall enough for two lines; before the first column\'s bars and after the last column\'s, never on a band, and on a backing in a middle column.' },
    { part: 'target', required: false, description: 'With `onChange`: over the plot, it hears the tap that chooses a stage.' },
    { part: 'reading', required: true, description: 'Every stage with its amount and its flows, for assistive tech only; with `onChange` each is a button.' },
  ],
  accessibility: {
    pattern: null,
    name: 'label',
    description: [],
    states: [{ state: 'pressed', from: 'value' }, { state: 'busy', from: 'loading' }],
    keyboard: [
      { keys: 'Tab', effect: 'Moves through the stages in the reading list' },
      { keys: 'Enter or Space', effect: 'Chooses the stage, or lets it go' },
    ],
    contrast: [
      { what: 'stage bars', pair: ['chart-1', 'surface'], minimum: '3:1' },
      { what: 'names', pair: ['text', 'surface'], minimum: '4.5:1' },
    ],
    notes: [
      'Each stage is read with its amount and where it flows, or for a final stage where it came from.',
      'The summary reads the number of stages and flows, all that enters, and the largest flow.',
    ],
  },
  guidance: {
    do: [
      'Use it when where an amount goes matters more than its size alone: traffic, money, energy, a funnel with branches.',
      'Keep it to a few columns and up to a dozen stages in each.',
      'Pass `formatValue` with the unit or currency.',
    ],
    dont: [
      'Use it for a single path that only narrows; a BarChart reads a plain funnel better.',
      'Feed it flows that loop back; a loop is left out of the drawing.',
    ],
  },
  examples: [
    { name: 'Visits', title: 'Visits through a site, a stage chosen by a tap' },
    { name: 'Budget', title: 'Income and spending through one budget' },
  ],
  gaps: [],
  limits: [
    'A stage shorter than about 14 points has no name beside it; the reading list still names it.',
    'Flows run start to end in every language.',
  ],
  related: ['Chart', 'BarChart', 'PieChart'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'Flows by stage',
    order: 12,
    page: {
      lead: 'Use a sankey chart for an amount that flows between stages, each flow as wide as its amount.',
      hero: 'Visits',
      variants: [{ name: 'Budget', title: 'Income and spending through one budget' }],
    },
  },
};

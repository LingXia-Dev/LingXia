import type { ComponentDoc } from '@liulidesign/core/internal/doc';

export const doc: ComponentDoc = {
  name: 'RadarChart',
  category: 'charts',
  status: 'preview',
  since: '2026-12-03',
  summary: 'Several measures of one thing, or a few things compared, as shapes on a web',
  description:
    'RadarChart lays one spoke per row clockwise from the top and draws each series as a tinted shape whose corners sit at its values, over rings at round numbers. ' +
    'Up to four series overlap, each with its own outline; the legend shows and hides them. With `onChange` a tap near a spoke chooses it and its values are read out over the web. ' +
    'Give `domainMax` when scores share a scale, such as out of ten.',
  keywords: ['radar chart', 'spider chart', 'web chart', 'star chart', 'skills', 'scores', 'profile', 'compare', 'chart', 'graph'],
  propsType: 'RadarChartProps',
  recipe: { map: 'radarChartRecipe', parts: 'radarChartParts' },
  anatomy: [
    { part: 'plot', required: true, description: 'The box that centres the web.' },
    { part: 'web', required: true, description: 'A square holding the drawing and the spoke names.' },
    { part: 'drawing', required: true, description: 'The rings, the spokes and one shape per series; with `onChange` a tap chooses the nearest spoke. Hidden from assistive tech, which reads the spokes in a list.' },
    { part: 'axisLabel', required: false, description: 'Each spoke\'s name outside the rim, leaning away from it; the chosen one in the text colour. Not at `xs`.' },
    { part: 'reading', required: true, description: 'Every spoke as "name: values", for assistive tech only; with `onChange` each is a button.' },
  ],
  accessibility: {
    pattern: null,
    name: 'label',
    description: [],
    states: [{ state: 'pressed', from: 'value' }, { state: 'busy', from: 'isLoading' }],
    keyboard: [
      { keys: 'Tab', effect: 'Moves through the spokes in the reading list, and the legend entries when they can be pressed' },
      { keys: 'Enter or Space', effect: 'Chooses the spoke, or lets it go; shows or hides a series' },
    ],
    contrast: [
      { what: 'first mark colour', pair: ['chart-1', 'surface'], minimum: '3:1' },
      { what: 'second mark colour', pair: ['chart-2', 'surface'], minimum: '3:1' },
      { what: 'spoke names', pair: ['text-muted', 'surface'], minimum: '4.5:1' },
    ],
    notes: [
      'The spokes are read in order as a list, each with every series\' value; a spoke without a number reads as a dash.',
      'Series are told apart by their outlines and the legend as well as by colour; their fills are light enough to see the others through.',
    ],
  },
  guidance: {
    do: [
      'Use it for three to twelve measures on one scale: skills, tasting notes, a product\'s ratings.',
      'Keep spoke names to a word or two; they sit round the web.',
      'Give `domainMax` when the scores have a fixed top, so a shape is read against the full scale.',
    ],
    dont: [
      'Compare more than four things; use a grouped BarChart.',
      'Mix measures on different scales; the shape would mean nothing.',
      'Use it for a series over time; use a LineChart.',
    ],
  },
  examples: [
    { name: 'Players', title: 'Two players compared, a spoke chosen by a tap' },
    { name: 'Single', title: 'One series, its rim a round number' },
  ],
  gaps: [],
  limits: [
    'A spoke without a number is drawn at the centre.',
    'Values below zero are drawn at the centre; the web starts at zero.',
  ],
  related: ['Chart', 'BarChart', 'LineChart'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'Measures on a web',
    order: 7,
    page: {
      lead: 'Use a radar chart to compare a few things on several measures of one scale.',
      hero: 'Players',
      variants: [{ name: 'Single', title: 'One series, its rim a round number' }],
    },
  },
};

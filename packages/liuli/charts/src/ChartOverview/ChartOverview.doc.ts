import type { ComponentDoc } from '@liulidesign/core/internal/doc';

export const doc: ComponentDoc = {
  name: 'ChartOverview',
  category: 'charts',
  status: 'preview',
  since: '2026-12-03',
  summary: 'A whole series small, with a range that sets the part a chart shows',
  description:
    'ChartOverview sits under a chart that shows part of a long series: a year of days, a day of minutes. ' +
    'It draws every row small, veils the rows outside the window, and holds a range whose ends zoom and whose middle pans. ' +
    'The app owns the window and gives the chart `rows.slice(from, to + 1)`; with LineChart\'s `onBrushChange`, a drag across the chart zooms into the rows brushed.',
  keywords: ['overview', 'zoom', 'pan', 'brush', 'range', 'navigator', 'time series', 'window', 'scroll chart'],
  propsType: 'ChartOverviewProps',
  recipe: { map: 'chartOverviewRecipe', parts: 'chartOverviewParts' },
  anatomy: [
    { part: 'strip', required: true, description: 'Every row as a small area, the rows outside the window veiled; hidden from assistive tech.' },
    { part: 'frame', required: true, description: 'The outline of the rows the chart shows.' },
  ],
  accessibility: {
    pattern: null,
    name: 'label',
    description: [],
    states: [],
    keyboard: [{ keys: 'Arrow keys on a thumb', effect: 'Moves that end of the window a row at a time' }],
    contrast: [{ what: 'window outline', pair: ['accent', 'surface'], minimum: '3:1' }],
    notes: ['Each thumb is read as its name and the window in words: "First shown, Mar 2 – Apr 30".'],
  },
  guidance: {
    do: ['Start with the latest part shown, and the window wide enough to read its shape.'],
    dont: ['Use it for a series that fits the chart whole.'],
  },
  examples: [{ name: 'Zoom', title: 'Brush the chart to zoom in; drag the range to pan or zoom out' }],
  gaps: [],
  limits: ['Wheel and pinch zoom on the chart need wheel and pinch input from the View.'],
  related: ['LineChart', 'Sparkline', 'Slider'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'Zoom and pan',
    order: 18,
    page: {
      lead: 'Use an overview under a chart of a long series, so people can zoom into part of it and move along.',
      hero: 'Zoom',
      variants: [],
    },
  },
};

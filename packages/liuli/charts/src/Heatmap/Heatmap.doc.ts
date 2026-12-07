import type { ComponentDoc } from '@liulidesign/core/internal/doc';

export const doc: ComponentDoc = {
  name: 'Heatmap',
  category: 'charts',
  status: 'preview',
  since: '2026-12-03',
  summary: 'A number for each pair of two categories, or for each day, as shaded cells',
  description:
    'Heatmap draws a grid of square cells, one per row of data, each shaded by its number in one colour sorted into a few steps. ' +
    'Give `x` and `y` to lay out a matrix (hours by weekday), or `dateField` for a calendar of days: one column a week from the user\'s first weekday. ' +
    'A key under it reads "Less … More". With `onChange` a tap on a cell chooses it and its number is read out.',
  keywords: ['heatmap', 'heat map', 'matrix', 'calendar heatmap', 'contributions', 'activity', 'density', 'chart', 'graph'],
  propsType: 'HeatmapProps',
  recipe: { map: 'heatmapRecipe', parts: 'heatmapParts' },
  anatomy: [
    { part: 'grid', required: true, description: 'The row names and the cells beside them.' },
    { part: 'rowNames', required: true, description: 'Each row\'s name at the start; a calendar names every other weekday.' },
    { part: 'columnNames', required: true, description: 'Each column\'s name along the top; a calendar names a month over the week it starts.' },
    { part: 'cells', required: true, description: 'A box with the grid\'s proportions, as wide as the body.' },
    { part: 'drawing', required: true, description: 'Every cell in one drawing, empty ones faint; the chosen one outlined. Hidden from assistive tech, which reads the cells in a list.' },
    { part: 'key', required: false, description: 'The shades from "Less" to "More".' },
    { part: 'reading', required: true, description: 'Every cell with a number as "name: value", for assistive tech only; with `onChange` each is a button.' },
  ],
  accessibility: {
    pattern: null,
    name: 'label',
    description: [],
    states: [{ state: 'pressed', from: 'value' }, { state: 'busy', from: 'isLoading' }],
    keyboard: [
      { keys: 'Tab', effect: 'Moves through the cells in the reading list when they can be chosen' },
      { keys: 'Enter or Space', effect: 'Chooses the cell, or lets it go' },
    ],
    contrast: [
      { what: 'the darkest shade', pair: ['chart-1', 'surface'], minimum: '3:1' },
      { what: 'names and key', pair: ['text-muted', 'surface'], minimum: '4.5:1' },
    ],
    notes: [
      'Shades alone carry the number on screen; every cell is read with its value, and a summary gives the lowest and highest.',
      'The cells are one drawing whatever their number, so a year of days costs as much as a week.',
    ],
  },
  guidance: {
    do: [
      'Use it to find when or where something peaks across two dimensions: hours by weekday, days of a year.',
      'Keep `steps` at four to six; more shades are hard to tell apart.',
      'Give the rows in the order the names should run; the matrix keeps the order each name first appears in.',
    ],
    dont: [
      'Use it to compare exact values; use a BarChart.',
      'Use it for values below and above zero meaning opposite things; one colour cannot show two directions.',
    ],
  },
  examples: [
    { name: 'Hours', title: 'Hours by weekday, a cell chosen by a tap' },
    { name: 'Calendar', title: 'A calendar of days, one column a week' },
  ],
  gaps: [],
  limits: [
    'Shades split the range from zero, or from the lowest value when it is below zero, to the highest, evenly.',
    'A calendar needs days as `YYYY-MM-DD`; other values are left out.',
  ],
  related: ['Chart', 'BarChart'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'Shaded cells',
    order: 8,
    page: {
      lead: 'Use a heatmap to see where a number peaks across two dimensions, or across the days of a year.',
      hero: 'Hours',
      variants: [{ name: 'Calendar', title: 'A calendar of days, one column a week' }],
    },
  },
};

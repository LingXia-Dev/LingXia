import type { ComponentDoc } from '@liulidesign/core/internal/doc';

export const doc: ComponentDoc = {
  name: 'CandlestickChart',
  category: 'charts',
  status: 'preview',
  since: '2026-12-03',
  summary: 'Prices over time as candles: open, high, low and close',
  description:
    'CandlestickChart draws one candle per period: a body between its open and close on a wick from its low to its high, in one colour when it closed higher and the other when lower. ' +
    'Rising periods are green and falling ones red by default, the other way round in Chinese, Japanese and Korean pages; `risingTone` sets it. ' +
    'Give `volumeField` for quiet bars along the foot on their own scale. With `onChange` a tap chooses a period and its four prices are read out.',
  keywords: ['candlestick chart', 'ohlc', 'stock chart', 'price chart', 'k line', 'finance', 'trading', 'chart', 'graph'],
  propsType: 'CandlestickChartProps',
  recipe: { map: 'candlestickChartRecipe', parts: 'candlestickChartParts' },
  anatomy: [
    { part: 'drawing', required: true, description: 'The volume bars, then the wicks and bodies, one path each for rising and falling periods. Hidden from assistive tech, which reads the periods in a list.' },
    { part: 'target', required: false, description: 'With `onChange`: over the plot, it hears the tap that chooses a period.' },
    { part: 'reading', required: true, description: 'Every period with its open, high, low, close and volume, for assistive tech only; with `onChange` each is a button.' },
  ],
  accessibility: {
    pattern: null,
    name: 'label',
    description: [],
    states: [{ state: 'pressed', from: 'value' }, { state: 'busy', from: 'isLoading' }],
    keyboard: [
      { keys: 'Tab', effect: 'Moves through the periods in the reading list' },
      { keys: 'Enter or Space', effect: 'Chooses the period, or lets it go' },
    ],
    contrast: [
      { what: 'rising candles', pair: ['success-mark', 'surface'], minimum: '3:1' },
      { what: 'falling candles', pair: ['danger-mark', 'surface'], minimum: '3:1' },
      { what: 'scale labels', pair: ['text-muted', 'surface'], minimum: '4.5:1' },
    ],
    notes: [
      'Each period is read with its four prices in words, so rising and falling do not rest on colour.',
      'The summary reads the closing prices: their range, first and last, and whether they rose or fell.',
    ],
  },
  guidance: {
    do: [
      'Use it for a price over periods where the spread within each period matters: shares, currencies, commodities.',
      'Pass `formatValue` with the currency.',
      'Leave `risingTone` to the page\'s language unless the market the app serves has its own convention.',
    ],
    dont: [
      'Use it for a single value per period; use a LineChart.',
      'Draw more periods than the plot is wide in candles; show a coarser period instead.',
    ],
  },
  examples: [
    { name: 'Prices', title: 'Daily prices with volume, a day chosen by a tap' },
    { name: 'RedUp', title: 'Rising periods in red' },
  ],
  gaps: [],
  limits: [
    'A period missing any of its four prices is left out of the drawing and read as a dash.',
    'Volume takes the bottom fifth of the plot, on its own scale with no labels.',
  ],
  related: ['Chart', 'LineChart', 'BarChart'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'Price candles',
    order: 11,
    page: {
      lead: 'Use a candlestick chart for a price over periods, with each period\'s open, high, low and close.',
      hero: 'Prices',
      variants: [{ name: 'RedUp', title: 'Rising periods in red' }],
    },
  },
};

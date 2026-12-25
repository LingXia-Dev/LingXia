export const codeParts = {
  inline: 'span',
  block: 'view',
  header: 'view',
  title: 'text',
  scroll: 'scroll',
  split: 'view',
  lines: 'view',
  tints: 'view',
  tint: 'view',
  gutter: 'text',
  signs: 'text',
  mark: 'span',
  headerLine: 'span',
  text: 'text',
  syntax: 'span',
  chunks: 'view',
  wrap: 'view',
  capped: 'scroll',
  fold: 'view',
  runs: 'view',
  runGap: 'view',
  run: 'button',
  runIcon: 'vector',
  runLabel: 'text',
  more: 'button',
  moreLabel: 'text',
  moreIcon: 'vector',
} as const;

/**
 * Code is the one text whose meaning needs a face: the platform's fixed-width one, by its generic
 * name, on a tint of the text color. Markdown's code uses the same classes.
 */
export const codeRecipe = {
  inline: {
    base: 'font-mono bg-text/8',
  },
  block: {
    base: 'self-stretch overflow-hidden rounded-control bg-text/6',
  },
  header: {
    base: 'flex-row items-center gap-3 min-h-10 ps-3 pe-1.5 border-b border-line',
  },
  title: {
    base: 'grow basis-0 min-w-0 truncate text-footnote font-medium text-muted',
  },
  /** Long lines scroll sideways; they never wrap, since a wrapped line reads as two. */
  scroll: {
    base: 'self-stretch overflow-x-auto p-3',
    /** Tints reach the block's sides, so the inline padding moves onto the columns. */
    lined: 'self-stretch overflow-x-auto py-3',
    // An edge the lines run on under fades: past the end at rest, past both mid-scroll.
    more: {
      end: 'mask-[linear-gradient(to_left,transparent_0,#000_1.5rem)] rtl:mask-[linear-gradient(to_right,transparent_0,#000_1.5rem)]',
      start: 'mask-[linear-gradient(to_right,transparent_0,#000_1.5rem)] rtl:mask-[linear-gradient(to_left,transparent_0,#000_1.5rem)]',
      both: 'mask-[linear-gradient(to_right,transparent_0,#000_1.5rem),linear-gradient(to_left,transparent_0,#000_1.5rem)]',
    },
  },
  /**
   * Numbers, signs and code side by side over the tints. Every column and every tint row is 1.5 of the
   * same font size high per line, so the rows stay under their lines in any pack and at any text size.
   */
  lines: {
    base: 'relative self-start min-w-full flex-row text-footnote',
  },
  /** A split diff: the old file and the new side by side, each scrolling sideways on its own, a rule between them. */
  split: {
    base: 'flex-row items-start',
    side: 'grow basis-0 min-w-0',
    after: 'border-s border-line',
  },
  tints: {
    base: 'absolute inset-0',
  },
  tint: {
    base: 'h-[1.5em] self-stretch',
    context: '',
    added: 'bg-success-soft',
    removed: 'bg-danger-soft',
    header: 'bg-text/6',
    highlighted: 'bg-accent-soft',
    /** A split diff's row with no line on this side, facing a line on the other. */
    filler: 'bg-text/3',
  },
  gutter: {
    base: 'shrink-0 ps-3 pe-3 border-e border-line font-mono text-footnote leading-[1.5] text-end text-muted tabular-nums whitespace-pre select-none',
  },
  signs: {
    base: 'shrink-0 ps-3 font-mono text-footnote leading-[1.5] whitespace-pre select-none',
    numbered: 'ps-2',
  },
  /** A changed line's number and sign carry the change, so it reads without the tint's color. */
  mark: {
    context: 'text-muted',
    header: 'text-muted',
    added: 'text-success',
    removed: 'text-danger',
  },
  headerLine: {
    base: 'text-muted',
  },
  /**
   * A few kinds of token, each in one color that reads at 4.5:1 on the block and on its line tints;
   * names, operators and punctuation stay the text color. Categorical hues, never status ones: a
   * string is not a success.
   */
  syntax: {
    keyword: 'text-accent',
    string: 'text-chart-5',
    number: 'text-chart-4',
    type: 'text-chart-7',
    comment: 'text-muted',
  },
  /** Code past one text's runs: its texts stacked, line under line. */
  chunks: {
    base: 'shrink-0',
  },
  /** Wrapped code: no sideways scroll, lines break at the block's width; `anywhere`, so that a message's bubble around it narrows too. */
  wrap: {
    base: 'self-stretch p-3',
  },
  /** Past `maxHeight` the code scrolls up and down; at its end the page takes over. */
  capped: {
    base: 'self-stretch overflow-y-auto overscroll-contain',
  },
  text: {
    base: 'font-mono text-footnote text-text',
    unwrapped: 'self-start whitespace-pre',
    wrapped: 'self-stretch whitespace-pre-wrap wrap-anywhere',
    selectable: 'select-text',
    lined: 'shrink-0 pe-3 leading-[1.5]',
    start: 'ps-3',
    afterSign: 'ps-2',
  },
  /** A diff's folded run: the row over the code is a button, one line high, the rest of the layer lets presses through. */
  runs: {
    base: 'absolute inset-0 pointer-events-none',
  },
  runGap: {
    base: 'h-[1.5em]',
  },
  run: {
    base: 'h-[1.5em] self-stretch flex-row items-center gap-1.5 px-3 pointer-events-auto hover:bg-accent/6 active:bg-accent/10 focus-visible:inset-ring-2 focus-visible:inset-ring-focus',
  },
  runIcon: {
    base: 'size-4 text-muted',
  },
  runLabel: {
    base: 'text-footnote font-medium text-accent',
  },
  /** Under folded code: a hairline, and the button that shows the rest. */
  fold: {
    base: 'flex-row border-t border-line px-1.5 py-1',
  },
  more: {
    base: 'min-h-9 px-2 flex-row items-center gap-1 rounded-control hover:bg-accent/6 active:bg-accent/10 focus-visible:ring-2 focus-visible:ring-focus',
  },
  moreLabel: {
    base: 'text-footnote font-medium text-accent',
  },
  moreIcon: {
    base: 'size-4 text-accent',
  },
} as const;

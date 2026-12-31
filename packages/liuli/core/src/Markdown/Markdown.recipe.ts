import type { MarkdownSize } from './Markdown';

export const markdownParts = {
  root: 'view',
  growing: 'text',
  heading: 'text',
  paragraph: 'text',
  image: 'image',
  run: 'span',
  link: 'link',
  list: 'view',
  item: 'view',
  marker: 'text',
  itemBody: 'view',
  taskSlot: 'view',
  taskGhost: 'text',
  task: 'view',
  quote: 'view',
  rule: 'view',
  cell: 'text',
  reference: 'span',
  notes: 'view',
  note: 'text',
} as const;

/**
 * Reading text: paragraphs in the body role with open line height, headings a step apart in
 * weight more than in size, lists hung from quiet markers. Code sits on a tint of the text
 * color. Nothing is colored but links.
 */
export const markdownRecipe = {
  /** A long address is cut at the edge; `anywhere`, so that a message's bubble around it narrows too. */
  root: {
    base: 'self-stretch text-pretty wrap-anywhere',
    size: { sm: 'gap-2', md: 'gap-3' } satisfies Record<MarkdownSize, string>,
    selectable: 'select-text',
  },
  /** The block still being written, and a text in it: words already read stay on their line while more come. */
  growing: {
    base: 'text-wrap',
  },
  heading: {
    base: 'text-text font-semibold',
    whole: 'text-balance',
    level: { 1: 'text-title', 2: 'text-callout', 3: 'text-body', 4: 'text-footnote text-muted' } satisfies Record<1 | 2 | 3 | 4, string>,
    /** With the column's gap, 24 above the first two levels and 16 above the rest, 8 below; at `sm`, 16, 10 and 6. */
    above: {
      sm: { 1: 'mt-2', 2: 'mt-2', 3: 'mt-0.5', 4: 'mt-0.5' },
      md: { 1: 'mt-3', 2: 'mt-3', 3: 'mt-1', 4: 'mt-1' },
    } satisfies Record<MarkdownSize, Record<1 | 2 | 3 | 4, string>>,
    below: { sm: '-mb-0.5', md: '-mb-1' } satisfies Record<MarkdownSize, string>,
  },
  /** At its picture's size, never wider than the text; its height follows its width. */
  image: {
    base: 'max-w-full h-auto self-start rounded-control',
  },
  paragraph: {
    base: 'text-text',
    size: { sm: 'text-footnote', md: 'text-body' } satisfies Record<MarkdownSize, string>,
  },
  run: {
    strong: 'font-semibold',
    emphasis: 'italic',
    struck: 'line-through text-muted',
    code: 'font-mono bg-text/8',
  },
  link: {
    base: 'text-accent underline active:text-accent/70',
  },
  list: {
    base: 'self-stretch gap-1',
  },
  item: {
    base: 'flex-row items-start gap-2 self-stretch',
  },
  marker: {
    base: 'shrink-0 min-w-5 text-end text-muted tabular-nums',
  },
  itemBody: {
    base: 'grow shrink basis-0 min-w-0 gap-1',
  },
  // The mark is centered on the first line of its item: an empty run in the item's type gives the slot that line's height at any text size.
  taskSlot: {
    base: 'shrink-0 flex-row items-center justify-end',
    // In the item's type, so the column grows with its mark.
    size: { sm: 'text-footnote w-[1.54em]', md: 'text-body w-[1.33em]' } satisfies Record<MarkdownSize, string>,
  },
  taskGhost: {
    base: '',
  },
  task: {
    base: 'shrink-0 items-center justify-center rounded-[calc(var(--radius-checkbox)*0.8)] border-2',
    // In the item's type, so the mark grows with the text, capped by the View at 1.5×.
    size: { sm: 'text-footnote size-[1.23em]', md: 'text-body size-[1.07em]' } satisfies Record<MarkdownSize, string>,
    open: 'border-line-strong',
    done: 'border-accent-solid bg-accent-solid text-on-accent-solid',
    tick: { sm: 'size-[0.92em]', md: 'size-[0.8em]' } satisfies Record<MarkdownSize, string>,
  },
  quote: {
    base: 'self-stretch gap-2 ps-3 border-s-2 border-line-strong',
  },
  rule: {
    base: 'self-stretch h-px bg-line',
  },
  /** Whole words, as in the Table's own stacked name: its longest one pushes the figure under it. */
  cell: {
    base: 'min-w-0 text-footnote break-words',
  },
  reference: {
    base: 'text-accent',
  },
  /** The footnotes, after a short hairline that ends the text above them. */
  notes: {
    base: 'self-stretch gap-1 pt-3 mt-1 border-t border-line',
  },
  note: {
    base: 'text-footnote text-muted',
    body: 'grow shrink basis-0 min-w-0',
  },
} as const;

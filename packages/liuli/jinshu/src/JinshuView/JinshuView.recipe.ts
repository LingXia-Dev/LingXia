import type { ImageSize } from '../schema/types';
import type { CodeTokenKind } from '../internal/codeTokens';

export const jinshuViewParts = {
  root: 'view',
  docTitle: 'text',
  findBar: 'view',
  resume: 'view',
  agentBar: 'view',
  activity: 'view',
  heading: 'text',
  paragraph: 'text',
  quote: 'view',
  callout: 'view',
  list: 'view',
  code: 'view',
  math: 'view',
  table: 'view',
  divider: 'view',
  image: 'view',
  video: 'view',
  audio: 'view',
  file: 'view',
  columns: 'view',
  customBlock: 'view',
  endMark: 'text',
} as const;

/** The document's typography and rhythm, in Liuli's theme roles and scale names. */
export const jinshuViewRecipe = {
  /** Every text in it is the document's: a word longer than its line is cut, not run past the edge. */
  root: {
    /** Focused by code alone, as a notice or Find closes: the whole of it needs no ring. */
    focus: 'focus-visible:ring-0',
    base: 'w-full max-w-[65ch] gap-0 break-words',
    wide: 'w-full gap-0 break-words',
    /** `scrollable`: the app bounds it; the measure moves to each row, so the scroll spans the width. */
    scrollable: 'w-full min-h-0 gap-0 break-words',
  },
  /** `scrollable`: the list of blocks and the rows it builds near the screen. */
  rows: {
    list: 'grow basis-0 min-h-0',
    // In the page's scroll. A list clips what stands out of it: room for the change bar.
    page: '-mx-3 px-3',
    row: 'w-full items-center',
    measure: 'w-full max-w-[65ch]',
    wide: 'w-full',
  },
  /** `scrollable`: under the last block once the reader has scrolled there. Its room is kept, so nothing moves. */
  endMark: {
    base: 'select-none pt-8 pb-6 text-center text-footnote text-muted transition-opacity duration-base ease-standard',
    hidden: 'opacity-0',
  },
  skeleton: {
    base: 'gap-4 py-2',
    title: 'w-2/3',
    lines: 'w-full',
    block: 'w-full h-36 rounded-container',
  },
  unavailable: {
    base: 'grow justify-center',
  },
  resume: {
    base: 'select-none mb-5 flex-row items-center gap-1 rounded-control bg-accent-soft/50 ps-3 pe-1 py-1',
  },
  resumeText: {
    base: 'grow min-w-0 truncate text-footnote text-text',
  },
  /** The agent bar and whole-document marks, held at the top of the page's scroll while reading. */
  agentHeader: {
    base: 'select-none sticky top-0 z-10 gap-2 bg-canvas pb-3',
  },
  /** An agent's latest change: who, how much, View and Dismiss; the editor's bar without Undo. */
  agentBar: {
    base: 'w-full flex-row flex-wrap items-center justify-between gap-2 rounded-control bg-accent-soft/40 ps-3 pe-1.5 py-1',
    text: 'text-footnote font-medium text-text min-w-0 shrink',
    actions: 'flex-row items-center gap-0.5 shrink-0',
  },
  /** An agent writing here; nothing to press in a reader. */
  activity: {
    base: 'select-none w-full flex-row items-center gap-2 rounded-control bg-info-soft/40 px-3 py-1.5',
    // Above the block it marks, which keeps its own gap below.
    block: 'mt-4',
    dot: 'size-2 shrink-0 rounded-full bg-info',
    text: 'grow min-w-0 text-footnote text-text truncate',
  },
  /** A change bar at a changed block's start edge, as in the editor. */
  agentChanged: {
    base: 'absolute -start-3 top-0.5 bottom-0.5 w-0.75 rounded-full bg-accent',
  },
  findBar: {
    base: 'w-full max-w-[74ch] mx-auto gap-1.5 rounded-control border border-line bg-surface px-1.5 py-1.5',
    row: 'flex-row flex-wrap items-center gap-1.5',
    spoken: 'sr-only',
    /** Under the find field: the toggle's width plus the gap. */
    replaceRow: 'flex-row flex-wrap items-center gap-1.5 ps-[38px]',
    field: 'grow min-w-24 basis-0 rounded-control bg-surface-sunken px-2.5 py-1 text-footnote text-text placeholder:text-muted',
    count: 'text-caption tabular-nums text-muted',
    error: 'text-caption text-danger',
    group: 'flex-row items-center gap-0.5',
  },
  docTitle: {
    base: 'text-display font-semibold text-text mb-4',
    /** A title of Latin letters. */
    tight: 'tracking-tight',
    /** Where it is read, not typed in. */
    read: 'text-balance',
  },
  heading: {
    base: 'font-semibold text-text',
    tight: 'tracking-tight',
    read: 'text-balance',
    level: {
      1: 'text-display',
      2: 'text-title',
      3: 'text-callout',
      4: 'text-body',
    },
  },
  paragraph: {
    base: 'text-body leading-relaxed text-text',
  },
  run: {
    bold: 'font-semibold',
    italic: 'italic',
    underline: 'underline',
    strike: 'line-through',
    // Translucent so the chip reads on a tinted callout or highlight in both themes.
    code: 'font-mono text-footnote bg-text/8 text-text',
    sub: 'text-caption',
    super: 'text-caption',
    highlight: {
      accent: 'bg-accent-soft text-text',
      warning: 'bg-warning-soft text-text',
      success: 'bg-success-soft text-text',
      danger: 'bg-danger-soft text-text',
    },
    link: 'text-accent underline',
    math: 'font-serif italic text-body text-text',
    atom: 'text-footnote font-medium bg-accent-soft text-accent',
    // The delimiters an open field shows around its marks.
    syntax: 'text-muted',
  },
  quote: {
    base: 'border-s-2 border-accent ps-4 py-0.5 gap-2 text-muted',
  },
  callout: {
    base: 'rounded-container p-4 gap-2',
    body: 'gap-1',
    tone: {
      info: 'bg-info-soft',
      tip: 'bg-success-soft',
      warning: 'bg-warning-soft',
      danger: 'bg-danger-soft',
    },
    title: {
      info: 'text-footnote font-semibold text-info',
      tip: 'text-footnote font-semibold text-success',
      warning: 'text-footnote font-semibold text-warning',
      danger: 'text-footnote font-semibold text-danger',
    },
  },
  list: {
    base: 'gap-1.5',
    item: 'flex-row items-start gap-2',
    marker: 'text-body leading-relaxed text-muted shrink-0 min-w-4 text-center select-none',
    body: 'grow min-w-0 gap-1.5',
    /** Reaches 4 px past the box on every side, into the gaps around it. */
    checkbox: 'size-6 min-w-0 min-h-0 p-1 -mx-1 -mb-1 shrink-0 rounded-[calc(var(--radius-checkbox)*0.8)]',
    box: 'size-4 rounded-[calc(var(--radius-checkbox)*0.8)] border items-center justify-center',
    boxDone: 'bg-accent border-accent',
    boxOpen: 'border-line-strong bg-surface',
    tick: 'size-3 text-on-accent',
    done: 'text-muted',
  },
  code: {
    root: 'rounded-container border border-line bg-surface-sunken overflow-hidden',
    header: 'select-none flex-row items-center justify-between px-3.5 py-2 border-b border-line bg-surface',
    lang: 'min-w-0 text-caption font-mono font-medium text-muted',
    lineText: 'text-footnote font-mono text-text whitespace-pre',
    body: 'self-stretch overflow-x-auto py-3',
    /** A stretch of lines: numbers beside text. */
    part: 'relative self-start min-w-full flex-row font-mono text-footnote',
    /** The parts of a long block. */
    parts: 'self-start w-full font-mono text-footnote',
    // Each tint row is `h-[1.5em]`, matching `leading-[1.5]` on the same text size, so it holds at any text scale.
    marks: 'absolute inset-0',
    mark: 'h-[1.5em] self-stretch',
    markOn: 'bg-accent-soft border-s-2 border-accent',
    numbers: 'shrink-0 ps-3.5 pe-3 border-e border-line font-mono text-footnote leading-[1.5] text-end text-muted tabular-nums whitespace-pre select-none',
    text: 'shrink-0 ps-3.5 pe-3.5 font-mono text-footnote leading-[1.5] text-text whitespace-pre',
    token: {
      plain: '',
      keyword: 'text-accent font-medium',
      string: 'text-success',
      comment: 'text-muted italic',
      number: 'text-warning',
      type: 'text-info',
      attribute: 'text-muted',
    } satisfies Record<CodeTokenKind, string>,
  },
  math: {
    root: 'py-2 items-center justify-center',
    scroll: 'w-full overflow-x-auto',
    // The formula is many small texts; `source` over it selects and copies as its LaTeX.
    inner: 'relative min-w-full items-center justify-center select-none',
    source: 'absolute inset-0 text-callout font-mono text-center text-transparent select-all',
    label: 'text-caption font-mono text-muted self-end mb-1',
    latex: 'font-mono text-callout text-text text-center',
  },
  table: {
    frame: 'rounded-container border border-line bg-surface overflow-hidden',
    scroll: 'w-full overflow-x-auto',
    // The run-under edge fades: past the end at rest, past both mid-scroll.
    more: {
      end: 'mask-[linear-gradient(to_left,transparent_0,#000_1.5rem)] rtl:mask-[linear-gradient(to_right,transparent_0,#000_1.5rem)]',
      start: 'mask-[linear-gradient(to_right,transparent_0,#000_1.5rem)] rtl:mask-[linear-gradient(to_left,transparent_0,#000_1.5rem)]',
      both: 'mask-[linear-gradient(to_right,transparent_0,#000_1.5rem),linear-gradient(to_left,transparent_0,#000_1.5rem)]',
    },
    grid: 'relative w-full',
    /** Tells which columns of a wide table are on screen. */
    marks: 'absolute top-0 inset-x-0 h-px flex-row pointer-events-none',
    headerRow: 'flex-row border-b border-line bg-surface-sunken',
    /** The reader's header row stays at the top of the page's scroll while its table is in view; the table still carries it sideways. */
    headerPinned: 'sticky top-0 z-10',
    row: 'flex-row border-b border-line',
    cell: {
      box: 'relative px-3 py-2 justify-center',
      header: 'text-footnote font-semibold text-text',
      text: 'text-footnote text-text',
    },
  },
  /** Rows so many that only those near the screen are built, with where a row to show will be. */
  many: {
    base: 'relative',
    aim: 'absolute start-0 size-px pointer-events-none',
  },
  divider: {
    base: 'h-px w-full bg-line',
  },
  media: {
    // The figure's gap spaces it, the same under an image as under a video.
    caption: 'text-footnote text-muted text-center',
    errorBox: 'select-none rounded-container border border-line bg-surface-sunken p-6 items-center justify-center gap-2',
    error: 'text-footnote text-muted',
    /** The end of a description too long for a name: read, never drawn. */
    unsaid: 'sr-only select-none',
  },
  image: {
    figure: 'gap-2',
    size: { sm: 'w-1/2 self-center', md: 'w-3/4 self-center', full: 'w-full' } satisfies Record<ImageSize, string>,
    frame: 'rounded-container overflow-hidden border border-line bg-surface-sunken w-full',
    picture: 'size-full',
  },
  video: {
    base: 'w-full gap-2',
    frame: 'select-none bg-surface-sunken',
    seekNote: 'select-none text-caption text-muted',
  },
  /** In an editor, over media not yet selected: a press selects it, and only the play control also plays. */
  press: {
    frame: 'relative',
    cover: 'absolute inset-0 z-10 rounded-container',
    center: 'absolute inset-0 z-10 items-center justify-center',
    // Over the player's own start disc, a 44-point target.
    play: 'size-11 rounded-full',
    raised: 'relative z-20',
  },
  chapters: {
    base: 'select-none self-stretch overflow-x-auto',
    row: 'flex-row gap-1 min-w-max',
  },
  file: {
    /** Where the buttons would leave the name less than a word's room, they go under it. */
    card: 'relative flex-row flex-wrap items-center justify-between gap-3 rounded-container border border-line bg-surface p-3.5',
    badge: 'select-none px-2 py-1 rounded-segment bg-accent-soft text-caption font-mono font-semibold text-accent shrink-0',
    info: 'grow min-w-0 gap-0.5',
    name: 'text-body font-medium text-text',
    meta: 'text-footnote text-muted',
    main: 'flex-row items-center gap-3 grow basis-40 min-w-0',
    actions: 'select-none flex-row items-center gap-2 shrink-0',
    // A badge keeps to the start of its row unless told; here it is centered with the buttons.
    inline: 'self-center',
  },
  audio: {
    card: 'rounded-container border border-line bg-surface p-4 gap-3 relative overflow-hidden',
    // Plays the source with no picture; the card is the player.
    player: 'absolute top-0 start-0 size-0 opacity-0',
    row: 'flex-row items-center gap-3',
    toggle: 'size-10 shrink-0 rounded-full items-center justify-center bg-accent-solid text-on-accent-solid active:opacity-80',
    toggleGlyph: 'size-5',
    main: 'grow min-w-0 gap-1',
    // Title, rate and time share one baseline.
    header: 'flex-row items-baseline justify-between gap-2',
    title: 'text-body font-medium text-text truncate',
    meta: 'select-none flex-row items-baseline gap-2 shrink-0',
    rateButton: 'rounded-segment bg-surface-sunken px-1.5 py-0.5 hover:bg-text/10',
    rateText: 'text-caption font-medium tabular-nums text-muted',
    time: 'text-caption tabular-nums text-muted',
    slider: 'w-full',
    errorRow: 'flex-row items-center justify-between gap-2',
    error: 'text-caption text-danger',
    transcript: 'gap-2',
  },
  details: {
    body: 'gap-1',
  },
  columns: {
    base: 'flex-row items-start gap-5',
    stacked: 'gap-4',
    column: 'min-w-0',
  },
  customBlock: {
    base: 'rounded-container border border-dashed border-line bg-surface-sunken p-3.5 gap-1',
    type: 'text-caption font-mono text-muted',
    failed: 'text-caption font-mono text-danger',
    fallback: 'text-footnote text-muted',
  },
  highlightUpdate: {
    base: 'bg-accent-soft/60 rounded-control transition-colors duration-slow',
  },
  selectable: 'select-text',
  /** The gap above a block, by what precedes it. */
  spacing: {
    heading: 'mt-7',
    headingAfterHeading: 'mt-3',
    afterHeading: 'mt-2.5',
    divider: 'mt-5',
    spacious: 'mt-4',
    text: 'mt-3',
  },
} as const;

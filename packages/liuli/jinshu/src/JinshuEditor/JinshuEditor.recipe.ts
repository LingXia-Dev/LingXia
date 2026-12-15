export const jinshuEditorParts = {
  root: 'view',
  scroll: 'scroll',
  header: 'view',
  footer: 'view',
  footerInner: 'view',
  toolbar: 'view',
  toolbarScroll: 'scroll',
  toolbarRow: 'view',
  toolbarEnd: 'view',
  toolbarSep: 'view',
  history: 'view',
  saved: 'view',
  wordCount: 'text',
  link: 'view',
  math: 'view',
  findBar: 'view',
  agentBar: 'view',
  activity: 'view',
  queue: 'view',
  unanchored: 'view',
  stream: 'view',
  loading: 'text',
  canvas: 'view',
  source: 'view',
  row: 'view',
  title: 'button',
  block: 'view',
  gutter: 'view',
  blocks: 'view',
  grip: 'view',
  moved: 'text',
  mathEditor: 'view',
  textEditor: 'view',
  textBlock: 'view',
  objectBlock: 'view',
  selectionBar: 'view',
  bubbleBar: 'view',
  suggestions: 'view',
  suggestion: 'view',
  slashMenu: 'view',
  insertPanel: 'view',
  tablePicker: 'view',
  trailing: 'button',
} as const;

/**
 * The editing chrome around the document: a compact formatting and insert pill docked at the bottom
 * (riding above the keyboard on phones) with word count and save state at the trailing end, a quiet
 * top strip that appears only for search or an agent's changes and review queue, a gutter of block
 * handles on desktop, a selection bar under a selected media or table block, and suggestions reviewed
 * in place under their block. Opening the editor shifts nothing at the top of the document.
 */
export const jinshuEditorRecipe = {
  /** `scrollable`: the editor's own scroll; the app bounds it. */
  scroll: {
    base: 'w-full min-h-0',
  },
  root: {
    base: 'w-full gap-4',
    // Room for the bottom bar when it rides fixed above a phone's soft keyboard.
    keyboardPad: 'pb-14',
    /** Files are dragged over it. */
    dropOver: 'rounded-container bg-accent-soft',
  },
  /** Appears only when find, an agent batch, activity or the review queue is open; pinned at the top. */
  header: {
    base: 'w-full gap-2 bg-canvas',
    sticky: 'sticky top-0 z-10 pb-2',
  },
  /** Bottom dock: sticky at the foot of the scroll, or riding above the soft keyboard on phones. */
  footer: {
    base: 'w-full pt-2 pb-3',
    // On the page's canvas, so text scrolling past ends at the dock instead of showing between and through its capsules.
    sticky: 'sticky bottom-0 z-10 bg-canvas',
    // On a compact phone screen, the active editor's dock pins to the bottom of the page instead of floating mid-scroll above later sections.
    mobileDock: 'fixed start-0 end-0 bottom-0 z-10 pt-2 pb-2',
    keyboard: 'fixed start-0 end-0 z-20 flex-row items-center gap-1.5 border-t border-line bg-surface-raised ps-1.5 pe-2 py-1',
  },
  /** One row, centered under the document: the pill, then the status; the status wraps under it only when both can't fit. */
  footerInner: {
    base: 'w-full flex-row flex-wrap items-center justify-center gap-2 px-2',
    keyboard: 'grow min-w-0 flex-row items-center gap-1.5',
  },
  /** Floating formatting & insert capsule ahead of the status; flat inside the phone keyboard bar. */
  toolbar: {
    base: 'relative max-w-full min-w-0 flex-row items-center rounded-container border border-line bg-surface-raised px-1.5 py-1 shadow-raised',
    keyboard: 'relative grow min-w-0 flex-row items-center',
  },
  toolbarScroll: {
    base: 'max-w-full min-w-0 overflow-x-auto',
  },
  /** A quiet fade over an edge with more buttons scrolled past it: solid steps of the bar's own surface, outermost last. */
  toolbarFade: {
    // Plain views take no taps, so the half-covered button under them stays pressable.
    end: ['absolute top-0 bottom-0 w-1.5 end-4.5 bg-surface-raised/25', 'absolute top-0 bottom-0 w-1.5 end-3 bg-surface-raised/50', 'absolute top-0 bottom-0 w-1.5 end-1.5 bg-surface-raised/75', 'absolute top-0 bottom-0 w-1.5 end-0 bg-surface-raised'],
    start: ['absolute top-0 bottom-0 w-1.5 start-4.5 bg-surface-raised/25', 'absolute top-0 bottom-0 w-1.5 start-3 bg-surface-raised/50', 'absolute top-0 bottom-0 w-1.5 start-1.5 bg-surface-raised/75', 'absolute top-0 bottom-0 w-1.5 start-0 bg-surface-raised'],
  },
  toolbarRow: {
    base: 'flex-row items-center gap-0.5 min-w-max',
  },
  /** Status and utilities: a second capsule of the pill's surface and height, so they read as part of the dock. */
  toolbarEnd: {
    base: 'flex-row items-center gap-1 shrink-0 rounded-container border border-line bg-surface-raised px-1.5 py-1 shadow-raised',
  },
  toolbarSep: {
    base: 'w-px h-4 bg-line mx-1 shrink-0',
  },
  history: {
    base: 'w-full gap-2',
    empty: 'text-footnote text-muted py-2',
    scroll: 'max-h-72',
    list: 'gap-0.5',
    entry: 'flex-row items-center justify-between gap-2 rounded-control px-2 py-1.5',
    entryBody: 'grow min-w-0 gap-0.5',
    note: 'text-footnote truncate',
    noteUndone: 'text-faint line-through',
    noteDone: 'text-text',
    origin: 'text-caption text-muted',
  },
  wordCount: { base: 'text-caption text-muted px-1.5 shrink-0' },
  saved: {
    base: 'flex-row items-center gap-1 px-1.5',
    glyph: 'size-3.5 text-success',
    label: 'text-caption text-muted',
  },
  link: {
    base: 'w-full gap-2.5',
    text: 'w-full rounded-control border border-line-strong bg-surface px-2.5 py-1.5 text-footnote text-text',
    href: 'w-full rounded-control border border-line-strong bg-surface px-2.5 py-1.5 text-footnote font-mono text-text',
    sections: 'gap-1',
    sectionsTitle: 'text-caption text-muted',
    sectionList: 'gap-0.5',
    section: 'rounded-control px-2 py-1 text-start hover:bg-text/5',
    sectionSelected: 'bg-accent-soft',
    sectionText: 'text-footnote text-text truncate',
    actions: 'flex-row justify-end',
  },
  math: {
    base: 'w-full gap-2.5',
    preview: 'rounded-control bg-surface-sunken p-3 min-h-14 items-center justify-center',
    source: 'w-full rounded-control border border-line-strong bg-surface px-2.5 py-1.5 font-mono text-footnote text-text',
    actions: 'flex-row justify-end gap-1.5',
  },
  /** The fields, the count and the button groups wrap among themselves; close stays at the end of the first row. */
  findBar: {
    base: 'w-full max-w-[74ch] mx-auto flex-row items-start gap-2 rounded-control border border-line bg-surface px-2.5 py-2',
    fields: 'grow min-w-0 flex-row flex-wrap items-center gap-2',
    field: 'grow min-w-28 basis-28 rounded-control bg-surface-sunken px-2.5 py-1 text-footnote text-text',
    count: 'text-caption tabular-nums text-muted',
    error: 'text-caption text-danger',
    group: 'flex-row items-center gap-0.5',
  },
  /** One agent batch: who changed how much, with view and undo for that batch only. */
  agentBar: {
    base: 'w-full max-w-[74ch] mx-auto flex-row flex-wrap items-center justify-between gap-2 rounded-control bg-accent-soft/40 ps-3 pe-1.5 py-1',
    text: 'text-footnote font-medium text-text min-w-0 shrink',
    actions: 'flex-row items-center gap-0.5 shrink-0',
  },

  /** An agent reading or writing here. */
  activity: {
    base: 'w-full flex-row items-center gap-2 rounded-control bg-info-soft/40 ps-3 pe-1.5 py-1',
    top: 'max-w-[74ch] mx-auto',
    dot: 'size-2 shrink-0 rounded-full bg-info',
    text: 'grow min-w-0 text-footnote text-text truncate',
  },
  /** Everything waiting for the person, one item at a time. */
  queue: {
    base: 'w-full max-w-[74ch] mx-auto gap-1 rounded-control bg-accent-soft/40 ps-3 pe-1.5 py-1.5',
    head: 'flex-row items-center justify-between gap-2',
    nav: 'flex-row items-center gap-1 min-w-0',
    count: 'text-footnote font-medium text-text',
    item: 'flex-row flex-wrap items-center justify-between gap-2',
    body: 'grow min-w-0 gap-0.5',
    title: 'text-footnote text-text',
    detail: 'text-caption text-muted',
    actions: 'flex-row items-center gap-0.5 shrink-0',
  },
  unanchored: {
    base: 'w-full max-w-[74ch] mx-auto gap-1.5',
  },
  stream: {
    base: 'rounded-container border border-info/30 bg-info-soft p-3.5 gap-2',
  },
  loading: {
    base: 'text-footnote text-muted py-8 text-center',
  },
  canvas: {
    base: 'w-full max-w-[74ch] mx-auto pb-4',
  },
  /** Source mode: the document as one Markdown text, with what needs the person above it. */
  source: {
    base: 'w-full max-w-[74ch] mx-auto pb-4 gap-3',
    notice: 'gap-1.5 rounded-control bg-warning-soft/50 ps-3 pe-1.5 py-2',
    noticeTitle: 'text-footnote font-medium text-text',
    noticeItem: 'text-caption text-text',
    actions: 'flex-row flex-wrap justify-end gap-1',
    field: 'w-full rounded-control border border-line bg-surface-sunken px-3 py-2.5 font-mono text-footnote text-text',
  },
  /** The gutter track and the block or title beside it. */
  row: {
    base: 'flex-row items-start gap-1.5',
    body: 'grow min-w-0',
  },
  title: {
    input: 'w-full bg-canvas/0',
    button: 'w-full text-start rounded-checkbox hover:bg-text/5',
    empty: 'text-faint',
  },
  block: {
    base: 'gap-1.5 transition-opacity duration-base motion-reduce:transition-none',
    /** Focus mode: a block other than the one being edited. */
    dimmed: 'opacity-40',
    // Every match's block faintly, the current one more strongly; its text is marked where it is drawn.
    findMatch: 'bg-warning-soft/30 rounded-control',
    findCurrent: 'bg-warning-soft rounded-control',
    // A change bar at the block's start edge: it reads on any block, a tinted callout included.
    agentChanged: 'absolute -start-3 top-0.5 bottom-0.5 w-0.75 rounded-full bg-accent',
    body: 'relative grow min-w-0 gap-1.5',
  },
  gutter: {
    // Takes no height: the handles float beside the first line, so showing them moves nothing.
    base: 'relative w-22 shrink-0 self-stretch',
    handles: 'absolute end-0 -top-1 flex-row items-center gap-0.5',
    spacer: 'w-22 shrink-0',
    // Lines suggestions and the slash menu up with the blocks past the gutter.
    indent: 'ps-22',
  },
  /** The blocks, reorderable by dragging; nothing else sits among them. */
  blocks: {
    base: 'w-full',
  },
  /** A block's drag handle: in the gutter on desktop, at the start of a selected block's bar on touch. */
  grip: {
    gutter: 'w-4 h-control-sm items-center justify-center rounded-checkbox text-muted hover:bg-text/5',
    bar: 'size-control-sm items-center justify-center rounded-control text-muted',
  },
  /** Read, never drawn: says where a dragged block landed. */
  moved: {
    base: 'absolute size-px overflow-hidden opacity-0 pointer-events-none',
  },
  mathEditor: {
    base: 'rounded-container border border-accent bg-surface-sunken p-4 gap-3',
    scroll: 'w-full overflow-x-auto',
    preview: 'min-w-full items-center justify-center py-1',
    source: 'border-t border-line pt-2.5 gap-1.5',
    field: 'w-full rounded-control bg-surface px-3 py-1.5 font-mono text-footnote text-text',
    footer: 'flex-row items-center justify-between',
    hint: 'text-caption text-muted',
  },
  textEditor: {
    base: 'relative w-full',
    field: 'w-full p-0 bg-canvas/0 text-text',
    /** Typewriter scrolling's invisible target, centered on the caret's line. */
    caretLine: 'absolute start-0 w-px pointer-events-none',
  },
  textBlock: {
    base: 'relative w-full rounded-checkbox hover:bg-text/5 transition-colors duration-fast',
    hit: 'absolute inset-0 rounded-checkbox',
  },
  objectBlock: {
    base: 'relative gap-2 rounded-container',
    selected: 'ring-2 ring-accent p-1',
    // Coarse pointer: an unselected media or table block is one target that selects it.
    hit: 'absolute inset-0 rounded-container',
  },
  /** Under the selected block: move, replace, properties, preview, delete, more. */
  selectionBar: {
    base: 'self-start flex-row flex-wrap items-center gap-0.5 rounded-control border border-line bg-surface-raised ps-1 pe-1 py-0.5',
    sep: 'w-px h-5 bg-line mx-0.5',
  },
  /** On a fine pointer: the marks beside the selected words, above them or below where there is no room. */
  bubbleBar: {
    panel: 'my-1.5 rounded-control border border-line bg-surface-overlay shadow-raised p-0.5',
    base: 'flex-row items-center gap-0.5',
  },
  suggestions: {
    base: 'gap-1.5',
  },
  suggestion: {
    base: 'rounded-control border border-line bg-accent-soft/25 px-3 py-2 gap-1.5',
    header: 'flex-row flex-wrap items-center justify-between gap-2',
    meta: 'flex-row items-center gap-1.5 min-w-0',
    note: 'text-footnote text-text truncate',
    actions: 'flex-row items-center gap-1 shrink-0',
    summary: 'text-caption font-mono text-muted',
    formatOnly: 'gap-0.5',
    formatLabel: 'text-caption text-muted',
    diff: 'text-footnote leading-relaxed text-text',
    context: 'text-muted',
    removed: 'bg-danger-soft line-through text-danger',
    added: 'bg-success-soft font-medium text-success',
  },
  slashMenu: {
    base: 'rounded-container border border-line bg-surface p-2 gap-1 shadow-raised',
    hint: 'text-caption text-muted px-2 py-0.5',
    grid: 'grid grid-cols-2 md:grid-cols-3 gap-1',
    item: 'flex-row items-center gap-2 rounded-control px-2.5 py-1.5 transition-colors duration-fast',
    itemSelected: 'bg-accent-soft',
    itemIdle: 'hover:bg-text/5',
    badge: 'w-6 text-center text-caption font-mono font-semibold text-accent',
    label: 'text-footnote text-text',
  },
  insertPanel: {
    base: 'w-full gap-3',
    // Wide enough for two columns of labels inside the panel's padding.
    panel: 'w-80',
    section: 'gap-1',
    heading: 'text-caption font-medium text-muted px-2',
    grid: 'grid grid-cols-2 gap-0.5',
    item: 'flex-row items-center gap-2 rounded-control px-2.5 py-1.5 text-start hover:bg-text/5 active:bg-text/8',
    badge: 'w-6 shrink-0 text-center text-caption font-mono font-semibold text-muted',
    label: 'text-footnote text-text',
  },
  tablePicker: {
    base: 'gap-1.5 px-2',
    header: 'flex-row items-center justify-between',
    title: 'text-caption font-medium text-muted',
    size: 'text-caption tabular-nums text-muted',
    grid: 'gap-1 self-start',
    row: 'flex-row gap-1',
    cell: 'size-5 rounded-xs border transition-colors duration-fast',
    cellLit: 'bg-accent-soft border-accent',
    cellIdle: 'bg-surface border-line',
  },
  trailing: {
    base: 'mt-4 py-8 text-start rounded-control hover:bg-text/5',
    hint: 'text-footnote text-muted',
  },
} as const;

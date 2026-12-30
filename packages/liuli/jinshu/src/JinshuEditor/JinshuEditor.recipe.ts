export const jinshuEditorParts = {
  root: 'view',
  scroll: 'scroll',
  header: 'view',
  footer: 'view',
  footerInner: 'view',
  toolbar: 'view',
  findBar: 'view',
  toolbarScroll: 'scroll',
  toolbarRow: 'view',
  toolbarEnd: 'view',
  toolbarSep: 'view',
  history: 'view',
  saved: 'view',
  wordCount: 'text',
  link: 'view',
  math: 'view',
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
  pickBar: 'view',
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
    base: 'w-full min-h-0 break-words',
    /** Never without a line's height: rows out of sight are taken down, the one being typed in too. */
    list: 'w-full grow basis-0 min-h-12',
  },
  /** As the reader's: a word of the document longer than its line is cut. */
  root: {
    base: 'w-full gap-4 break-words',
    /** Focused by code alone, as a notice or Find closes: the whole of it needs no ring. */
    focus: 'focus-visible:ring-0',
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
    squeezed: 'hidden',
    /** With a nested block's bar: it takes a full line of its own above the formatting. */
    keyboardStacked: 'flex-wrap',
  },
  /** One row, centered under the document: the pill, then the status; short of room the pill narrows and scrolls. */
  footerInner: {
    base: 'w-full flex-row items-center justify-center gap-2',
    wide: 'px-2',
    keyboard: 'grow min-w-0 flex-row items-center gap-1.5',
  },
  /** Floating formatting & insert capsule ahead of the status; flat inside the phone keyboard bar. */
  toolbar: {
    base: 'relative max-w-full min-w-0 flex-row items-center rounded-container border border-line bg-surface-raised px-1.5 py-1 shadow-raised',
    keyboard: 'relative grow min-w-0 flex-row items-center',
    // Beside what is offered for several blocks: it scrolls and says so, so it narrows first.
    givesWay: 'shrink-[9999]',
  },
  toolbarScroll: {
    base: 'max-w-full min-w-0 overflow-x-auto',
  },
  toolbarRow: {
    marker: 'size-px shrink-0',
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
    many: 'h-72 gap-0.5',
    entry: 'flex-row items-center justify-between gap-2 rounded-control px-2 py-1.5',
    entryBody: 'grow min-w-0 gap-0.5',
    note: 'text-footnote truncate',
    noteUndone: 'text-muted line-through',
    noteDone: 'text-text',
    origin: 'text-caption text-muted truncate',
    meta: 'flex-row items-center gap-2',
    time: 'text-caption text-muted shrink-0',
    refused: 'text-caption text-danger',
    entryButton: 'text-start rounded-control hover:bg-text/5',
  },
  wordCount: { base: 'text-caption text-muted px-1.5 shrink-0' },
  saved: {
    base: 'flex-row items-center gap-1 px-1.5',
    aloud: 'sr-only',
    glyph: 'size-3.5 text-success',
    label: 'text-caption text-muted',
    waits: 'text-muted',
  },
  link: {
    base: 'w-full gap-2.5',
    text: 'w-full rounded-control border border-line-strong bg-surface px-2.5 py-1.5 text-footnote text-text placeholder:text-muted',
    href: 'w-full rounded-control border border-line-strong bg-surface px-2.5 py-1.5 text-footnote font-mono text-text placeholder:text-muted',
    sections: 'gap-1',
    sectionsTitle: 'text-caption text-muted',
    sectionList: 'gap-0.5',
    section: 'rounded-control px-2 py-1 text-start hover:bg-text/5',
    sectionSelected: 'bg-accent-soft',
    sectionText: 'text-footnote text-text truncate',
    problem: 'text-caption text-danger',
    actions: 'flex-row flex-wrap justify-end gap-1.5',
  },
  math: {
    base: 'w-full gap-2.5',
    preview: 'rounded-control bg-surface-sunken p-3 min-h-14 items-center justify-center',
    source: 'w-full rounded-control border border-line-strong bg-surface px-2.5 py-1.5 font-mono text-footnote text-text placeholder:text-muted',
    actions: 'flex-row flex-wrap justify-end gap-1.5',
  },
  /** The fields, the count and the button groups wrap among themselves; close stays at the end of the first row. */
  /** One agent batch: who changed how much, with view and undo for that batch only. */
  agentBar: {
    base: 'w-full max-w-[74ch] mx-auto flex-row flex-wrap items-center justify-between gap-2 rounded-control bg-accent-soft/40 ps-3 pe-1.5 py-1',
    text: 'text-footnote font-medium text-text min-w-0 shrink',
    actions: 'max-w-full flex-row flex-wrap items-center gap-0.5',
  },

  /** An agent reading or writing here. */
  activity: {
    base: 'w-full flex-row items-center gap-2 rounded-control bg-info-soft/40 ps-3 pe-1.5 py-1',
    top: 'max-w-[74ch] mx-auto',
    dot: 'size-2 shrink-0 rounded-full bg-info',
    text: 'grow min-w-0 text-footnote text-text truncate',
  },
  /** What the strip has to say, one thing at a time. */
  asks: {
    base: 'w-full gap-1',
    head: 'w-full max-w-[74ch] mx-auto flex-row flex-wrap items-center justify-between gap-2 ps-3 pe-1.5',
    nav: 'flex-row items-center gap-1 min-w-0',
    count: 'text-footnote font-medium text-text',
  },
  queue: {
    base: 'w-full max-w-[74ch] mx-auto gap-1 rounded-control bg-accent-soft/40 ps-3 pe-1.5 py-1.5',
    item: 'flex-row flex-wrap items-center justify-between gap-2',
    body: 'grow min-w-0 gap-0.5',
    title: 'text-footnote text-text',
    detail: 'text-caption text-muted',
    actions: 'max-w-full flex-row flex-wrap items-center gap-0.5',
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
  unavailable: {
    base: 'grow justify-center',
  },
  canvas: {
    base: 'w-full max-w-[74ch] mx-auto pb-4',
    listRow: 'w-full items-center',
    listMeasure: 'w-full max-w-[74ch]',
    listTail: 'w-full max-w-[74ch] pb-4',
  },
  /** Source mode: the document as one Markdown text, with what needs the person above it. */
  source: {
    base: 'w-full max-w-[74ch] mx-auto pb-4 gap-3',
    notice: 'gap-1.5 rounded-control bg-warning-soft/50 ps-3 pe-1.5 py-2',
    noticeTitle: 'text-footnote font-medium text-text',
    noticeItem: 'text-caption text-text',
    noticeQuote: 'text-footnote text-text line-clamp-3 border-s-2 border-line-strong ps-2',
    noticeTime: 'text-caption text-muted',
    actions: 'flex-row flex-wrap justify-end gap-1',
    field: 'w-full rounded-control border border-line bg-surface-sunken px-3 py-2.5 font-mono text-footnote text-text',
    /** One of several that read on as one text. */
    section: 'w-full bg-surface-sunken px-3 py-0.5 font-mono text-footnote text-text',
  },
  /** The gutter track and the block or title beside it. */
  row: {
    base: 'flex-row items-start gap-1.5',
    body: 'grow min-w-0',
  },
  title: {
    input: 'w-full p-0 bg-canvas/0 placeholder:text-muted',
    button: 'w-full text-start rounded-checkbox hover:bg-text/5',
    empty: 'text-muted',
  },
  block: {
    base: 'gap-1.5',
    focusable: 'transition-opacity duration-base motion-reduce:transition-none',
    // Every match's block faintly, the current one more strongly; its text is marked where it is drawn.
    findMatch: 'bg-warning-soft/30 rounded-control',
    findCurrent: 'bg-warning-soft rounded-control',
    /** Selected together with others. */
    picked: 'bg-accent-soft rounded-control',
    /** On touch, over each block while several are being selected. */
    pickHit: 'absolute inset-0 rounded-control',
    // A change bar at the block's start edge: it reads on any block, a tinted callout included.
    agentChanged: 'absolute -start-3 top-0.5 bottom-0.5 w-0.75 rounded-full bg-accent',
    body: 'relative grow min-w-0 gap-1.5',
  },
  /** Blocks selected together: how many, and what to do with them. */
  pickBar: {
    stack: 'max-w-full min-w-0 items-start gap-1',
    note: 'rounded-control bg-surface-raised px-2 text-footnote text-muted',
    // Takes no room; the key field sits in it.
    keys: 'relative size-0',
    base: 'relative max-w-full min-w-0 flex-row items-center gap-0.5 rounded-container border border-line bg-surface-raised ps-3 pe-1.5 py-1 shadow-raised',
    count: 'shrink-0 text-footnote font-medium text-text tabular-nums pe-1.5',
    // Clear selection stays outside it, at the bar's end.
    scroll: 'min-w-0 shrink overflow-x-auto',
    row: 'flex-row flex-nowrap items-center gap-0.5 min-w-max',
  },
  gutter: {
    // Takes no height: the handles float beside the first line, so showing them moves nothing.
    base: 'relative w-22 shrink-0 self-stretch',
    handles: 'absolute end-0 -top-1 flex-row items-center gap-0.5',
    // The caret's block while the pointer is on another one: for the keyboard and a screen reader still there.
    quiet: 'opacity-0 focus-within:opacity-100',
    spacer: 'w-22 shrink-0',
    // Lines suggestions and the slash menu up with the blocks past the gutter and the row's gap.
    indent: 'ps-23.5',
  },
  /** The blocks, reorderable by dragging; nothing else sits among them. */
  blocks: {
    base: 'w-full',
    // A list clips what stands out of it: room for the change bar, and for the actions of a block in another.
    rows: '-ms-3 ps-3 -me-8 pe-8',
  },
  /** A block's drag handle: in the gutter on desktop, at the start of a selected block's bar on touch. */
  grip: {
    gutter: 'w-4 h-control-sm items-center justify-center rounded-checkbox text-muted hover:bg-text/5',
  },
  /** Read, never drawn: says where a dragged block landed, or that a replaced file did. */
  moved: {
    base: 'absolute size-px overflow-hidden opacity-0 pointer-events-none',
  },
  mathEditor: {
    base: 'rounded-container border border-accent bg-surface-sunken p-4 gap-3',
    scroll: 'w-full overflow-x-auto',
    preview: 'min-w-full items-center justify-center py-1',
    source: 'border-t border-line pt-2.5 gap-1.5',
    field: 'w-full rounded-control bg-surface px-3 py-1.5 font-mono text-footnote text-text placeholder:text-muted',
    footer: 'flex-row items-center justify-between',
    hint: 'text-caption text-muted',
  },
  textEditor: {
    // Tells when the field it stands beside is built.
    built: 'absolute size-0',
    base: 'relative w-full',
    field: 'w-full p-0 bg-canvas/0 text-text placeholder:text-muted',
    /** Typewriter scrolling's invisible target, centered on the caret's line. */
    caretLine: 'absolute start-0 w-px pointer-events-none',
  },
  textBlock: {
    base: 'relative w-full rounded-checkbox hover:bg-text/5 transition-colors duration-fast',
    hit: 'absolute inset-0 rounded-checkbox',
  },
  objectBlock: {
    base: 'relative gap-2 rounded-container',
    // Over the block and inside its edges: selecting moves nothing, and a narrow page cuts nothing off.
    selected: 'absolute inset-0 z-10 rounded-container inset-ring-2 inset-ring-accent pointer-events-none',
    // Coarse pointer: an unselected media or table block is one target that selects it.
    hit: 'absolute inset-0 rounded-container',
    /** A replacement on its way: the new file over the old one, with how far its upload got. */
    pending: 'absolute inset-0 z-10 items-center justify-center gap-2 rounded-container p-4',
    pendingPicture: 'absolute inset-0 size-full rounded-container object-cover',
    /** Fades what is under it, the new picture included. */
    pendingScrim: 'absolute inset-0 rounded-container bg-canvas/75',
    pendingProgress: 'w-full max-w-60',
    failed: 'flex-row flex-wrap items-center gap-2 rounded-control bg-danger-soft ps-3 pe-1.5 py-1.5',
    failedText: 'grow min-w-0 text-footnote text-danger',
    /** With a keyboard: holds focus for the selected block, named by it, so its keys reach the editor. */
    keys: 'absolute top-0 start-0 size-px opacity-0',
  },
  /** A selected block's labeled actions: over it with a mouse or trackpad, in the bottom dock on touch. */
  selectionBar: {
    // No height and sticky at the block's top: the bar floats above it, and stays in view while the block's top is scrolled away.
    anchor: 'sticky top-12 z-20 h-0 w-full',
    float: 'absolute start-0 bottom-1.5 max-w-full',
    base: 'flex-col items-stretch rounded-container border border-line bg-surface-overlay px-1 py-1 shadow-raised',
    dock: 'relative max-w-full min-w-0 flex-col items-stretch rounded-container border border-line bg-surface-raised px-1.5 py-1 shadow-raised',
    actions: 'min-w-0 flex-row items-center',
    // Shrinks before More, which stays outside it at the dock's end.
    scroll: 'min-w-0 shrink overflow-x-auto',
    row: 'flex-row flex-nowrap items-center gap-0.5 min-w-max',
    sep: 'w-px h-5 bg-line mx-1 shrink-0',
    choice: 'shrink-0',
    // A nested block's two levels, as Liuli's Breadcrumb draws a path; the level not selected switches to it.
    // Compact: the platform touch target widens a segment's presses, not the row's height.
    pathRow: 'flex-row items-center px-0.5 pb-0.5',
    path: 'flex-row items-center gap-0.5 shrink-0',
    pathWay: 'flex-row items-center rounded-control px-1.5 py-0.5 transition-colors duration-fast ease-standard hover:bg-text/5 active:bg-text/8 focus-visible:ring-2 focus-visible:ring-focus',
    pathName: 'max-w-24 text-footnote text-muted truncate',
    pathCurrent: 'max-w-24 px-1.5 py-0.5 text-footnote font-medium text-text truncate',
    pathSep: 'shrink-0 text-muted',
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
    meta: 'flex-row flex-wrap items-center gap-1.5 min-w-0 max-w-full',
    note: 'text-footnote text-text shrink',
    actions: 'max-w-full flex-row flex-wrap items-center gap-1',
    changes: 'gap-2',
    change: 'gap-1.5',
    formatOnly: 'gap-0.5',
    diff: 'text-footnote leading-relaxed text-text',
    context: 'text-footnote text-muted',
    removed: 'bg-danger-soft line-through text-danger',
    added: 'bg-success-soft font-medium text-success underline',
  },
  slashMenu: {
    base: 'w-96 max-w-[92vw] rounded-container border border-line bg-surface-overlay p-2 gap-1 shadow-raised transition duration-fast ease-standard starting:opacity-0 exit:opacity-0',
    // Shrinks when the View caps the menu to the room it has, and scrolls inside.
    scroll: 'max-h-80 shrink min-h-0 overscroll-contain',
    hint: 'text-caption text-muted px-2 py-0.5',
    grid: 'grid grid-cols-2 md:grid-cols-3 gap-1',
    item: 'flex-row items-center gap-2 rounded-control px-2.5 py-1.5 transition-colors duration-fast',
    itemSelected: 'bg-accent-soft',
    itemIdle: 'hover:bg-text/5',
    badge: 'w-6 text-center text-caption font-mono font-semibold text-accent',
    iconBox: 'w-6 items-center',
    icon: 'text-accent',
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
    iconBox: 'w-6 shrink-0 items-center',
    icon: 'text-muted',
    label: 'text-footnote text-text',
  },
  tablePicker: {
    touch: 'gap-2',
    dimensions: 'text-title font-semibold tabular-nums text-text',
    hint: 'text-footnote text-muted',
    gridTouch: 'gap-1 pt-1',
    headerCell: 'grow basis-0 h-5 rounded-xs border',
    headerLit: 'bg-accent border-accent',
    touchCell: 'grow basis-0 min-w-0 h-9 rounded-xs border items-center justify-center',
    check: 'text-accent',
    base: 'gap-1.5 px-2',
    header: 'flex-row items-center justify-between',
    title: 'text-caption font-medium text-muted',
    size: 'text-caption tabular-nums text-muted',
    grid: 'gap-1 self-start',
    row: 'flex-row gap-1',
    cell: 'size-6 rounded-xs border transition-colors duration-fast',
    cellLit: 'bg-accent-soft border-accent',
    cellIdle: 'bg-surface border-line',
  },
  trailing: {
    base: 'mt-4 py-8 text-start rounded-control hover:bg-text/5',
    hint: 'text-footnote text-muted',
  },
} as const;

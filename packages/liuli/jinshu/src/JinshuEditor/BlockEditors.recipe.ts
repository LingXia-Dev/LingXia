/** The in-place editors for structured blocks; typography comes from the document's recipe. */
export const blockEditorsRecipe = {
  list: {
    item: 'flex-row items-start gap-2',
    body: 'grow min-w-0',
    /** A block nested in an item, spaced as the reader spaces it. */
    nested: 'pt-1.5',
    input: 'w-full p-0 bg-canvas/0 placeholder:text-muted',
    itemButton: 'w-full text-start rounded-checkbox hover:bg-text/5',
    /** An item that holds no blocks, its text beside the marker at once. */
    itemAlone: 'grow min-w-0 text-start rounded-checkbox hover:bg-text/5',
    checked: 'text-muted',
    empty: 'text-muted',
  },
  /** A block inside a quote, callout, toggle, column or list item. */
  container: {
    child: 'relative',
    /** Its actions, past its end edge: they cover none of its words, and showing them moves nothing. */
    menu: 'absolute top-0 start-full z-10 rounded-control bg-surface-raised',
    /** An empty paragraph, which would otherwise draw nothing to press. */
    placeholder: 'text-muted',
  },
  callout: {
    base: 'relative',
    title: 'w-full p-0 bg-canvas/0 placeholder:text-muted',
    titleButton: 'w-full text-start rounded-checkbox hover:bg-text/5',
    tones: 'absolute top-1.5 end-1.5',
  },
  details: {
    // The reader's summary row: same height, inset and chevron.
    header: 'flex-row items-center gap-3 min-h-control-lg py-2.5 -mx-3 px-3 rounded-control',
    summary: 'grow min-w-0 text-start rounded-checkbox',
    summaryText: 'text-body font-medium text-text',
    summaryEmpty: 'text-muted',
    summaryField: 'w-full p-0 bg-canvas/0 text-body font-medium text-text placeholder:text-muted',
    toggle: 'size-8 -me-1.5 shrink-0 items-center justify-center rounded-control hover:bg-text/5 active:bg-text/8',
    chevron: {
      base: 'size-5 text-muted transition-transform duration-base ease-standard',
      open: '-rotate-180',
    },
    body: 'pb-4',
  },
  code: {
    idle: 'relative',
    hit: 'absolute inset-0 rounded-container',
    editing: 'ring-1 ring-accent',
    fields: 'grow min-w-0 flex-row items-center gap-1.5',
    // As easy to hit as a control, taking only the text's room here: opening the code moves nothing.
    filename: 'grow min-w-0 min-h-0 -my-4 bg-canvas/0 px-0 py-4 text-caption font-mono font-medium text-text placeholder:text-muted',
    language: 'w-20 min-h-0 -my-4 bg-canvas/0 px-0 py-4 text-caption font-mono font-medium text-muted placeholder:text-muted',
    // The reader's body padding; the field wraps nothing, so each number stays on its line.
    body: 'self-stretch py-3',
    lines: 'self-stretch flex-row items-start',
    input: 'grow min-w-0 p-0 ps-3.5 pe-3.5 bg-canvas/0 font-mono text-footnote leading-[1.5] text-text whitespace-pre',
  },
  table: {
    root: 'relative',
    // Floats above the table so showing it moves nothing.
    toolbarDock: 'absolute bottom-full start-0 end-0 mb-1.5 z-20 items-start',
    toolbar: 'self-start max-w-full overflow-x-auto rounded-control border border-line bg-surface px-1.5 py-0.5 shadow-raised',
    toolbarRow: 'flex-row items-center gap-0.5 min-w-max',
    toolbarLabel: 'text-caption font-medium text-muted px-1.5',
    toolbarSeparator: 'w-px h-4 bg-line mx-0.5',
    cell: {
      selected: 'bg-accent-soft/45',
      doomed: 'bg-danger-soft',
      editing: 'bg-surface inset-ring-2 inset-ring-accent',
    },
    // The reader's cell text, as a field.
    input: {
      header: 'w-full p-0 bg-canvas/0 text-footnote font-semibold text-text',
      text: 'w-full p-0 bg-canvas/0 text-footnote text-text',
    },
    cellButton: 'w-full text-start',
    cellAlone: 'text-start items-stretch',
    cellEmpty: 'text-muted',
    colHandle: 'absolute top-0 inset-x-0 h-2.5 items-center pt-0.5',
    rowHandle: 'absolute start-0 inset-y-0 w-2.5 justify-center ps-0.5',
    handle: {
      base: 'rounded-full transition-colors duration-fast',
      col: 'h-1 w-6',
      row: 'w-1 h-5',
      idle: 'bg-text/15',
      // Out of sight until the table is hovered or touched, still a target.
      hidden: 'bg-text/0',
      selected: 'bg-accent',
      doomed: 'bg-danger',
    },
  },
  /** Under selected media: its caption, or a prompt while it has none, and the field it becomes. */
  caption: {
    button: 'self-center max-w-full rounded-checkbox px-2 py-0.5 hover:bg-text/5',
    prompt: 'text-footnote text-muted text-center',
    field: 'w-full rounded-checkbox bg-surface-sunken px-2.5 py-1 text-footnote text-text text-center placeholder:text-muted',
  },
  mediaText: {
    fields: 'w-full gap-4',
  },
} as const;

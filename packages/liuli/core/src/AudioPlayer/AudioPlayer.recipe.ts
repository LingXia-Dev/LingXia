export const audioPlayerParts = {
  root: 'view',
  artwork: 'view',
  heading: 'view',
  scrubber: 'slider',
  times: 'view',
  transport: 'view',
  button: 'button',
  play: 'button',
  extras: 'view',
  chip: 'button',
  list: 'view',
  row: 'button',
  failure: 'view',
} as const;

/** A now-playing card: artwork, the track's names, the scrubber with its times, the transport, then chapters or the list. */
export const audioPlayerRecipe = {
  root: {
    base: 'self-stretch',
    variant: {
      full: 'gap-4',
      compact: 'flex-row items-center gap-3 rounded-container border border-line bg-surface p-2',
    },
  },
  artwork: {
    base: 'shrink-0 items-center justify-center overflow-hidden bg-accent/12 text-accent',
    variant: {
      // As wide as the card, up to a phone's half-height, kept square.
      full: 'self-center w-full max-w-72 aspect-square rounded-container shadow-raised',
      compact: 'size-11 rounded-control',
    },
  },
  image: { base: 'w-full h-full object-cover' },
  note: {
    base: '',
    variant: { full: 'size-16', compact: 'size-5' },
  },
  heading: {
    base: 'min-w-0',
    variant: { full: 'gap-0.5', compact: 'grow basis-0 gap-0' },
  },
  title: {
    base: 'truncate font-semibold text-text',
    variant: { full: 'text-title', compact: 'text-body' },
  },
  subtitle: {
    base: 'truncate text-muted',
    variant: { full: 'text-body', compact: 'text-footnote' },
  },
  chapter: { base: 'truncate text-footnote text-accent' },
  // Slider's own md control, so the scrubber matches a Slider beside it.
  scrubber: {
    base: 'self-stretch h-control-md p-0 text-accent track:h-1.5 track:rounded-full track:bg-line range:h-1.5 range:rounded-full range:bg-accent-solid secondary:h-1.5 secondary:rounded-full secondary:bg-line-strong/50 thumb:w-8 thumb:h-5.5 thumb:rounded-full thumb:bg-knob thumb:border thumb:border-line contrast-more:thumb:border-line-strong thumb:shadow-contact hover:thumb:scale-105 active:thumb:scale-110 focus-visible:thumb:ring-2 focus-visible:thumb:ring-focus focus-visible:thumb:ring-offset-2 disabled:range:bg-accent/40 disabled:thumb:bg-surface disabled:thumb:border-line disabled:thumb:shadow-none',
  },
  // In line with the track's ends, which sit half a thumb in from the slider's.
  times: { base: 'flex-row justify-between -mt-1 px-4' },
  time: { base: 'text-caption tabular-nums text-muted' },
  transport: {
    base: 'flex-row items-center',
    variant: { full: 'justify-center gap-6', compact: 'shrink-0 gap-0' },
  },
  button: {
    base: 'items-center justify-center rounded-full text-text transition-colors duration-fast ease-standard hover:bg-text/5 active:bg-text/8 disabled:text-faint focus-visible:ring-2 focus-visible:ring-focus',
    variant: { full: 'size-12', compact: 'size-11' },
  },
  glyph: {
    base: '',
    variant: { full: 'size-7', compact: 'size-6' },
  },
  play: {
    base: 'items-center justify-center rounded-full transition-colors duration-fast ease-standard focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2',
    variant: {
      full: 'size-16 bg-accent-solid text-on-accent-solid shadow-control-solid hover:bg-accent-solid-hover active:bg-accent-solid-pressed',
      compact: 'size-11 text-text hover:bg-text/5 active:bg-text/8',
    },
  },
  playGlyph: {
    base: '',
    variant: { full: 'size-8', compact: 'size-7' },
  },
  spinner: {
    base: 'animate-spin',
    variant: { full: 'size-7', compact: 'size-6' },
  },
  extras: { base: 'flex-row items-center justify-between' },
  chip: {
    base: 'flex-row items-center gap-1 h-8 px-3 rounded-full transition-colors duration-fast ease-standard focus-visible:ring-2 focus-visible:ring-focus',
    on: 'bg-accent/12 text-accent hover:bg-accent/16 active:bg-accent/20',
    off: 'text-muted hover:bg-text/5 active:bg-text/8',
  },
  chipText: { base: 'text-footnote font-semibold tabular-nums' },
  chipGlyph: { base: 'size-5' },
  section: { base: 'gap-1' },
  // In line with the rows' text.
  sectionTitle: { base: 'text-footnote font-semibold text-muted px-2' },
  list: { base: 'gap-0.5' },
  row: {
    base: 'flex-row items-center gap-3 min-h-11 px-2 py-1.5 rounded-control transition-colors duration-fast ease-standard focus-visible:ring-2 focus-visible:ring-focus',
    on: 'bg-accent/10 hover:bg-accent/14 active:bg-accent/18',
    off: 'hover:bg-text/5 active:bg-text/8',
  },
  rowWords: { base: 'grow basis-0 min-w-0 text-start' },
  rowTitle: {
    base: 'truncate text-body',
    on: 'font-semibold text-accent',
    off: 'text-text',
  },
  rowDetail: { base: 'truncate text-footnote text-muted' },
  rowTime: { base: 'shrink-0 text-footnote tabular-nums text-muted' },
  failure: { base: 'flex-row items-center gap-2' },
  failureText: { base: 'grow basis-0 text-footnote text-danger' },
} as const;

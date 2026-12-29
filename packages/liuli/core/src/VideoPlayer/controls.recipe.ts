/**
 * Over the picture only the media roles paint, in both appearances: the accent stays off the video.
 * Glass is the `media` fill without a backdrop, which would be recaptured every frame over a moving
 * picture.
 * The scrubber's touch box ends just under its line and grows up into the picture, so none of it
 * lies over the buttons; its top padding puts the line there. Pressed, the track thickens and the
 * thumb shows.
 */
export const videoControlsRecipe = {
  root: {
    overlay: 'absolute inset-0 text-on-media',
    bar: 'gap-1 text-text',
  },
  edges: {
    base: 'absolute text-on-media',
  },
  surface: {
    base: 'absolute inset-0 bg-transparent',
    under: 'z-0',
    over: 'z-[2]',
  },
  /** The hold's fast rate, at the top while a finger holds the picture. */
  boost: {
    base: 'absolute top-3 inset-x-0 z-[3] items-center',
    pill: 'rounded-full border border-on-media/20 bg-media px-3 py-1',
    text: 'text-footnote text-scale-max-[1.3] font-semibold text-on-media tabular-nums',
  },
  center: {
    base: 'absolute inset-0 items-center justify-center-safe',
    under: 'z-[1]',
    over: 'z-[2]',
  },
  disc: {
    // The hairline keeps media glass visible on a black letterbox as on a bright picture.
    base: 'items-center justify-center rounded-full border border-on-media/20 bg-media text-on-media',
    inline: 'size-15',
    full: 'size-18',
  },
  spinner: {
    inline: 'size-7 animate-spin',
    full: 'size-8 animate-spin',
  },
  start: {
    base: 'ps-0.5',
  },
  failure: {
    base: 'max-w-70 items-center gap-2.5 rounded-dialog bg-media px-4.5 py-3.5',
    text: 'text-center text-body font-medium text-on-media',
    retry: 'h-11 min-w-24 items-center justify-center rounded-full bg-on-media/25 px-4.5',
    retryText: 'text-body font-semibold text-on-media',
  },
  chrome: {
    base: 'absolute inset-0 z-[1] transition-opacity duration-base ease-standard',
    shown: 'opacity-100',
    hidden: 'opacity-0',
  },
  bar: {
    inline: 'absolute start-2 end-2 bottom-2 rounded-container border border-on-media/20 bg-media px-0.5 pt-3.5',
    full: 'absolute start-4 end-4 bottom-3 rounded-dialog border border-on-media/20 bg-media px-0.5 pt-4 pb-1',
  },
  scrubber: {
    base: 'absolute start-3 end-3 px-0 pb-0 track:rounded-full track:bg-on-media/20 secondary:rounded-full secondary:bg-on-media/45 range:rounded-full range:bg-on-media thumb:size-3 thumb:rounded-full thumb:bg-transparent track:h-0.75 secondary:h-0.75 range:h-0.75 active:track:h-1.25 active:secondary:h-1.25 active:range:h-1.25 active:thumb:bg-knob focus-visible:thumb:bg-on-media focus-visible:thumb:ring-2 focus-visible:thumb:ring-focus',
    inline: '-top-7.5 h-11 pt-10',
    full: '-top-8 h-12 pt-11',
  },
  row: {
    base: 'flex-row items-center justify-between',
    group: 'shrink-0 flex-row items-center',
  },
  button: {
    base: 'items-center justify-center bg-transparent focus-visible:ring-2 focus-visible:ring-focus',
    inline: 'size-11 rounded-container',
    full: 'size-12 rounded-container',
    overlay: 'text-on-media',
    bar: 'text-text',
  },
  glyph: {
    inline: 'size-5',
    full: 'size-5.5',
    disc: 'size-7.5',
    discFull: 'size-9',
  },
  time: {
    // Over the picture the bar keeps its height: the time grows with system text only so far.
    base: 'ps-0.5 text-scale-max-[1.3] tabular-nums text-on-media',
    inline: 'text-caption',
    full: 'text-footnote',
    total: 'text-on-media/70',
    bar: 'shrink-0 ps-3.5 pe-3 text-caption text-scale-max-[1.3] tabular-nums text-muted',
    /** Beside the controls at large text: it gives way rather than push them off the bar. */
    shrinks: 'shrink min-w-0',
  },
  live: {
    base: 'ps-1 text-caption font-semibold uppercase',
    overlay: 'text-on-media',
    bar: 'text-accent',
  },
  close: {
    // A 44-point target round a small glass disc, its edge in line with the bar's, as a system player's close.
    button: 'absolute top-2 start-2.5 size-11 items-center justify-center rounded-full bg-transparent focus-visible:ring-2 focus-visible:ring-focus',
    disc: 'size-7.5 items-center justify-center rounded-full border border-on-media/15 bg-media',
    glyph: 'size-3.5 text-on-media',
  },
  menuLayer: {
    base: 'absolute inset-0 z-[3]',
    dismiss: 'absolute inset-0 bg-transparent',
    // The menu takes the bar's place, so the two never overlap on a small player.
    inline: 'absolute start-2 end-2 bottom-2',
    full: 'absolute start-4 end-4 bottom-3',
  },
  menu: {
    base: 'overflow-hidden border border-on-media/20 bg-media',
    inline: 'rounded-container',
    full: 'rounded-dialog',
    body: 'gap-2 p-2',
    // One row per setting, the chips sharing its width.
    group: 'flex-row gap-1.5',
  },
  chip: {
    base: 'h-11 min-w-0 grow basis-0 items-center-safe justify-center rounded-container px-1 focus-visible:ring-2 focus-visible:ring-focus',
    overlay: { off: 'bg-on-media/25', on: 'bg-on-media', textOff: 'font-normal text-on-media', textOn: 'font-semibold text-media' },
    page: { off: 'bg-text/8', on: 'bg-accent-solid', textOff: 'font-normal text-text', textOn: 'font-semibold text-on-accent-solid' },
    text: 'tabular-nums',
    textInline: 'text-footnote',
    textFull: 'text-body',
  },
  barRow: {
    // No gap: each icon's own inset and the time's padding give one 24-unit space between glyphs.
    base: 'flex-row items-center',
    // Inset as the row's glyphs are, and as far from the picture above as from the glyphs below.
    menu: 'gap-1.5 px-3 pt-3',
    failure: 'flex-row items-center gap-2 px-3',
    failureText: 'grow basis-0 text-caption text-danger',
    // The page tone of the settings chips, at the bar's 44-point touch height.
    retry: 'h-11 shrink-0 items-center justify-center rounded-full bg-text/8 px-3.5 focus-visible:ring-2 focus-visible:ring-focus',
    retryText: 'text-footnote font-semibold text-text',
    // At large text: the scrubber's own row, its track level with the play glyph's start.
    scrub: 'flex-row px-2.5',
    spacer: 'grow',
    // Slider's own md control, so a player on a page matches the Slider beside it.
    slider: 'mx-0.5 grow basis-0 h-control-md p-0 text-accent track:h-1.5 track:rounded-full track:bg-line range:h-1.5 range:rounded-full range:bg-accent-solid secondary:h-1.5 secondary:rounded-full secondary:bg-line-strong/50 thumb:w-8 thumb:h-5.5 thumb:rounded-full thumb:bg-knob thumb:border thumb:border-line contrast-more:thumb:border-line-strong thumb:shadow-contact hover:thumb:scale-105 active:thumb:scale-110 focus-visible:thumb:ring-2 focus-visible:thumb:ring-focus focus-visible:thumb:ring-offset-2 disabled:range:bg-accent/40 disabled:thumb:bg-surface disabled:thumb:border-line disabled:thumb:shadow-none',
  },
  fullscreen: {
    // The panel paints the media canvas out to the screen edges, under a cutout or notch too.
    panel: 'm-0 h-full max-h-full w-full max-w-full rounded-none bg-media-canvas p-0',
    stage: 'relative grow justify-center',
    // Letterboxed on the same ground, so the bars and the safe-area edges read as one.
    video: 'w-full grow object-contain bg-media-canvas',
  },
} as const;

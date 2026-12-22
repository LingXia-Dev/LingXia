import type { ComponentDoc } from '../doc';

export const doc: ComponentDoc = {
  name: 'AudioPlayer',
  category: 'media',
  status: 'preview',
  since: '2026-12-03',
  summary: 'Draws an lx.audio player: artwork, the scrubber, the transport, speed, repeat, chapters and the list',
  description:
    'AudioPlayer draws a player that Logic owns: `lx.audio` plays, Logic copies `player.state` to the page, and each control calls back. ' +
    '`full` is a now-playing card with chapters and the list; `compact` is one line, for a voice message or a mini player. It plays nothing by itself.',
  keywords: ['audio', 'player', 'podcast', 'music', 'voice message', 'now playing', 'chapters', 'queue', 'scrubber', 'lx.audio'],
  propsType: 'AudioPlayerProps',
  otherPropsTypes: ['AudioPlayerStatus', 'AudioTrack', 'AudioChapter'],
  recipe: { map: 'audioPlayerRecipe', parts: 'audioPlayerParts' },
  anatomy: [
    { part: 'artwork', required: true, description: 'The track\'s cover, or a note on the accent tint; hidden from assistive tech.' },
    { part: 'heading', required: true, description: 'The title, the artist and album, and the chapter playing.' },
    { part: 'scrubber', required: false, description: 'A slider that holds a dragged position until the player reaches it, with the time played and the time left under it.' },
    { part: 'transport', required: true, description: 'Previous, play or pause (a ring while loading), and Next.' },
    { part: 'extras', required: false, description: 'Speed, stepping through `rates`, and Repeat, stepping off, all, one.' },
    { part: 'list', required: false, description: 'Chapters, each seeking to its start, and the tracks, each playing its own.' },
  ],
  accessibility: {
    pattern: null,
    name: 'label',
    description: [],
    states: [
      { state: 'busy', from: 'play while the player loads or buffers' },
      { state: 'pressed', from: 'Repeat while on' },
    ],
    keyboard: [{ keys: 'Arrow keys on the scrubber', effect: 'Seeks a second at a time' }],
    contrast: [
      { what: 'play glyph', pair: ['on-accent-solid', 'accent-solid'], minimum: '4.5:1' },
      { what: 'times', pair: ['text-muted', 'surface'], minimum: '4.5:1' },
    ],
    notes: ['The chapter and the track playing are read as current.', 'The scrubber reads its position as "m:ss / m:ss" and runs left to right in every language.'],
  },
  guidance: {
    do: ['Pass `player.state` from Logic as is, and call the player from each callback.', 'Use `compact` for a voice message in a conversation.'],
    dont: ['Play audio from the page; the page has no player of its own.'],
  },
  examples: [
    { name: 'Playing', title: 'Real music from lx.audio: three public-domain piano pieces' },
    { name: 'Podcast', title: 'A podcast with chapters and the next episodes' },
    { name: 'VoiceMessage', title: 'A voice message on one line' },
    { name: 'Failed', title: 'A track that failed to load' },
  ],
  gaps: [],
  related: ['VideoPlayer', 'Slider'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'Draw a player',
    order: 7,
    page: {
      lead: 'Use AudioPlayer to draw an lx.audio player: Logic plays, the page shows where it is and calls back.',
      hero: 'Playing',
      variants: [{ name: 'Podcast', title: 'A podcast with chapters' }, { name: 'VoiceMessage', title: 'One line' }, { name: 'Failed', title: 'Failed' }],
    },
  },
};

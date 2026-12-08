import type { ComponentDoc } from '../doc';

export const doc: ComponentDoc = {
  name: 'VideoPlayer',
  category: 'media',
  status: 'preview',
  since: '2026-11-13',
  summary: 'A video with its controls, over the picture or under it, and full screen',
  description:
    'VideoPlayer shows a `useVideo` player with its controls: over the picture as a quiet bar that hides on touch while it plays, or as a row under it. ' +
    'Play, seek, mute, speed and quality, captions, and full screen as a dialog over the page that shows the same player again. ' +
    'The page keeps the player, so Logic and the page drive the same video.',
  keywords: ['video', 'player', 'movie', 'stream', 'hls', 'media', 'playback', 'fullscreen', 'controls', 'scrubber', 'captions', 'subtitles'],
  propsType: 'VideoPlayerProps',
  recipe: { map: 'videoPlayerRecipe', parts: 'videoPlayerParts' },
  anatomy: [
    { part: 'video', required: true, description: 'The picture, backed in black where it leaves room.' },
    { part: 'captions', required: false, description: 'The current caption on a dark plate, above the bar.' },
    { part: 'surface', required: true, description: 'The picture under the bar. On touch a tap shows or hides the bar, a double tap on the left or right half skips 10 s back or on, and a hold plays at 2x until release; with a mouse a click plays or pauses.' },
    { part: 'boost', required: false, description: 'The fast rate, at the top while a hold lasts.' },
    { part: 'bar', required: true, description: 'Media glass at the bottom edge: the scrubber line, then play and the time, then settings, mute and full screen. Under the picture, one row: play, the slider, the time, settings, mute and full screen.' },
    { part: 'scrubber', required: false, description: 'A slider whose touch box grows up into the picture; it thickens and shows its thumb while pressed. Absent for live streams.' },
    { part: 'center', required: false, description: 'A large play before the first play, a ring from a play tap until the player answers and while loading, or the error with Retry.' },
    { part: 'menu', required: false, description: 'Speed and quality, a row of chips each, in the bar\'s place while open.' },
    { part: 'fullscreen', required: false, description: 'A dialog showing the player again, full window, with its captions, the same controls and a way out.' },
  ],
  accessibility: {
    pattern: null,
    name: 'label',
    description: [],
    states: [
      { state: 'pressed', from: 'mute and full screen' },
      { state: 'expanded', from: 'the settings menu' },
      { state: 'busy', from: 'play while the player loads' },
    ],
    keyboard: [
      { keys: 'Arrow keys on the scrubber', effect: 'seek by 0.1 s steps' },
      { keys: 'Escape', effect: 'leaves full screen' },
    ],
    contrast: [
      { what: 'icons and time', pair: ['on-media', 'media'], minimum: '4.5:1' },
      { what: 'progress line', pair: ['on-media', 'media'], minimum: '3:1' },
      { what: 'progress against the unplayed track', pair: ['on-media', 'on-media/20'], over: 'media', minimum: '3:1' },
      { what: 'chosen speed or quality', pair: ['media', 'on-media'], minimum: '4.5:1' },
      { what: 'speed or quality under the picture', pair: ['text', 'text/8'], over: 'surface', minimum: '4.5:1' },
      { what: 'chosen speed or quality under the picture', pair: ['on-accent-solid', 'accent-solid'], minimum: '4.5:1' },
    ],
    notes: [
      'The video is named by `label`; every control is named by `labels`.',
      'The scrubber reads its position as "m:ss / m:ss" and runs left to right in every language.',
      'Over the picture the accent is not used: progress, the chosen chip and LIVE paint in the media roles.',
      'Faded controls stay in the tree, so a screen reader reaches every one of them.',
      'On touch the picture is a button named "Show controls" or "Hide controls", for a keyboard; the double tap and the hold are shortcuts for the scrubber and the speed menu.',
    ],
  },
  guidance: {
    do: [
      'Give it a poster, so the box is never blank before the first frame.',
      'Pass `sources` when the video comes at several qualities.',
      'Pass every label in the page\'s language.',
    ],
    dont: [
      'Start a video with sound on its own; pair `autoPlay` with `muted`, or use it only for silent clips.',
    ],
  },
  examples: [
    { name: 'Standard', title: 'Controls over the picture' },
    { name: 'UnderThePicture', title: 'Controls under the picture' },
    { name: 'Captions', title: 'With captions' },
    { name: 'Unreachable', title: 'When the source cannot be reached' },
  ],
  gaps: [
    {
      missing: 'Hiding the bar when a mouse leaves the picture.',
      needs: 'pointer enter and leave on components',
      today: 'with a mouse the bar stays up.',
    },
  ],
  related: ['Slider', 'Lightbox'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'Watch a video',
    order: 1,
    page: {
      lead: 'Use VideoPlayer to show a video with standard controls.',
      stage: 'bare',
      hero: 'Standard',
      variants: [
        { name: 'UnderThePicture', title: 'Controls under the picture' },
        { name: 'Captions', title: 'Captions over the picture' },
        { name: 'Unreachable', title: 'A source that cannot be reached, with Retry' },
      ],
    },
  },
};

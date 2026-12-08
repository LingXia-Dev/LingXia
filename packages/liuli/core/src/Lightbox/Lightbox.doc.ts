import type { ComponentDoc } from '../doc';

export const doc: ComponentDoc = {
  name: 'Lightbox',
  category: 'media',
  status: 'preview',
  since: '2026-11-15',
  summary: 'Pictures and videos one at a time, over the whole screen',
  description:
    'Lightbox covers the screen with an opaque dark surface and shows pictures whole, one at a time: a swipe or a dot moves between them, and a line of caption follows the one in view. ' +
    'It opens from a Thumbnail at the picture that was pressed, and closes from its button, Escape, back or a swipe down. With `hasZoom`, a pinch, a double tap or the zoom button enlarges the picture up to four times, and a drag moves it around. ' +
    'An item of `type: \'video\'` plays with VideoPlayer\'s controls, and pauses when a swipe moves on or the lightbox closes.',
  keywords: ['lightbox', 'image viewer', 'gallery', 'photo', 'video', 'fullscreen', 'zoom', 'pinch', 'preview'],
  propsType: 'LightboxProps',
  recipe: { map: 'lightboxRecipe', parts: 'lightboxParts' },
  anatomy: [
    { part: 'panel', required: true, description: 'The dialog primitive, covering the screen on the opaque media canvas.' },
    { part: 'bar', required: true, description: 'Where the viewer is, the zoom button, and the close button.' },
    { part: 'scroll', required: true, description: 'The pictures side by side, stopping on each.' },
    { part: 'stage', required: true, description: 'Each picture\'s frame, named by its alt; the one in view zooms and pans inside it.' },
    { part: 'image', required: true, description: 'A picture, shown whole.' },
    { part: 'video', required: false, description: 'A video item: a VideoPlayer as wide as the screen.' },
    { part: 'caption', required: false, description: 'The caption of the picture in view.' },
  ],
  accessibility: {
    pattern: 'dialog',
    name: 'label',
    description: [],
    states: [],
    keyboard: [
      { keys: 'Escape', effect: 'Closes it' },
      { keys: 'Tab', effect: 'Between the zoom and close buttons and the dots' },
      { keys: 'Enter or Space on a dot', effect: 'Shows its picture' },
      { keys: '+ and - on the picture', effect: 'With `hasZoom`, zooms it' },
    ],
    target: { md: 44 },
    contrast: [
      { what: 'controls and caption', pair: ['on-media', 'media-canvas'], minimum: '4.5:1' },
    ],
    notes: [
      'A dialog named by `label`; assistive tech reads only the lightbox while it is open, and focus returns to what opened it.',
      'The pictures are a list read by their `alt`; the place ("2 of 4") is a status, said when it changes.',
      'A tap on the dark surface does not close it; a swipe down does, and the close button does the same for everyone else.',
      'With `hasZoom` the picture in view is a zoom stop: `+` and `-` and a screen reader\'s zoom actions reach it, and the zoom button stays for switch and voice users.',
      'The zoom button is named for what it does next ("Zoom in", "Zoom out"); while it is enlarged the dots step aside, so the place stays the one picture.',
    ],
  },
  guidance: {
    do: [
      'Open it at the picture that was pressed: set the bound page, then open.',
      'Write a caption only where it adds to the picture.',
    ],
    dont: [
      'Use it for a document; it shows pictures and videos.',
      'Put actions that change the picture inside it; it is for looking.',
    ],
  },
  examples: [
    { name: 'FromGrid', title: 'Opened from a grid of thumbnails' },
    { name: 'WithVideo', title: 'Pictures and a video' },
    { name: 'Single', title: 'One picture' },
  ],
  gaps: [],
  limits: [
    'The zoom button steps between whole and twice the size; four times is reached by pinch.',
    'The picture does not follow a finger down before it closes.',
    'No previous and next arrows; on a desktop the dots move between pictures.',
  ],
  playground: { props: { isOpen: false, label: 'Photos of the house', value: 0 }, fixture: true, opener: 'View photos' },
  related: ['Thumbnail', 'Carousel', 'Dialog'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'A picture, whole',
    order: 5,
    page: {
      lead: 'Use a lightbox to look at pictures whole.',
      hero: 'FromGrid',
      variants: [
        { name: 'WithVideo', title: 'Pictures and a video: it pauses when a swipe moves on' },
        { name: 'Single', title: 'One picture: no count and no dots' },
      ],
    },
  },
};

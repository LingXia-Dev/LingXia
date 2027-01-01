import type { ComponentDoc } from '../../../core/src/doc';

export const doc: ComponentDoc = {
  name: 'HuapingView',
  category: 'documents',
  status: 'preview',
  since: '2026-12-24',
  summary: 'A hand-drawn whiteboard drawing, read: pan, zoom, fit and links',
  description:
    'HuapingView shows a drawing of shapes, arrows, notes, pen strokes, text and pictures in a hand-drawn style. It shows a drawing the page ' +
    'holds (`drawing`), or follows a live one that Logic serves (`channel` and `drawingKey`), so a change by a person or an agent appears as it ' +
    'lands. The whole drawing fits its box until the reader moves it.',
  keywords: ['whiteboard', 'drawing', 'sketch', 'diagram', 'canvas', 'flowchart', 'hand-drawn', 'arrows', 'viewer', 'huaping'],
  propsType: 'HuapingViewProps',
  recipe: { map: 'huapingViewRecipe', parts: 'huapingViewParts' },
  anatomy: [
    { part: 'root', required: true, description: 'The box the drawing is shown in, on the drawing\'s own paper color; `className` gives it a height.' },
    { part: 'board', required: true, description: 'The surface that takes fingers, pointer and wheel.' },
    { part: 'zoom', required: false, description: 'Zoom out, the current zoom, zoom in and fit; hidden by `hasZoomBar={false}` and on an empty drawing.' },
    { part: 'lost', required: false, description: 'Says that a live drawing is no longer updated, with a button to connect again, or that it was deleted.' },
  ],
  accessibility: {
    pattern: null,
    name: 'label',
    description: [],
    states: [],
    keyboard: [
      { keys: 'Tab', effect: 'Goes through the linked elements on screen, then the zoom buttons' },
    ],
    contrast: [
      { what: 'zoom level', pair: ['text-muted', 'surface-overlay'], minimum: '4.5:1' },
      { what: 'link mark', pair: ['text-muted', 'surface-raised'], minimum: '4.5:1' },
    ],
    notes: [
      'Each element on screen is an image named by its kind and its words, in reading order, up to 200 at once; a linked one is a button.',
      'On a dark page the drawing\'s colors change places, light for dark, and keep their hue. The file keeps the colors it was drawn with.',
    ],
  },
  guidance: {
    do: [
      'Give it a height with `className`: it has none of its own, and shows nothing without one.',
      'Use `dragMode="scroll"` for a drawing inside a page that scrolls.',
      'Pass `label` to name the drawing. Otherwise the reader uses the source label or the words in the drawing.',
      'Pass a `nav` from `useHuapingNav()` for buttons of the page: `nav.show(ids)` or a box, `nav.setZoom(2)`, `nav.fit()`, `nav.toImage()`. One handle drives one board. A reader reports `nav.state.readOnly` as true.',
      'Show many drawings as buttons (`onClick`) in the rows of a `<List>`: only those near the screen are then opened and drawn.',
      'Handle `onLinkClick` in Logic, where the address can be checked before it is opened.',
    ],
    dont: ['Parse a file on every render: keep what `parseDrawing` returned.'],
  },
  examples: [
    { name: 'Whiteboard', title: 'A sketch with a link' },
    { name: 'InText', title: 'Inside a text' },
    { name: 'Previews', title: 'A list of drawings, each a button' },
    { name: 'Empty', title: 'Nothing drawn yet' },
  ],
  gaps: [],
  limits: [
    'Lettering uses the fonts the page declares and names in `fonts`; the package carries none, so without one a drawing is lettered in the system\'s.',
    'Web pages placed in a drawing are shown as a box with their address.',
    'The grid of a drawing that has one is not shown.',
  ],
  related: ['HuapingEditor', 'JinshuView', 'Lightbox'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'A drawing, read',
    order: 4,
    page: {
      lead: 'Use HuapingView to show a sketch or a diagram people can move around in.',
      stage: 'bare',
      hero: 'Whiteboard',
      variants: [{ name: 'InText', title: 'Inside a text' }, { name: 'Previews', title: 'A list of drawings' }],
      states: [{ name: 'Empty', title: 'Nothing drawn yet' }],
      statesLayout: 'stack',
    },
  },
};

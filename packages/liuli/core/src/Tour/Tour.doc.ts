import type { ComponentDoc } from '../doc';

export const doc: ComponentDoc = {
  name: 'Tour',
  category: 'overlays',
  status: 'preview',
  since: '2026-11-15',
  summary: 'A few callouts, one at a time, each pointing at something',
  description:
    'Tour shows one callout at a time beside an element of the page: a title, a sentence or two, where the tour is, and buttons to go on, go back or skip. ' +
    'Each step names its target by `id`; the callout sits under, over or beside it and flips for room. The app holds which step is in view, so it can start, end and remember the tour. ' +
    'The page is not dimmed and stays usable: the callout points, it does not block. With `hasSpotlight` the page dims but a hole around the target, ' +
    'which follows it as it scrolls; the target still takes a press there, the dimmed rest takes none.',
  keywords: ['tour', 'onboarding', 'walkthrough', 'coach mark', 'guide', 'callout', 'spotlight'],
  propsType: 'TourProps',
  recipe: { map: 'tourRecipe', parts: 'tourParts' },
  anatomy: [
    { part: 'callout', required: true, description: 'A popover anchored to the target, on the inverted surface, clear of the target by its margin.' },
    { part: 'caret', required: true, description: 'A small point on the edge facing the target, on the target\'s centre line even when the callout is shifted to fit; it follows a flip.' },
    { part: 'title', required: true, description: 'The step\'s title, a heading.' },
    { part: 'description', required: true, description: 'One or two sentences under the title.' },
    { part: 'count', required: true, description: 'Where the tour is, from `stepLabel`.' },
    { part: 'actions', required: true, description: 'Skip, Back and Next; Done on the last step.' },
  ],
  accessibility: {
    pattern: null,
    name: null,
    description: [],
    states: [],
    keyboard: [
      { keys: 'Tab', effect: 'Through the callout\'s buttons' },
      { keys: 'Enter or Space', effect: 'Presses the button' },
      { keys: 'Escape', effect: 'Ends the tour, as Skip does' },
    ],
    target: { sm: 32 },
    contrast: [
      { what: 'callout text', pair: ['surface', 'text'], minimum: '4.5:1' },
    ],
    notes: [
      'The callout is a non-modal dialog named for what it points at and its title: "The New note button: Start a note". Keyboard focus moves into it as it opens, so Tab reaches Next.',
      'Without `hasSpotlight` it has no backdrop, so the page under it keeps its taps and its focus. With it, the dimmed page takes no taps but keeps its focus and stays readable to assistive tech; the target keeps both.',
      'When the tour ends the callout closes and focus stays where the user left it; if it was on a callout button, move it to the control the tour started from.',
    ],
  },
  guidance: {
    do: [
      'Keep a tour to three or four steps, about things already in view.',
      'Let people skip it, and offer it again from Help.',
      'At large text, let the rows around a target wrap so the target keeps its size; the callout follows it to its new line.',
    ],
    dont: [
      'Use a tour to explain a screen that needs explaining; fix the screen.',
      'Start it over something the user is in the middle of.',
    ],
  },
  examples: [{ name: 'Welcome', title: 'Three steps' }, { name: 'Spotlight', title: 'Dimmed around the target' }],
  gaps: [],
  limits: [
    'A step does not wait for the user to do something; it moves on from its buttons.',
    'Focus is not moved into the callout or back by the component.',
  ],
  related: ['Popover', 'Tooltip', 'Banner'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'Point things out',
    order: 12,
    page: {
      lead: 'Use a tour to point out a few things the first time someone arrives.',
      hero: 'Welcome',
    },
  },
};

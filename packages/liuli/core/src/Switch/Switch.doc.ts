import type { ComponentDoc } from '../doc';

export const doc: ComponentDoc = {
  name: 'Switch',
  category: 'selection',
  status: 'preview',
  since: '2026-11-12',
  summary: 'A setting that turns on or off the moment it flips',
  description:
    'Switch turns one setting on or off and applies it at once, with no Save. ' +
    'The label, its help text and the track are one press target, unless an info button sits after the label: then the track alone is. The help text is read as the description.',
  keywords: ['switch', 'toggle', 'on off', 'setting', 'preference', 'enable', 'disable'],
  propsType: 'SwitchProps',
  recipe: { map: 'switchRecipe', parts: 'switchParts' },
  anatomy: [
    { part: 'control', required: true, description: 'The switch primitive: its content at the start, the track and thumb at the end, and the accessible node.' },
    { part: 'label', required: true, description: 'The visible label, also the name.' },
    { part: 'description', required: false, description: 'Help text under the label, read as the description; inside the press target unless there is an info button.' },
    { part: 'labelRow', required: false, description: 'With `info`: the label and its info button, beside the track.' },
    { part: 'failedMark', required: false, description: 'Label hidden, after a failed `changeAction`: an error mark before the track, named by the failure, until the next change. In an Item the row draws the failure under its words instead.' },
    { part: 'alert', required: false, description: 'Label hidden: the failure\'s words, announced at once and read as the switch\'s description; not drawn.' },
  ],
  accessibility: {
    pattern: 'switch',
    name: 'label',
    description: ['description'],
    states: [
      { state: 'checked', from: 'value or bind' },
      { state: 'disabled', from: 'isDisabled' },
    ],
    keyboard: [{ keys: 'Space', effect: 'Flips it.' }],
    target: { sm: 32, md: 32 },
    contrast: [
      { what: 'track, on, against the surface', pair: ['surface', 'accent-solid'], minimum: '3:1' },
      { what: 'thumb against the track, on', pair: ['knob', 'accent-solid'], minimum: '3:1' },
      { what: 'keyboard focus ring', pair: ['focus', 'surface'], minimum: '3:1' },
      { what: 'label', pair: ['text', 'surface'], minimum: '4.5:1' },
    ],
    notes: [
      'On and off differ in the thumb\'s side as well as the track colour, never in colour alone.',
      'The standalone switch is 32 px tall at both sizes; the row variant gives it a 48 px row.',
      'The off track is decorative and has no contrast minimum: off is carried by the thumb at the start and the missing accent.',
      'Disabled and on, the track keeps its accent at reduced strength, so the state still reads.',
      'The thumb is the `knob` role, white in both appearances; the on track is `accent-solid`, the fill made to carry white.',
      'Keyboard focus rings a standalone switch; on a row it rings the row and its help text, except with an info button, when the thumb is ringed.',
      'A failed `changeAction` with the label hidden is announced as an alert and describes the switch until the next change; it is marked before the track, or, in an Item, drawn under the row\'s words.',
    ],
  },
  guidance: {
    do: [
      'Name the setting, not the action: "Wi-Fi", not "Turn on Wi-Fi".',
      'Use a switch only when the change applies at once.',
    ],
    dont: [
      'Use a switch on a form with a Save button; use a Checkbox.',
      'Put the state in the label ("Wi-Fi on"); the switch shows it.',
    ],
  },
  examples: [
    { name: 'Basic', title: 'With help text' },
    { name: 'WithInfo', title: 'With an info button' },
    { name: 'InList', title: 'As list rows' },
    { name: 'Sizes', title: 'Small and medium' },
    { name: 'LabelHidden', title: 'With its label hidden, in a row that names it' },
    { name: 'Saved', title: 'Saved by an action, undone if it fails' },
    { name: 'SavedLabelHidden', title: 'A failure with the label hidden, alone and in an Item' },
  ],
  gaps: [
    {
      missing: 'Keyboard focus shown only by the thumb ring or the row ring.',
      needs: 'the switch primitive\'s built-in focus ring giving way to authored focus styles',
      today: 'The built-in ring also draws around the track.',
    },
  ],
  playground: { props: { value: true, label: 'Wi-Fi', description: 'Join known networks' } },
  related: ['Checkbox', 'Item'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'On or off, at once',
    order: 3,
    page: {
      lead: 'Use a switch for a setting that takes effect the moment it flips. On a form that is sent later, use a checkbox.',
      hero: 'Basic',
      variants: [
        { name: 'InList', title: 'As rows in a list, beside an Item' },
        { name: 'WithInfo', title: 'With an info button: the words beside the track, which alone flips it' },
        { name: 'Saved', title: 'Saved by an action: busy while it runs, undone with a note if it fails' },
        { name: 'LabelHidden', title: 'With its label hidden, in a row that names it' },
        { name: 'SavedLabelHidden', title: 'Label hidden, when the action fails: a mark beside it, or a line in its Item' },
      ],
      sizes: [{ name: 'Sizes', title: 'Small (36 by 20) for dense rows, medium (44 by 26) by default' }],
      states: [
        { name: 'StateOff', title: 'Off' },
        { name: 'StateOn', title: 'On' },
        { name: 'StateReadOnlyOn', title: 'Read only, on' },
        { name: 'StateDisabledOff', title: 'Disabled, off' },
        { name: 'StateDisabledOn', title: 'Disabled, on' },
      ],
    },
  },
};

import type { ComponentDoc } from '../doc';

export const doc: ComponentDoc = {
  name: 'Field',
  category: 'inputs',
  status: 'preview',
  since: '2026-11-12',
  summary: 'Label, help text and validation status around one form control',
  description:
    'Field lays out the parts every form control shares: a label, the control, help text and a status message. ' +
    'Liuli form controls use it inside; wrap a raw primitive in it only when Liuli has no component for that control yet.',
  keywords: ['field', 'form', 'label', 'help text', 'error', 'validation', 'required'],
  propsType: 'FieldProps',
  recipe: { map: 'fieldRecipe', parts: 'fieldParts' },
  anatomy: [
    { part: 'label', required: true, description: 'The visible label; hidden from assistive tech because the control carries the same text as its name.' },
    { part: 'required', required: false, description: 'An asterisk after the label when `required`.' },
    { part: 'description', required: false, description: 'Help text, or `disabledMessage` while disabled.' },
    { part: 'status', required: true, description: 'A polite live region, always mounted; it shows an icon and the message when `status` has one.' },
  ],
  accessibility: {
    pattern: null,
    name: 'label',
    description: ['description, or disabledMessage while disabled', 'the status message'],
    states: [
      { state: 'disabled', from: 'disabled' },
      { state: 'invalid', from: "status.type === 'error'" },
      { state: 'required', from: 'required' },
    ],
    keyboard: [],
    contrast: [
      { what: 'label', pair: ['text', 'canvas'], minimum: '4.5:1' },
      { what: 'help text', pair: ['text-muted', 'canvas'], minimum: '4.5:1' },
      { what: 'status icon', pair: ['danger', 'canvas'], minimum: '3:1' },
    ],
    notes: [
      'Field hands its control the name, the description ids and the states; pass each one on to the control element.',
      'The status region also announces a message politely when it appears or changes.',
    ],
  },
  guidance: {
    do: [
      'On a dense desktop screen wrap the form in a DensityProvider with `compact` (from `@liulidesign/core/density`): every control built on Field defaults to its small size, and one that sets `size` keeps it.',
      'Pass every prop Field hands the control on to the control element.',
      'Say what to fix in a status message, not only that something is wrong.',
      'To move focus to this field from code — after a failed submit, say — give it a `useElement()` or `useEditor()` handle as `ref` and call its `focus()`: `const ok = await actions.signIn(); if (!ok) password.focus();`.',
      'At large text, a long label wraps with the optional mark and info button on its first line; keep the label to a few words.',
    ],
    dont: [
      'Use the placeholder as the label; it disappears as soon as someone types.',
      'Wrap a Liuli form control in a Field; it already has one.',
    ],
  },
  examples: [{ name: 'WrappedSelect', title: 'Wrapping a primitive select' }, { name: 'Info', title: 'A note behind an info button' }],
  gaps: [
    {
      missing: 'Validation when the user leaves a field, for editors other than TextInput.',
      needs: 'focus and blur events passed through by every editor',
      today: 'TextInput takes `onBlur`; validate the others on change or on submit.',
    },
  ],
  playground: { props: { label: 'Billing period', description: 'You can change it later.' }, fixture: true },
  related: ['TextInput', 'Checkbox'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'Label, help, status',
    order: 6,
    page: {
      lead: 'Use a field to give a control Liuli\'s label, help text and status when Liuli has no component for it yet.',
      hero: 'WrappedSelect',
      variants: [{ name: 'Info', title: 'A note behind an info button beside the label' }],
      states: [
        { name: 'StateHelp', title: 'With help' },
        { name: 'StateWarning', title: 'Warning' },
        { name: 'StateError', title: 'With an error' },
        { name: 'StateDisabled', title: 'Disabled' },
      ],
    },
  },
};

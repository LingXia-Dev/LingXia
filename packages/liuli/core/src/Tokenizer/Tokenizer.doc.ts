import type { ComponentDoc } from '../doc';

export const doc: ComponentDoc = {
  name: 'Tokenizer',
  category: 'inputs',
  status: 'preview',
  since: '2026-11-26',
  summary: 'Typed entries that become tokens',
  description:
    'Tokenizer is a field whose value is a list of words the user types: addresses, tags, keywords. Enter, a comma, a semicolon or a line break turns the text into a token, a pasted list splits into one token each, and leaving the field keeps what was typed. ' +
    'An entry already there is not added twice. With `validate`, a refused entry stays in the editor with the reason as the field\'s error. With `suggestions` a list under the editor offers matching entries and the typed text as a new one; `onQueryChange` looks them up elsewhere. `maxEntries` caps the count, `hasClear` removes them all, and Backspace in the empty editor takes the last token back. It carries Field\'s label, help text and status.',
  keywords: ['tokenizer', 'tags', 'chips', 'token input', 'recipients', 'emails', 'keywords', 'free text', 'multiple'],
  propsType: 'TokenizerProps',
  recipe: { map: 'tokenizerRecipe', parts: 'tokenizerParts' },
  anatomy: [
    { part: 'box', required: true, description: 'The field box: a group named by the label, holding the tokens and the editor.' },
    { part: 'editor', required: true, description: 'The text after the last token, named by the label; it wraps to a line of its own when the tokens fill the line.' },
  ],
  accessibility: {
    pattern: null,
    name: 'label',
    description: ['description', 'status'],
    states: [{ state: 'disabled', from: 'isDisabled' }, { state: 'invalid', from: 'status, or an entry validate refused' }],
    keyboard: [
      { keys: 'Enter', effect: 'Turns the typed text, or the suggestion the arrows are on, into a token' },
      { keys: 'Up and Down', effect: 'Move through the suggestions while focus stays in the text' },
      { keys: 'Backspace', effect: 'In the empty editor, removes the last token' },
      { keys: 'Escape', effect: 'Closes the suggestions' },
      { keys: ', or ;', effect: 'Ends the entry before it, which becomes a token' },
      { keys: 'Tab', effect: 'To each token\'s remove button, then the editor; leaving the editor keeps what was typed' },
    ],
    target: { sm: 24 },
    contrast: [
      { what: 'boundary', pair: ['line-strong', 'surface'], minimum: '3:1' },
      { what: 'placeholder', pair: ['text-muted', 'surface'], minimum: '4.5:1' },
    ],
    notes: [
      'The editor is named by the field\'s label and described by its help and status; a refused entry is announced as the field\'s error.',
      'Each token\'s remove button says what it removes.',
      'With suggestions the editor is a combobox: the suggestion the arrows are on is its active descendant, and the list is never focused.',
    ],
  },
  guidance: {
    do: [
      'Use it when the entries are the user\'s own words: addresses, tags, search terms.',
      'Check addresses or codes with `validate`, so a typo is fixed before it becomes a token.',
    ],
    dont: [
      'Use it to choose only from a known list; a MultiSelect offers the options. Suggestions here are a help, not a limit.',
      'Use it for one value; that is a TextInput.',
    ],
  },
  examples: [
    { name: 'Recipients', title: 'Email addresses, checked as they are entered' },
    { name: 'Tags', title: 'Free tags, small' },
    { name: 'Topics', title: 'Suggestions, a limit and clearing' },
    { name: 'Empty', title: 'Nothing entered, with an error' },
  ],
  gaps: [],
  playground: { props: { label: 'Tags', placeholder: 'Add a tag' }, fixture: true },
  related: ['MultiSelect', 'Token', 'TextInput', 'Combobox'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'Words into tokens',
    order: 17,
    page: {
      lead: 'Use a tokenizer to enter several words of the user\'s own.',
      hero: 'Recipients',
      variants: [
        { name: 'Tags', title: 'Free tags, in the small size' },
        { name: 'Topics', title: 'Suggestions while typing, five at most, cleared at once' },
        { name: 'Empty', title: 'Empty and required, with an error' },
        { name: 'StateDisabled', title: 'Disabled, with the reason' },
      ],
    },
  },
};

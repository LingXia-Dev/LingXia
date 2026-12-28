import type { ComponentDoc } from '../doc';

export const doc: ComponentDoc = {
  name: 'TextArea',
  category: 'inputs',
  status: 'preview',
  since: '2026-11-13',
  summary: 'Multi-line text field that grows with its text, with label, help text and status',
  description:
    'TextArea is a labeled editor for notes, comments, replies and descriptions. It shows `rows` lines, grows with the text ' +
    'up to `maxRows`, then scrolls. Bind it to a `useLocal` cell, or pass `value` and `onChange` when the app owns the text.',
  keywords: ['textarea', 'text area', 'multiline', 'multi-line', 'note', 'comment', 'reply', 'message', 'description', 'form'],
  propsType: 'TextAreaProps',
  recipe: { map: 'textAreaRecipe', parts: 'textAreaParts' },
  anatomy: [
    { part: 'box', required: true, description: 'The bordered box; it takes the focus color while the editor has focus and the status color otherwise.' },
    { part: 'editor', required: true, description: 'The editor; it fills the box, shows `rows` lines and grows to `maxRows`.' },
  ],
  accessibility: {
    pattern: 'textbox',
    name: 'label',
    description: ['description, or disabledMessage while disabled', 'the status message'],
    states: [
      { state: 'disabled', from: 'disabled' },
      { state: 'invalid', from: "status.type === 'error'" },
      { state: 'required', from: 'required' },
    ],
    keyboard: [
      { keys: 'Return', effect: 'a new line; with enterKeyHint send, go, done or search it runs onSubmit' },
      { keys: 'Shift+Return', effect: 'a new line when Return submits' },
    ],
    contrast: [
      { what: 'text', pair: ['text', 'surface'], minimum: '4.5:1' },
      { what: 'placeholder', pair: ['text-muted', 'surface'], minimum: '4.5:1' },
      { what: 'box boundary', pair: ['line-strong', 'surface'], minimum: '3:1' },
      { what: 'focus boundary', pair: ['focus', 'surface'], minimum: '3:1' },
    ],
    notes: [
      'The editor is named by the label even when the label is hidden; the placeholder is not its name.',
      'Growing does not move focus or the caret; past `maxRows` the editor scrolls its own text.',
    ],
  },
  guidance: {
    do: [
      'Use it when the answer may run past one line: a note, a comment, a reason.',
      'Set `rows` to the length you expect, so the box says how much to write.',
      'Use enterKeyHint="send" for a chat or reply box, so Return sends and Shift+Return adds a line.',
      'To move focus to this field from code — after a failed submit, say — give it a `useElement()` or `useEditor()` handle as `ref` and call its `focus()`: `const ok = await actions.signIn(); if (!ok) password.focus();`.',
      'To handle a paste, copy, cut, undo, redo or select all yourself, use `onPaste`, `onCopy` and the others: they work as on the View\'s `<textarea>`, so call `event.preventDefault()` to keep the field from doing its own.',
    ],
    dont: [
      'Use it for a name, an email or a code; use TextInput.',
      'Let it grow without a `maxRows` in a sheet or a short screen; the keyboard covers the rest.',
    ],
  },
  examples: [
    { name: 'Bound', title: 'Bound to local state, growing to six lines' },
    { name: 'Reply', title: 'A reply box that sends on Return' },
    { name: 'Invalid', title: 'Required, with an error' },
    { name: 'Counted', title: 'With a character count' },
    { name: 'ReadOnly', title: 'Read-only' },
    { name: 'CheckedOnLeave', title: 'Checked when the writer leaves it' },
  ],
  gaps: [],
  playground: { props: { value: '', label: 'Comment', placeholder: 'Add a comment' } },
  related: ['TextInput', 'Field'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'Several lines',
    order: 2,
    page: {
      lead: 'Use a text area when the answer may run to several lines: a note, a comment, a reply.',
      hero: 'Bound',
      variants: [{ name: 'Reply', title: 'A reply box that sends on Return' }, { name: 'Counted', title: 'A character count against the limit' }, { name: 'CheckedOnLeave', title: 'Checked when the writer leaves it' }],
      sizes: [{ name: 'Sizes', title: 'Small, medium and large' }],
      states: [
        { name: 'StateEmpty', title: 'Empty' },
        { name: 'StateFilled', title: 'Filled' },
        { name: 'StateInvalid', title: 'Invalid' },
        { name: 'StateDisabled', title: 'Disabled' },
        { name: 'ReadOnly', title: 'Read-only' },
      ],
      inContext: [{ name: 'Invalid', title: 'Required, with an error' }],
    },
  },
};

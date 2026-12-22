import type { ComponentDoc } from '../doc';

export const doc: ComponentDoc = {
  name: 'CopyButton',
  category: 'actions',
  status: 'preview',
  since: '2026-12-02',
  summary: 'A button that puts text on the clipboard, for pasting in another app',
  description:
    'CopyButton copies its `text` when pressed and says so: a tick and a "Copied" bubble, or "Could not copy" when the platform refuses. ' +
    'The copy is real: other apps paste it. The page\'s Logic writes it with `lx.clipboard.writeText`, so the app writes no clipboard code. CodeBlock has one built in.',
  keywords: ['copy', 'clipboard', 'copy button', 'copy to clipboard', 'copy link', 'share link', 'paste'],
  propsType: 'CopyButtonProps',
  recipe: { map: 'copyButtonRecipe', parts: 'copyButtonParts' },
  anatomy: [
    { part: 'root', required: true, description: 'The IconButton, or with `label` the Button, and what the bubble is placed against.' },
    { part: 'bubble', required: true, description: 'After a press: "Copied" or "Could not copy" above the button, in the inverse of the page, for a moment.' },
    { part: 'bubbleText', required: true, description: 'The bubble\'s words, read as a status.' },
  ],
  accessibility: {
    pattern: 'button',
    name: 'label',
    description: [],
    states: [],
    keyboard: [{ keys: 'Enter, Space', effect: 'Copies' }],
    target: { sm: 32, md: 40, lg: 48 },
    contrast: [{ what: 'bubble text', pair: ['surface', 'text'], minimum: '4.5:1' }],
    notes: [
      'The bubble is a status: a screen reader says "Copied" without moving focus.',
      'An icon button is renamed "Copied" while the tick shows, so the change is not only visual.',
    ],
  },
  guidance: {
    do: [
      'Put it beside what it copies: a link, a code, an address.',
      'Give it a `label` where the icon alone is not clear: "Copy link".',
      'Pass a function as `text` for text that costs something to build, such as a whole table as CSV.',
    ],
    dont: [
      'Copy anything other than what the person sees beside the button.',
      'Write the clipboard call yourself in `onCopy`; it runs after the copy, for counting or moving on.',
    ],
  },
  examples: [
    { name: 'InviteLink', title: 'A link to share, copied with words on the button' },
    { name: 'Inline', title: 'An icon beside a value' },
  ],
  gaps: [],
  playground: { props: { label: 'Copy link' }, fixture: true },
  related: ['Button', 'IconButton', 'CodeBlock'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'Copy to paste',
    order: 6,
    page: {
      lead: 'Use a copy button beside text people will paste somewhere else: a link, a code, an address.',
      hero: 'InviteLink',
      variants: [{ name: 'Inline', title: 'An icon button beside a value' }],
    },
  },
};

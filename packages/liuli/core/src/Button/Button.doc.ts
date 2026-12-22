import type { ComponentDoc } from '../doc';

export const doc: ComponentDoc = {
  name: 'Button',
  category: 'actions',
  status: 'preview',
  since: '2026-11-12',
  summary: 'Runs an action when pressed, with variants, sizes and a loading state',
  description:
    'Button starts an action: save, send, delete, open a dialog. Its `label` is both its text and its accessible name, ' +
    'and it can wait on an async action with `clickAction`. To open a menu use Menu.',
  keywords: ['button', 'action', 'submit', 'cta', 'primary', 'destructive', 'loading', 'press', 'tap'],
  propsType: 'ButtonProps',
  recipe: { map: 'buttonRecipe', parts: 'buttonParts' },
  anatomy: [
    { part: 'root', required: true, description: 'The pressable box: fill, border, press and hover paint.' },
    { part: 'glyph', required: false, description: '`startIcon`, replaced by the spinner while loading, and `endIcon`; from the icon set in use, hidden from assistive tech.' },
    { part: 'icon', required: false, description: 'The trailing slot that holds `endContent`.' },
    { part: 'spinner', required: false, description: 'Spins while `loading` or a `clickAction` is pending.' },
    { part: 'label', required: true, description: 'The text; never truncated, so keep it short.' },
  ],
  accessibility: {
    pattern: 'button',
    name: 'label',
    description: ['disabledMessage, while disabled'],
    states: [
      { state: 'disabled', from: 'disabled' },
      { state: 'busy', from: 'loading, or a pending clickAction' },
    ],
    keyboard: [],
    target: { sm: 32, md: 40, lg: 48 },
    contrast: [
      { what: 'primary label', pair: ['on-accent-solid', 'accent-solid'], minimum: '4.5:1' },
      { what: 'destructive label', pair: ['on-danger-solid', 'danger-solid'], minimum: '4.5:1' },
      { what: 'secondary label', pair: ['text', 'surface'], minimum: '4.5:1' },
      { what: 'secondary boundary', pair: ['line-strong', 'surface'], minimum: '3:1' },
      { what: 'tonal label on its 6% ink fill, on the page', pair: ['text', 'text/6'], over: 'canvas', minimum: '4.5:1' },
      { what: 'tonal label on its 6% ink fill, on a card', pair: ['text', 'text/6'], over: 'surface', minimum: '4.5:1' },
      { what: 'link label', pair: ['accent', 'canvas'], minimum: '4.5:1' },
      { what: 'disabled label on its 6% ink fill, on the page', pair: ['text-muted', 'text/6'], over: 'canvas', minimum: '4.5:1' },
      { what: 'disabled label on its 6% ink fill, on a card', pair: ['text-muted', 'text/6'], over: 'surface', minimum: '4.5:1' },
    ],
    notes: [
      'A loading button stays enabled and focusable, reports busy, and ignores presses.',
      'Disabled, every variant turns to a faint ink fill with muted text, so the label stays readable in both themes.',
      'Sizes sm (32) and md (40) are shorter than the 44 pt touch minimum; a finger still reaches them in a 44 pt band around the box, which the host adds without changing what is drawn.',
    ],
  },
  guidance: {
    do: [
      'Give a ghost or link button at the start or end of a row `edge`, so its label or icon lines up with the text above and below instead of sitting in by its padding.',
      'Use one primary button per view, for the action most people take.',
      'Use `tonal` for a secondary action inside a card or a row, where an outlined button adds a second edge inside the card\'s.',
      'Write the label as a verb phrase that names the outcome.',
      'Pass a Logic action to clickAction so the button shows progress by itself.',
      'Confirm destructive actions that cannot be undone with a Dialog.',
      'To make a raw `<button>` (a `popoverTarget` invoker) look like a Button, give it `className={buttonClasses({ variant, size })}`: the options are the contract, the returned classes are not.',
      'At large text, set buttons side by side in a row that wraps (`flex-wrap`): a button keeps its label on one line and wraps it only when it alone is wider than the row.',
    ],
    dont: [
      'Put two primary buttons side by side.',
      'Build a button from a view and classes; only a button takes presses, focus and a role.',
      'Hard-code copy inside the button; labels come from the app.',
      'Use a button for words in a sentence that lead to another page; that is a Link.',
    ],
  },
  examples: [
    { name: 'Variants', title: 'Variants' },
    { name: 'VariantTonal', title: "A quiet filled button for a card's own action" },
    { name: 'Sizes', title: 'Sizes' },
    { name: 'WithIcons', title: 'With icons' },
    { name: 'AsyncAction', title: 'Waiting on a Logic action' },
    { name: 'DisabledWithReason', title: 'Disabled, with the reason' },
    { name: 'Floating', title: 'Floating over a list' },
    { name: 'ToPage', title: 'Going to a page' },
  ],
  gaps: [
    {
      missing: 'The disabled reason shown to sighted users.',
      needs: 'a focusable disabled state, so a hint note can open from it',
      today: 'The reason is read as the description; nothing is drawn.',
    },
    {
      missing: 'Announcing that loading started.',
      needs: 'an announcement without a mounted live region',
      today: 'Busy state only; a page that needs speech keeps its own status line.',
    },
  ],
  related: ['IconButton', 'ButtonGroup', 'Menu', 'Dialog'],
  playground: { props: { label: 'Save changes', variant: 'primary', size: 'md', disabled: false, loading: false } },
  gallery: {
    specimen: 'Specimen',
    tagline: 'Starts an action',
    order: 1,
    page: {
      lead: 'Use a button to start an action: save, send, delete or open a dialog. Keep one primary button per view.',
      hero: 'Hero',
      variants: [
        { name: 'VariantsEveryday', title: 'Primary for the main action, secondary and ghost for the rest' },
        { name: 'VariantTonal', title: "A quiet filled button for a card's own action" },
        { name: 'VariantDestructive', title: 'Destructive, for loss' },
        { name: 'VariantLink', title: 'Link, a quiet way out beside a form' },
        { name: 'ToPage', title: 'Going to a page with `to`: a link drawn as a button' },
        { name: 'WithIcons', title: 'An icon before the label for the kind of action, after it for where it leads' },
      ],
      sizes: [
        { name: 'Sizes', title: 'Small, medium and large' },
        { name: 'WrappedLabel', title: 'A label longer than its button wraps, each line centered' },
      ],
      states: [
        { name: 'StateDefault', title: 'Default' },
        { name: 'StateBusy', title: 'While busy' },
        { name: 'StateDisabled', title: 'Disabled' },
        { name: 'StateSecondaryDisabled', title: 'Disabled, secondary' },
      ],
      inContext: [
        { name: 'DisabledWithReason', title: 'A form footer that waits for consent' },
        { name: 'AsyncAction', title: 'Waiting on a Logic action' },
        { name: 'Floating', title: 'Floating: one main action over content that scrolls' },
      ],
    },
  },
};

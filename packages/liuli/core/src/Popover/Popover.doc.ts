import type { ComponentDoc } from '../doc';

export const doc: ComponentDoc = {
  name: 'Popover',
  category: 'overlays',
  status: 'preview',
  since: '2026-11-13',
  summary: 'A panel of content beside its trigger, opened by a press or shown on interest',
  description:
    'Popover shows a small panel, its `content`, beside the trigger that opened it: view options, a share link, a short form. Its children are the trigger, ' +
    'a Button or IconButton, or any element, which is wrapped in a plain button that takes the Popover\'s `data-testid` and is named by the element\'s text. The panel is a ' +
    'non-modal dialog: Tab can leave it, and a tap outside, Escape or back closes it and focus goes back to the trigger. ' +
    'With `openOn="interest"` it is a preview of what the trigger names, a person, a term, shown while a pointer rests on the trigger or focus is on it, ' +
    'and on a tap where there is no pointer; it goes away by itself, so it holds nothing people must reach. For a list of actions use ' +
    'Menu; for a note about something use InfoTip; for a decision use Dialog.',
  keywords: ['popover', 'popup', 'panel', 'flyout', 'options', 'share', 'overlay', 'anchored', 'hover card', 'preview', 'peek', 'profile card', 'definition'],
  propsType: 'PopoverProps',
  recipe: { map: 'popoverRecipe', parts: 'popoverParts' },
  anatomy: [
    { part: 'trigger', required: false, description: 'With `openOn="interest"` and words as the trigger: a plain button around them, under a dotted line that says there is more and is not a link.' },
    { part: 'panel', required: true, description: 'The raised card above or below the trigger, named by `title` or else `label`.' },
    { part: 'title', required: false, description: '`title`, drawn as a heading at the top of the panel.' },
    { part: 'header', required: false, description: 'With `hasCloseButton`: the title and the close button on one line.' },
    { part: 'close', required: false, description: 'With `hasCloseButton`: an icon button named "Close" in the page\'s language at the top end.' },
  ],
  accessibility: {
    pattern: null,
    name: 'label',
    description: [],
    states: [{ state: 'expanded', from: 'whether the panel is open' }],
    keyboard: [
      { keys: 'Enter, Space', effect: 'On the trigger, opens or closes the panel.' },
      { keys: 'Tab', effect: 'Moves through the panel\'s controls and on past it; the panel stays open.' },
      { keys: 'Escape', effect: 'Closes the panel; focus returns to the trigger.' },
      { keys: 'Tab', effect: 'With `openOn="interest"`, onto the trigger shows the panel and off it hides it.' },
    ],
    target: { sm: 32, md: 40, lg: 48 },
    contrast: [
      { what: 'title', pair: ['text', 'surface-overlay'], minimum: '4.5:1' },
      { what: 'panel edge', pair: ['line-strong', 'surface'], minimum: '3:1' },
    ],
    notes: [
      'The panel is a dialog named by `title`, else `label`; it is not modal, so the page stays readable around it. With `modal`, Tab and a screen reader stay inside it until it closes.',
      'The trigger reports expanded while the panel is open.',
      'With `openOn="interest"` focus does not move into the panel, so it holds nothing that needs focus.',
      'A tap outside closes the panel and reaches nothing else, as with any light-dismiss popover.',
      'It opens below the trigger or above it only; near the bottom of the screen open it above, as it stays under the tab bar.',
    ],
  },
  guidance: {
    do: [
      'Use a `Link` as the trigger for words in a sentence: put the overlay in the `<text>`, around the Link, and the panel opens from the linked words.',
      'Keep the panel short: a title and a few controls or lines.',
      'Apply its controls at once; it has no Save.',
      'Open it upward when the trigger sits near the bottom of the screen.',
      'Use `openOn="interest"` to preview what a name or term stands for, in a few lines; make sure all of it can be reached another way, such as the page the trigger stands for.',
    ],
    dont: [
      'Put a task that must be finished in a popover; use a Dialog.',
      'Use it for a list of actions; that is a Menu.',
      'Open a popover from a popover.',
      'Put buttons, links or fields in a panel shown on interest; it goes away when the pointer leaves. Help about a control is an InfoTip.',
      'Reach for `anchor` when a trigger cannot hold it, such as a chart mark; the caller then opens and closes it.',
    ],
  },
  examples: [
    { name: 'ViewOptions', title: 'View options under the trigger' },
    { name: 'Share', title: 'A share link above the trigger' },
    { name: 'Beside', title: 'Beside the trigger' },
    { name: 'Anchored', title: 'Against an element that is not its trigger' },
    { name: 'InSentence', title: 'On a link in a sentence' },
    { name: 'TextSize', title: 'Focus on the control the panel is for, not its first' },
    { name: 'Rename', title: 'A short modal form with a close button' },
    { name: 'Person', title: 'Shown on interest: a person, from their name' },
    { name: 'Term', title: 'Shown on interest: a term, beside it' },
  ],
  gaps: [
    {
      missing: 'A panel beside its trigger, at the start or end side.',
      needs: 'side values for a popover\'s `positionArea` (`inline-end`, `inline-start`), flipping to the other side where there is no room',
      today: 'Above or below the trigger, lined up with its start, center or end.',
    },
  ],
  playground: { props: { open: false, title: 'Show in the list' }, fixture: true },
  related: ['Menu', 'InfoTip', 'Tooltip', 'Dialog'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'A panel beside it',
    order: 7,
    page: {
      lead: 'Use a popover for a few controls or lines that belong to the button that opens them.',
      hero: 'ViewOptions',
      parts: { name: 'Parts', title: 'The trigger, then the panel with its title' },
      variants: [{ name: 'Share', title: 'Above, lined up with the trigger\'s end' }, { name: 'Beside', title: 'At the side of the trigger; it flips or drops below when there is no room' }, { name: 'Rename', title: 'A short form: modal, with a close button' }, { name: 'TextSize', title: 'Opening on its slider, past a reset button' }, { name: 'Person', title: 'Shown on interest: who a name is' }, { name: 'Term', title: 'Shown on interest, beside a term in small text' }],
      inContext: [{ name: 'InSentence', title: 'On a link in a sentence' }],
    },
  },
};

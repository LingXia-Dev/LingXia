import type { ComponentDoc } from '../doc';

export const doc: ComponentDoc = {
  name: 'SearchField',
  category: 'inputs',
  status: 'preview',
  since: '2026-11-15',
  summary: 'A field for searching what is on the page, with a clear button and a line that says what was found',
  description:
    'SearchField is the field at the top of a list or a catalogue: a magnifier, the text, a button that clears it, and under it a line the app words to say what the search found. ' +
    'That line is announced when it changes, so a person who cannot see the list still learns the result. While a search runs elsewhere, a spinner takes the magnifier\'s place. ' +
    'With `filters` it narrows by fields as well as text: each filter a token that reads as a sentence, "Status is Open", added from the filter button or by typing a choice\'s name, and edited in a small panel whose value is chosen as the field\'s kind asks. ' +
    'Filters are data the app applies itself, in its own time zone and against its own records.',
  keywords: ['search', 'search field', 'search box', 'filter', 'find', 'query', 'magnifier', 'query builder', 'faceted search', 'advanced search', 'structured search'],
  propsType: 'SearchFieldProps',
  otherPropsTypes: ['SearchFilterField', 'SearchFilter'],
  recipe: { map: 'searchFieldRecipe', parts: 'searchFieldParts' },
  anatomy: [
    { part: 'root', required: true, description: 'The column: the field, then the results line. It is reported busy while loading.' },
    { part: 'spinner', required: false, description: 'Takes the magnifier\'s place while `loading`.' },
    { part: 'results', required: true, description: '`resultsLabel`: drawn under the field, or kept for assistive tech only; a status region, always mounted.' },
    { part: 'box', required: false, description: 'With `filters`, the search: a group named by `label` holding the filters, the text, the clear button and the filter button.' },
    { part: 'editor', required: false, description: 'With `filters`, the free text; Backspace in it, empty, takes the last filter back.' },
    { part: 'matches', required: false, description: 'With `filters`, the choices the typed text names, three to a field and then a row for the rest, under the box while focus stays in the text.' },
    { part: 'panel', required: false, description: 'With `filters`, a filter\'s panel: its conditions, its value, Apply, and Remove for one already in the search.' },
  ],
  accessibility: {
    pattern: 'textbox',
    name: 'label',
    description: [],
    states: [{ state: 'busy', from: 'loading' }, { state: 'disabled', from: 'disabled' }],
    keyboard: [
      { keys: 'Enter, or the keyboard\'s search key', effect: 'Runs `onSubmit` with the text' },
      { keys: 'Tab', effect: 'Moves from the text to the clear button while there is text' },
      { keys: 'Up, Down, Enter', effect: 'With `filters`, moves through the matches and adds one, while focus stays in the text' },
      { keys: 'Backspace in the empty text', effect: 'With `filters`, takes the last filter back' },
      { keys: 'Escape', effect: 'With `filters`, hides the matches, or closes a filter\'s panel without a change' },
    ],
    target: { sm: 32, md: 40, lg: 48 },
    contrast: [
      { what: 'text', pair: ['text', 'surface'], minimum: '4.5:1' },
      { what: 'placeholder, magnifier and results line', pair: ['text-muted', 'surface'], minimum: '4.5:1' },
      { what: 'results line on the page', pair: ['text-muted', 'canvas'], minimum: '4.5:1' },
      { what: 'field edge', pair: ['line-strong', 'surface'], minimum: '3:1' },
    ],
    notes: [
      'A search editor named by `label`; a placeholder is never the name, so `label` is required even when it is not drawn.',
      'The results line is a status region: each new `resultsLabel` is announced. Word it for the ear: "3 of 6 notes", "No notes match".',
      'The clear button is named by `clearLabel` and appears only while there is text.',
      'The on-screen keyboard\'s action key reads "search".',
      'With `filters`, each filter is read as its sentence, and its remove button as "Remove" and the sentence.',
    ],
  },
  guidance: {
    do: [
      'Filter as the person types when the list is on the device; use `onSubmit` when a search costs a request.',
      'Always pass `resultsLabel` once there is text, including when nothing matches.',
      'Hide the results line with `resultsLabelHidden` only when the list under the field already shows the count.',
      'Keep the field where it is while results change, so typing is never interrupted.',
      'With `filters`, offer the few fields people filter by most; put the rest in a page of its own.',
      'To move focus to this field from code — after a failed submit, say — give it a `useElement()` or `useEditor()` handle as `ref` and call its `focus()`: `field.focus()`.',
      'At large text, give the field a line of its own rather than squeezing it beside a button, where it shrinks to its magnifier.',
      'In a column the field fills the width; in a row, a bar or toolbar, it is about twenty characters wide, as a native search input, and gives way when the row is short. Set a width with `className` only to change that.',
    ],
    dont: [
      'Use it to choose one value for a form; that is a Combobox.',
      'Clear the text when a search finds nothing; let the person edit it.',
      'Show a spinner for filtering that happens at once.',
      'Give `filters` for one choice of a few, such as a status alone; use a SegmentedControl or Tabs.',
    ],
  },
  examples: [
    { name: 'Notes', title: 'A list that narrows as you type' },
    { name: 'Loading', title: 'While a search runs' },
    { name: 'Labelled', title: 'With its label shown' },
    { name: 'Sizes', title: 'Sizes' },
    { name: 'Orders', title: 'With filters: orders by status, date and text' },
    { name: 'FiltersEmpty', title: 'With filters, none yet: the text and the filter button' },
  ],
  gaps: [
    {
      missing: 'Recent searches and free suggestions under the field while typing; with `filters`, only the choices the text names show.',
      needs: 'a suggestions prop, drawn as the filter matches are',
      today: 'The page shows its own results under the field.',
    },
    {
      missing: 'A cancel button beside the field that ends the search, as a phone\'s search bar has.',
      needs: 'focus and blur events on an editor',
      today: 'The clear button empties the text; the page decides what an empty search shows.',
    },
  ],
  playground: { props: { value: '', label: 'Search', clearLabel: 'Clear search', placeholder: 'Search files' } },
  limits: ['A filter takes one value; two values of one field are two filters, all of which must match.'],
  related: ['TextInput', 'Combobox', 'Token', 'Popover'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'Find in a list',
    order: 7,
    page: {
      lead: 'Use a search field above a list or a catalogue, so people can narrow it by typing.',
      hero: 'Notes',
      variants: [
        { name: 'Loading', title: 'A spinner in the magnifier\'s place while a search runs elsewhere' },
        { name: 'Labelled', title: 'With its label shown, among other fields' },
        { name: 'Orders', title: 'With filters: type a status, or tap the filter button' },
        { name: 'FiltersEmpty', title: 'With filters, none yet' },
      ],
      sizes: [{ name: 'Sizes', title: 'Small, medium and large' }],
      states: [
        { name: 'StateEmpty', title: 'Empty' },
        { name: 'StateFilled', title: 'With text and a result' },
        { name: 'StateNothing', title: 'Nothing found' },
        { name: 'StateDisabled', title: 'Disabled' },
      ],
      statesLayout: 'stack',
    },
  },
};

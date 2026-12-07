import type { ComponentDoc } from '../doc';

export const doc: ComponentDoc = {
  name: 'DateInput',
  category: 'inputs',
  status: 'preview',
  since: '2026-11-13',
  summary: 'A labelled date field that opens a month picker, with an optional time of day',
  description:
    'DateInput takes one day: a due date, a birthday, the day a trip starts. A tap opens the View\'s month picker, which ' +
    'marks today, greys days outside `min` and `max`, and starts weeks on the user\'s first weekday. It has Field\'s label, ' +
    'help text and status. The value is `YYYY-MM-DD`, or `null` while empty. With `hasTime` a TimeInput sits beside the day under the ' +
    'same label, and the value is `YYYY-MM-DDTHH:mm` once both parts are set, in the user\'s own time; the app converts it.',
  keywords: ['date input', 'date time', 'datetime', 'reminder', 'appointment', 'date picker', 'calendar', 'day', 'due date', 'birthday', 'form', 'field'],
  propsType: 'DateInputProps',
  recipe: { map: 'dateInputRecipe', parts: 'dateInputParts' },
  anatomy: [
    { part: 'box', required: true, description: 'TextInput\'s bordered box; it takes the focus colour while the field is focused and the status colour otherwise.' },
    { part: 'input', required: true, description: 'The date editor; the day shows in the user\'s language, and a tap opens the picker.' },
    { part: 'icon', required: true, description: 'A calendar mark at the start, before the value in either direction, that grows with the text; hidden from assistive tech.' },
    { part: 'group', required: false, description: 'With `hasTime`, the day and the time in a row that wraps: a group named by the label.' },
    { part: 'date', required: false, description: 'With `hasTime`, the day part named by `dateLabel`; it takes the width left.' },
    { part: 'time', required: false, description: 'With `hasTime`, a TimeInput named by `timeLabel`.' },
  ],
  accessibility: {
    pattern: 'textbox',
    name: 'label',
    description: ['description, or disabledMessage while disabled', 'the status message'],
    states: [
      { state: 'disabled', from: 'isDisabled' },
      { state: 'invalid', from: "status.type === 'error'" },
      { state: 'required', from: 'isRequired' },
    ],
    keyboard: [
      { keys: 'Enter, Space', effect: 'Opens the picker.' },
      { keys: 'Escape', effect: 'Closes the picker without a change.' },
      { keys: 'Return', effect: 'In the picker, picks.' },
      { keys: 'Arrows, Page Up, Page Down', effect: 'In the picker, a day, a week, a month.' },
    ],
    target: { sm: 32, md: 40, lg: 48 },
    contrast: [
      { what: 'value', pair: ['text', 'surface'], minimum: '4.5:1' },
      { what: 'placeholder', pair: ['text-muted', 'surface'], minimum: '4.5:1' },
      { what: 'box boundary', pair: ['line-strong', 'surface'], minimum: '3:1' },
      { what: 'start mark', pair: ['text-muted', 'surface'], minimum: '3:1' },
    ],
    notes: [
      'The picker is the View\'s own, drawn in the theme\'s roles: a popover under the field with a pointer, a sheet with Cancel and Done on touch.',
      'Month and day names follow the display language; the week starts on the user\'s first weekday.',
      'With `hasTime`, a group named by the label and described by its help and status; each part has its own name, and an error marks both parts invalid but is said once.',
      'Sizes sm (32) and md (40) are shorter than the 44 pt touch minimum; a finger still reaches them in a 44 pt band around the box, which the host adds without changing what is drawn.',
    ],
  },
  guidance: {
    do: [
      'Bound the range with `min` and `max` when only some days make sense.',
      'Tie a second date to the first, as a return to its departure, through `min`.',
      'Use `hasTime` when the day and the time are one answer: a reminder, a meeting, a deadline. Name the parts in full: "Start date", "Start time".',
    ],
    dont: [
      'Parse the value as local midnight in Logic without a time zone; it is a calendar day.',
      'Use it for a time of day alone; that is TimeInput.',
      'Show a time zone inside it; say which zone in the help text.',
    ],
  },
  examples: [
    { name: 'DueDate', title: 'A due date' },
    { name: 'Clearable', title: 'Clearable: the clear button empties the day' },
    { name: 'Trip', title: 'A return tied to its departure' },
    { name: 'Reminder', title: 'With a time: a reminder' },
    { name: 'Required', title: 'With a time, required, from a first moment' },
    { name: 'Narrow', title: 'With a time, in a narrow place' },
    { name: 'Meeting', title: 'A day and a separate time in one row' },
    { name: 'Sizes', title: 'Sizes' },
    { name: 'Delivery', title: 'Weekdays only, with a day ruled out' },
  ],
  gaps: [],
  limits: ['The picker\'s week starts on the user\'s own first weekday and takes no override; for a week that is the app\'s own, show a Calendar or a DateRangeInput with `firstWeekday`.'],
  playground: { props: { value: null, label: 'Start date' } },
  related: ['TimeInput', 'DateRangeInput', 'TextInput', 'Field'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'One day',
    order: 3,
    page: {
      lead: 'Use a date field to take one day, picked from a month.',
      hero: 'DueDate',
      variants: [
        { name: 'Clearable', title: 'Clearable: the clear button empties the day' },
        { name: 'Reminder', title: 'With a time: one value, two parts' },
        { name: 'ClearableWithTime', title: 'With a time, clearable: one clear button for both parts' },
        { name: 'Required', title: 'With a time, empty and required, with an error' },
        { name: 'Narrow', title: 'With a time in a narrow place, the time goes under the date' },
      ],
      sizes: [{ name: 'Sizes', title: 'Small, medium and large' }],
      statesLayout: 'stack',
      states: [
        { name: 'StateEmpty', title: 'Empty' },
        { name: 'StateFilled', title: 'Filled' },
        { name: 'StateInvalid', title: 'Invalid' },
        { name: 'StateDisabled', title: 'Disabled' },
        { name: 'StateDisabledWithTime', title: 'Disabled with a time, with the reason' },
      ],
      inContext: [
        { name: 'Trip', title: 'A trip: leave, then return' },
        { name: 'Meeting', title: 'A day and a time side by side in a narrow row; each keeps room for its whole value' },
      ],
    },
  },
};

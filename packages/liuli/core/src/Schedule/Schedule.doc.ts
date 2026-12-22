import type { ComponentDoc } from '../doc';

export const doc: ComponentDoc = {
  name: 'Schedule',
  category: 'content',
  status: 'preview',
  since: '2026-12-03',
  summary: 'A day, a week or a month of events, placed by their time',
  description:
    'Schedule shows events across time: a team\'s week, a room\'s bookings, a month of shifts. ' +
    'A day or a week puts hours down the start and days across; each event is a tinted block from its start to its end, side by side with those it overlaps, and whole-day events sit in a row above. ' +
    'A month lists each day\'s first events and how many more. Events are wall time, `YYYY-MM-DDTHH:mm` or `YYYY-MM-DD`, as the page shows them. Today and the minute now are the page\'s, in its time zone, renewed as the clock turns, unless the page passes `today`. ' +
    'With `onEventClick` each event is a button; with `onCreate`, empty time is a place to start one.',
  keywords: ['schedule', 'calendar', 'agenda', 'events', 'week view', 'day view', 'month view', 'timetable', 'bookings'],
  propsType: 'ScheduleProps',
  otherPropsTypes: ['ScheduleEntry'],
  recipe: { map: 'scheduleRecipe', parts: 'scheduleParts' },
  anatomy: [
    { part: 'root', required: true, description: 'The schedule, a group named by `label`.' },
    { part: 'header', required: true, description: 'The span shown, as a heading, and the buttons to the span before and after.' },
    { part: 'controls', required: true, description: 'The switch between the views offered, and the button back to today.' },
    { part: 'heads', required: false, description: 'In a day or a week: each day\'s short name and number, today\'s filled. Hidden from assistive tech, since each event names its day.' },
    { part: 'allDay', required: false, description: 'The row of whole-day events above the hours, when there are any.' },
    { part: 'gutter', required: false, description: 'The hours down the start.' },
    { part: 'column', required: false, description: 'A day\'s column of hours; with `onCreate`, a tap on empty time starts an event at that half hour.' },
    { part: 'event', required: true, description: 'An event: its title, and its start once it is tall enough. Named by its title, day, times and detail.' },
    { part: 'now', required: false, description: 'A line across today at the minute now.' },
    { part: 'cell', required: false, description: 'In a month: a day, its number and its first events; with `onCreate`, the number is a button that starts one.' },
    { part: 'more', required: false, description: 'How many more events a month\'s day has than it lists.' },
    { part: 'agendaDay', required: false, description: 'In a list: a day that has events, under its heading; today\'s in the accent.' },
    { part: 'agendaItem', required: false, description: 'In a list: an event as a row, its start over its end (or "All day") at the start, its title and detail after.' },
    { part: 'agendaEmpty', required: false, description: 'In a list: what a week without events says.' },
  ],
  accessibility: {
    pattern: null,
    name: 'label',
    description: [],
    states: [],
    keyboard: [
      { keys: 'Tab', effect: 'To the previous and next buttons, the views, Today, then each event in order of time' },
      { keys: 'Enter or Space on an event', effect: 'Runs onEventClick' },
      { keys: 'Enter or Space on a month\'s day', effect: 'With onCreate: starts an event on that day' },
    ],
    contrast: [
      { what: 'event title', pair: ['text', 'hue-1-soft'], minimum: '4.5:1' },
      { what: 'hour labels', pair: ['text-muted', 'surface'], minimum: '4.5:1' },
      { what: 'today\'s number', pair: ['on-accent-solid', 'accent-solid'], minimum: '4.5:1' },
    ],
    notes: [
      'Each event is read as its title, its day and times in the page\'s language, and its detail.',
      'Starting an event at a time of day is by pointer; by keyboard, a month\'s day starts one on that day.',
    ],
  },
  guidance: {
    do: [
      'Leave `today` and `now` to the clock, in the page\'s time zone; pass `today` only to show a day other than the real one.',
      'Give events of one kind one hue, so the week reads at a glance.',
    ],
    dont: [
      'Use it to choose a date; use a Calendar or a DateInput.',
      'Pass instants: convert them to the page\'s wall time first, with `dateParts`.',
    ],
  },
  examples: [
    { name: 'Week', title: 'A list on a phone, the week on a wider screen: tap an event to open it, or empty time to start one' },
    { name: 'Month', title: 'A month: each day\'s first two events and how many more' },
    { name: 'Agenda', title: 'The week as a list, the view a phone opens on' },
    { name: 'Day', title: 'One day, read only' },
  ],
  gaps: [],
  limits: [
    'An event that crosses midnight is drawn on each day it touches.',
    'Whole-day events take a row each in their days; they are not drawn as one bar across the week.',
    'At a phone\'s width a week\'s columns are narrow, and titles break inside words; a phone opens on the list unless `view` or `defaultView` says otherwise.',
  ],
  related: ['Calendar', 'DateInput', 'Timestamp'],
  gallery: {
    specimen: 'Specimen',
    tagline: 'Events in time',
    order: 19,
    page: {
      lead: 'Use a schedule to show events across a day, a week or a month.',
      hero: 'Week',
      variants: [
        { name: 'Month', title: 'A month: each day\'s first two events and how many more' },
        { name: 'Agenda', title: 'A list: the week\'s events under their days, the view a phone opens on' },
        { name: 'Day', title: 'One day, read only' },
      ],
    },
  },
};

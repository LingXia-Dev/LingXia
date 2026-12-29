// The View's own pickers for `type="date"`/`"time"` editors and `<select>`: drawn like the other
// overlays, themed by roles, the same on every platform. Native opens one when the control is tapped or
// activated, forwards the picker keys while it is open, and applies the result through the control's
// own path (the editor's pick, the select's choice).
import { h } from './nodes.js';
import { scales } from '../generated/contract.js';
import { dateParts } from '@lingxia/logic/time';
import { render, page } from './state.js';
import { haptics } from './haptic.js';
import { envOf } from './hooks.js';
import { listTag } from './elements.js';
import { monthGrid, weekday, weekdayOrder, moveDate, within, clampDate, compare, addMonths, parseDate, parseTime, iso, timeIso,
  hourValues, minuteValues, secondValues, wordsFor, clockText, normalizeLocale } from './calendar.js';
import { mark, unmark, PICKER } from './host-words.js';

// Type sizes as theme steps (`[slot, 1, 0]`), so the picker follows the page's type ramp.
const type = Object.fromEntries(['xs', 'sm', 'base', 'lg'].map(step => [step, [scales.findIndex(scale => scale.name === `text.${step}`), 1, 0]]));

let picker = null, results = [], nextKey = 1;

let fixedToday = null;
// The page's clock, not the engine's: `Date`'s local fields follow the system zone on some engines.
const wallNow = () => {
  const view = render.active ? render.view : page.committed?.view;
  try { return dateParts(Date.now(), { timeZone: envOf(view)?.timeZone || 'UTC' }); }
  catch { return dateParts(Date.now(), { timeZone: 'UTC' }); }
};
const today = () => {
  if (fixedToday) return fixedToday;
  const { year, month, day } = wallNow();
  return { year, month, day };
};

const nearest = (values, target) => values.reduce((best, value) =>
  Math.abs(value - target) < Math.abs(best - target) ? value : best, values[0]);

const snappedNow = () => {
  const now = wallNow();
  const hour = now.hour;
  const minute = nearest(picker.minutes, now.minute);
  return picker.seconds ? { hour, minute, second: nearest(picker.seconds, now.second) } : { hour, minute };
};

/**
 * A date or time editor asked for its picker: `{identity, kind, value, min, max, step}` from native,
 * `identity` being the editor's native key, returned with the result. False for any other kind.
 */
export function openPicker({ identity, kind, value, min, max, step, today: day, options, selected, label, anchorWidth, disabledDays } = {}) {
  if (typeof identity !== 'string' || !['date', 'time', 'select'].includes(kind)) return false;
  fixedToday = parseDate(day);
  const key = nextKey++;
  if (kind === 'select') {
    const list = Array.isArray(options) ? options.slice(0, 1024).map(option => ({
      value: String(option.value), label: String(option.label), enabled: option.enabled !== false,
      group: typeof option.group === 'string' ? option.group : undefined })) : [];
    if (!list.length) return false;
    const chosen = Number.isInteger(selected) && list[selected] ? selected : -1;
    // As wide as its field up to 360 pt, never narrower than its options.
    const width = Number.isFinite(anchorWidth) ? Math.min(Math.max(anchorWidth, 0), 360) : 0;
    picker = { kind, key, identity, options: list, selected: chosen, pick: chosen, focus: chosen >= 0 ? chosen : list.findIndex(o => o.enabled),
      label: typeof label === 'string' ? label : '', typed: '', typedAt: 0, width };
    return true;
  }
  if (kind === 'date') {
    const low = parseDate(min), high = parseDate(max);
    // `pick` is the day a tap chose, apart from `focus`: an empty field opens on today with nothing chosen.
    picker = { kind, key, identity, min: low, max: high, value: parseDate(value), pick: parseDate(value), keyed: false, typed: '', typedAt: 0,
      focus: clampDate(parseDate(value) ?? today(), low, high),
      weekdays: new Set(Array.isArray(disabledDays?.weekdays) ? disabledDays.weekdays : []),
      dates: new Set(Array.isArray(disabledDays?.dates) ? disabledDays.dates : []) };
  } else {
    const seconds = secondValues(Number(step));
    const { hour, minute, second } = parseTime(value) ?? { hour: 9, minute: 0 };
    picker = { kind, key, identity, step: Number(step), minutes: minuteValues(Number(step)), seconds,
      value: seconds ? { hour, minute, second: second ?? 0 } : { hour, minute }, min: parseTime(min), max: parseTime(max) };
    if (!timeAllowed(picker.value)) picker.value = firstAllowed(picker.value) ?? picker.value;
  }
  return true;
}

const daySeconds = ({ hour, minute, second = 0 }) => hour * 3600 + minute * 60 + second;

// A day the date picker offers: within min and max, and not ruled out by `disabledDays`.
const dayAllowed = date => within(date, picker.min, picker.max) && !picker.dates.has(iso(date))
  && !picker.weekdays.has(weekday(date.year, date.month, date.day) || 7);

// Typed digits fill a date in the language's order of day, month and year, as a desktop date field does.
function typedDate(digits, language) {
  let order;
  try {
    // Years are typed in the Gregorian calendar, whatever the field shows.
    order = new Intl.DateTimeFormat(normalizeLocale(language), { year: 'numeric', month: '2-digit', day: '2-digit', timeZone: 'UTC', calendar: 'gregory' })
      .formatToParts(new Date(Date.UTC(2000, 0, 1))).map(part => part.type).filter(type => type === 'year' || type === 'month' || type === 'day');
  } catch { order = ['year', 'month', 'day']; }
  if (order.length !== 3) order = ['year', 'month', 'day'];
  const parts = {};
  let at = 0;
  for (const type of order) {
    const width = type === 'year' ? 4 : 2;
    parts[type] = Number(digits.slice(at, at + width));
    at += width;
  }
  const date = { year: parts.year, month: parts.month, day: parts.day };
  return parseDate(iso(date)) && date.year > 0 ? date : null;
}

// `min` after `max` is a range across midnight, as an HTML time field reads it.
function timeAllowed(time) {
  const { min, max } = picker;
  if (!min && !max) return true;
  const at = daySeconds(time), low = min ? daySeconds(min) : 0, high = max ? daySeconds(max) : 86399;
  return low <= high ? at >= low && at <= high : at >= low || at <= high;
}

// The times the columns offer within one hour, in order; `second` only with a seconds column.
const hourTimes = hour => picker.minutes.flatMap(minute =>
  picker.seconds ? picker.seconds.map(second => ({ hour, minute, second })) : [{ hour, minute }]);

/** The first offered time in range from `from` onward, wrapping past midnight; null when none is. */
function firstAllowed(from) {
  for (let offset = 0; offset < 25; offset++) {
    const hour = (from.hour + offset) % 24;
    const found = hourTimes(hour).find(time => (offset > 0 || daySeconds(time) >= daySeconds(from)) && timeAllowed(time));
    if (found) return found;
  }
  return null;
}

const hourAllowed = hour => hourTimes(hour).some(timeAllowed);

export const hasPicker = () => picker !== null;
export const pickerIdentity = () => picker?.identity ?? null;

function settle(value) {
  if (!picker) return;
  results.push({ identity: picker.identity, value });
  mark(PICKER);
  picker = null;
}

/** The editor lost focus some other way (blur, unmount): the picker goes without a choice. */
export function closePicker() { picker = null; }

/** Results the picker produced: `[{identity, value}]`, `value` null for a cancel. */
export function takePickerResults() { const out = results; results = []; unmark(PICKER); return JSON.stringify(out); }

function settleSelect(index) {
  const option = picker.options[index];
  if (!option?.enabled) return;
  results.push({ identity: picker.identity, value: option.value, index });
  mark(PICKER);
  picker = null;
}

function selectKey(key) {
  const { options } = picker;
  const step = { ArrowDown: 1, ArrowUp: -1, PageDown: 8, PageUp: -8 }[key];
  if (step !== undefined) {
    let next = picker.focus;
    for (let moved = 0; moved < Math.abs(step); moved++) {
      let probe = next;
      do probe += Math.sign(step); while (probe >= 0 && probe < options.length && !options[probe].enabled);
      if (probe < 0 || probe >= options.length) break;
      next = probe;
    }
    picker.focus = next;
    return true;
  }
  if (key === 'Enter') { settleSelect(picker.focus); return true; }
  if (key.length === 1) {
    // Type-ahead: letters typed within a second match the start of an option's label.
    const now = Date.now();
    picker.typed = (now - picker.typedAt < 1000 ? picker.typed : '') + key.toLowerCase();
    picker.typedAt = now;
    const found = options.findIndex(o => o.enabled && o.label.toLowerCase().startsWith(picker.typed));
    if (found >= 0) picker.focus = found;
    return true;
  }
  return false;
}

/** A key while the picker is open; true when the picker used it. */
export function pickerKey(key, rtl = false) {
  if (!picker) return false;
  if (key === 'Escape') { settle(null); return true; }
  if (picker.kind === 'select') return selectKey(key);
  if (picker.kind === 'date') {
    if (key === 'Enter') { if (dayAllowed(picker.focus)) settle(iso(picker.focus)); return true; }
    if (/^[0-9]$/.test(key)) {
      // Eight digits make a date; one in range takes the keyboard focus, and Enter chooses it. A pause
      // of a second, or any other key, starts the entry again.
      const now = Date.now();
      picker.typed = (now - picker.typedAt < 1000 ? picker.typed : '') + key;
      picker.typedAt = now;
      if (picker.typed.length < 8) return true;
      const date = typedDate(picker.typed, envOf(render.active ? render.view : page.committed?.view)?.language);
      picker.typed = '';
      if (date && within(date, picker.min, picker.max)) { picker.focus = date; picker.keyed = true; }
      return true;
    }
    picker.typed = '';
    const moved = moveDate(picker.focus, key, rtl);
    if (!moved) return false;
    picker.focus = clampDate(moved, picker.min, picker.max);
    picker.keyed = true;
    return true;
  }
  if (key === 'Enter') { if (timeAllowed(picker.value)) settle(timeIso(picker.value)); return true; }
  if (/^[0-9]$/.test(key)) {
    // Typed digits fill HH, MM (and SS), as a desktop time field does; an out-of-range time waits.
    const width = picker.seconds ? 6 : 4;
    picker.typed = ((picker.typed ?? '') + key).slice(-width);
    const digits = picker.typed.padStart(width, '0');
    const hour = Number(digits.slice(0, 2)), minute = Number(digits.slice(2, 4)), second = Number(digits.slice(4) || 0);
    if (hour < 24 && minute < 60 && second < 60) picker.value = picker.seconds ? { hour, minute, second } : { hour, minute };
    return true;
  }
  const delta = { ArrowUp: -1, ArrowDown: 1 }[key];
  if (delta === undefined) return false;
  // The minute moves by the step, across hours; it stops at the edge of the range.
  const { minutes } = picker;
  let { hour, minute } = picker.value;
  const index = Math.max(0, minutes.indexOf(minute)) + delta;
  if (index < 0) { hour = (hour + 23) % 24; minute = minutes.at(-1); }
  else if (index >= minutes.length) { hour = (hour + 1) % 24; minute = minutes[0]; }
  else minute = minutes[index];
  picker.value = minuteTime(hour, minute) ?? picker.value;
  return true;
}

// The time at this hour and minute, keeping the second when it is in range: null when none is.
function minuteTime(hour, minute) {
  if (!picker.seconds) return timeAllowed({ hour, minute }) ? { hour, minute } : null;
  const kept = { hour, minute, second: picker.value.second };
  if (timeAllowed(kept)) return kept;
  const second = picker.seconds.find(value => timeAllowed({ hour, minute, second: value }));
  return second === undefined ? null : { hour, minute, second };
}

// On touch the sheet's toolbar carries the month title; the body keeps the month arrows.
function dateBody(words, env, titled) {
  const { focus, value, min, max } = picker;
  const first = env?.firstWeekday ?? 7, now = today();
  const shift = months => { picker.focus = clampDate(addMonths(picker.focus, months), min, max); };
  const iconButton = (testId, label, d, months) => h('button', { 'data-testid': testId, 'aria-label': label, onClick: () => shift(months),
    style: { width: 36, height: 36, borderRadius: 18, alignItems: 'center', justifyContent: 'center', color: 'text' } },
    h('vector', { 'aria-hidden': true, paths: [{ d, fill: 'none', stroke: 'currentColor', strokeWidth: 2, strokeLinecap: 'round', strokeLinejoin: 'round' }],
      style: { width: 20, height: 20 } }));
  const title = words.title(words.months[focus.month - 1], focus.year);
  const cells = monthGrid(focus, first);
  const rows = Array.from({ length: 6 }, (_, week) => cells.slice(week * 7, week * 7 + 7));
  const cell = ({ date, inMonth }) => {
    const id = iso(date), enabled = dayAllowed(date);
    // On touch a tap picks and Done commits, so the picked day shows as chosen; today is only a ring.
    const selected = titled ? value && compare(date, value) === 0 : picker.pick !== null && compare(date, picker.pick) === 0;
    const focused = (titled || picker.keyed) && compare(date, focus) === 0, isToday = compare(date, now) === 0;
    const name = words.full(date.day, words.months[date.month - 1], date.year, words.longDays[weekday(date.year, date.month, date.day)]);
    return h('button', { key: id, 'data-testid': `lx-picker-day-${id}`, role: 'gridcell', 'aria-label': name, 'aria-selected': Boolean(selected),
      disabled: !enabled, onClick: () => { if (!enabled) return; if (titled) settle(id); else picker.pick = picker.focus = date; },
      style: { width: 36, height: 36, borderRadius: 18, alignItems: 'center', justifyContent: 'center',
        backgroundColor: selected ? 'accent-solid' : focused ? band : 'transparent',
        borderWidth: isToday && !selected ? 1 : 0, borderColor: 'accent',
        color: selected ? 'on-accent-solid' : !inMonth || !enabled ? 'text-faint' : 'text', fontSize: type.base, fontWeight: selected || isToday ? 600 : 400 } },
      String(date.day));
  };
  // Content-sized and centered, so a full-width sheet keeps the month compact.
  return h('view', { style: { gap: 8, alignSelf: 'center' } },
    h('view', { style: { flexDirection: 'row', alignItems: 'center', gap: 4, justifyContent: titled ? 'start' : 'space-between' } },
      titled && h('text', { 'data-testid': 'lx-picker-title', 'aria-live': 'polite', style: { flexGrow: 1, fontSize: type.lg, fontWeight: 600, color: 'text', paddingLeft: 8 } }, title),
      iconButton('lx-picker-previous', words.previous, 'M12.5 4l-6 6 6 6', -1),
      iconButton('lx-picker-next', words.next, 'M7.5 4l6 6-6 6', 1)),
    h('view', { role: 'grid', 'aria-label': title, style: { gap: 2 } },
      h('view', { 'aria-hidden': true, style: { flexDirection: 'row', gap: 2 } }, ...weekdayOrder(first).map(day => h('text', { key: `w${day}`,
        style: { width: 36, textAlign: 'center', fontSize: type.xs, color: 'text-muted' } }, words.days[day]))),
      ...rows.map((week, index) => h('view', { key: `r${index}`, style: { flexDirection: 'row', gap: 2 } }, ...week.map(cell)))));
}

const ROW = 40, VISIBLE = 5;

// A column of choices whose selected row starts in the middle band; scrolling snaps row by row. A
// cyclic column (hours, minutes) repeats its values around the middle copy, so it never shows blanks.
function timeColumn(testId, label, values, selected, format, choose, cyclic = false, enabled = () => true) {
  const copies = cyclic ? 3 : 1, middle = cyclic ? 1 : 0;
  const index = middle * values.length + Math.max(0, values.indexOf(selected));
  const pad = cyclic ? 0 : ROW * Math.floor(VISIBLE / 2);
  const offset = cyclic ? Math.floor(VISIBLE / 2) : 0;
  return h('view', { 'data-testid': testId, role: 'listbox', 'aria-label': label, style: { width: 64 } },
    h(listTag, { count: values.length * copies, itemKeys: Array.from({ length: values.length * copies }, (_, i) => `${Math.floor(i / values.length)}:${values[i % values.length]}`),
      height: () => ROW, anchor: { index: Math.max(0, index - offset), align: 'start', seq: index },
      style: { height: ROW * VISIBLE, paddingTop: pad, paddingBottom: pad, scrollSnapType: 'y' },
      row: i => {
        const value = values[i % values.length], copy = Math.floor(i / values.length), on = value === selected, live = enabled(value);
        // Automation names the middle copy's rows; the others are its repeats.
        const id = copy === middle ? `${testId}-${value}` : `${testId}-${value}-${copy}`;
        return h('button', { key: `${copy}:${value}`, 'data-testid': id, role: 'option', 'aria-selected': on && copy === middle,
          'aria-hidden': copy !== middle, disabled: !live, onClick: () => { haptics(); choose(value); },
          style: { height: ROW, alignItems: 'center', justifyContent: 'center', borderRadius: 8, scrollSnapAlign: 'center',
            backgroundColor: on ? 'accent/12' : 'transparent', color: on ? 'accent' : live ? 'text' : 'text-faint',
            fontSize: type.lg, fontWeight: on ? 600 : 400, fontVariantNumeric: 'tabular-nums' } }, format(value));
      } }));
}

function timeBody(words, env) {
  const cycle = env?.hourCycle === 'h12' ? 'h12' : 'h23';
  const { hour, minute, second } = picker.value;
  const two = value => String(value).padStart(2, '0');
  // A choice that leaves the range moves the smaller columns to the first time in range under it.
  const set = next => {
    const wanted = { ...picker.value, ...next };
    picker.value = timeAllowed(wanted) ? wanted
      : 'second' in next ? picker.value
        : 'minute' in next ? minuteTime(wanted.hour, wanted.minute) ?? picker.value
          : hourTimes(wanted.hour).find(timeAllowed) ?? picker.value;
    picker.typed = '';
  };
  const hour12 = value => (value % 12) + (hour >= 12 ? 12 : 0);
  const columns = [
    timeColumn('lx-picker-hour', words.hour, hourValues(cycle), cycle === 'h12' ? (hour % 12 || 12) : hour, cycle === 'h12' ? String : two,
      value => set({ hour: cycle === 'h12' ? hour12(value) : value }), true, value => hourAllowed(cycle === 'h12' ? hour12(value) : value)),
    timeColumn('lx-picker-minute', words.minute, picker.minutes, minute, two, value => set({ minute: value }), true,
      value => minuteTime(hour, value) !== null),
  ];
  if (picker.seconds) columns.push(timeColumn('lx-picker-second', words.second, picker.seconds, second, two, value => set({ second: value }), true,
    value => timeAllowed({ hour, minute, second: value })));
  // The day period keeps the hour on the clock face; a half with nothing in range is inert.
  const halfHours = period => Array.from({ length: 12 }, (_, index) => index + (period === 'pm' ? 12 : 0));
  // The period column stands where the language writes the period: after the time, or before it ("上午9:30").
  if (cycle === 'h12') columns[words.periodFirst ? 'unshift' : 'push'](timeColumn('lx-picker-period', words.period, ['am', 'pm'], hour >= 12 ? 'pm' : 'am', period => words[period],
    period => {
      const moved = (hour % 12) + (period === 'pm' ? 12 : 0);
      set({ hour: hourAllowed(moved) ? moved : halfHours(period).find(hourAllowed) ?? moved });
    }, false, period => halfHours(period).some(hourAllowed)));
  return h('view', { style: { flexDirection: 'row', gap: 8, justifyContent: 'center' } }, ...columns);
}

// The panel is glass, where a solid band is heavy and muted ink too faint for an action.
const band = 'text/8', actionInk = 'text';

function selectBody(touch, words) {
  const { options, focus } = picker;
  // On touch a tap picks and Done commits; with a mouse a click chooses at once. The check marks the
  // choice, never the keyboard focus: with no value nothing is ticked.
  const selected = touch ? picker.pick : picker.selected;
  const check = 'M4 10.5l4 4 8-9';
  // The band follows the keyboard; the trailing check marks the choice.
  const row = (option, index) => h('button', { key: `o${index}`, 'data-testid': `lx-picker-option-${index}`, role: 'option',
      'aria-selected': index === selected, disabled: !option.enabled, onClick: () => { if (touch) picker.pick = picker.focus = index; else settleSelect(index); },
      style: { flexDirection: 'row', alignItems: 'center', gap: 8, minHeight: 36, paddingLeft: 12, paddingRight: 10, borderRadius: 8,
        backgroundColor: index === focus ? band : 'transparent', color: option.enabled ? 'text' : 'text-faint', fontSize: type.base } },
      h('text', { style: { flexGrow: 1, textAlign: 'start' } }, option.label),
      index === selected
        ? h('vector', { 'aria-hidden': true, paths: [{ d: check, fill: 'none', stroke: 'currentColor', strokeWidth: 2,
          strokeLinecap: 'round', strokeLinejoin: 'round' }], style: { width: 18, height: 18, color: 'accent' } })
        : h('view', { style: { width: 18, height: 18 } }));
  // Each run of one group sits under its heading, which names the group and is not a choice.
  const runs = [];
  options.forEach((option, index) => {
    const last = runs.at(-1);
    if (last && last.group === option.group) last.rows.push(row(option, index));
    else runs.push({ group: option.group, rows: [row(option, index)] });
  });
  return h('view', { role: 'listbox', 'aria-label': picker.label || words.options, style: { gap: 2, minWidth: Math.max(160, picker.width - 24) } },
    // Ungrouped options after a group stand apart from it, under a rule.
    ...runs.flatMap(({ group, rows }, at) => group === undefined ? (at ? [h('view', { key: `r${at}`, 'aria-hidden': true,
      style: { height: 1, marginTop: 4, marginBottom: 4, marginLeft: 12, marginRight: 10, backgroundColor: 'line' } }), ...rows] : rows) : [
      h('view', { key: `g${at}`, role: 'group', 'aria-label': group, style: { gap: 2 } },
        h('text', { 'aria-hidden': true, style: { paddingLeft: 12, paddingRight: 10, paddingTop: at ? 8 : 4, paddingBottom: 2,
          color: 'text-muted', fontSize: type.sm, fontWeight: 600 } }, group),
        ...rows)]));
}

/** The popover's anchor: the editor it opened from, or null for a sheet. */
export const pickerAnchor = env => picker && (env?.pointer ?? 'coarse') !== 'coarse' ? picker.identity : null;

const sheetStyle = ({ borderRadius, ...rest }) => rest;

// The touch sheet floats clear of the screen's edges, as every glass sheet does. The gap is from the
// edge itself, so what the layer keeps for the home indicator moves inside.
const edgeGap = 8, sheetRadius = [scales.findIndex(scale => scale.name === 'radius.3xl'), 1.4, 0];
function touchSheet(env) {
  const { left = 0, right = 0, bottom = 0 } = env?.safeArea ?? {};
  const clear = Math.max(0, bottom - (env?.keyboard?.height ?? 0));
  return { marginTop: 'auto', marginBottom: edgeGap - clear, borderRadius: sheetRadius, maxWidth: 640,
    width: env?.viewport ? env.viewport.width - left - right - 2 * edgeGap : '100%',
    paddingLeft: 20, paddingRight: 20, paddingBottom: 12 + Math.max(0, clear - edgeGap) };
}
const clock = (time, words, env) => clockText(time, words, env?.hourCycle);

/** The open picker above the page, or null. */
export function pickerNode(env) {
  if (!picker) return null;
  const words = wordsFor(env?.language);
  const touch = (env?.pointer ?? 'coarse') === 'coarse';
  const body = picker.kind === 'date' ? dateBody(words, env, !touch) : picker.kind === 'time' ? timeBody(words, env) : selectBody(touch, words);
  // Done waits for a day on an empty date field, and for a time in range.
  const unpicked = picker.kind === 'date' ? picker.pick === null || !dayAllowed(picker.pick) : picker.kind === 'time' && !timeAllowed(picker.value);
  const commit = () => unpicked ? undefined : picker.kind === 'date' ? settle(iso(picker.pick))
    : picker.kind === 'time' ? settle(timeIso(picker.value)) : picker.pick >= 0 ? settleSelect(picker.pick) : settle(null);
  const cancel = style => h('button', { 'data-testid': 'lx-picker-cancel', onClick: () => settle(null), style }, words.cancel);
  const done = style => h('button', { 'data-testid': 'lx-picker-done', onClick: commit, disabled: unpicked,
    style: unpicked ? { ...style, color: 'text-faint' } : style }, words.done);
  const monthTitle = picker.kind === 'date' && words.title(words.months[picker.focus.month - 1], picker.focus.year);
  // Touch: a toolbar on top, as iOS's and WeChat's picker sheets have, clear of the home indicator.
  const text = { paddingTop: 8, paddingBottom: 8, paddingLeft: 4, paddingRight: 4, fontSize: type.lg, backgroundColor: 'transparent' };
  const toolbar = touch && h('view', { style: { flexDirection: 'row', alignItems: 'center', gap: 8 } },
    cancel({ ...text, color: actionInk }),
    h('text', { 'data-testid': 'lx-picker-title', 'aria-live': 'polite',
      style: { flexGrow: 1, flexBasis: 0, minWidth: 0, textAlign: 'center', fontSize: type.lg, fontWeight: 600, color: 'text', lineClamp: 1 } },
      monthTitle || (picker.kind === 'time' ? clock(picker.value, words, env) : picker.label || '')),
    done({ ...text, color: 'accent', fontWeight: 600 }));
  // A mouse: the time popover confirms with a button pair below its columns.
  const button = { paddingTop: 8, paddingBottom: 8, paddingLeft: 14, paddingRight: 14, borderRadius: 8, fontSize: type.base };
  const clearButton = style => h('button', { 'data-testid': 'lx-picker-clear', onClick: () => settle(''), style }, words.clear);
  const currentDay = picker.kind === 'date' ? today() : null;
  const todayAllowed = currentDay !== null && dayAllowed(currentDay);
  const todayButton = style => h('button', { 'data-testid': 'lx-picker-today', disabled: !todayAllowed,
    onClick: () => { if (!todayAllowed) return; if (touch) picker.pick = picker.focus = currentDay; else settle(iso(currentDay)); },
    style: todayAllowed ? style : { ...style, color: 'text-faint' } }, words.today);
  const currentTime = picker.kind === 'time' ? snappedNow() : null;
  const nowAllowed = currentTime !== null && timeAllowed(currentTime);
  const nowButton = style => h('button', { 'data-testid': 'lx-picker-now', disabled: !nowAllowed,
    onClick: () => { if (!nowAllowed) return; picker.value = currentTime; picker.typed = ''; },
    style: nowAllowed ? style : { ...style, color: 'text-faint' } }, words.now);
  const touchFooter = touch && picker.kind !== 'select' && h('view', { style: { flexDirection: 'row', alignItems: 'center', justifyContent: 'space-between', gap: 8 } },
    clearButton({ ...text, color: actionInk }),
    picker.kind === 'date' ? todayButton({ ...text, color: 'accent', fontWeight: 600 }) : nowButton({ ...text, color: 'accent', fontWeight: 600 }));
  const footer = !touch && (picker.kind === 'time'
    ? h('view', { style: { flexDirection: 'row', alignItems: 'center', gap: 8 } },
      clearButton({ ...button, paddingLeft: 8, paddingRight: 8, color: actionInk }),
      nowButton({ ...button, paddingLeft: 8, paddingRight: 8, color: 'accent', fontWeight: 600, marginRight: 'auto' }),
      cancel({ ...button, color: 'text' }), done({ ...button, backgroundColor: 'accent-solid', color: 'on-accent-solid', fontWeight: 600 }))
    : picker.kind === 'date' && h('view', { style: { flexDirection: 'row', alignItems: 'center', justifyContent: 'space-between', gap: 8 } },
      clearButton({ ...button, paddingLeft: 8, paddingRight: 8, color: actionInk }),
      todayButton({ ...button, paddingLeft: 8, paddingRight: 8, color: 'accent', fontWeight: 600 })));
  const name = picker.kind === 'date' ? monthTitle : picker.kind === 'time' ? words.hour : picker.label || words.options;
  const panel = { 'data-testid': 'lx-picker', key: `picker-${picker.key}`, 'aria-label': name,
    style: { padding: 12, gap: 12, borderRadius: 14, glass: 'regular', backgroundColor: '#00000000', borderWidth: 0 } };
  // Touch: a bottom sheet. A mouse: a popover that native moves against its editor.
  return touch
    ? h('dialog', { ...panel, open: true, closedBy: 'any', onOpenChange: () => settle(null),
      style: { ...sheetStyle(panel.style), ...touchSheet(env) } }, toolbar, body, touchFooter)
    : h('popover', { ...panel, id: 'lx-picker', mode: 'auto', open: true, onOpenChange: open => { if (!open) settle(null); },
      style: { ...panel.style, position: 'absolute', top: 0, left: 0 } }, body, footer);
}

export function resetPicker() { picker = null; results = []; }

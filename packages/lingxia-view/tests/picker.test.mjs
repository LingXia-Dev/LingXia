import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, commit, dispatch, useLocal, useEditor, reset } from '../src/internal.js';
import { openPicker, pickerKey, takePickerResults, hasPicker } from '../src/runtime/picker.js';
import { decode } from './support/wire.mjs';
import { publishHost } from '../src/host.js';

const open = request => openPicker({ identity: '/i:0:0/i:0:0', ...request });
const render = (view, env) => { const out = decode(prepare(view, { env })); commit(); return out; };
// Every row of the picker's columns, not only the first window.
const renderAll = (view, env) => {
  const lists = decode(prepare(view, { env })).filter(n => n.props?.listId !== undefined);
  const windows = Object.fromEntries(lists.map(n => [n.props.listId, { start: 0, end: n.props.listCount, leading: 0, trailing: 0 }]));
  const out = decode(prepare(view, { env }, windows)); commit(); return out;
};

test('a date picker opens on its editor, moves by keys and commits an ISO date', () => {
  reset();
  const view = () => h('view', {});
  const env = { pointer: 'fine', firstWeekday: 1, language: 'en-GB' };
  assert.equal(open({ kind: 'text' }), false);
  assert.equal(open({ kind: 'date', value: '2026-10-29', min: '2026-10-05', max: '2026-11-20' }), true);
  let nodes = render(view, env);
  assert.equal(nodes.find(n => n.testId === 'lx-picker-title').text, 'October 2026');
  const cells = nodes.filter(n => n.testId.startsWith('lx-picker-day-'));
  assert.equal(cells.length, 42);
  assert.equal(cells[0].testId, 'lx-picker-day-2026-09-28', 'weeks start on Monday');
  assert.equal(nodes.find(n => n.testId === 'lx-picker-day-2026-10-04').props.enabled, 0, 'before min is inert');
  for (const key of ['PageDown', 'ArrowDown']) assert.equal(pickerKey(key), true);
  nodes = render(view, env);
  assert.equal(nodes.find(n => n.testId === 'lx-picker-title').text, 'November 2026');
  assert.equal(pickerKey('ArrowDown'), true, 'clamped to max');
  assert.equal(pickerKey('Enter'), true);
  assert.deepEqual(JSON.parse(takePickerResults()), [{ identity: '/i:0:0/i:0:0', value: '2026-11-20' }]);
  assert.equal(hasPicker(), false);
});

test('a date picker grays disabled days, refuses them, and takes a typed date in the language order', () => {
  reset();
  const view = () => h('view', {});
  open({ kind: 'date', value: '2026-12-21', disabledDays: { weekdays: [6, 7], dates: ['2026-12-24'] } });
  let nodes = render(view, { pointer: 'fine', language: 'en-US' });
  const day = id => nodes.find(n => n.testId === `lx-picker-day-${id}`).props.enabled;
  assert.equal(day('2026-12-23'), undefined, 'a weekday is offered');
  assert.equal(day('2026-12-24'), 0, 'a listed date');
  assert.equal(day('2026-12-26'), 0, 'a Saturday');
  for (const key of ['ArrowRight', 'ArrowRight', 'ArrowRight', 'Enter']) pickerKey(key);
  assert.equal(hasPicker(), true, 'Enter on a disabled day chooses nothing');
  // en-US types month, day, year.
  for (const key of '12232026') pickerKey(key);
  pickerKey('Enter');
  assert.deepEqual(JSON.parse(takePickerResults()), [{ identity: '/i:0:0/i:0:0', value: '2026-12-23' }]);
  open({ kind: 'date', value: '2026-12-21' });
  render(view, { pointer: 'fine', language: 'de-DE' });
  for (const key of '05012027') pickerKey(key);
  pickerKey('Enter');
  assert.equal(JSON.parse(takePickerResults())[0].value, '2027-01-05', 'de-DE types day, month, year');
  open({ kind: 'date', value: '2026-12-21', min: '2026-12-01' });
  render(view, { pointer: 'fine', language: 'ja-JP' });
  for (const key of '20261130') pickerKey(key);
  for (const key of '1') pickerKey(key);
  pickerKey('ArrowLeft');
  for (const key of '20261215') pickerKey(key);
  pickerKey('Enter');
  assert.equal(JSON.parse(takePickerResults())[0].value, '2026-12-15', 'ja types year first; a date before min and a stray digit are dropped');
  open({ kind: 'date', value: '2026-12-26', disabledDays: { weekdays: [6] } });
  nodes = render(view, { pointer: 'coarse', language: 'en-US' });
  assert.equal(nodes.find(n => n.testId === 'lx-picker-done').props.enabled, 0, 'Done does not re-commit a ruled-out value');
});

test('on touch a tap picks a day and Done commits it; Cancel and Escape keep the old value', () => {
  reset();
  const view = () => h('view', {});
  const env = { pointer: 'coarse', language: 'zh-Hans-CN' };
  open({ kind: 'date', value: '2026-10-29' });
  let nodes = render(view, env);
  dispatch(nodes.find(n => n.testId === 'lx-picker-day-2026-10-21').props.onClick);
  assert.equal(takePickerResults(), '[]', 'a tap alone commits nothing');
  nodes = render(view, env);
  assert.equal(nodes.find(n => n.testId === 'lx-picker-day-2026-10-21').props.ariaSelected, 1, 'the picked day shows as chosen');
  dispatch(nodes.find(n => n.testId === 'lx-picker-cancel').props.onClick);
  assert.deepEqual(JSON.parse(takePickerResults())[0].value, null);
  open({ kind: 'date', value: '2026-10-29' });
  nodes = render(view, env);
  dispatch(nodes.find(n => n.testId === 'lx-picker-day-2026-10-21').props.onClick);
  nodes = render(view, env);
  dispatch(nodes.find(n => n.testId === 'lx-picker-done').props.onClick);
  assert.equal(JSON.parse(takePickerResults())[0].value, '2026-10-21');
  open({ kind: 'date', value: '' }); pickerKey('Escape');
  assert.deepEqual(JSON.parse(takePickerResults())[0].value, null);
});

test("the sheet speaks the page's language", () => {
  reset();
  open({ kind: 'date', value: '2026-10-29' });
  const nodes = render(() => h('view', {}), { pointer: 'coarse', language: 'en' });
  assert.equal(nodes.find(n => n.testId === 'lx-picker-title').text, 'October 2026');
  pickerKey('Escape'); takePickerResults();
});

test('a time picker honors the step and the hour cycle, and takes typed digits', () => {
  reset();
  const view = () => h('view', {});
  const env = { pointer: 'fine', hourCycle: 'h12', language: 'en-US' };
  open({ kind: 'time', value: '13:15', step: 900 });
  const nodes = render(view, env);
  const column = testId => nodes.find(n => n.testId === testId).children[0].props;
  const minutes = column('lx-picker-minute').listItemKeys;
  assert.deepEqual(minutes.slice(4, 8), ['1:0', '1:15', '1:30', '1:45'], 'a 15-minute step offers four minutes, repeated around the middle');
  assert.equal(minutes.length, 12);
  assert.deepEqual(column('lx-picker-period').listItemKeys, ['0:am', '0:pm'], 'AM/PM does not repeat');
  pickerKey('ArrowDown'); pickerKey('Enter');
  assert.equal(JSON.parse(takePickerResults())[0].value, '13:30');
  open({ kind: 'time', value: '13:15', step: 900 });
  for (const key of ['0', '7', '4', '5']) pickerKey(key);
  pickerKey('Enter');
  assert.equal(JSON.parse(takePickerResults())[0].value, '07:45');
});

test('a time picker keeps to min and max: out-of-range rows are inert, a choice moves into range, Done waits', () => {
  reset();
  const view = () => h('view', {});
  const env = { pointer: 'fine', hourCycle: 'h23', language: 'en' };
  open({ kind: 'time', value: '08:00', min: '09:30', max: '17:15', step: 900 });
  let nodes = renderAll(view, env);
  const row = id => nodes.find(n => n.testId === id);
  assert.equal(row('lx-picker-hour-9').props.ariaSelected, 1, 'a value before min opens on the first time in range');
  assert.equal(row('lx-picker-minute-30').props.ariaSelected, 1);
  assert.equal(row('lx-picker-hour-8').props.enabled === 0, true, 'an hour with no time in range is inert');
  assert.equal(row('lx-picker-hour-18').props.enabled === 0, true);
  assert.equal(row('lx-picker-minute-15').props.enabled === 0, true, 'in 9 o\'clock, minutes before :30 are inert');
  dispatch(row('lx-picker-hour-17').props.onClick);
  nodes = renderAll(view, env);
  assert.equal(row('lx-picker-minute-0').props.ariaSelected, 1, '17:30 is past max, so the minute moves to 17:00');
  assert.equal(row('lx-picker-minute-30').props.enabled === 0, true);
  pickerKey('ArrowDown'); pickerKey('ArrowDown');
  pickerKey('Enter');
  assert.equal(JSON.parse(takePickerResults())[0].value, '17:15', 'arrows stop at the last time in range');

  open({ kind: 'time', value: '12:00', min: '09:00', max: '10:00' });
  for (const key of ['1', '1', '0', '0']) pickerKey(key);
  nodes = renderAll(view, env);
  assert.equal(row('lx-picker-done').props.enabled === 0, true, 'a typed time past max cannot be committed');
  pickerKey('Enter');
  assert.equal(hasPicker(), true, 'Enter waits too');
  pickerKey('Escape'); takePickerResults();
});

test('a time range across midnight and a 12-hour period column', () => {
  reset();
  const view = () => h('view', {});
  open({ kind: 'time', value: '23:00', min: '22:00', max: '02:00', step: 3600 });
  let nodes = renderAll(view, { pointer: 'fine', hourCycle: 'h12', language: 'en-US' });
  const row = id => nodes.find(n => n.testId === id);
  assert.equal(row('lx-picker-hour-10').props.enabled === 0, false, '10 PM is in range');
  assert.equal(row('lx-picker-hour-1').props.enabled === 0, true, '1 PM is not');
  dispatch(row('lx-picker-period-am').props.onClick);
  nodes = renderAll(view, { pointer: 'fine', hourCycle: 'h12', language: 'en-US' });
  assert.equal(row('lx-picker-hour-1').props.enabled === 0, false, '1 AM is');
  assert.equal(row('lx-picker-hour-5').props.enabled === 0, true);
  pickerKey('Enter');
  assert.equal(JSON.parse(takePickerResults())[0].value, '00:00', '11 PM to AM has no 11 AM in range, so it takes the first AM hour');
});

test('a step under a minute adds a seconds column and commits HH:MM:SS', () => {
  reset();
  const view = () => h('view', {});
  const env = { pointer: 'coarse', hourCycle: 'h23', language: 'en' };
  open({ kind: 'time', value: '10:20:45', step: 15 });
  let nodes = renderAll(view, env);
  const row = id => nodes.find(n => n.testId === id);
  assert.ok(nodes.some(n => n.testId === 'lx-picker-second'), 'a seconds column');
  assert.equal(row('lx-picker-second-45').props.ariaSelected, 1);
  assert.equal(row('lx-picker-title').text, '10:20:45');
  dispatch(row('lx-picker-second-15').props.onClick);
  nodes = renderAll(view, env);
  dispatch(row('lx-picker-done').props.onClick);
  assert.equal(JSON.parse(takePickerResults())[0].value, '10:20:15');
  open({ kind: 'time', value: '10:20', step: 1 });
  for (const key of ['0', '7', '0', '8', '0', '9']) pickerKey(key);
  pickerKey('Enter');
  assert.equal(JSON.parse(takePickerResults())[0].value, '07:08:09');
});

test('the picker lets its glass through the focused row, and its actions keep the full ink', () => {
  const env = { pointer: 'fine' };
  const look = (request, id) => { reset(); open(request); return render(() => h('view', {}), env).find(n => n.testId === id); };
  const select = { kind: 'select', options: [{ value: 'a', label: 'Apple' }], selected: 0, label: 'Fruit' };
  assert.equal(look(select, 'lx-picker-option-0').props.background, 'text/8');
  const date = { kind: 'date', value: '2026-10-29' };
  assert.equal(look(date, 'lx-picker-clear').props.color, 'text');
});

test('a select picker lists options, skips disabled ones and types ahead', () => {
  reset();
  const options = [{ value: 'a', label: 'Apple' }, { value: 'b', label: 'Banana', enabled: false }, { value: 'c', label: 'Cherry' }, { value: 'd', label: 'Date' }];
  assert.equal(open({ kind: 'select', options, selected: 0, label: 'Fruit' }), true);
  const nodes = render(() => h('view', {}), { pointer: 'fine' });
  assert.equal(nodes.find(n => n.testId === 'lx-picker-option-1').props.enabled, 0);
  pickerKey('ArrowDown');
  pickerKey('Enter');
  assert.deepEqual(JSON.parse(takePickerResults()), [{ identity: '/i:0:0/i:0:0', value: 'c', index: 2 }], 'Banana is skipped');
  open({ kind: 'select', options, selected: 0 });
  pickerKey('d'); pickerKey('Enter');
  assert.equal(JSON.parse(takePickerResults())[0].value, 'd');
});

test('a select picker lists each group under its heading; keys and type-ahead run across groups', () => {
  reset();
  const options = [{ value: 'any', label: 'Anywhere' },
    { value: 'de', label: 'Germany', group: 'Europe' }, { value: 'fr', label: 'France', group: 'Europe' },
    { value: 'jp', label: 'Japan', group: 'Asia' }, { value: 'x', label: 'Other' }];
  open({ kind: 'select', options, selected: 0, label: 'Region' });
  const nodes = render(() => h('view', {}), { pointer: 'fine' });
  const groups = nodes.filter(n => n.props.role === 'group');
  assert.deepEqual(groups.map(n => n.props.ariaLabel), ['Europe', 'Asia']);
  const rowsOf = group => group.children.filter(n => /^lx-picker-option-/.test(n.testId)).map(n => n.testId);
  assert.deepEqual(groups.map(rowsOf), [['lx-picker-option-1', 'lx-picker-option-2'], ['lx-picker-option-3']]);
  const heading = groups[0].children.find(n => n.text === 'Europe');
  assert.equal(heading.props.ariaHidden, 1, 'the group names itself; its heading is not read again');
  const list = nodes.find(n => n.props.role === 'listbox');
  const after = list.children.findIndex(n => n.testId === 'lx-picker-option-4');
  assert.equal(list.children[after - 1].props.ariaHidden, 1, 'a rule sets Other apart from Asia');
  assert.equal(list.children[0].testId, 'lx-picker-option-0', 'no rule before the first options');
  pickerKey('ArrowDown'); pickerKey('ArrowDown'); pickerKey('ArrowDown'); pickerKey('Enter');
  assert.equal(JSON.parse(takePickerResults())[0].value, 'jp', 'arrows cross from one group into the next');
  open({ kind: 'select', options, selected: 0 });
  pickerKey('f'); pickerKey('Enter');
  assert.equal(JSON.parse(takePickerResults())[0].value, 'fr');
});

test('a select sheet without a value ticks nothing until a tap picks, and Done then commits the tap', () => {
  reset();
  const options = [{ value: 'de', label: 'Germany' }, { value: 'fr', label: 'France' }];
  open({ kind: 'select', options, selected: null, label: 'Country' });
  const ticked = () => render(() => h('view', {}), { pointer: 'coarse' })
    .filter(n => /^lx-picker-option-/.test(n.testId) && n.props.ariaSelected === 1).map(n => n.testId);
  assert.deepEqual(ticked(), [], 'focus is not selection');
  let nodes = render(() => h('view', {}), { pointer: 'coarse' });
  dispatch(nodes.find(n => n.testId === 'lx-picker-done').props.onClick);
  assert.deepEqual(JSON.parse(takePickerResults()), [{ identity: '/i:0:0/i:0:0', value: null }], 'Done with no pick changes nothing');
  open({ kind: 'select', options, selected: null, label: 'Country' });
  nodes = render(() => h('view', {}), { pointer: 'coarse' });
  dispatch(nodes.find(n => n.testId === 'lx-picker-option-1').props.onClick);
  assert.deepEqual(ticked(), ['lx-picker-option-1']);
  nodes = render(() => h('view', {}), { pointer: 'coarse' });
  dispatch(nodes.find(n => n.testId === 'lx-picker-done').props.onClick);
  assert.equal(JSON.parse(takePickerResults())[0].value, 'fr');
});

test('on touch every picker sheet opens with Cancel, a title and Done on top', () => {
  for (const [request, title] of [
    [{ kind: 'date', value: '2026-10-29' }, 'October 2026'],
    [{ kind: 'time', value: '18:05' }, '6:05 PM'],
    [{ kind: 'select', options: [{ value: 'a', label: 'A' }, { value: 'b', label: 'B' }], selected: 0, label: 'Plan' }, 'Plan'],
  ]) {
    reset();
    open(request);
    const nodes = render(() => h('view', {}), { pointer: 'coarse', hourCycle: 'h12', language: 'en-US' });
    const sheet = nodes.find(n => n.testId === 'lx-picker');
    const toolbar = sheet.children[0];
    assert.deepEqual(toolbar.children.map(n => n.testId), ['lx-picker-cancel', 'lx-picker-title', 'lx-picker-done'], request.kind);
    assert.equal(toolbar.children[1].text, title);
    dispatch(toolbar.children[2].props.onClick);
    assert.equal(hasPicker(), false, `${request.kind}: Done commits`);
  }
});

test('a touch picker floats clear of the edges and clears the home indicator once', () => {
  const env = { pointer: 'coarse', language: 'en', viewport: { width: 390, height: 844 },
    insets: { top: 47, right: 0, bottom: 34, left: 0 }, safeArea: { top: 47, right: 0, bottom: 34, left: 0 } };
  reset();
  open({ kind: 'select', options: [{ value: 'a', label: 'A' }], selected: 0 });
  const { props: glass } = render(() => h('view', {}), env).find(n => n.testId === 'lx-picker');
  assert.equal(glass.glass, 'regular');
  assert.equal(glass.width, 390 - 16);
  // The layer keeps 34 clear: 8 from the screen's edge is 26 back into that.
  assert.equal(glass.marginBottom, 8 - 34);
  assert.equal(glass.paddingBottom, 12 + 26);
});

test('on touch an empty date field opens with nothing chosen; today is a ring, and Done waits for a tap', () => {
  reset();
  const view = () => h('view', {});
  const env = { pointer: 'coarse', language: 'en' };
  const day = id => nodes.find(n => n.testId === `lx-picker-day-${id}`);
  open({ kind: 'date', value: '', today: '2026-11-13' });
  let nodes = render(view, env);
  assert.equal(nodes.filter(n => n.testId.startsWith('lx-picker-day-') && n.props.ariaSelected === 1).length, 0, 'nothing chosen');
  assert.notEqual(day('2026-11-13').props.ariaSelected, 1, 'today is not the choice');
  assert.equal(nodes.find(n => n.testId === 'lx-picker-done').props.enabled, 0, 'Done is inert until a day is picked');
  dispatch(nodes.find(n => n.testId === 'lx-picker-done').props.onClick);
  assert.equal(takePickerResults(), '[]', 'Done without a choice commits nothing');
  assert.equal(hasPicker(), true);
  dispatch(day('2026-11-20').props.onClick);
  nodes = render(view, env);
  assert.equal(day('2026-11-20').props.ariaSelected, 1, 'the tapped day is chosen');
  assert.notEqual(nodes.find(n => n.testId === 'lx-picker-done').props.enabled, 0);
  dispatch(nodes.find(n => n.testId === 'lx-picker-done').props.onClick);
  assert.deepEqual(JSON.parse(takePickerResults()), [{ identity: '/i:0:0/i:0:0', value: '2026-11-20' }]);
});

test('on touch a date field with a value opens with that day chosen', () => {
  reset();
  open({ kind: 'date', value: '2026-10-29', today: '2026-11-13' });
  const nodes = render(() => h('view', {}), { pointer: 'coarse', language: 'en' });
  const chosen = nodes.filter(n => n.testId.startsWith('lx-picker-day-') && n.props.ariaSelected === 1).map(n => n.testId);
  assert.deepEqual(chosen, ['lx-picker-day-2026-10-29']);
  dispatch(nodes.find(n => n.testId === 'lx-picker-done').props.onClick);
  assert.equal(JSON.parse(takePickerResults())[0].value, '2026-10-29');
});

test('an unbound date or time field sends no display text, only its width', () => {
  reset();
  const view = () => h('view', {}, h('input', { 'data-testid': 'at', type: 'time' }), h('input', { 'data-testid': 'on', type: 'date' }));
  const nodes = render(view, { hourCycle: 'h12', language: 'en-US' });
  for (const id of ['at', 'on']) {
    const props = nodes.find(n => n.testId === id).props;
    assert.equal(Object.hasOwn(props, 'displayValue'), false, id);
    assert.equal(Object.hasOwn(props, 'inputValue'), false, id);
    assert.ok(props.sizeText.length > 0, `${id} keeps its width`);
  }
});

test('the core reads an unbound field\'s own value in the committed page\'s clock and language', () => {
  reset(); publishHost(() => h('view', {}));
  const text = globalThis.__lingxiaFieldText;
  const view = () => h('input', { type: 'time' });
  render(view, { hourCycle: 'h12', language: 'en-US' });
  assert.equal(text('time', '13:05', {}), '1:05 PM');
  assert.equal(text('time', '09:30:15', {}), '9:30:15 AM');
  assert.equal(text('date', '2026-11-14', {}), 'Nov 14, 2026');
  render(view, { hourCycle: 'h23', language: 'zh-Hans-CN' });
  assert.equal(text('time', '13:05', {}), '13:05');
  assert.equal(text('date', '2026-11-14', {}), '2026年11月14日');
  // The core's own environment wins: it asks before the frame that carries a new one commits.
  assert.equal(text('time', '13:05', { language: 'en-US', hourCycle: 'h12' }), '1:05 PM');
  assert.equal(text('date', '2026-11-14', { language: 'en-US' }), 'Nov 14, 2026');
  // Text that does not parse, an unknown kind or a missing env comes back as given; nothing throws.
  assert.equal(text('date', 'soon', {}), 'soon');
  assert.equal(text('week', '2026-W46', {}), '2026-W46');
  assert.equal(text('time', 5, undefined), '');
  reset();
  assert.equal(text('time', '13:05'), '13:05');
});

test('a time field shows its ISO value in the user\'s clock and re-lowers when the clock or language changes', () => {
  reset();
  const view = () => h('view', {}, h('input', { 'data-testid': 'at', type: 'time', value: '13:05' }),
    h('input', { 'data-testid': 'on', type: 'date', value: '2026-11-14' }));
  const field = (nodes, id) => nodes.find(n => n.testId === id).props;
  let nodes = render(view, { hourCycle: 'h12', language: 'en-US' });
  assert.equal(field(nodes, 'at').inputValue, '13:05', 'the bound value stays ISO');
  assert.equal(field(nodes, 'at').displayValue, '1:05 PM');
  assert.equal(field(nodes, 'at').sizeText, '00:00 AM\n00:00 PM');
  assert.equal(field(nodes, 'on').inputValue, '2026-11-14', 'the bound date stays ISO');
  assert.equal(field(nodes, 'on').displayValue, 'Nov 14, 2026');
  assert.equal(field(nodes, 'on').sizeText.split('\n').length, 12, 'every month name sizes the field');
  nodes = render(view, { hourCycle: 'h23', language: 'en-US' });
  assert.equal(field(nodes, 'at').displayValue, '13:05');
  assert.equal(field(nodes, 'at').sizeText, '00:00');
  nodes = render(view, { hourCycle: 'h12', language: 'zh-Hans-CN' });
  assert.equal(field(nodes, 'at').displayValue, '下午1:05', 'the day period stands where Chinese writes it');
  assert.equal(field(nodes, 'on').displayValue, '2026年11月14日');
  assert.equal(field(nodes, 'on').sizeText, '0000年0月00日\n0000年00月00日');
  assert.equal(field(nodes, 'at').sizeText, '上午00:00\n下午00:00');
  nodes = render(() => h('input', { 'data-testid': 'at', type: 'time', value: '09:30:15', step: 1 }), { hourCycle: 'h12', language: 'en-US' });
  assert.equal(field(nodes, 'at').displayValue, '9:30:15 AM');
  assert.equal(field(nodes, 'at').sizeText, '00:00:00 AM\n00:00:00 PM');
});

test('showPicker() asks a date editor for its picker and warns on an editor that has none', () => {
  reset();
  const warnings = [];
  globalThis.__lingxiaWarn = message => warnings.push(message);
  try {
    const editors = {};
    const view = () => {
      const day = useLocal('2026-10-29');
      editors.day = useEditor(); editors.off = useEditor(); editors.name = useEditor();
      return h('view', {},
        h('input', { 'data-testid': 'day', type: 'date', bind: day, ref: editors.day, 'aria-label': 'Day' }),
        h('input', { 'data-testid': 'off', type: 'date', value: '2026-10-29', ref: editors.off, disabled: true, 'aria-label': 'Off' }),
        h('input', { 'data-testid': 'name', defaultValue: '', ref: editors.name, 'aria-label': 'Name' }));
    };
    const request = (nodes, id) => nodes.find(n => n.testId === id).props.pickerRequest;
    let nodes = render(view, {});
    assert.equal(request(nodes, 'day'), undefined);
    editors.day.showPicker(); editors.off.showPicker(); editors.name.showPicker();
    nodes = render(view, {});
    assert.equal(request(nodes, 'day'), 1, 'the date editor carries the request');
    assert.equal(request(nodes, 'off'), undefined, 'a disabled editor opens nothing');
    assert.equal(request(nodes, 'name'), undefined);
    assert.deepEqual(warnings, ['VIEW_INPUT: showPicker() does nothing on <input>; only a date or time editor opens a picker']);
  } finally { delete globalThis.__lingxiaWarn; }
});

test('date and time pickers expose Clear and Today/Now actions', () => {
  reset();
  const view = () => h('view', {});
  open({ kind: 'date', value: '2026-10-29', today: '2026-11-13' });
  let nodes = render(view, { pointer: 'fine', language: 'en' });
  dispatch(nodes.find(n => n.testId === 'lx-picker-clear').props.onClick);
  assert.deepEqual(JSON.parse(takePickerResults()), [{ identity: '/i:0:0/i:0:0', value: '' }]);

  reset();
  open({ kind: 'date', value: '2026-10-29', today: '2026-11-13' });
  nodes = render(view, { pointer: 'fine', language: 'en' });
  dispatch(nodes.find(n => n.testId === 'lx-picker-today').props.onClick);
  assert.deepEqual(JSON.parse(takePickerResults()), [{ identity: '/i:0:0/i:0:0', value: '2026-11-13' }]);

  reset();
  open({ kind: 'date', value: '2026-10-29', min: '2026-11-20', today: '2026-11-13' });
  nodes = render(view, { pointer: 'coarse', language: 'en' });
  assert.equal(nodes.find(n => n.testId === 'lx-picker-today').props.enabled, 0, 'Today is disabled outside [min, max]');

  reset();
  open({ kind: 'time', value: '09:00' });
  nodes = render(view, { pointer: 'coarse', language: 'en' });
  assert.ok(nodes.find(n => n.testId === 'lx-picker-now'), 'time picker shows Now');
  dispatch(nodes.find(n => n.testId === 'lx-picker-clear').props.onClick);
  assert.deepEqual(JSON.parse(takePickerResults()), [{ identity: '/i:0:0/i:0:0', value: '' }]);
});

test("Now reads the page's time zone, not the engine's", async () => {
  const { dateParts } = await import('@lingxia/logic/time');
  const pad = n => String(n).padStart(2, '0');
  const wall = () => { const p = dateParts(Date.now(), { timeZone: 'Asia/Kathmandu' }); return `${pad(p.hour)}:${pad(p.minute)}`; };
  reset();
  const view = () => h('view', {});
  open({ kind: 'time', value: '09:00' });
  const env = { pointer: 'fine', language: 'en', timeZone: 'Asia/Kathmandu' };
  const before = wall();
  const nodes = render(view, env);
  dispatch(nodes.find(n => n.testId === 'lx-picker-now').props.onClick);
  render(view, env);
  assert.equal(pickerKey('Enter'), true);
  const [{ value }] = JSON.parse(takePickerResults());
  assert.ok([before, wall()].includes(value), `${value} is the wall time in Asia/Kathmandu`);
});

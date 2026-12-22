import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample, renderPage } from '../testing/harness.mjs';

test('DueDate: a date editor named by its label; a picked day reaches the cell', async () => {
  const screen = await renderExample('DateInput/DateInput', 'DueDate');
  const input = screen.getByTestId('due');
  assert.equal(input.tag, 'input');
  assert.equal(input.props.ariaLabel, 'Due date');
  assert.equal(input.props.keyboard, 'date');
  screen.type(input, '2026-12-01');
  assert.equal(textOf(screen.getByTestId('due-value')), 'Due 2026-12-01');
});

test('Trip: the return takes the departure as its earliest day and is marked before it', async () => {
  const screen = await renderExample('DateInput/DateInput', 'Trip');
  assert.equal(screen.getByTestId('back').props.inputMin, '2026-12-18');
  screen.type(screen.getByTestId('back'), '2026-12-10');
  assert.equal(screen.getByTestId('back').props.ariaInvalid, 1);
  screen.getByText('Return after you leave.');
});

test('the editor leaves its width to the View and cuts a long placeholder with an ellipsis', async () => {
  const input = (await renderExample('DateInput/DateInput', 'DueDate')).getByTestId('due');
  assert.equal(input.props.minWidthCh, undefined);
  assert.equal(input.props.fontVariantNumeric, 'tabular-nums');
  assert.equal(input.props.textOverflow, 'ellipsis');
});

test('Meeting: a day and a time share a row, each growing from zero beside the other', async () => {
  const screen = await renderExample('DateInput/DateInput', 'Meeting');
  assert.equal(screen.getByTestId('meeting-day').props.keyboard, 'date');
  assert.equal(screen.getByTestId('meeting-time').props.keyboard, 'time');
  assert.equal(screen.getByTestId('meeting-day').props.minWidthCh, undefined);
});

test('Clearable: a clear button named "Clear Due date" empties the field, and is gone once it is empty', async () => {
  const screen = await renderExample('DateInput/DateInput', 'Clearable');
  const clear = screen.getByTestId('clearable-clear');
  assert.equal(clear.props.ariaLabel, 'Clear Due date');
  screen.press(clear);
  assert.equal(screen.queryAll(node => node.testId === 'clearable-clear').length, 0, 'gone once empty');
});

test('onFocus and onBlur reach the app from a date and a time field', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { DateInput } from '@liulidesign/core/DateInput';
    import { TimeInput } from '@liulidesign/core/TimeInput';
    export function render() {
      const day = useLocal<string | null>(null);
      const time = useLocal<string | null>(null);
      const said = useLocal('');
      const say = word => said.set(said.value + word);
      return <page>
        <DateInput bind={day} label="Day" onFocus={() => say('d+')} onBlur={() => say('d-')} data-testid="day" />
        <TimeInput bind={time} label="Time" onFocus={() => say('t+')} onBlur={() => say('t-')} data-testid="time" />
        <text data-testid="said">{said.value}</text>
      </page>;
    }
  `);
  screen.focus(screen.getByTestId('day'));
  screen.blur(screen.getByTestId('day'));
  screen.focus(screen.getByTestId('time'));
  screen.blur(screen.getByTestId('time'));
  assert.equal(textOf(screen.getByTestId('said')), 'd+d-t+t-');
});

test('With a time, Reminder: one group named by the label, with a named date and time holding the parts of one value', async () => {
  const screen = await renderExample('DateInput/DateInput', 'Reminder');
  const group = screen.getByTestId('remind');
  assert.deepEqual([group.props.role, group.props.ariaLabel], ['group', 'Remind me']);
  const [date, time] = [screen.getByTestId('remind-date'), screen.getByTestId('remind-time')];
  assert.deepEqual([date.props.ariaLabel, date.props.inputValue, time.props.ariaLabel, time.props.inputValue], ['Reminder date', '2026-11-20', 'Reminder time', '09:00']);
  screen.type(time, '14:30');
  screen.getByText('Set for 2026-11-20 at 14:30');
});

test('With a time, Required: the value is whole only once both parts are set; one part is kept while the other is empty', async () => {
  const screen = await renderExample('DateInput/DateInput', 'Required');
  const part = id => screen.getByTestId(`starts-${id}`);
  screen.type(part('date'), '2026-11-21');
  assert.deepEqual([part('date').props.inputValue, part('time').props.inputValue], ['2026-11-21', '']);
  screen.getByText('Choose a day and a time.');
  screen.type(part('time'), '08:15');
  assert.equal(screen.queryAll(node => node.text === 'Choose a day and a time.').length, 0);
});

test('With a time, Reminder: the pair wraps by base widths; each part grows to fill its line and has no least width of its own', async () => {
  const screen = await renderExample('DateInput/DateInput', 'Reminder');
  const group = screen.getByTestId('remind');
  assert.deepEqual([group.props.flexDirection, group.props.flexWrap], ['row', 'wrap']);
  // Each part is its own field column inside the group.
  const [date, time] = group.children;
  assert.deepEqual([date.props.flexBasis, date.props.grow, time.props.flexBasis, time.props.grow], [160, 2, 112, 1]);
  assert.ok(date.props.flexBasis + time.props.flexBasis + group.props.gap > 240, 'under 280 pt the time takes its own row');
  // The View keeps an editor as wide as its widest value; a least width of the part's own would push it past a narrow container.
  assert.deepEqual([date.props.minWidth, time.props.minWidth], [undefined, undefined]);
});

test('With a time at large text: measured values that no longer fit side by side put the time under the date, each the whole width', async () => {
  const screen = await renderExample('DateInput/DateInput', 'Reminder');
  const group = () => screen.getByTestId('remind');
  const measured = () => group().children.at(-1).children;
  const editor = screen.getByTestId('remind-date').props.fontSize;
  assert.deepEqual(measured().map(node => [node.text, node.props.whiteSpace, node.props.fontSize]), [['Sep 30, 2026', 'nowrap', editor], ['12:00 PM', 'nowrap', editor]], 'set in the editors\' type');
  const set = (date, time) => {
    screen.layout(measured()[0], { width: date, height: 22 });
    screen.layout(measured()[1], { width: time, height: 22 });
  };
  screen.layout(group(), { width: 296, height: 48 });
  // Each part needs its value plus 34 pt of padding, border and gap and its 16 pt mark; 8 pt between the parts.
  set(100, 70);
  assert.deepEqual(group().children.slice(0, 2).map(part => part.props.flexBasis), [160, 112], 'at the standard size they share the line');
  set(130, 92);
  assert.deepEqual(group().children.slice(0, 2).map(part => part.props.flexBasis), ['100%', '100%'], 'at 130 % the time moves under the date');
});

test('With a time at large text: the parts\' marks grow too, so values that fit beside each other at the standard size stack', async () => {
  const parts = async textScale => {
    const screen = await renderExample('DateInput/DateInput', 'Reminder', { env: { textScale } });
    const group = () => screen.getByTestId('remind');
    const measured = () => group().children.at(-1).children;
    screen.layout(group(), { width: 296, height: 48 });
    screen.layout(measured()[0], { width: 100, height: 22 });
    screen.layout(measured()[1], { width: 74, height: 22 });
    return group().children.slice(0, 2).map(part => part.props.flexBasis);
  };
  // 100 + 74 + 2 × (34 + 16) + 8 = 282 fits 296; with 24 pt marks it is 298.
  assert.deepEqual(await parts(1), [160, 112]);
  assert.deepEqual(await parts(1.5), ['100%', '100%']);
});

test('With a time, Clearable: a clear button named "Clear Remind me" empties the field, and is gone once it is empty', async () => {
  const screen = await renderExample('DateInput/DateInput', 'ClearableWithTime');
  const clear = screen.getByTestId('clearable-when-clear');
  assert.equal(clear.props.ariaLabel, 'Clear Remind me');
  screen.press(clear);
  assert.equal(screen.queryAll(node => node.testId === 'clearable-when-clear').length, 0, 'gone once empty');
});

test('With a time, a reset from outside empties both parts; a part the reader set alone is kept', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { DateInput } from '@liulidesign/core/DateInput';
    export function render() {
      const when = useLocal<string | null>('2026-11-20T09:00');
      return <page>
        <DateInput hasTime label="Remind me" bind={when} data-testid="remind" />
        <button data-testid="reset" onClick={() => when.set(null)}><text>Reset</text></button>
      </page>;
    }
  `);
  const part = id => screen.getByTestId(`remind-${id}`).props.inputValue;
  screen.type(screen.getByTestId('remind-time'), '14:30');
  screen.press(screen.getByTestId('reset'));
  assert.deepEqual([part('date'), part('time')], ['', ''], 'the old parts are not shown after a reset');
  screen.type(screen.getByTestId('remind-date'), '2026-11-22');
  assert.deepEqual([part('date'), part('time')], ['2026-11-22', '']);
});

test('With a time, the earliest time holds on the earliest day only', async () => {
  const screen = await renderExample('DateInput/DateInput', 'Required');
  const part = id => screen.getByTestId(`starts-${id}`);
  assert.deepEqual([part('date').props.inputMin, part('time').props.inputMin], ['2026-11-15', undefined]);
  screen.type(part('date'), '2026-11-15');
  assert.equal(part('time').props.inputMin, '08:00');
  screen.type(part('date'), '2026-11-16');
  assert.equal(part('time').props.inputMin, undefined);
});

test('With a time, focus and blur run as focus enters and leaves the pair, not as it moves between the parts', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { DateInput } from '@liulidesign/core/DateInput';
    export function render() {
      const when = useLocal<string | null>(null);
      const said = useLocal('');
      const say = word => said.set(said.value + word);
      return <page>
        <DateInput hasTime label="Remind me" bind={when} onFocus={() => say('+')} onBlur={() => say('-')} data-testid="remind" />
        <text data-testid="said">{said.value}</text>
      </page>;
    }
  `);
  const part = id => screen.getByTestId(`remind-${id}`);
  const [dateId, timeId] = [part('date').props.elementId, part('time').props.elementId];
  assert.ok(dateId && timeId);
  screen.focus(part('date'));
  screen.blur(part('date'), { relatedId: timeId });
  screen.focus(part('time'), { relatedId: dateId });
  screen.blur(part('time'));
  assert.equal(textOf(screen.getByTestId('said')), '+-');
});

test('Delivery: the days a rule rules out reach the date field', async () => {
  const screen = await renderExample('DateInput/DateInput', 'Delivery');
  assert.deepEqual(JSON.parse(JSON.stringify(screen.getByTestId('delivery').props.disabledDays)), { weekdays: [6, 7], dates: ['2026-12-24'] });
});

test('With a time, the ruled-out days reach the day part', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { DateInput } from '@liulidesign/core/DateInput';
    export function render() {
      const when = useLocal<string | null>(null);
      return <page><DateInput hasTime label="Pick up" bind={when} disabledDays={{ weekdays: [7] }} data-testid="pick" /></page>;
    }
  `);
  assert.deepEqual(JSON.parse(JSON.stringify(screen.getByTestId('pick-date').props.disabledDays)), { weekdays: [7], dates: [] });
});

test('With a time, a part emptied alone does not come back after the app sets a value and resets it', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { DateInput } from '@liulidesign/core/DateInput';
    export function render() {
      const when = useLocal<string | null>('2026-11-20T09:00');
      return <page>
        <DateInput hasTime label="Remind me" bind={when} data-testid="remind" />
        <button data-testid="set" onClick={() => when.set('2026-12-01T10:00')}><text>Set</text></button>
        <button data-testid="reset" onClick={() => when.set(null)}><text>Reset</text></button>
      </page>;
    }
  `);
  const part = id => screen.getByTestId(`remind-${id}`).props.inputValue;
  screen.type(screen.getByTestId('remind-time'), '');
  assert.deepEqual([part('date'), part('time')], ['2026-11-20', ''], 'the date the reader kept stays while the time is empty');
  screen.press(screen.getByTestId('set'));
  assert.deepEqual([part('date'), part('time')], ['2026-12-01', '10:00']);
  screen.press(screen.getByTestId('reset'));
  assert.deepEqual([part('date'), part('time')], ['', ''], 'not the 2026-11-20 left from before');
});

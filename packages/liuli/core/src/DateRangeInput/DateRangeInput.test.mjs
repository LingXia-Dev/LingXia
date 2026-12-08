import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { described, renderExample, renderPage } from '../testing/harness.mjs';

const fine = { env: { pointer: 'fine' } };
const panel = (screen, id) => screen.queryAll(node => node.testId === `${id}-panel`);

test('Stay: the field is a button named by its label, with the span in the page\'s language read after the name', async () => {
  const screen = await renderExample('DateRangeInput/DateRangeInput', 'Stay');
  const field = screen.getByTestId('stay');
  assert.equal(field.tag, 'button');
  assert.equal(field.props.ariaLabel, 'Stay');
  assert.equal(textOf(field), 'Nov 18 – Nov 24');
  assert.equal(field.children[0].props.fontVariantNumeric, 'tabular-nums');
  assert.deepEqual(described(screen, field), ['Nov 18 – Nov 24', 'Check-in from 3 pm, check-out by 11 am.']);
  assert.equal(panel(screen, 'stay').length, 0, 'closed, no calendar is rendered');
});

test('Stay, on touch: a sheet titled by the label; the first day starts a span and stays open, the second ends it and closes', async () => {
  const screen = await renderExample('DateRangeInput/DateRangeInput', 'Stay');
  const field = () => screen.getByTestId('stay');
  screen.press(field());
  const [sheet] = panel(screen, 'stay');
  assert.equal(sheet.props.ariaLabel, 'Stay');
  assert.equal(screen.queryAll(node => node.props.role === 'heading').map(textOf).includes('Stay'), true);
  const day = date => screen.getByTestId(`stay-calendar-${date}`);
  assert.equal(day('2026-11-21').props.ariaSelected, 1, 'the span is in the calendar');
  assert.equal(day('2026-11-10').props.onClick, undefined, 'before the minimum');
  screen.press(day('2026-11-20'));
  assert.equal(panel(screen, 'stay').length, 1, 'still open after the first day');
  assert.equal(textOf(field()), 'Nov 20 – ', 'a span in progress shows an open end');
  assert.equal(day('2026-11-20').props.onClick, undefined, 'a stay is at least one night: two days, both ends counted');
  screen.press(day('2026-11-27'));
  assert.equal(panel(screen, 'stay').length, 0);
  assert.equal(textOf(field()), 'Nov 20 – Nov 27');
  screen.press(field());
  assert.throws(() => screen.getByTestId('stay-close'), undefined, 'no close button unless asked: Escape, a tap outside or Back close it');
  screen.escape();
  assert.equal(panel(screen, 'stay').length, 0);
  assert.equal(textOf(field()), 'Nov 20 – Nov 27', 'closing keeps the span');
});

test('Stay, with a mouse: the calendar is in a panel under the field', async () => {
  const screen = await renderExample('DateRangeInput/DateRangeInput', 'Stay', fine);
  screen.press(screen.getByTestId('stay'));
  const [popover] = panel(screen, 'stay');
  assert.deepEqual([popover.props.width, popover.props.marginTop, popover.props.background], [312, 4, 'surface-overlay']);
  assert.equal(screen.queryAll(node => node.props.role === 'heading').length, 0, 'no sheet title');
  screen.press(screen.getByTestId('stay-calendar-2026-11-19'));
  screen.press(screen.getByTestId('stay-calendar-2026-11-16'));
  assert.equal(panel(screen, 'stay').length, 0);
  assert.equal(textOf(screen.getByTestId('stay')), 'Nov 16 – Nov 19', 'the earlier day first');
});

test('Stay, with a mouse and room: two months side by side, paged together, and a span chosen across their seam', async () => {
  const screen = await renderExample('DateRangeInput/DateRangeInput', 'Stay', { env: { pointer: 'fine', sizeClass: 'regular' } });
  screen.press(screen.getByTestId('stay'));
  const [popover] = panel(screen, 'stay');
  assert.equal(popover.props.width, 648);
  const title = id => textOf(screen.getByTestId(`${id}-title`));
  assert.deepEqual([title('stay-calendar'), title('stay-calendar-next')], ['November 2026', 'December 2026']);
  const pagers = screen.queryAll(node => node.tag === 'button' && /^stay-calendar(-next)?-(previous|next)$/.test(node.testId ?? '')).map(node => node.testId);
  assert.deepEqual(pagers, ['stay-calendar-previous', 'stay-calendar-next-next'], 'the pair has one previous, on the first month, and one next, on the second');
  screen.press(screen.getByTestId('stay-calendar-next-next'));
  assert.deepEqual([title('stay-calendar'), title('stay-calendar-next')], ['December 2026', 'January 2027'], 'either month pages both');
  screen.press(screen.getByTestId('stay-calendar-previous'));
  screen.press(screen.getByTestId('stay-calendar-2026-11-28'));
  screen.press(screen.getByTestId('stay-calendar-next-2026-12-03'));
  assert.equal(textOf(screen.getByTestId('stay')), 'Nov 28 – Dec 3');
});

test('Empty and states: the placeholder is muted; an error marks the edge and is read; disabled takes no press', async () => {
  const empty = await renderExample('DateRangeInput/DateRangeInput', 'Empty');
  const field = empty.getByTestId('leave');
  assert.equal(textOf(field), 'First and last day');
  assert.equal(field.children[0].props.color, 'text-muted');
  const invalid = await renderExample('DateRangeInput/DateRangeInput', 'StateInvalid');
  assert.equal(invalid.getByTestId('invalid').props.borderColor, 'danger');
  assert.deepEqual(described(invalid, invalid.getByTestId('invalid')), ['Dec 1 – Dec 5', 'These nights are taken.']);
  const disabled = (await renderExample('DateRangeInput/DateRangeInput', 'StateDisabled')).getByTestId('disabled');
  assert.equal(disabled.props.onClick, undefined);
});

test('firstWeekday: the calendar it opens starts its week where a standalone Calendar would', async () => {
  const screen = await renderPage(`
    import { DateRangeInput } from '@liulidesign/core/DateRangeInput';
    export function render() {
      return <page><DateRangeInput label="Term" value={{ start: null, end: null }} onChange={() => {}} format={day => day} today="2026-11-15" firstWeekday={1} data-testid="term" /></page>;
    }
  `, fine);
  screen.press(screen.getByTestId('term'));
  assert.equal(textOf(screen.queryAll(node => node.props.role === 'grid')[0].children[0]), 'MTWTFSS');
});

test('Clearable: a clear button named "Clear Stay" empties the field, and is gone once it is empty', async () => {
  const screen = await renderExample('DateRangeInput/DateRangeInput', 'Clearable');
  const clear = screen.getByTestId('clearable-clear');
  assert.equal(clear.props.ariaLabel, 'Clear Stay');
  screen.press(clear);
  assert.equal(screen.queryAll(node => node.testId === 'clearable-clear').length, 0, 'gone once empty');
});

test('Presets: named spans over the calendar; the one held reports pressed, and another pressed fills the field and closes the calendar', async () => {
  const screen = await renderExample('DateRangeInput/DateRangeInput', 'Presets');
  screen.press(screen.getByTestId('period'));
  const group = screen.getByTestId('period-presets');
  assert.equal(group.props.role, 'group');
  assert.equal(group.props.ariaLabel, 'Quick ranges');
  const preset = name => screen.getByTestId(`period-preset-${name}`);
  assert.equal(preset('Last 7 days').props.ariaPressed, 1, 'the field holds this span');
  assert.equal(preset('Last month').props.ariaPressed, 0);
  screen.press(preset('Last month'));
  assert.equal(panel(screen, 'period').length, 0, 'a finished span closes the sheet');
  assert.equal(textOf(screen.getByTestId('period')), 'Oct 1 – Oct 31');
  screen.press(screen.getByTestId('period'));
  assert.deepEqual(['Last 7 days', 'Last month'].map(name => preset(name).props.ariaPressed), [0, 1], 'the held span reports pressed');
});


test('with a mouse: the panel is a dialog popover, so it takes focus on opening; its months follow a span set from outside, not a day picked in them', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { DateRangeInput } from '@liulidesign/core/DateRangeInput';
    export function render() {
      const stay = useLocal<{ start: string | null; end: string | null }>({ start: null, end: null });
      return <page>
        <button data-testid="preset" onClick={() => stay.set({ start: '2027-03-02', end: '2027-03-05' })}><text>Preset</text></button>
        <button data-testid="none" onClick={() => stay.set({ start: null, end: null })}><text>None</text></button>
        <button data-testid="again" onClick={() => stay.set({ start: '2027-04-10', end: '2027-04-12' })}><text>Again</text></button>
        <DateRangeInput label="Stay" today="2026-11-20" bind={stay} data-testid="stay" />
      </page>;
    }
  `, { env: { pointer: 'fine', sizeClass: 'regular' } });
  const title = id => textOf(screen.getByTestId(`${id}-title`));
  screen.press(screen.getByTestId('preset'));
  screen.press(screen.getByTestId('stay'));
  assert.equal(panel(screen, 'stay')[0].props.role, 'dialog');
  assert.deepEqual([title('stay-calendar'), title('stay-calendar-next')], ['March 2027', 'April 2027'], 'a span arriving later shows its months');
  screen.press(screen.getByTestId('stay-calendar-next-2027-04-10'));
  assert.deepEqual([title('stay-calendar'), title('stay-calendar-next')], ['March 2027', 'April 2027'], 'a day picked in the second month does not shift the pair');
  screen.escape();
  screen.press(screen.getByTestId('none'));
  screen.press(screen.getByTestId('again'));
  screen.press(screen.getByTestId('stay'));
  assert.deepEqual([title('stay-calendar'), title('stay-calendar-next')], ['April 2027', 'May 2027'], 'set from outside, the start the person last picked is followed too');
});

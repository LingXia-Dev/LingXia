import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample, renderPage } from '../testing/harness.mjs';

const nameOf = node => node.props.ariaLabel ?? '';
const event = (screen, id) => screen.getByTestId(`${screen.prefix}-event-${id}`);
// The week grid is what a wider screen opens on.
const wide = { env: { sizeClass: 'regular' } };
const said = screen => screen.queryAll(node => node.props.role === 'status').map(textOf).join('');

test('Week: events overlapping in time share their hour side by side; the rest take the column', async () => {
  const screen = await renderExample('Schedule/Schedule', 'Week', wide);
  screen.prefix = 'team';
  const [planning, interview, focus] = ['planning', 'interview', 'focus'].map(id => event(screen, id).props);
  assert.equal(planning.widthPercent, 50);
  assert.equal(interview.widthPercent, 50);
  assert.equal(interview.insetLeft, '50%');
  assert.equal(focus.widthPercent, 100);
  // Nine to six: ten in the morning is one ninth down, and two hours tall is two ninths.
  assert.equal(parseFloat(planning.insetTop), 100 / 9);
  assert.equal(planning.heightPercent, 200 / 9);
});

test('Week: each event is named by its title, day, times and detail; the week runs from the user\'s first weekday', async () => {
  const screen = await renderExample('Schedule/Schedule', 'Week', wide);
  screen.prefix = 'team';
  assert.equal(nameOf(event(screen, 'review')), 'Design review, Monday, March 2, 11:00 AM – 12:30 PM, Room 4');
  assert.equal(nameOf(event(screen, 'offsite')), 'Team offsite, Friday, March 6');
  assert.ok(screen.queryAll(node => node.props.role === 'heading' && /Mar 1 – Mar 7|Mar 2 – Mar 8/.test(textOf(node))).length === 1);
});

test('Week: now is a line across today only; a tap on empty time starts an event at its half hour; pressing an event opens it', async () => {
  const screen = await renderExample('Schedule/Schedule', 'Week', wide);
  screen.prefix = 'team';
  const lines = screen.queryAll(node => node.props.background === 'danger' && node.props.height === 2);
  assert.equal(lines.length, 1);
  // 2:15 pm is five and a quarter hours of nine down.
  assert.equal(parseFloat(lines[0].props.insetTop), (5.25 / 9) * 100);
  // The line lies under the 2 pm focus block, so it never crosses its title; the dot sits over it.
  const wednesday = screen.getByTestId('team-day-2026-03-04').children;
  const focus = wednesday.indexOf(event(screen, 'focus'));
  assert.ok(wednesday.indexOf(lines[0]) < focus);
  assert.ok(wednesday.findIndex(node => node.props.background === 'danger' && node.props.height !== 2) > focus);
  screen.pointer(screen.getByTestId('team-day-2026-03-05'), { phase: 'up', x: 20, y: 200, width: 40, height: 432 });
  assert.equal(said(screen), 'New event at 2026-03-05T13:00');
  screen.press(event(screen, 'lunch'));
  assert.equal(said(screen), 'Opened Team lunch');
});

test('Week: the hours grow to hold an event outside them; paging moves a week, and Today comes back', async () => {
  const screen = await renderExample('Schedule/Schedule', 'Week', wide);
  screen.prefix = 'team';
  // The day example asks for nine to five, but the 4:30 focus block is inside; the week's Thursday call is too.
  screen.press(screen.getByTestId('team-next'));
  assert.ok(event(screen, 'trip'), 'next week holds the conference');
  assert.throws(() => event(screen, 'planning'));
  screen.press(screen.getByTestId('team-today'));
  assert.ok(event(screen, 'planning'));
});

test('Month: each day lists its first two events, then how many more; a day\'s number starts an event on it', async () => {
  const screen = await renderExample('Schedule/Schedule', 'Month');
  const wednesday = screen.getByTestId('month-day-2026-03-04');
  const listed = screen.queryAll(node => node.props.ariaLabel?.startsWith('Stand-up, Wednesday') || node.props.ariaLabel?.startsWith('Sprint planning'));
  assert.equal(listed.length, 2);
  assert.ok(textOf(wednesday).includes('+2'));
  assert.equal(screen.queryAll(node => nameOf(node) === '2 more').length, 1);
  screen.press(screen.queryAll(node => nameOf(node) === 'New event, Friday, March 13')[0]);
  assert.equal(said(screen), 'New event on 2026-03-13');
  // The conference runs Wednesday to Friday of the next week: it is listed on each of its days.
  assert.equal(screen.queryAll(node => nameOf(node).startsWith('Conference')).length, 3);
});

test('Day: the hours widen to hold the late focus block', async () => {
  const screen = await renderExample('Schedule/Schedule', 'Day');
  const hours = screen.queryAll(node => node.tag === 'text' && /^\d+ (AM|PM)$/.test(textOf(node))).map(textOf);
  assert.equal(hours[0], '10 AM');
  assert.equal(hours[hours.length - 1], '4 PM');
});

test('without today or now, the page\'s day and minute draw the line, and it moves with the clock', async () => {
  const screen = await renderPage(`
    import { Schedule } from '@liulidesign/core/Schedule';
    export function render() {
      return <page><Schedule label="Day" events={[]} defaultView="day" views={['day']} hours={[9, 18]} data-testid="day" /></page>;
    }
  `, { now: Date.UTC(2026, 2, 4, 14, 15), env: { timeZone: 'UTC' } });
  const line = () => screen.queryAll(node => node.props.background === 'danger' && node.props.height === 2)[0];
  assert.equal(parseFloat(line().props.insetTop), (5.25 / 9) * 100);
  screen.advance(45 * 60_000);
  assert.equal(parseFloat(line().props.insetTop), (6 / 9) * 100);
});

test('Agenda: the week\'s days with events, each under its heading, whole-day first, each event a row with its time; paging moves a week', async () => {
  const screen = await renderExample('Schedule/Schedule', 'Agenda', { env: { firstWeekday: 1 } });
  screen.prefix = 'agenda';
  const heads = screen.queryAll(node => node.props.role === 'heading' && node.props.headingLevel === 3).map(textOf);
  assert.deepEqual(heads, ['Monday, March 2', 'Tuesday, March 3', 'Wednesday, March 4', 'Thursday, March 5', 'Friday, March 6'], 'only days with events');
  const wednesday = screen.getByTestId('agenda-day-2026-03-04');
  assert.deepEqual(wednesday.children[1].children.map(row => row.props.ariaLabel.split(',')[0]), ['Stand-up', 'Sprint planning', 'Interview', 'Focus time']);
  const lines = id => event(screen, id).children[0].children.map(textOf);
  assert.deepEqual(lines('review'), ['11:00 AM', '12:30 PM'], 'the start over the end');
  assert.equal(nameOf(event(screen, 'review')), 'Design review, Monday, March 2, 11:00 AM – 12:30 PM, Room 4', 'the name keeps the range');
  assert.deepEqual(lines('offsite'), ['All day']);
  screen.press(event(screen, 'planning'));
  assert.equal(said(screen), 'Opened Sprint planning');
  screen.press(screen.getByTestId('agenda-next'));
  assert.ok(event(screen, 'trip'), 'next week holds the conference');
  screen.press(screen.getByTestId('agenda-next'));
  screen.press(screen.getByTestId('agenda-next'));
  screen.getByText('Nothing this week');
});

test('without a view, a compact screen opens the list and a wide one the week', async () => {
  const page = `
    import { Schedule } from '@liulidesign/core/Schedule';
    export function render() { return <page><Schedule label="Plans" events={[]} today="2026-03-04" data-testid="s" /></page>; }
  `;
  const checked = screen => screen.queryAll(node => node.props.role === 'radio' && node.props.ariaChecked === 1).map(node => node.props.ariaLabel);
  assert.deepEqual(checked(await renderPage(page, { env: { sizeClass: 'compact' } })), ['List']);
  assert.deepEqual(checked(await renderPage(page, { env: { sizeClass: 'regular' } })), ['Week']);
});

test('Agenda: an event over midnight shows its start on its first day and when it ends on the next', async () => {
  const screen = await renderPage(`
    import { Schedule } from '@liulidesign/core/Schedule';
    const events = [{ id: 'night', title: 'Night shift', start: '2026-03-04T22:00', end: '2026-03-05T06:00' }];
    export function render() { return <page><Schedule label="Shifts" events={events} today="2026-03-04" data-testid="s" /></page>; }
  `, { env: { sizeClass: 'compact' } });
  const lines = day => screen.getByTestId(`s-day-${day}`).children[1].children[0].children[0].children.map(textOf);
  assert.deepEqual(lines('2026-03-04'), ['10:00 PM']);
  assert.deepEqual(lines('2026-03-05'), ['until 6:00 AM']);
});

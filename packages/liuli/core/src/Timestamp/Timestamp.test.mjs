import { test } from 'node:test';
import assert from 'node:assert/strict';
import { join } from 'node:path';
import { hintOf, renderExample, renderPage } from '../testing/harness.mjs';

// The test environment's clock is 12-hour; the time follows it.

test('Activity: how long ago today, yesterday with its time, then the date, with the year only for another year', async () => {
  const screen = await renderExample('Timestamp/Timestamp', 'Activity');
  const shown = [0, 1, 2, 3, 4, 5].map(index => screen.getByTestId(`when-${index}`).text);
  assert.deepEqual(shown, ['Just now', '23 minutes ago', '2 hours ago', 'Yesterday, 6:30 PM', '2 November', '19 December 2025']);
});

test('Activity: a short form is read in full; digits keep their width', async () => {
  const when = (await renderExample('Timestamp/Timestamp', 'Activity')).getByTestId('when-1');
  assert.deepEqual([when.props.ariaLabel, when.props.fontVariantNumeric], ['14 November, 9:42 AM', 'tabular-nums']);
});

test('Formats: one moment in each form; the full form needs no second reading', async () => {
  const screen = await renderExample('Timestamp/Timestamp', 'Formats');
  const at = format => screen.getByTestId(`format-${format}`);
  assert.deepEqual(['relative', 'date', 'time', 'date-time'].map(format => at(format).text), ['Yesterday, 6:30 PM', '13 November', '6:30 PM', '13 November, 6:30 PM']);
  assert.deepEqual([at('date-time').props.ariaLabel, at('date-time').props.interestFor], [undefined, undefined]);
});

test('Activity: a short form shows the full moment as a hint, which is not read again', async () => {
  const screen = await renderExample('Timestamp/Timestamp', 'Activity');
  const hint = await hintOf(screen, screen.getByTestId('when-1'));
  assert.deepEqual([hint.props.role, hint.children[0].text, hint.children[0].props.ariaHidden], ['tooltip', '14 November, 9:42 AM', 1]);
  assert.equal(screen.getByTestId('when-1').props.ariaLabel, '14 November, 9:42 AM', 'its name is the full moment');
});

test('Chinese: a Chinese page writes the same moments in Chinese', async () => {
  const screen = await renderExample('Timestamp/Timestamp', 'Activity', { env: { language: 'zh-CN' } });
  assert.deepEqual([1, 3, 5].map(index => screen.getByTestId(`when-${index}`).text), ['23分钟前', '昨天 下午6:30', '2025年12月19日']);
});

// Thirty rows of three moments: the words are worked out once per moment and form, and the present once a minute.
test('A list of timestamps works out each moment once, and the present once a minute, in the page language', async () => {
  const screen = await renderPage(linked => `
import { Timestamp } from ${JSON.stringify(join(linked, 'src', 'Timestamp', 'Timestamp'))};
// A formatting looks up its month name; reading the present formats with seconds, which month names never do.
const counts = globalThis.counts = { formatted: 0, present: 0 };
const canonical = Intl.getCanonicalLocales;
Intl.getCanonicalLocales = (...args) => (counts.formatted++, canonical(...args));
const toParts = Intl.DateTimeFormat.prototype.formatToParts;
Intl.DateTimeFormat.prototype.formatToParts = function (...args) { if (this.resolvedOptions().second) counts.present++; return toParts.apply(this, args); };
const moments = ['2026-11-14T09:42', '2026-11-13T18:30', '2025-12-19T16:00'];
export function render() {
  return <page>{Array.from({ length: 30 }, (_, i) => <Timestamp key={String(i)} value={moments[i % 3]} data-testid={'when-' + i} />)}</page>;
}
`, { now: Date.UTC(2026, 10, 14, 10, 5), env: { timeZone: 'UTC' } });
  const { counts } = screen.host;
  const shown = () => [0, 1, 2, 27].map(index => screen.getByTestId(`when-${index}`).text);
  assert.deepEqual(shown(), ['23 minutes ago', 'Yesterday, 6:30 PM', '19 December 2025', '23 minutes ago']);
  assert.deepEqual({ ...counts }, { formatted: 6, present: 1 }, 'three moments in two forms, one present');
  screen.advance(60_000);
  assert.deepEqual(shown(), ['24 minutes ago', 'Yesterday, 6:30 PM', '19 December 2025', '24 minutes ago']);
  assert.deepEqual({ ...counts }, { formatted: 9, present: 2 }, 'a tick asks again only for the relative words');
  screen.rerender({ env: { timeZone: 'UTC', language: 'zh-CN' } });
  assert.deepEqual(shown(), ['24分钟前', '昨天 下午6:30', '2025年12月19日', '24分钟前']);
});

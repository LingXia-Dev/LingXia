import assert from 'node:assert/strict';
import { test } from 'node:test';
import { render } from '@lingxia/view/testing';
import { clearInTurn, clearingCalls } from '../shared/clearing.ts';

const baseData = {
  rows: [], shown: 0, hasMore: false, total: 1, now: '', today: '', yesterday: '', query: '', loading: false,
  clearingLimits: { allTimeOnly: true, keepsOfflineData: true, keepsServerPasswords: true, includesAppPages: true },
};

async function openDialog(clearingLimits: object | null = baseData.clearingLimits, failures: (string[] | Promise<string[]>)[] = []) {
  const calls: unknown[] = [];
  const nothing = async () => null;
  const screen = await render('pages/history/index.tsx', {
    data: { ...baseData, clearingLimits },
    actions: {
      search: nothing, loadMore: nothing, removeEntry: nothing, openUrl: nothing, openClear: nothing,
      clearBrowsingData: async (input: unknown) => { calls.push(input); return { message: 'Cleared', failed: (await failures.shift()) ?? [] }; },
    },
  });
  screen.click(screen.getByTestId('history-clear-data'));
  await screen.settle();
  const box = (name: string) => screen.getByRole('checkbox', { name });
  return {
    screen,
    box,
    range: () => screen.getByTestId('clear-data-range'),
    shows: (id: string) => screen.queryByTestId(`clear-data-${id}`) !== null,
    async clear() {
      screen.click(screen.getByTestId('clear-data-confirm'));
      await screen.settle();
      return calls.at(-1);
    },
  };
}

test('where only all time can be cleared, the history keeps its range and the rest says what it takes', async () => {
  const { screen, box, range, shows, clear } = await openDialog();
  assert.equal(box('Cached images and files').checked, false);
  assert.ok(!shows('whole') && !shows('apps') && !shows('offline'));

  screen.toggle(box('Cookies and site data'), true);
  assert.ok(shows('whole') && shows('apps') && shows('offline') && shows('passwords'));
  assert.equal(range().disabled, false, 'the range is still that of the history');
  assert.deepEqual(await clear(), [
    { timeRange: 'last24Hours', history: true, cache: false, siteData: false },
    { timeRange: 'allTime', history: false, cache: false, siteData: true },
  ]);
});

test('without the history, only all time is left to choose', async () => {
  const { screen, box, range, clear } = await openDialog();
  screen.toggle(box('Cookies and site data'), true);
  screen.toggle(box('Browsing history'), false);
  assert.equal(range().disabled, true);
  assert.deepEqual(await clear(), [{ timeRange: 'allTime', history: false, cache: false, siteData: true }]);
});

test('an engine that keeps to a range gets it for every kind', async () => {
  const { box, range, shows, clear } = await openDialog({ allTimeOnly: false, keepsOfflineData: false, keepsServerPasswords: false, includesAppPages: false });
  assert.equal(box('Cached images and files').checked, true);
  assert.ok(!range().disabled && !shows('whole') && !shows('apps') && !shows('offline'));
  assert.deepEqual(await clear(), [
    { timeRange: 'last24Hours', history: true, cache: false, siteData: false },
    { timeRange: 'last24Hours', history: false, cache: true, siteData: false },
  ]);
});

test('what could not be cleared is named and the dialog stays until it is', async () => {
  const { screen, box, shows, clear } = await openDialog(undefined, [['siteData']]);
  screen.toggle(box('Cookies and site data'), true);
  await clear();
  assert.ok(shows('confirm') && shows('failed-siteData'));
  assert.ok(!shows('failed-history'), 'the history went');
  await clear();
  assert.ok(!shows('confirm'), 'closed once everything went');
});

test('passwords that stay are told where offline data does not', async () => {
  const { screen, box, shows } = await openDialog({ allTimeOnly: false, keepsOfflineData: false, keepsServerPasswords: true, includesAppPages: false });
  assert.ok(!shows('passwords'), 'only with the site data');
  screen.toggle(box('Cookies and site data'), true);
  assert.ok(shows('passwords') && !shows('offline'));
});

test('nothing closes the dialog while it clears, so a late failure is told in it', async () => {
  let answer: (failed: string[]) => void = () => {};
  const { screen, shows, clear } = await openDialog(undefined, [new Promise((resolve) => { answer = resolve; })]);
  const isLocked = () => screen.getByTestId('clear-data-cancel').disabled;
  assert.equal(isLocked(), false);
  await clear();
  assert.equal(isLocked(), true);
  screen.click(screen.getByTestId('clear-data-dialog-close'));
  await screen.settle();
  assert.ok(shows('confirm'), 'still open');
  answer(['history']);
  await screen.settle();
  assert.ok(shows('failed-history'));
  assert.equal(isLocked(), false);
  screen.click(screen.getByTestId('clear-data-cancel'));
  await screen.settle();
  assert.ok(!shows('confirm'));
});

test('one kind that fails keeps no other from going', async () => {
  const calls = clearingCalls(['history', 'cache', 'siteData'], 'lastHour', false);
  const cleared = await clearInTurn(calls, async ({ history, cache }) => {
    if (cache) throw new Error('no store');
    return { historyRemoved: history ? 2 : 0 };
  });
  assert.deepEqual(cleared, { historyRemoved: 2, failed: ['cache'] });
});

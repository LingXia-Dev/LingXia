import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createChannelMock, createLxMock, mount } from '@lingxia/logic/testing';
import { defaultEnv, render } from '@lingxia/view/testing';
import startPage, { recentSites, type FocusMessage } from '../pages/start/index.ts';

type Watch = (event: any) => unknown;

/** The browser's routes as the start page calls them, recording each call and replaying watches. */
function fakeNative(options: { granted?: boolean; navigate?: (input: { tabId: string; input: string }) => unknown } = {}) {
  const calls: Array<[string, unknown]> = [];
  const watches = new Map<string, Watch>();
  const call = (route: string, answer: (input: any) => unknown = () => ({})) => async (input?: unknown) => {
    calls.push([route, input]);
    return answer(input);
  };
  const watch = (route: string) => (onEvent: Watch) => {
    watches.set(route, onEvent);
    return () => watches.delete(route);
  };
  const native = {
    startPage: {
      watch: watch('startPage.watch'),
      watchBackground: watch('startPage.watchBackground'),
      claimFocus: call('startPage.claimFocus', () => ({ granted: options.granted ?? true })),
      navigate: call('startPage.navigate', (input) => options.navigate?.(input) ?? { url: input.input }),
      open: call('startPage.open'),
      openInNewTab: call('startPage.openInNewTab', () => ({ tabId: 'tab-2' })),
      chooseBackground: call('startPage.chooseBackground', () => ({ status: 'canceled' })),
      clearBackground: call('startPage.clearBackground', () => ({ veil: 0.3 })),
      setVeil: call('startPage.setVeil', (input) => ({ veil: input.veil })),
    },
    searchEngines: {
      watch: watch('searchEngines.watch'),
      setDefault: call('searchEngines.setDefault', (input) => ({ defaultId: input.id })),
    },
    bookmarks: {
      watch: watch('bookmarks.watch'),
      setPinned: call('bookmarks.setPinned'),
      rename: call('bookmarks.rename'),
      remove: call('bookmarks.remove'),
      add: call('bookmarks.add', () => ({ entry: { id: 'b9' } })),
    },
    history: {
      watch: watch('history.watch'),
      list: call('history.list', () => ({ entries: [] })),
      remove: call('history.remove'),
    },
    shell: {
      pins: call('shell.pins', () => ({ items: [], max: 12 })),
      siteIcons: call('shell.siteIcons', () => ({ icons: {} })),
    },
  };
  return {
    native,
    calls,
    /** The calls made to `route`, inputs only. */
    of: (route: string) => calls.filter(([name]) => name === route).map(([, input]) => input),
    emit: (route: string, event: unknown) => watches.get(route)?.(event),
  };
}

const lx = () => createLxMock({ app: { t: (key: string, args?: Record<string, unknown>) => (args ? `${key} ${JSON.stringify(args)}` : key) } } as never);

async function mountStart(fake: ReturnType<typeof fakeNative>) {
  (globalThis as { __lingxiaCreatePageNative?: unknown }).__lingxiaCreatePageNative = () => fake.native;
  return mount(startPage, { lx: lx(), leakedTimers: 'allow' });
}

test('a focus token is claimed once, and only a granted claim reaches the field', async () => {
  const fake = fakeNative();
  const page = await mountStart(fake);
  const line = createChannelMock<FocusMessage, never>();
  void page.actions.focusLine(undefined, line.channel);

  fake.emit('startPage.watch', { tabId: 'tab-1', dataMode: 'persistent' });
  await page.advance(0);
  assert.deepEqual(fake.of('startPage.claimFocus'), [], 'no token, no claim');
  assert.deepEqual(line.sent, []);

  fake.emit('startPage.watch', { tabId: 'tab-1', dataMode: 'persistent', focusToken: 'focus-1' });
  fake.emit('startPage.watch', { tabId: 'tab-1', dataMode: 'persistent', focusToken: 'focus-1' });
  await page.advance(0);
  assert.deepEqual(fake.of('startPage.claimFocus'), [{ tabId: 'tab-1', focusToken: 'focus-1' }]);
  assert.deepEqual(line.sent, [{ kind: 'focus' }]);
  await page.unmount();
});

test('a refused claim leaves focus alone', async () => {
  const fake = fakeNative({ granted: false });
  const page = await mountStart(fake);
  const line = createChannelMock<FocusMessage, never>();
  void page.actions.focusLine(undefined, line.channel);
  fake.emit('startPage.watch', { tabId: 'tab-1', dataMode: 'persistent', focusToken: 'focus-2' });
  await page.advance(0);
  assert.equal(fake.of('startPage.claimFocus').length, 1);
  assert.deepEqual(line.sent, []);
  await page.unmount();
});

test('a grant before the View opened its line reaches it when it opens', async () => {
  const fake = fakeNative();
  const page = await mountStart(fake);
  fake.emit('startPage.watch', { tabId: 'tab-1', dataMode: 'persistent', focusToken: 'focus-3' });
  await page.advance(0);
  const line = createChannelMock<FocusMessage, never>();
  void page.actions.focusLine(undefined, line.channel);
  assert.deepEqual(line.sent, [{ kind: 'focus' }]);
  await page.unmount();
});

test('Enter navigates this tab with the typed text, and refused words say why', async () => {
  const fake = fakeNative({
    navigate: ({ input }) => {
      if (input === 'not an address') throw Object.assign(new Error('refused'), { code: 'E_INVALID_ARG' });
      return { url: `https://${input}/` };
    },
  });
  const page = await mountStart(fake);
  fake.emit('startPage.watch', { tabId: 'tab-1', dataMode: 'persistent' });
  assert.equal(await page.actions.submit({ input: '  example.com ' }), null);
  assert.deepEqual(fake.of('startPage.navigate'), [{ tabId: 'tab-1', input: 'example.com' }]);
  assert.deepEqual(await page.actions.submit({ input: 'not an address' }), { problem: 'start.problem.addressOnly' });
  await page.unmount();
});

test('pins follow pinnedIds in order; Unpin, Rename and Remove reach the bookmarks', async () => {
  const fake = fakeNative();
  const page = await mountStart(fake);
  fake.emit('bookmarks.watch', {
    version: 1,
    groups: [],
    entries: [
      { id: 'a', url: 'https://a.example/', title: 'A' },
      { id: 'b', url: 'https://www.b.example/x', title: '' },
      { id: 'c', url: 'https://c.example/', title: 'C' },
    ],
    pinnedIds: ['c', 'b'],
  });
  assert.deepEqual(page.data.pins.map((pin) => [pin.id, pin.title]), [['c', 'C'], ['b', 'b.example']]);
  await page.actions.unpin({ id: 'c' });
  await page.actions.renamePin({ id: 'b', title: ' Bee ' });
  await page.actions.removeBookmark({ id: 'b' });
  assert.deepEqual(fake.of('bookmarks.setPinned'), [{ id: 'c', pinned: false }]);
  assert.deepEqual(fake.of('bookmarks.rename'), [{ id: 'b', title: 'Bee' }]);
  assert.deepEqual(fake.of('bookmarks.remove'), [{ id: 'b' }]);
  await page.unmount();
});

test('adding a pin past the limit says the limit the route reports', async () => {
  const fake = fakeNative();
  fake.native.bookmarks.setPinned = async () => {
    throw Object.assign(new Error('full'), { code: 'E_QUOTA', data: { max: 12 } });
  };
  const page = await mountStart(fake);
  assert.deepEqual(await page.actions.addPin({ title: '', url: 'ftp://x' }), { problem: 'start.problem.url' });
  assert.deepEqual(await page.actions.addPin({ title: 'X', url: 'https://x.example' }), { problem: 'start.problem.pinsFull {"max":12}' });
  await page.unmount();
});

test('recently visited is the latest distinct sites, each with all its visits', () => {
  const visit = (id: string, url: string, title = '') => ({ id, url, title, visitedAtMs: 0 });
  const { sites, ids } = recentSites([
    visit('1', 'https://www.a.example/one', 'One'),
    visit('2', 'https://b.example/', 'B'),
    visit('3', 'https://a.example/two', 'Two'),
    visit('4', 'lx://app/page'),
    visit('5', 'https://c.example/'),
  ], 2);
  assert.deepEqual(sites.map((site) => [site.host, site.title]), [['a.example', 'One'], ['b.example', 'B']]);
  assert.deepEqual(ids, { 'a.example': ['1', '3'], 'b.example': ['2'] });
});

test('a history change reads the newest visits again, once the burst settles', async () => {
  const fake = fakeNative();
  const page = await mountStart(fake);
  fake.emit('history.watch', { kind: 'snapshot', entries: [] });
  fake.emit('history.watch', { kind: 'upsert', entry: { id: '1', url: 'https://a.example/', title: 'A', visitedAtMs: 1 } });
  await page.advance(200);
  assert.deepEqual(fake.of('history.list'), [{ maxCount: 200 }]);
  await page.unmount();
});

test('choosing an engine sets the default; a dismissed picker changes nothing; the veil is stored', async () => {
  const fake = fakeNative();
  const page = await mountStart(fake);
  await page.actions.setEngine({ id: 'bing' });
  assert.deepEqual(fake.of('searchEngines.setDefault'), [{ id: 'bing' }]);
  assert.equal(page.data.defaultId, 'bing');
  assert.equal(await page.actions.choosePhoto(), null);
  assert.equal(page.data.photo, null);
  await page.actions.setVeil({ veil: 0.55 });
  assert.deepEqual(fake.of('startPage.setVeil'), [{ veil: 0.55 }]);
  await page.unmount();
});

// The View, rendered on the real runtime.

const site = (id: string, title: string) => ({ id, url: `https://${id}.example/`, title, host: `${id}.example` });
const baseData = {
  tabId: 'tab-1',
  ephemeral: false,
  engines: [
    { id: 'google', name: 'Google', host: 'google.com' },
    { id: 'bing', name: 'Bing', host: 'bing.com' },
  ],
  defaultId: 'google',
  pins: [site('c', 'Cee'), site('a', 'Ay')],
  pinMax: 12,
  recent: [site('r', 'Recent site')],
  recentIds: { 'r.example': ['1'] },
  photo: 'lx://userdata/start-page/a.jpg',
  veil: 0.3,
  loading: false,
};
const desktop = defaultEnv({ sizeClass: 'regular', pointer: 'fine', viewport: { width: 1200, height: 800 } });

function served() {
  const calls: Array<[string, unknown]> = [];
  const record = (name: string, answer: unknown = null) => async (input: unknown) => {
    calls.push([name, input]);
    return answer;
  };
  return {
    calls,
    actions: Object.fromEntries(
      ['submit', 'open', 'unpin', 'renamePin', 'removeBookmark', 'addPin', 'forgetSite', 'setEngine', 'manageEngines', 'choosePhoto', 'removePhoto', 'setVeil']
        .map((name) => [name, record(name)]),
    ),
    channels: { focusLine() {} },
  };
}

test('the field searches with the default engine and Enter submits what was typed', async () => {
  const serve = served();
  const screen = await render('pages/start/index.tsx', { data: baseData, env: desktop, actions: serve.actions, channels: serve.channels });
  const field = screen.getByTestId('start-search');
  assert.equal(screen.getByRole('textbox', { name: 'Search or enter address' }).testId, 'start-search');
  screen.fill(field, 'rust lang');
  screen.submit(field);
  await screen.settle();
  assert.deepEqual(serve.calls, [['submit', { input: 'rust lang' }]]);
  screen.rerender({ data: { ...baseData, defaultId: 'bing' } });
  assert.equal(screen.getByTestId('start-engine').name, 'Bing');
});

test('pins render in order, the add tile shows the limit when full, and recent is absent in an ephemeral tab', async () => {
  const serve = served();
  const screen = await render('pages/start/index.tsx', { data: baseData, env: desktop, actions: serve.actions, channels: serve.channels });
  const pins = screen.getAllByRole('button').filter((button) => button.testId?.match(/^start-pin-[a-z]+-open$/));
  assert.deepEqual(pins.map((pin) => pin.name), ['Cee', 'Ay']);
  assert.ok(screen.queryByTestId('start-recent'));
  screen.rerender({ data: { ...baseData, ephemeral: true, pinMax: 2 } });
  assert.equal(screen.queryByTestId('start-recent'), null);
  assert.equal(screen.getByTestId('start-pin-add').disabled, true);
  assert.equal(screen.getByTestId('start-pin-add').text, '2 pinned');
});

test('the veil previews at once and is stored once per drag, as it is let go', async () => {
  const serve = served();
  const screen = await render('pages/start/index.tsx', { data: baseData, env: desktop, actions: serve.actions, channels: serve.channels });
  screen.click(screen.getByRole('button', { name: 'Customize' }));
  screen.slide(screen.getByTestId('start-veil'), 60);
  assert.equal(screen.getByTestId('start-veil').value, 60, 'the held value shows before it is stored');
  await screen.settle();
  assert.deepEqual(serve.calls.filter(([name]) => name === 'setVeil'), [['setVeil', { veil: 0.6 }]]);
  screen.rerender({ data: { ...baseData, veil: 0.6 } });
  assert.equal(screen.getByTestId('start-veil').value, 60);
});

test('on a phone, Customize is a sheet inside the page, and Back closes it first', async () => {
  const serve = served();
  const screen = await render('pages/start/index.tsx', { data: baseData, env: defaultEnv(), actions: serve.actions, channels: serve.channels });
  screen.click(screen.getByRole('button', { name: 'Customize' }));
  assert.ok(screen.getByRole('dialog', { name: 'Customize' }));
  assert.equal(screen.escape('back'), true, 'Back closed the sheet');
  assert.equal(screen.queryByRole('dialog'), null);
  assert.equal(screen.escape('back'), false, 'with the sheet gone Back leaves the page to the host');
});

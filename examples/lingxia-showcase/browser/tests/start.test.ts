import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createChannelMock, createLxMock, mount } from '@lingxia/logic/testing';
import { defaultEnv, render } from '@lingxia/view/testing';
import startPage, { recentSites, type FocusMessage } from '../pages/start/index.ts';
import { addEngine, isValidTemplate, readEngines, regionOf, removeEngine, searchUrl, setDefaultEngine } from '../logic/engines.ts';

type Watch = (event: any) => unknown;

/** The browser's routes as the start page calls them, recording each call and replaying watches. */
function fakeNative(options: { granted?: boolean; resolve?: (input: { input: string }) => unknown } = {}) {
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
    tabs: {
      watchActive: watch('tabs.watchActive'),
      claimFocus: call('tabs.claimFocus', () => ({ granted: options.granted ?? true })),
      open: call('tabs.open', (input) => ({ tabId: input.tabId ?? 'tab-2' })),
    },
    addressBar: {
      resolve: call('addressBar.resolve', (input) => options.resolve?.(input) ?? { kind: 'address', url: `https://${input.input}/` }),
      setActions: call('addressBar.setActions'),
      watchActionPresses: watch('addressBar.watchActionPresses'),
    },
    history: {
      watch: watch('history.watch'),
      list: call('history.list', () => ({ entries: [] })),
      remove: call('history.remove'),
    },
    shell: {
      pins: call('shell.pins', () => ({ items: [], max: 8 })),
      watchPins: watch('shell.watchPins'),
      pinSite: call('shell.pinSite', (input) => ({ item: { kind: 'site', id: 's9', url: input.url, title: input.title ?? input.url }, items: [], max: 8 })),
      updateSitePin: call('shell.updateSitePin'),
      unpin: call('shell.unpin'),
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

/** `lx.storage` over a map, as one launch of the lxapp keeps it. */
function memoryStorage(values = new Map<string, unknown>()) {
  return {
    values,
    get: async (key: string, options?: { decode?: (value: unknown) => unknown }) => {
      if (!values.has(key)) return undefined;
      const value = structuredClone(values.get(key));
      return options?.decode ? options.decode(value) : value;
    },
    set: async (key: string, value: unknown) => { values.set(key, structuredClone(value)); },
    delete: async (key: string) => { values.delete(key); },
  };
}

/** `lx.fs` over a set of kept paths, logging what it does. */
function memoryFs(calls: Array<[string, unknown]>, kept = new Set<string>()) {
  return {
    kept,
    userData: 'lx://userdata',
    file: (path: string) => ({ exists: async () => kept.has(path) }),
    rename: async (path: string, options: { to: string }) => { calls.push(['rename', [path, options.to]]); kept.add(options.to); },
    remove: async (path: string) => { calls.push(['remove', path]); kept.delete(path); },
  };
}

const t = (key: string, args?: Record<string, unknown>) => (args ? `${key} ${JSON.stringify(args)}` : key);
const lx = (extra: Record<string, unknown> = {}) => createLxMock({ app: { t }, storage: memoryStorage(), ...extra } as never);

async function mountStart(fake: ReturnType<typeof fakeNative>, options: { lx?: ReturnType<typeof lx>; params?: Record<string, string> } = {}) {
  (globalThis as { __lingxiaCreatePageNative?: unknown }).__lingxiaCreatePageNative = () => fake.native;
  return mount(startPage, { lx: options.lx ?? lx(), params: options.params, leakedTimers: 'allow' } as never);
}

const atStart = (focusToken?: string) => ({ tabId: 'tab-1', atStart: true, dataMode: 'persistent', ...(focusToken ? { focusToken } : {}) });

test('a focus token is claimed once, and only a granted claim reaches the field', async () => {
  const fake = fakeNative();
  const page = await mountStart(fake);
  const line = createChannelMock<FocusMessage, never>();
  void page.actions.focusLine(undefined, line.channel);

  fake.emit('tabs.watchActive', atStart());
  await page.advance(0);
  assert.deepEqual(fake.of('tabs.claimFocus'), [], 'no token, no claim');
  assert.deepEqual(line.sent, []);

  fake.emit('tabs.watchActive', atStart('focus-1'));
  fake.emit('tabs.watchActive', atStart('focus-1'));
  await page.advance(0);
  assert.deepEqual(fake.of('tabs.claimFocus'), [{ tabId: 'tab-1', focusToken: 'focus-1' }]);
  assert.deepEqual(line.sent, [{ kind: 'focus' }]);
  await page.unmount();
});

test('a refused claim leaves focus alone', async () => {
  const fake = fakeNative({ granted: false });
  const page = await mountStart(fake);
  const line = createChannelMock<FocusMessage, never>();
  void page.actions.focusLine(undefined, line.channel);
  fake.emit('tabs.watchActive', atStart('focus-2'));
  await page.advance(0);
  assert.equal(fake.of('tabs.claimFocus').length, 1);
  assert.deepEqual(line.sent, []);
  await page.unmount();
});

test('a grant before the View opened its line reaches it when it opens', async () => {
  const fake = fakeNative();
  const page = await mountStart(fake);
  fake.emit('tabs.watchActive', atStart('focus-3'));
  await page.advance(0);
  const line = createChannelMock<FocusMessage, never>();
  void page.actions.focusLine(undefined, line.channel);
  assert.deepEqual(line.sent, [{ kind: 'focus' }]);
  await page.unmount();
});

test('Enter opens an address in this tab, words search with the default engine, and other text says why', async () => {
  const fake = fakeNative({
    resolve: ({ input }) => {
      if (input === 'file:///etc/hosts') throw Object.assign(new Error('refused'), { code: 'E_INVALID_ARG' });
      return input.includes(' ') ? { kind: 'words' } : { kind: 'address', url: `https://${input}/` };
    },
  });
  const page = await mountStart(fake);
  fake.emit('tabs.watchActive', atStart());
  assert.equal(await page.actions.submit({ input: '  example.com ' }), null);
  assert.equal(await page.actions.submit({ input: 'rust lang' }), null);
  assert.deepEqual(fake.of('addressBar.resolve'), [{ input: 'example.com' }, { input: 'rust lang' }]);
  assert.deepEqual(fake.of('tabs.open'), [
    { tabId: 'tab-1', url: 'https://example.com/' },
    { tabId: 'tab-1', url: 'https://www.google.com/search?q=rust+lang' },
  ]);
  assert.deepEqual(await page.actions.submit({ input: 'file:///etc/hosts' }), { problem: 'start.problem.notAddress' });
  await page.unmount();
});

test('words from the address bar reach the entry page as its query, and their results open in that tab', async () => {
  const fake = fakeNative();
  const page = await mountStart(fake, { params: { search: 'rust lang', tabId: 'tab-7' } });
  await page.advance(0);
  assert.deepEqual(fake.of('tabs.open'), [{ tabId: 'tab-7', url: 'https://www.google.com/search?q=rust+lang' }]);
  assert.deepEqual(fake.of('history.list'), [], 'an unpresented search page reads nothing else');
  await page.unmount();
});

test('a tab that is not at its start is not this page\'s tab', async () => {
  const fake = fakeNative();
  const page = await mountStart(fake);
  fake.emit('tabs.watchActive', { tabId: 'tab-1', atStart: false, dataMode: 'persistent' });
  assert.equal(page.data.tabId, null);
  fake.emit('tabs.watchActive', atStart());
  assert.equal(page.data.tabId, 'tab-1');
  await page.unmount();
});

test('pins follow shell.watchPins in order; Unpin and Rename reach shell pin routes', async () => {
  const fake = fakeNative();
  const page = await mountStart(fake);
  fake.emit('shell.watchPins', {
    max: 8,
    items: [
      { kind: 'lxapp', key: 'app.chat' },
      { kind: 'site', id: 'c', url: 'https://c.example/', title: 'C' },
      { kind: 'site', id: 'b', url: 'https://www.b.example/x', title: '' },
    ],
  });
  assert.deepEqual(page.data.pins.map((pin) => [pin.id, pin.title]), [['c', 'C'], ['b', 'b.example']]);
  await page.actions.unpin({ id: 'c' });
  await page.actions.renamePin({ id: 'b', title: ' Bee ' });
  await page.actions.removeBookmark({ id: 'b' });
  assert.deepEqual(fake.of('shell.unpin'), [{ kind: 'site', id: 'c' }, { kind: 'site', id: 'b' }]);
  assert.deepEqual(fake.of('shell.updateSitePin'), [{ id: 'b', title: 'Bee' }]);
  await page.unmount();
});

test('adding a pin past the limit says the limit the route reports', async () => {
  const fake = fakeNative();
  fake.native.shell.pinSite = async () => {
    throw Object.assign(new Error('full'), { code: 'SHELL_PIN_LIMIT', data: { max: 8 } });
  };
  const page = await mountStart(fake);
  assert.deepEqual(await page.actions.addPin({ title: '', url: 'ftp://x' }), { problem: 'start.problem.url' });
  assert.deepEqual(await page.actions.addPin({ title: 'X', url: 'https://x.example' }), { problem: 'start.problem.pinsFull {"max":8}' });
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

test('choosing an engine sets the default; a dismissed picker changes nothing; the veil is stored and clamped', async () => {
  const fake = fakeNative();
  const storage = memoryStorage();
  const page = await mountStart(fake, { lx: lx({ storage, pick: { media: async () => ({ status: 'canceled' }) } }) });
  await page.actions.setEngine({ id: 'bing' });
  assert.equal(page.data.defaultId, 'bing');
  assert.equal((storage.values.get('searchEngines') as { defaultId: string }).defaultId, 'bing');
  assert.equal(await page.actions.choosePhoto(), null);
  assert.equal(page.data.photo, null);
  await page.actions.setVeil({ veil: 0.55 });
  assert.deepEqual(storage.values.get('startPageBackground'), { photo: null, veil: 0.55 });
  await page.actions.setVeil({ veil: 3 });
  assert.equal(page.data.veil, 0.8);
  await page.unmount();
});

test('a chosen photo is bounded, kept in user data and replaces the last one; a huge one is refused before decoding', async () => {
  const fake = fakeNative();
  const storage = memoryStorage();
  const calls: Array<[string, unknown]> = [];
  let size = { width: 4000, height: 3000 };
  const page = await mountStart(fake, {
    lx: lx({
      storage,
      pick: { media: async () => ({ status: 'ok', files: [{ path: 'lx://temp/picked', name: 'a.heic', size: 1, type: 'image/heic' }] }) },
      media: {
        imageInfo: async () => ({ ...size, type: 'image/heic', path: 'lx://temp/picked' }),
        compressImage: async (path: string, options: unknown) => { calls.push(['compress', options]); return { path: 'lx://temp/small' }; },
      },
      fs: memoryFs(calls),
    }),
  });
  await page.advance(0);
  assert.equal(await page.actions.choosePhoto(), null);
  const first = page.data.photo;
  assert.match(first ?? '', /^lx:\/\/userdata\/start-page\/.+\.jpg$/);
  assert.deepEqual(calls[0], ['compress', { quality: 85, maxWidth: 2560, maxHeight: 2560 }]);
  assert.deepEqual(calls[1], ['rename', ['lx://temp/small', first]]);
  await page.advance(5);
  await page.actions.choosePhoto();
  assert.notEqual(page.data.photo, first);
  assert.deepEqual(calls.at(-1), ['remove', first], 'the photo it replaced is deleted');
  size = { width: 10000, height: 5000 };
  const before = calls.length;
  assert.deepEqual(await page.actions.choosePhoto(), { problem: 'start.problem.photoTooLarge' });
  assert.equal(calls.length, before, 'nothing decoded or kept');
  const last = page.data.photo;
  await page.actions.removePhoto();
  assert.equal(page.data.photo, null);
  assert.deepEqual(calls.at(-1), ['remove', last], 'a cleared photo is deleted');
  assert.equal(storage.values.has('startPageBackground'), false, 'the default background keeps no key');
  await page.unmount();
});

test('a kept photo that is gone is forgotten, and its key with it', async () => {
  const fake = fakeNative();
  const storage = memoryStorage(new Map([['startPageBackground', { photo: 'lx://userdata/start-page/gone.jpg', veil: 0.35 }]]));
  const page = await mountStart(fake, { lx: lx({ storage, fs: memoryFs([]) }) });
  await page.advance(0);
  assert.equal(page.data.photo, null);
  assert.equal(storage.values.has('startPageBackground'), false);
  await page.unmount();
});

test('the first run picks the region\'s engine and keeps it; custom engines are checked, bounded and removable', async () => {
  const { setLx } = await import('@lingxia/logic/testing');
  const storage = memoryStorage();
  setLx(createLxMock({ storage } as never));
  assert.equal((await readEngines(() => 'CN')).defaultId, 'baidu');
  assert.equal((await readEngines(() => 'DE')).defaultId, 'baidu', 'a later region does not move the choice');
  const fresh = memoryStorage();
  setLx(createLxMock({ storage: fresh } as never));
  assert.equal((await readEngines(() => undefined)).defaultId, 'google');
  assert.equal(await addEngine(' ', 'https://mine.example/?q=%s'), 'name');
  assert.equal(await addEngine('Mine', 'http://mine.example/?q=%s'), 'template');
  const mine = await addEngine('Mine', 'https://mine.example/s/%s');
  assert.ok(typeof mine === 'object' && !mine.builtIn);
  assert.deepEqual(await addEngine('Again', 'https://mine.example/s/%s'), mine, 'one engine per template');
  await setDefaultEngine(mine.id);
  assert.equal((await removeEngine(mine.id)).defaultId, 'google', 'removing the default falls back');
  assert.equal((await removeEngine('google')).items.some((item) => item.id === 'google'), true, 'built-in engines stay');
  for (let index = 0; index < 16; index += 1) await addEngine('Many', `https://many.example/${index}?q=%s`);
  assert.equal(await addEngine('Late', 'https://late.example/?q=%s'), 'full');
});

test('a template is one %s in the path or query of an https URL, and the words are encoded for where it sits', () => {
  assert.ok(isValidTemplate('https://search.example/?q=%s'));
  assert.ok(isValidTemplate('https://search.example/find/%s/all'));
  for (const template of [
    'https://search.example/?q=',
    'https://search.example/?q=%s&r=%s',
    'https://%s.example/',
    'https://search.example/#%s',
    'http://search.example/?q=%s',
    'https://me:pw@search.example/?q=%s',
    'https://me@search.example/?q=%s',
    'javascript:alert(%s)',
    'search.example/?q=%s',
    `https://search.example/?q=%s&pad=${'a'.repeat(2048)}`,
  ]) assert.equal(isValidTemplate(template), false, template);
  assert.equal(searchUrl('https://search.example/?q=%s&t=web', ' a b/c&d '), 'https://search.example/?q=a+b%2Fc%26d&t=web');
  assert.equal(searchUrl('https://search.example/find/%s', 'a b/c'), 'https://search.example/find/a%20b%2Fc');
  assert.equal(searchUrl('https://search.example/?q=%s', '日本'), 'https://search.example/?q=%E6%97%A5%E6%9C%AC');
  assert.equal(regionOf('zh-Hans-CN'), 'CN');
  assert.equal(regionOf('en_us'), 'US');
  assert.equal(regionOf('zh-Hans'), undefined);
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

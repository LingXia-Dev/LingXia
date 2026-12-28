// The Mock tab of the Runner's Inspector: what it shows of a dev session, and what each press asks for.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';
import { render } from '@lingxia/view/testing';

const root = fileURLToPath(new URL('../../../crates/lingxia/inspector', import.meta.url));
const page = `${root}/pages/inspector/index.tsx`;

const session = {
  whole: 'mixed',
  rest: 'real',
  apps: [{
    appid: 'shop',
    rest: 'real',
    selection: "all — from mocks/config.json · live: none 'GET **/cart'",
    http: [
      { key: 'GET **/cart', hits: 2, selected: 'real' },
      { key: 'GET **/cart/1', hits: 0, selected: 'mock', hiddenBy: 'GET **/cart/*' },
    ],
    native: [{ key: 'native notes.list', hits: 0, selected: 'mock' }],
    unhandled: [{ method: 'GET', url: 'https://h/offers', key: 'GET **/offers', count: 2, last: '12:01:03' }],
    errors: [{ key: 'GET **/cart', message: 'mocks/cart.ts:12: TypeError: x', count: 1, last: '12:01:04' }],
    since: '12:00:00',
    reason: 'load',
  }],
  functions: { mocked: 1, total: 2, rows: [{ key: 'orders.submit', hits: 3, selected: 'mock' }] },
  scenario: null,
  scenarios: [
    { name: 'wifi', file: 'wifi', group: 'Network', about: 'Wi-Fi', active: false },
    { name: 'wifi:b', file: 'wifi', variant: 'b', about: 'Net B', active: true },
    { name: 'broken', error: 'not valid JSON' },
  ],
  testRun: false,
  changing: false,
  blocked: false,
  rulesLeft: null,
  loadErrors: [],
};

async function mockTab(change = {}, mock = {}) {
  return inspector('mock', {
    phase: 'ready', note: null, pending: null, error: null, restart: false, stale: false,
    scenariosNote: null,
    session: { ...session, ...change }, ...mock,
  });
}

async function inspector(tab, mock) {
  const asked = [];
  const action = (name) => (params) => {
    asked.push([name, params]);
    return { ok: true };
  };
  const names = ['setNetFilter', 'setTab', 'clearActive', 'selectMock', 'useScenario', 'clearScenario', 'resetMocks',
    'reloadMockApp', 'openScenarioEntry', 'setMockRestart', 'dismissMockError', 'copyText'];
  const screen = await render(page, {
    data: { tab, mock },
    actions: Object.fromEntries(names.map((name) => [name, action(name)])),
  }, { root, messages: null });
  return { screen, asked, button: (name) => screen.getByRole('button', { name }) };
}

test('a press asks for exactly one change, named by its target', async () => {
  const { screen, asked, button } = await mockTab();
  for (const name of ['GET **/cart: Mock', 'native notes.list: Real', 'orders.submit: Real',
    'All apps: Mock', 'Reset mocks', 'Use scenario wifi', 'Reload app', 'Copy key GET **/offers',
    // Selected already.
    'GET **/cart: Real', 'native notes.list: Mock', 'Auto-reload app']) {
    screen.click(button(name));
  }
  await screen.settle();
  assert.deepEqual(asked, [
    ['selectMock', { mode: 'all', target: 'GET **/cart' }],
    ['selectMock', { mode: 'none', target: 'native notes.list' }],
    ['selectMock', { mode: 'none', target: 'orders.submit' }],
    ['selectMock', { mode: 'all' }],
    ['resetMocks', undefined],
    ['useScenario', { name: 'wifi' }],
    ['reloadMockApp', undefined],
    ['copyText', { text: '"GET **/offers"', label: 'Copied handler key' }],
    ['setMockRestart', { restart: true }],
  ]);
});

test('it says what did not answer, what failed and what never can', async () => {
  const { screen } = await mockTab();
  assert.ok(screen.getByText(/No handler answered 2×, last at 12:01:03. Add the key "GET \*\*\/offers"/));
  assert.ok(screen.getByText('mocks/cart.ts:12: TypeError: x'));
  assert.ok(screen.getByText(/^Never answers: GET \*\*\/cart\/\* comes first/));
  assert.ok(screen.getByText('1/2 mocked'));
  assert.ok(screen.getByText('broken · not valid JSON'));
  assert.equal(screen.queryByRole('button', { name: 'Use scenario broken' }), null);
});

test('nothing can be changed during a test run or another change', async () => {
  for (const [change, mock, text] of [
    [{ testRun: true }, {}, /^A test run is active/],
    [{ changing: true }, {}, 'Another change is in progress…'],
    [{}, { pending: 'Everything → real' }, 'Everything → real…'],
    [{}, { stale: true }, 'Reading the selection…'],
  ]) {
    const { screen, button } = await mockTab(change, mock);
    assert.ok(screen.getByText(text));
    for (const name of ['All apps: Mock', 'GET **/cart: Mock', 'Reset mocks', 'Use scenario wifi']) {
      assert.equal(button(name).disabled, true, name);
    }
  }
});

test('a mixed handler is discoverable from both selection filters', async () => {
  const { screen, button } = await mockTab({
    apps: [{ ...session.apps[0], http: [{ key: 'POST **/orders', hits: 0, selected: 'mixed' }] }],
  });
  for (const filter of ['Real', 'Mocked']) {
    screen.click(button(`Filter handlers: ${filter}`));
    await screen.settle();
    assert.ok(button('POST **/orders: Mock'));
    assert.ok(screen.getByText(/^Mixed · Another rule may/));
  }
});

test('filters narrow their own lists without hiding errors or changing the selection', async () => {
  const { screen, button, asked } = await mockTab();
  assert.ok(screen.getByText('Mixed'));
  screen.fill(screen.getByRole('textbox', { name: 'Filter scenarios' }), 'NET B');
  screen.fill(screen.getByRole('textbox', { name: 'Filter handlers' }), 'notes');
  await screen.settle();
  assert.equal(screen.queryByRole('button', { name: 'Use scenario wifi' }), null);
  assert.ok(screen.getByText('Active'));
  assert.equal(screen.queryByRole('button', { name: 'GET **/cart: Mock' }), null);
  assert.ok(button('native notes.list: Real'));
  assert.ok(screen.getByText('mocks/cart.ts:12: TypeError: x'));
  assert.equal(screen.queryByText(/^HTTP calls fail/), null);
  assert.deepEqual(asked, []);
});

test('an installed scenario distinguishes waiting for requests from partial matches', async () => {
  const scenario = {
    label: 'home', appid: 'shop', suspended: false,
    rules: [{ index: 1, target: 'GET **/clients', hits: 0 }, { index: 2, target: 'GET **/events', hits: 0 }],
  };
  const waiting = await mockTab({ scenario });
  assert.ok(waiting.screen.getByText(/^Waiting for a matching call/));
  scenario.rules[0].hits = 3;
  const active = await mockTab({ scenario }, { restart: true });
  assert.ok(active.screen.getByText('3 matching calls'));
  assert.ok(active.screen.getByText(/Scenario rules take priority/));
  const reload = await mockTab({}, { restart: true });
  assert.ok(reload.screen.getByText(/Runner stays open/));
  const paused = await mockTab({ scenario: { ...scenario, suspended: true } });
  assert.equal(paused.screen.queryByText(/matching calls/), null);
});

test('a scenario on top shows what reached it, and a blocked network the way out', async () => {
  const { screen, asked, button } = await mockTab({
    blocked: false,
    scenario: {
      label: 'wifi:b', appid: 'shop', suspended: false,
      rules: [{ index: 1, target: 'GET **/w', hits: 1 }, { index: 2, target: 'function f' }],
    },
  }, { error: 'the companion exited' });
  assert.equal(screen.queryByText('GET **/w'), null);
  screen.click(button('Show rules'));
  await screen.settle();
  assert.ok(screen.getByText('GET **/w'));
  assert.ok(screen.getByText('Answers shop before the handlers'));
  assert.ok(screen.getByText('1 confirmed · 1 rule counts unavailable'));
  assert.ok(screen.getByText('?×'));
  screen.click(button('Clear scenario'));
  screen.click(button('Dismiss'));
  await screen.settle();
  assert.deepEqual(asked.map(([name]) => name), ['clearScenario', 'dismissMockError']);
});

test('what a clear left behind can be cleared again, and a list that cannot be read is not empty', async () => {
  const { screen, asked, button } = await mockTab(
    { rulesLeft: true, scenarios: null, apps: [], rest: 'mock' },
    { scenariosNote: 'The scenarios cannot be read: timed out' },
  );
  screen.click(button('Recover by clearing scenario'));
  await screen.settle();
  assert.deepEqual(asked, [['clearScenario', undefined]]);
  assert.ok(screen.getByText('The scenarios cannot be read: timed out'));
  assert.equal(screen.queryByText(/^None yet/), null);
  assert.ok(screen.getByText(/^HTTP calls fail while they are mocked/));
});

test('an app without HTTP handlers is told that its mocked calls fail', async () => {
  const fails = /^HTTP calls fail: they are mocked/;
  const app = { ...session.apps[0], http: [] };
  const { screen: real } = await mockTab({ apps: [app] });
  assert.equal(real.queryByText(fails), null);
  const { screen: mocked } = await mockTab({ apps: [{ ...app, rest: 'mock' }], rulesLeft: 'unknown' });
  assert.ok(mocked.getByText(fails));
  assert.ok(mocked.getByText(/may still answer: the companion does not say/));
});

test('a mocks/ that does not load says so, and what answers instead', async () => {
  const loadErrors = [{ appid: 'shop', error: 'mocks/index.ts: 2:16: Unexpected token' }];
  const { screen: kept } = await mockTab({ loadErrors });
  assert.ok(kept.getByText('mocks/ of shop does not load, so what loaded before answers: mocks/index.ts: 2:16: Unexpected token'));
  const { screen: none } = await mockTab({ loadErrors, apps: [] });
  assert.ok(none.getByText('mocks/ of shop does not load: mocks/index.ts: 2:16: Unexpected token'));
  assert.equal(none.queryByText('No mock handlers are loaded'), null);
});

test('without a companion there are no Functions, and one that cannot tell says why', async () => {
  const { screen } = await mockTab({ functions: null });
  assert.equal(screen.queryByText('Functions'), null);
  const { screen: old } = await mockTab({ functions: { unavailable: 'the companion does not switch mocks' } });
  assert.ok(old.getByText('the companion does not switch mocks'));
});

test('outside a dev session it says how to start one, and a host without one has no tab', async () => {
  const { screen, asked } = await mockTab({}, { phase: 'offline', note: 'Start one with `lingxia dev`.', session: null, error: 'the app disconnected' });
  assert.ok(screen.getByText('the app disconnected'), 'a change that failed stays visible');
  assert.ok(screen.getByText('No dev session'));
  // Clearing the logs is the other tabs' key.
  assert.equal(screen.command('Mod+K'), false);
  assert.deepEqual(asked, []);
  const { screen: host } = await inspector('console', null);
  assert.equal(host.queryByRole('button', { name: 'Mock' }), null);
  assert.equal(host.command('Mod+3'), false);
  // The tab it was left on in a host with one.
  const { screen: left } = await inspector('mock', null);
  assert.ok(left.getByRole('textbox', { name: 'Filter network requests' }));
});

test('preview is local, a static scenario stays active and only a stateful one resets', async () => {
  const scenario = { label: 'wifi:b', rules: [{ index: 1, hits: 1, installed: false }] };
  const { screen, button, asked } = await mockTab({ scenario });
  screen.click(button('Preview scenario wifi'));
  await screen.settle();
  assert.ok(screen.getByText('Wi-Fi'));
  assert.ok(screen.getByText(/All rules used up/));
  assert.equal(screen.queryByRole('button', { name: 'Reset state' }), null);
  assert.equal(screen.queryByRole('button', { name: 'Use scenario wifi:b' }), null);
  assert.deepEqual(asked, []);
  const stateful = await mockTab({ scenario: { ...scenario, installedMs: 12, preview: {
    stateful: true, entries: [{ label: 'Map', page: 'map' }],
  } } });
  stateful.screen.click(stateful.button('Open Map'));
  stateful.screen.click(stateful.button('Reset state'));
  await stateful.screen.settle();
  assert.deepEqual(stateful.asked, [
    ['openScenarioEntry', { installedMs: 12, page: 'map' }],
    ['useScenario', { name: 'wifi:b', installedMs: 12, resetState: true }],
  ]);
});

test('network includes fallback requests since activation, scoped to the app', async () => {
  const { screen, button, asked } = await mockTab({
    scenario: { label: 'wifi:b', appid: 'shop', installedMs: 987, rules: [] },
  });
  screen.click(button('Network since scenario activation'));
  await screen.settle();
  assert.deepEqual(asked, [
    ['setNetFilter', { reset: true, query: 'since:987 appid:shop' }],
    ['setTab', { tab: 'network' }],
  ]);
});

test('handler scopes separate traffic and issues without changing routing', async () => {
  const { screen, button, asked } = await mockTab();
  screen.click(button('Filter handlers: Used'));
  await screen.settle();
  assert.ok(button('GET **/cart: Mock'));
  assert.equal(screen.queryByRole('button', { name: 'native notes.list: Real' }), null);
  screen.click(button('Filter handlers: Errors'));
  await screen.settle();
  assert.ok(screen.getByText('mocks/cart.ts:12: TypeError: x'));
  assert.equal(screen.queryByText(/^No handler answered/), null);
  screen.click(button('Filter handlers: Unhandled'));
  await screen.settle();
  assert.ok(screen.getByText(/^No handler answered/));
  assert.equal(screen.queryByText('mocks/cart.ts:12: TypeError: x'), null);
  assert.deepEqual(asked, []);
});

test('a disk edit stays separate from the installed description and state', async () => {
  const { screen, button, asked } = await mockTab({
    scenario: { label: 'wifi:b', installedMs: 19, preview: { about: 'Old answer', stateful: true }, rules: [
      { index: 1, target: 'GET **/wifi', hits: 2, timesLeft: 1 },
      { index: 2, target: 'GET **/a', hits: 0, shadowedBy: 1 },
    ] },
    scenarios: [{ name: 'wifi:b', file: 'wifi', variant: 'b', active: true, changed: true, about: 'New answer' }],
  });
  assert.ok(screen.getByText('Old answer'));
  assert.equal(screen.queryByRole('button', { name: 'Reset state' }), null);
  screen.click(button('Show rules'));
  screen.click(button('Preview scenario wifi:b'));
  await screen.settle();
  assert.ok(screen.getByText('New answer'));
  assert.ok(screen.getByText(/Covered by #1/));
  assert.ok(screen.getByText(/1 left/));
  screen.click(button('Apply changes'));
  await screen.settle();
  assert.deepEqual(asked, [['useScenario', { name: 'wifi:b', installedMs: 19, resetState: false }]]);
});

test('group disclosure and search never apply a scenario', async () => {
  const { screen, button, asked } = await mockTab({ scenarios: [
    ...session.scenarios, { name: 'other:flight-mode', file: 'other', variant: 'flight-mode' },
  ] });
  const visible = () => screen.queryByRole('button', { name: 'Use scenario other:flight-mode' });
  assert.equal(visible(), null);
  screen.click(button('Scenario group other'));
  await screen.settle();
  assert.ok(visible());
  screen.click(button('Scenario group other'));
  await screen.settle();
  assert.equal(visible(), null);
  screen.fill(screen.getByRole('textbox', { name: 'Filter scenarios' }), 'flight mode');
  await screen.settle();
  assert.ok(visible());
  assert.deepEqual(asked, []);
});

test('a blocked transition offers recovery instead of stale active actions', async () => {
  const { screen, asked, button } = await mockTab({ blocked: true, scenario: {
    label: 'wifi:b', installedMs: 111, preview: { entries: [{ page: 'map', label: 'Map' }] }, rules: [],
  } });
  assert.equal(screen.queryByRole('button', { name: 'Open Map' }), null);
  screen.click(button('Recover by clearing scenario'));
  await screen.settle();
  assert.deepEqual(asked, [['clearScenario', undefined]]);
});

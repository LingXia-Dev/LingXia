import { test } from 'node:test';
import assert from 'node:assert/strict';
import { bundlePage, mountPage } from './page-harness.mjs';

const source = bundlePage('../lxapp/pages/api/index.ts');
const WEBSITE = 'https://www.deepseek.com/';

function fixture({ choice = null, confirm = false, fail } = {}) {
  const calls = [];
  const record = name => async (...args) => {
    calls.push([name, ...structuredClone(args)]);
    if (fail === name) throw Object.assign(new Error('unavailable'), { code: 'E_UNAVAILABLE' });
  };
  const lx = {
    app: { t: key => key },
    host: { info: { formFactor: 'phone' } },
    control: { exit: record('exit') },
    nav: { go: record('go'), open: (...args) => ({ opened: record('open')(...args) }) },
    openExternal: record('external'),
    ui: {
      actionSheet: async () => (choice ? { status: 'selected', id: choice } : { status: 'canceled' }),
      confirm: async () => confirm,
    },
  };
  return { page: mountPage(source, { lx }), calls };
}

test('each website destination opens the page there, and a cancel opens nothing', async () => {
  const expected = {
    self: [['go', { url: WEBSITE }]],
    aside: [['open', { url: WEBSITE }, { placement: 'aside' }]],
    external: [['external', WEBSITE]],
  };
  for (const choice of ['self', 'aside', 'external', null]) {
    const { page, calls } = fixture({ choice });
    await page.openWebsite();
    assert.deepEqual(calls, choice ? expected[choice] : [], String(choice));
  }
});

test('a failed open rejects so the View can say why', async () => {
  const { page } = fixture({ choice: 'external', fail: 'external' });
  await assert.rejects(page.openWebsite(), { code: 'E_UNAVAILABLE' });
  const app = fixture({ fail: 'go' });
  await assert.rejects(app.page.openApp({ app: 'liuli-gallery' }), { code: 'E_UNAVAILABLE' });
});

test('another app opens at the target the entry names', async () => {
  const { page, calls } = fixture();
  await page.openApp({ app: 'lingxia-showcase-web', page: 'chat' });
  assert.deepEqual(calls, [['go', { app: 'lingxia-showcase-web', page: 'chat' }]]);
});

test('the app exits only once the person confirms', async () => {
  const declined = fixture({ confirm: false });
  await declined.page.exitApp();
  assert.deepEqual(declined.calls, []);
  const confirmed = fixture({ confirm: true });
  await confirmed.page.exitApp();
  assert.deepEqual(confirmed.calls, [['exit']]);
});

test('each load of the tab is counted', () => {
  const { page } = fixture();
  page.onLoad({});
  page.onLoad({});
  assert.equal(page.data.loadCount, 2);
});

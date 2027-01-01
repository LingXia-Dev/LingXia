import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createLxMock, mount, setLx } from '../lxapp/node_modules/@lingxia/logic/testing.js';

setLx(createLxMock({ host: { info: { formFactor: 'mobile' } }, supports: () => true }));
const { default: apiPage } = await import('../lxapp/pages/api/index.ts');

const WEBSITE = 'https://www.deepseek.com/';

async function fixture({ choice = null, confirm = false, webview = true, fail } = {}) {
  const calls = [];
  const record = name => async (...args) => {
    calls.push([name, ...structuredClone(args)]);
    if (fail === name) throw Object.assign(new Error('unavailable'), { code: 'E_UNAVAILABLE' });
  };
  const lx = createLxMock({
    app: { t: key => key },
    host: { info: { formFactor: 'mobile' } },
    supports: feature => feature === 'webview' && webview,
    control: { exit: record('exit') },
    nav: { go: record('go'), open: (...args) => ({ opened: record('open')(...args) }) },
    openExternal: record('external'),
    ui: {
      actionSheet: async () => (choice ? { status: 'ok', id: choice } : { status: 'canceled' }),
      confirm: async () => confirm,
    },
  });
  const mounted = await mount(apiPage, { lx });
  return { mounted, calls };
}

test('each website destination opens the page there, and a cancel opens nothing', async () => {
  const expected = {
    self: [['go', { url: WEBSITE }]],
    aside: [['open', { url: WEBSITE }, { placement: 'aside' }]],
    external: [['external', WEBSITE]],
  };
  for (const choice of ['self', 'aside', 'external', null]) {
    const { mounted, calls } = await fixture({ choice });
    try {
      await mounted.actions.openWebsite();
      assert.deepEqual(calls, choice ? expected[choice] : [], String(choice));
    } finally {
      await mounted.unmount();
    }
  }
});

test('a website opens outside the app where there is no WebView', async () => {
  const { mounted, calls } = await fixture({ choice: 'self', webview: false });
  try {
    await mounted.actions.openWebsite();
    assert.deepEqual(calls, [['external', WEBSITE]]);
  } finally {
    await mounted.unmount();
  }
});

test('a failed open rejects so the View can say why', async () => {
  const external = await fixture({ choice: 'external', fail: 'external' });
  try {
    await assert.rejects(external.mounted.actions.openWebsite(), { code: 'E_UNAVAILABLE' });
  } finally {
    await external.mounted.unmount();
  }
  const app = await fixture({ fail: 'go' });
  try {
    await assert.rejects(app.mounted.actions.openApp({ app: 'liuli-gallery' }), { code: 'E_UNAVAILABLE' });
  } finally {
    await app.mounted.unmount();
  }
});

test('another app opens at the target the entry names', async () => {
  const { mounted, calls } = await fixture();
  try {
    await mounted.actions.openApp({ app: 'lingxia-showcase-web', page: 'chat' });
    assert.deepEqual(calls, [['go', { app: 'lingxia-showcase-web', page: 'chat' }]]);
  } finally {
    await mounted.unmount();
  }
});

test('the app exits only once the person confirms', async () => {
  const declined = await fixture({ confirm: false });
  try {
    await declined.mounted.actions.exitApp();
    assert.deepEqual(declined.calls, []);
  } finally {
    await declined.mounted.unmount();
  }
  const confirmed = await fixture({ confirm: true });
  try {
    await confirmed.mounted.actions.exitApp();
    assert.deepEqual(confirmed.calls, [['exit']]);
  } finally {
    await confirmed.mounted.unmount();
  }
});

test('loading the tab counts one load', async () => {
  const { mounted } = await fixture();
  try {
    assert.equal(mounted.data.loadCount, 1);
  } finally {
    await mounted.unmount();
  }
});

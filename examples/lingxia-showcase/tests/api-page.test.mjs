import assert from 'node:assert/strict';
import { test } from 'node:test';
import { renderPage } from './render-page.mjs';

test('the API menu routes a choice, recovers from failed navigation and confirms exit', async t => {
  const calls = [];
  const choices = [{ status: 'canceled' }, { status: 'ok', id: 'sheet' }];
  const answers = [false, true];
  const { screen, sync } = await renderPage(t, 'api', {
    host: { info: { formFactor: 'mobile' } },
    supports: feature => feature === 'webview',
    app: { t: key => key },
    nav: {
      async go(target) {
        calls.push(['go', target.app]);
        if (target.app === 'liuli-gallery') throw new Error('gallery unavailable');
      },
      open(target, options) {
        calls.push(['open', target.app, target.page, options.placement]);
        return { opened: Promise.resolve() };
      },
    },
    ui: { actionSheet: async () => choices.shift(), confirm: async () => answers.shift() },
    control: { exit: () => calls.push(['exit']) },
  });
  const click = async id => {
    screen.click(screen.getByTestId('api-' + id));
    await sync();
  };
  assert.equal(screen.queryByTestId('api-showcase-web'), null);
  await click('navigation-section');
  await click('showcase-web');
  assert.deepEqual(calls, []);
  await click('showcase-web');
  assert.deepEqual(calls, [['open', 'lingxia-showcase-web', 'chat', 'sheet']]);
  await click('liuli-gallery');
  assert.ok(screen.getByTestId('api-error'));
  await click('jinshu-showcase');
  assert.equal(screen.queryByTestId('api-error'), null);
  await click('huaping-showcase');
  assert.deepEqual(calls.slice(1), [['go', 'liuli-gallery'], ['go', 'jinshu-showcase'], ['go', 'huaping-showcase']]);
  await click('system-section');
  await click('exit');
  assert.equal(calls.length, 4);
  await click('exit');
  assert.deepEqual(calls.slice(4), [['exit']]);
  assert.equal(answers.length, 0);
});

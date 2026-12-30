import { expect, test } from '@lingxia/test';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { harmonyDevice } from '@lingxia/test/showcase/helpers/harmony-device.js';
import { waitForCurrentPage } from '@lingxia/test/showcase/helpers/page.js';

test('tapping the Harmony tab labels changes the visible page, selected tab and native title bar', {
  id: 'HARMONY-TAB-GESTURE-001', app: SHOWCASE_APP_ID, start: { page: 'home' },
  covers: ['app:tabBar', 'app:tabBar.presentation=immersive', 'page:navigationBar=none'],
  requires: { args: ['harmonyDevice'] }, reason: 'taps native Harmony labels through the system input path',
  timeout: 60_000,
}, async t => {
  const { app } = t;
  const device = harmonyDevice(t);
  const items = (await app.info()).tabBar?.items;
  function tab(names: string[]) {
    const item = items?.find(i => i.label && names.includes(i.label));
    if (!item?.label) throw new Error('missing native tab ' + names[0]);
    return { label: item.label, index: item.index };
  }
  const home = tab(['Home', '首页']);
  const api = tab(['API', '接口']);
  const states = [];
  for (const [page, next] of [['home', 'api'], ['api', 'home'], ['home', null]] as const) {
    const selected = page === 'home' ? home : api;
    await waitForCurrentPage(app, page);
    const root = app.view.testId(page + '-page');
    await expect(root).toBeVisible();
    await app.view.settled();
    await expect.poll(async () => (await app.info()).tabBar?.selectedIndex).toBe(selected.index);
    const info = await app.info();
    expect(info.tabBar?.effectiveVisible).toBe(true);
    expect(info.tabBar?.presentation).toBe('immersive');

    // The title and the tab can have identical text. The system tree puts the
    // title in a full-width row above the page and the tabs along its foot.
    const nodes = await device.nodes();
    const surface = nodes.find(n => n.type === 'XComponent');
    if (!surface) throw new Error('missing GPU page surface');
    const [left, top, right, bottom] = surface.bounds;
    const middle = (top + bottom) / 2;
    const labels = nodes.filter(n => n.type === 'Text' && n.bounds[1] > middle);
    const rows = nodes.filter(n => n.type === 'Row' && n.bounds[1] >= top &&
      n.bounds[3] < middle && n.bounds[0] <= left && n.bounds[2] >= right);
    expect(rows.length).toBe(page === 'api' ? 1 : 0);
    const title = rows.length ? nodes.find(n => n.type === 'Text' && n.text === api.label &&
      n.bounds[1] >= rows[0].bounds[1] && n.bounds[3] <= rows[0].bounds[3]) : undefined;
    if (page === 'api') {
      expect(info.navigationBar?.title).toBe(api.label);
      expect(title?.text).toBe(api.label);
      const scroll = await app.view.testId('page-scroll').boundingBox();
      const box = await root.boundingBox();
      expect(Math.abs(scroll.y + scroll.height - box.y - box.height)).toBeLessThanOrEqual(1);
    }
    const tabs = [home, api].map(item => {
      const matches = labels.filter(n => n.text === item.label);
      expect(matches.length).toBe(1);
      expect(matches[0].bounds[3]).toBeLessThanOrEqual(bottom);
      return matches[0];
    });
    states.push({ page, selected: info.tabBar?.selectedIndex, tabs, title, surface: surface.bounds });
    if (!next) break;
    const [x1, y1, x2, y2] = tabs[next === 'home' ? 0 : 1].bounds;
    await t.step('chrome.tap ' + next, () => device.click(Math.round((x1 + x2) / 2), Math.round((y1 + y2) / 2)));
  }
  await t.attach('native-tab-states', states);
});

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample, renderPage } from '../testing/harness.mjs';
// Wire props arrive decoded, built in the page's realm; this copies them into the test's.
const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));

const indicator = screen => screen.queryAll(node => node.props.widthPercent !== undefined)[0];

test('Sections: one named tab list; the chosen tab is selected and names the panel', async () => {
  const screen = await renderExample('Tabs/Tabs', 'Sections');
  assert.equal(screen.getByTestId('project').props.ariaLabel, 'Project');
  const overview = screen.getByTestId('project-overview');
  assert.equal(overview.tag, 'button');
  assert.equal(overview.props.role, 'tab');
  assert.equal(overview.props.ariaSelected, 1);
  assert.equal(screen.getByTestId('project-panel').props.ariaLabel, 'Overview');
  screen.press(screen.getByTestId('project-activity'));
  assert.equal(screen.getByTestId('project-activity').props.ariaSelected, 1);
  assert.equal(screen.getByTestId('project-overview').props.ariaSelected, 0);
  assert.equal(screen.getByTestId('project-panel').props.ariaLabel, 'Activity');
  screen.getByText('Ana edited “Q3 plan” and two others today.');
});

test('Sections: the indicator is one tab wide and moves by its own width per tab', async () => {
  const screen = await renderExample('Tabs/Tabs', 'Sections');
  assert.equal(Math.round(indicator(screen).props.widthPercent), 33);
  assert.deepEqual(wire(indicator(screen).props.transform).translate, ['0%', 0]);
  screen.press(screen.getByTestId('project-members'));
  assert.deepEqual(wire(indicator(screen).props.transform).translate, ['200%', 0]);
});

test('StateDisabled: a disabled tab stays in the row but cannot be chosen', async () => {
  const screen = await renderExample('Tabs/Tabs', 'StateDisabled');
  const billing = screen.queryAll(node => node.props.elementId?.endsWith('-billing'))[0];
  assert.equal(billing.props.enabled, 0);
  assert.equal(billing.props.onClick, undefined);
});

test('Fitted: tabs keep their labels whole in a row that scrolls; the indicator sits under the chosen tab once the tabs before it are measured', async () => {
  const screen = await renderExample('Tabs/Tabs', 'Fitted');
  const list = () => screen.getByTestId('settings');
  assert.equal(list().parent.tag, 'scroll');
  const tab = value => screen.getByTestId(`settings-${value}`);
  assert.deepEqual([tab('privacy').props.shrink, tab('privacy').children[0].children[0].props.whiteSpace, tab('privacy').props.height], [0, 'nowrap', 40]);
  const bar = () => screen.queryAll(node => node.props.background === 'accent' && node.props.height === 2)[0];
  assert.equal(bar(), undefined, 'before any tab is measured there is no indicator');
  const tabs = { general: 74, notifications: 108, privacy: 150, billing: 64, integrations: 102, advanced: 86 };
  for (const [value, width] of Object.entries(tabs)) screen.layout(tab(value), { width, height: 40 });
  assert.deepEqual([bar().props.width, wire(bar().props.transform).translate], [74, [0, 0]]);
  screen.press(tab('privacy'));
  assert.equal(tab('privacy').props.ariaSelected, 1);
  assert.deepEqual([bar().props.width, wire(bar().props.transform).translate], [150, [182, 0]], 'after General (74) and Notifications (108)');
});

test('Large text: an equal tab is never narrower than its label; the indicator follows uneven tabs and the row fades where it runs on', async () => {
  const screen = await renderExample('Tabs/Tabs', 'Sections');
  const tab = value => screen.getByTestId(`project-${value}`);
  const bar = () => screen.queryAll(node => node.props.background === 'accent' && node.props.height === 2)[0];
  const scroll = () => screen.getByTestId('project').parent;
  assert.equal(scroll().tag, 'scroll');
  assert.deepEqual([tab('overview').props.grow, tab('overview').props.minWidth, tab('overview').children[0].children[0].props.whiteSpace], [1, undefined, 'nowrap'], 'no floor of zero, no cut');
  const frame = scroll().parent;
  screen.layout(frame, { width: 300, height: 44 });
  for (const value of ['overview', 'activity', 'members']) screen.layout(tab(value), { width: 100, height: 40 });
  assert.equal(Math.round(bar().props.widthPercent), 33, 'even tabs keep the share');
  assert.equal(scroll().props.maskImage, undefined, 'a row that fits does not fade');
  screen.layout(tab('overview'), { width: 130, height: 40 });
  screen.layout(tab('activity'), { width: 120, height: 40 });
  screen.layout(tab('members'), { width: 110, height: 40 });
  assert.deepEqual([bar().props.width, wire(bar().props.transform).translate], [130, [0, 0]]);
  assert.equal(wire(scroll().props.maskImage)[0].to, 'left', '360 in 300: the end edge fades');
  const fades = () => wire(scroll().props.maskImage).map(layer => layer.to);
  screen.fire(scroll(), 'scrollEdgeAction', JSON.stringify({ edge: 'start', at: false }));
  assert.deepEqual(fades(), ['right', 'left'], 'mid-scroll: both edges fade');
  screen.fire(scroll(), 'scrollEdgeAction', JSON.stringify({ edge: 'end', at: true }));
  assert.deepEqual(fades(), ['right'], 'at the end: only the start edge fades');
});

test('A value longer than a box name still renders and measures its tab', async () => {
  const long = 'https://example.com/projects/quarterly-planning/overview-of-the-whole-year';
  const screen = await renderPage(`import { useLocal } from '@lingxia/view';
import { Tabs } from '@liulidesign/core';
export function render() {
  const value = useLocal(${JSON.stringify(long)});
  return <page><Tabs label="Pages" data-testid="pages" width="content" value={value.value} onChange={value.set}
    items={[{ value: ${JSON.stringify(long)}, label: 'Overview' }, { value: 'notes', label: 'Notes' }]} /></page>;
}
`);
  const tab = value => screen.getByTestId(`pages-${value}`);
  assert.equal(tab(long).props.ariaSelected, 1);
  screen.layout(tab(long), { width: 90, height: 40 });
  screen.layout(tab('notes'), { width: 60, height: 40 });
  const bar = screen.queryAll(node => node.props.background === 'accent' && node.props.height === 2)[0];
  assert.deepEqual([bar.props.width, wire(bar.props.transform).translate], [90, [0, 0]]);
});

test('Icons: a count is read with the name ("Inbox, 3"); an icon-only tab is still named by its label', async () => {
  const screen = await renderExample('Tabs/Tabs', 'Icons');
  assert.equal(screen.getByTestId('mail-inbox').props.ariaLabel, 'Inbox, 3');
  assert.equal(screen.getByTestId('mail-starred').props.ariaLabel, 'Starred');
  const grid = screen.getByTestId('layout-grid');
  assert.equal(grid.props.ariaLabel, 'Grid');
  assert.equal(textOf(grid).trim(), '', 'icon only: no visible label');
  assert.equal(screen.getByTestId('mail-inbox').props.ariaLive, undefined, 'the count is not announced');
});

test('a restored selection is revealed on layout without a press', async () => {
  const screen = await renderPage(`
    import { Tabs } from '@liulidesign/core/Tabs';
    export function render() { return <page><Tabs label="Sections" value="last" width="content"
      onChange={() => {}} items={[{ value: 'first', label: 'First' }, { value: 'last', label: 'Last' }]} data-testid="tabs" /></page>; }
  `);
  const marker = screen.getByTestId('tabs-reveal');
  assert.ok(marker.props.onLayout);
  assert.ok(screen.getByTestId('tabs-last').props.elementId);
  screen.layout(marker, { width: 1, height: 1 });
  assert.equal(screen.getByTestId('tabs-last').props.ariaSelected, 1);
});

test('with no tabs there is no indicator to draw', async () => {
  const screen = await renderPage(`
    import { Tabs } from '@liulidesign/core/Tabs';
    export function render() { return <page><Tabs label="Sections" value="" onChange={() => {}} items={[]} data-testid="tabs" /></page>; }
  `);
  assert.equal(indicator(screen), undefined);
});

test('Icons: a tab with a selectedIcon draws it while chosen, its icon otherwise', async () => {
  const screen = await renderExample('Tabs/Tabs', 'Icons');
  const fills = () => screen.queryAll(node => node.tag === 'vector')
    .filter(node => /"fill":"currentColor"/.test(JSON.stringify(node.props.vectorSource))).length;
  assert.equal(fills(), 0);
  screen.press(screen.queryAll(node => node.props.role === 'tab' && node.props.ariaLabel === 'Starred')[0]);
  assert.equal(fills(), 1, 'the star is filled while Starred is chosen');
});

test('a value that names no tab chooses none, warns once, and every tab can still be chosen', async () => {
  const warned = [];
  const warn = console.warn;
  console.warn = message => warned.push(message);
  try {
    const screen = await renderPage(`import { useLocal } from '@lingxia/view';
import { Tabs } from '@liulidesign/core/Tabs';
export function render() {
  const value = useLocal('');
  return <page><Tabs label="Orphan sections" data-testid="tabs" value={value.value} onChange={value.set}
    items={[{ value: 'a', label: 'First' }, { value: 'b', label: 'Second' }]}><text>Panel</text></Tabs></page>;
}
`);
    const tab = value => screen.getByTestId(`tabs-${value}`);
    assert.deepEqual([tab('a').props.ariaSelected, tab('b').props.ariaSelected], [0, 0]);
    assert.equal(indicator(screen), undefined, 'no indicator under any tab');
    assert.deepEqual([screen.getByTestId('tabs-panel').props.ariaLabel, textOf(screen.getByTestId('tabs-panel'))], ['Orphan sections', 'Panel'], 'the content stays, named by the list');
    assert.deepEqual(warned.filter(m => m.includes('Orphan sections')), ['Liuli: Tabs "Orphan sections": value "" matches no tab, so none is chosen']);
    screen.press(tab('a'));
    assert.equal(tab('a').props.ariaSelected, 1, 'the first tab is pickable');
    assert.equal(screen.getByTestId('tabs-panel').props.ariaLabel, 'First');
  } finally {
    console.warn = warn;
  }
});

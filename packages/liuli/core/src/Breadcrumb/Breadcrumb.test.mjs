import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample } from '../testing/harness.mjs';

test('Path: a named list of levels; the ones above are buttons, the current page is plain, heavier and the current location', async () => {
  const screen = await renderExample('Breadcrumb/Breadcrumb', 'Path');
  const trail = screen.getByTestId('path');
  assert.deepEqual([trail.props.role, trail.props.ariaLabel], ['list', 'Breadcrumb']);
  const items = trail.children;
  assert.deepEqual(items.map(item => item.props.role), ['listitem', 'listitem', 'listitem']);
  assert.equal(screen.getByTestId('path-projects').tag, 'button');
  const current = screen.getByTestId('path-plan');
  assert.deepEqual([current.tag, current.text, current.props.color, current.props.fontWeight], ['text', 'Q3 plan', 'text', 500]);
  assert.deepEqual([current.props.ariaCurrent, screen.getByTestId('path-projects').props.ariaCurrent], ['location', undefined], 'the last level is where the person is');
  assert.equal(items[0].children.filter(node => node.tag === 'vector').length, 0, 'no separator before the first level');
  assert.ok(items[1].children[0].tag === 'vector' && items[1].children[0].props.ariaHidden === 1, 'a chevron, not read');
  screen.press(screen.getByTestId('path-projects'));
  screen.getByText('Opened Projects');
});

test('Deep: past four levels the middle ones fold into a named menu; the first and the last two stay', async () => {
  const screen = await renderExample('Breadcrumb/Breadcrumb', 'Deep');
  const trail = screen.getByTestId('deep');
  assert.equal(trail.children.length, 3);
  assert.deepEqual(['deep-drive', 'deep-invoices', 'deep-inv'].map(id => textOf(screen.getByTestId(id))), ['Drive', 'Invoices', 'INV-1043.pdf']);
  const more = screen.getByTestId('deep-more');
  assert.equal(more.props.ariaLabel, 'More levels');
  screen.press(more);
  assert.deepEqual(['deep-clients', 'deep-northwind', 'deep-2026'].map(id => screen.getByTestId(id).props.ariaLabel ?? textOf(screen.getByTestId(id))), ['Clients', 'Northwind', '2026']);
});

test('Pages: a level with to is a link button to its page; the current level is text', async () => {
  const screen = await renderExample('Breadcrumb/Breadcrumb', 'Pages');
  assert.deepEqual([screen.getByTestId('pages-home').tag, screen.getByTestId('pages-home').props.link], ['button', 1]);
  assert.deepEqual([screen.getByTestId('pages-settings').tag, screen.getByTestId('pages-settings').props.link], ['button', 1]);
  assert.equal(screen.getByTestId('pages-privacy').tag, 'text');
});

test('to: a deep trail folds by itself, into a menu named More levels; a folded level with to is a link row in it', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(`
    import { Breadcrumb } from '@liulidesign/core/Breadcrumb';
    const page = (id) => ({ id, label: id, to: { page: id } });
    export function render() {
      return <page><Breadcrumb label="Breadcrumb" items={[page('a'), page('b'), page('c'), page('d'), page('e'), { id: 'f', label: 'f' }]} data-testid="t" /></page>;
    }
  `);
  assert.equal(screen.getByTestId('t-more').props.ariaLabel, 'More levels');
  screen.press(screen.getByTestId('t-more'));
  const folded = screen.getByTestId('t-c');
  assert.deepEqual([folded.tag, folded.props.link], ['button', 1]);
  assert.equal(folded.props.role, 'menuitem');
});

test('Narrow: a trail wider than its room folds its middle levels, and opens out again given the room; icons are not read', async () => {
  const screen = await renderExample('Breadcrumb/Breadcrumb', 'Narrow');
  const levels = () => screen.getByTestId('narrow').children.filter(node => node.props.role === 'listitem').length;
  const measure = (room) => {
    screen.layout(screen.getByTestId('narrow-whole'), { width: 420, height: 0, minContentWidth: 300, maxContentWidth: 420 });
    screen.layout(screen.getByTestId('narrow'), { width: room, height: 32 });
  };
  measure(256);
  assert.equal(levels(), 3, 'Home, the menu and the last two');
  screen.getByTestId('narrow-more');
  measure(600);
  assert.equal(levels(), 4);
  const home = screen.getByTestId('narrow-home');
  assert.equal(home.children[0].tag, 'vector');
  assert.equal(home.children[0].props.ariaHidden, 1);
});

test('Siblings: a level with a menu has a button after it, named for switching it, whose places mark the current one; the level still opens', async () => {
  const screen = await renderExample('Breadcrumb/Breadcrumb', 'Siblings');
  assert.equal(screen.getByTestId('siblings-workspace-menu').props.ariaLabel, 'Switch Acme');
  assert.equal(screen.getByTestId('siblings-branch-menu').props.ariaLabel, 'Switch main', 'the current page switches too');
  screen.press(screen.getByTestId('siblings-workspace'));
  screen.getByText('Opened Acme');
  screen.press(screen.getByTestId('siblings-branch-menu'));
  const place = name => screen.queryAll(node => node.props.role === 'menuitemradio' && node.props.ariaLabel === name)[0];
  assert.deepEqual([place('main').props.ariaChecked, place('release-2.4').props.ariaChecked], [1, 0], 'the current branch is checked');
  screen.press(place('release-2.4'));
  assert.equal(textOf(screen.getByTestId('siblings-branch')), 'release-2.4', 'the trail follows the switch');
  assert.equal(screen.getByTestId('siblings-branch-menu').props.ariaLabel, 'Switch release-2.4');
});

test('menu: folded, a level with a menu is a submenu of its places', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(`
    import { Breadcrumb } from '@liulidesign/core/Breadcrumb';
    const page = (id) => ({ id, label: id, onClick: () => {} });
    export function render() {
      return <page><Breadcrumb label="Breadcrumb" items={[page('a'), { ...page('b'), menu: [{ label: 'b2', onClick: () => {} }] }, page('c'), page('d'), page('e'), { id: 'f', label: 'f' }]} data-testid="t" /></page>;
    }
  `);
  screen.press(screen.getByTestId('t-more'));
  const folded = screen.getByTestId('t-b');
  assert.equal(folded.props.role, 'menuitem');
  const b2 = () => screen.queryAll(node => node.props.role === 'menuitem' && node.props.ariaLabel === 'b2');
  assert.equal(b2().length, 0);
  screen.press(folded);
  assert.equal(b2().length, 1, 'its places open as a submenu');
});

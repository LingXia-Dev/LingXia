import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { described, renderExample, renderPage } from '../testing/harness.mjs';

test('Sidebar: one named tree; rows are treeitems at their level, the current one selected', async () => {
  const screen = await renderExample('NavList/NavList', 'Sidebar');
  const tree = screen.getByTestId('workspace');
  assert.equal(tree.props.role, 'tree');
  assert.equal(tree.props.ariaLabel, 'Workspace');
  const inbox = screen.getByTestId('workspace-inbox');
  assert.equal(inbox.tag, 'button');
  assert.equal(inbox.props.role, 'treeitem');
  assert.equal(inbox.props.ariaSelected, 1);
  assert.equal(inbox.props.ariaCurrent, 'page');
  assert.equal(screen.getByTestId('workspace-launch').props.ariaCurrent, undefined);
  assert.equal(screen.getByTestId('workspace-launch').props.ariaSelected, 0);
  assert.equal(screen.getByTestId('workspace-sent').props.ariaLevel, 1);
  assert.equal(screen.getByTestId('workspace-launch').props.ariaLevel, 2);
  assert.equal(screen.getByTestId('workspace-section-projects').props.ariaLevel, 1);
});

test('Sidebar: a row with a count is named by its label, the count read after it as its description', async () => {
  const screen = await renderExample('NavList/NavList', 'Sidebar');
  const inbox = screen.getByTestId('workspace-inbox');
  assert.equal(inbox.props.ariaLabel, 'Inbox');
  assert.deepEqual(described(screen, inbox), ['12']);
  assert.equal(screen.getByTestId('workspace-sent').props.ariaLabel, undefined);
});

test('Sidebar: a press makes its row current and runs onChange with its value', async () => {
  const screen = await renderExample('NavList/NavList', 'Sidebar');
  screen.press(screen.getByTestId('workspace-launch'));
  assert.equal(screen.getByTestId('workspace-launch').props.ariaSelected, 1);
  assert.equal(screen.getByTestId('workspace-inbox').props.ariaSelected, 0);
  assert.equal(textOf(screen.getByTestId('workspace-current')), 'Showing launch');
});

test('Sidebar: a section heading is an expanded treeitem that closes and reopens its rows', async () => {
  const screen = await renderExample('NavList/NavList', 'Sidebar');
  const heading = () => screen.getByTestId('workspace-section-projects');
  assert.equal(heading().props.role, 'treeitem');
  assert.equal(heading().props.ariaExpanded, 1);
  screen.press(heading());
  assert.equal(heading().props.ariaExpanded, 0);
  assert.equal(screen.queryAll(node => node.testId === 'workspace-launch').length, 0);
  screen.press(heading());
  screen.getByTestId('workspace-launch');
});

test('Sidebar: a disabled row takes no press', async () => {
  const screen = await renderExample('NavList/NavList', 'Sidebar');
  const archive = screen.getByTestId('workspace-archive');
  assert.equal(archive.props.enabled, 0);
  assert.equal(archive.props.onClick, undefined);
});

test('Closed: a section left out of defaultOpenSections starts closed and opens on a press', async () => {
  const screen = await renderExample('NavList/NavList', 'Closed');
  assert.equal(screen.getByTestId('library-section-feedback').props.ariaExpanded, 0);
  assert.equal(screen.queryAll(node => node.testId === 'library-badge').length, 0);
  screen.press(screen.getByTestId('library-section-feedback'));
  screen.getByTestId('library-badge');
});

test('Sidebar: the current row is brought into view by a mark that is new for each current row, and absent when its section is closed', async () => {
  const screen = await renderExample('NavList/NavList', 'Sidebar');
  const mark = () => screen.queryAll(node => node.testId === 'workspace-reveal');
  assert.equal(mark().length, 1);
  assert.deepEqual([mark()[0].props.ariaHidden, mark()[0].props.position, mark()[0].props.width], [1, 'absolute', 1], 'unseen and out of the rows');
  assert.ok(mark()[0].props.onLayout, 'its layout is the moment to reveal the row');
  const first = mark()[0].key;
  assert.equal(screen.getByTestId('workspace').children.at(-1), mark()[0], 'after the rows, so the first row stays the first child');
  assert.ok(screen.getByTestId('workspace-inbox').props.elementId, 'rows carry an id to be revealed by');
  screen.layout(mark()[0], { width: 1, height: 1 });
  screen.press(screen.getByTestId('workspace-launch'));
  assert.notEqual(mark()[0].key, first, 'another row is current: a new mark, laid out afresh');
  screen.press(screen.getByTestId('workspace-section-projects'));
  assert.equal(mark().length, 0, 'the current row is in a closed section');
});

test('Icons: a row leads with its icon, which is not read; the row keeps its label as its name', async () => {
  const screen = await renderExample('NavList/NavList', 'Icons');
  const inbox = screen.getByTestId('mailboxes-inbox');
  assert.equal(inbox.props.ariaLabel, 'Inbox');
  assert.equal(inbox.children[0].tag, 'vector');
});

test('Rail: folded, each row is its icon named by its label, with the label as a hint beside it; a count stays its description', async () => {
  const screen = await renderExample('NavList/NavList', 'Rail');
  assert.equal(screen.queryAll(node => textOf(node) === 'Inbox').length, 1, 'expanded, the label is drawn');
  screen.press(screen.getByTestId('rail-toggle'));
  const inbox = screen.getByTestId('rail-inbox');
  assert.deepEqual([inbox.props.role, inbox.props.ariaLabel], ['treeitem', 'Inbox']);
  assert.ok(inbox.props.interestFor, 'the label shows beside it while a pointer or focus rests on it');
  assert.equal(screen.queryAll(node => textOf(node) === 'Inbox').length, 0, 'folded, the label is not drawn in the row');
  assert.deepEqual(described(screen, inbox), ['12']);
  assert.equal(screen.queryAll(node => node.testId === 'rail-section-labels').length, 0, 'no heading to close a section with');
  screen.press(screen.getByTestId('rail-travel'));
  assert.equal(screen.getByTestId('rail-travel').props.ariaSelected, 1);
});

test('Sidebar: a label cut short shows whole in a hint beside its row, and only then', async () => {
  const screen = await renderExample('NavList/NavList', 'Sidebar');
  const row = () => screen.getByTestId('workspace-inbox');
  const label = () => row().children.find(child => child.tag === 'text' && textOf(child) === 'Inbox');
  assert.equal(row().props.interestFor, undefined, 'before its first layout, no hint');
  screen.layout(label(), { width: 40, height: 20, truncated: true });
  assert.match(String(row().props.interestFor), /-inbox-hint$/, 'cut: the row offers its hint, opened natively on hover');
  screen.layout(label(), { width: 160, height: 20, truncated: false });
  assert.equal(row().props.interestFor, undefined, 'whole again: no hint');
});

test('Rail: the header and footer sit outside the rows, which scroll between them', async () => {
  const screen = await renderExample('NavList/NavList', 'Rail');
  const holds = (node, target) => node === target || node.children.some(child => holds(child, target));
  const [scroll] = screen.queryAll(node => node.tag === 'scroll' && holds(node, screen.getByTestId('rail')));
  assert.ok(scroll, 'the rows are in a scroll');
  assert.equal(holds(scroll, screen.getByTestId('rail-toggle')), false, 'the header is not');
  assert.equal(holds(scroll, screen.getByText('Ada Park')), false, 'nor the footer');
});

test('a current row moved into a closed section opens it; held outside, the next press reports it open', async () => {
  const reported = [];
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { NavList } from '@liulidesign/core/NavList';
    const sections = [{ id: 'a', title: 'A', items: [{ value: 'a1', label: 'A1' }] }, { id: 'b', title: 'B', items: [{ value: 'b1', label: 'B1' }] }];
    export function render({ actions }) {
      const value = useLocal('a1');
      const open = useLocal(['a']);
      return <page>
        <button data-testid="go" onClick={() => value.set('b1')}>Go</button>
        <NavList label="Own" sections={sections} bind={value} defaultOpenSections={['a']} data-testid="own" />
        <NavList label="Held" sections={sections} bind={value} openSections={open.value} onOpenSectionsChange={ids => { open.set(ids); actions.opened(ids); }} data-testid="held" />
      </page>;
    }`, { actions: { opened: ids => { reported.push(ids); } } });
  assert.equal(screen.getByTestId('own-section-b').props.ariaExpanded, 0);
  screen.press(screen.getByTestId('go'));
  for (const id of ['own', 'held']) assert.ok(screen.getByTestId(`${id}-b1`), `${id}: the current row shows`);
  screen.press(screen.getByTestId('held-section-a'));
  await screen.settle();
  assert.deepEqual(reported, [['b']]);
  screen.press(screen.getByTestId('own-section-b'));
  assert.throws(() => screen.getByTestId('own-b1'), undefined, 'the person can close it again');
});

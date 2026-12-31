import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { described, renderExample, renderPage } from '../testing/harness.mjs';
// Wire props arrive decoded since ABI 2, built in the page's realm; this copies them into the test's.
const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));

const menus = screen => screen.queryAll(node => node.props.role === 'menu');

test('Basic: the trigger opens a menu named by the label; an item runs and closes it', async () => {
  const screen = await renderExample('Menu/Menu', 'Basic');
  assert.equal(screen.getByTestId('sort').props.ariaLabel, 'Sort by');
  assert.equal(menus(screen).length, 0);
  screen.press(screen.getByTestId('sort'));
  assert.equal(menus(screen).length, 1);
  assert.equal(menus(screen)[0].props.ariaLabel, 'Sort by');
  const items = screen.queryAll(node => node.props.role === 'menuitem');
  assert.deepEqual(items.map(textOf), ['Name', 'Last updatedNewest first', 'Size']);
  screen.press(screen.getByTestId('sort-updated'));
  assert.equal(textOf(screen.getByTestId('order')), 'Last updated');
  assert.equal(menus(screen).length, 0);
});

test('More: an icon-only square trigger; a disabled item takes no press; the divider is hidden', async () => {
  const screen = await renderExample('Menu/Menu', 'More');
  const trigger = screen.getByTestId('more');
  assert.equal(trigger.props.ariaLabel, 'More actions');
  assert.equal(trigger.props.minHeight, undefined);
  assert.equal(trigger.props.width, 40);
  screen.press(trigger);
  const share = screen.getByText('Share');
  let item = share;
  while (item.tag !== 'button') item = item.parent;
  assert.equal(item.props.onClick, undefined);
  assert.ok(menus(screen)[0].children[0].children.some(node => node.props.ariaHidden === 1 && node.children.length === 0), 'divider');
  screen.press(screen.getByTestId('delete'));
  assert.equal(screen.getByText('Removed').tag, 'text');
});

test('InList: each row has its own menu, without caller ids', async () => {
  const screen = await renderExample('Menu/Menu', 'InList');
  screen.press(screen.getByTestId('menu-Archive'));
  assert.equal(menus(screen).length, 1);
  assert.equal(menus(screen)[0].props.ariaLabel, 'Archive actions');
});

test('an item is named by its label alone; its second line is its description', async () => {
  const screen = await renderExample('Menu/Menu', 'Basic');
  screen.press(screen.getByTestId('sort'));
  const item = screen.getByTestId('sort-updated');
  assert.equal(item.props.ariaLabel, 'Last updated');
  assert.deepEqual(described(screen, item), ['Newest first']);
  assert.equal(screen.getByTestId('sort-name').props.ariaDescribedBy, undefined);
});

test('a plain menu is regular glass whatever its rows; custom content or glass={false} makes it solid', async () => {
  const screen = await renderPage(`
    import { Menu } from '@liulidesign/core/Menu';
    import { Button } from '@liulidesign/core/Button';
    export function render() {
      const actions = [{ label: 'Copy', 'data-testid': 'copy', onClick: () => {} }];
      const mixed = [...actions, { label: 'Info', description: 'Size and date', onClick: () => {} }, { type: 'divider' },
        { type: 'checkbox', label: 'All', value: false, indeterminate: true, onChange: () => {}, 'data-testid': 'all' },
        { label: 'Delete', variant: 'destructive', onClick: () => {} }];
      return <page>
        <Menu label="Actions" items={actions}><Button label="Open" data-testid="auto" /></Menu>
        <Menu label="Mixed" items={mixed}><Button label="Mixed" data-testid="mixed" /></Menu>
        <Menu label="Noted" items={actions} footer={<text>Note</text>}><Button label="Noted" data-testid="noted" /></Menu>
        <Menu label="More" items={actions} glass={false}><Button label="More" data-testid="solid" /></Menu>
        <Menu label="More" items={actions} header={false}><Button label="More" data-testid="absent" /></Menu>
      </page>;
    }
  `);
  screen.press(screen.getByTestId('auto'));
  assert.equal(menus(screen)[0].props.glass, 'regular');
  screen.press(screen.getByTestId('copy'));
  screen.press(screen.getByTestId('mixed'));
  assert.equal(menus(screen)[0].props.glass, 'regular', 'one more row never changes the panel');
  const dash = screen.getByTestId('all').children.at(-1);
  assert.deepEqual([dash.tag, dash.props.color], ['vector', 'accent'], 'the mixed mark is ink, which glass keeps readable');
  screen.press(screen.getByTestId('copy'));
  screen.press(screen.getByTestId('absent'));
  assert.equal(menus(screen)[0].props.glass, 'regular', 'a header that comes out false is none');
  screen.press(screen.getByTestId('copy'));
  for (const id of ['noted', 'solid']) {
    screen.press(screen.getByTestId(id));
    assert.equal(menus(screen)[0].props.glass, undefined, id);
    screen.press(screen.getByTestId('copy'));
  }
});

test('a solid menu uses the raised surface with a hairline border and the raised shadow, so it separates from the page in dark themes', async () => {
  const screen = await renderPage(`
    import { Menu } from '@liulidesign/core/Menu';
    import { Button } from '@liulidesign/core/Button';
    export function render() {
      return <page><Menu label="Sort" glass={false} items={[{ label: 'Name', onClick: () => {} }]}><Button label="Sort" data-testid="sort" /></Menu></page>;
    }
  `);
  screen.press(screen.getByTestId('sort'));
  const menu = menus(screen)[0];
  assert.equal(menu.props.background, 'surface-overlay');
  assert.equal(menu.props.borderColor, 'line');
  assert.equal(menu.props.borderTopWidth, 1);
  assert.equal(wire(menu.props.boxShadow).length, 2, 'contact and ambient layers');
});

test('Value: the trigger is the author\'s Button showing the choice; the menu keeps the setting\'s name', async () => {
  const screen = await renderExample('Menu/Menu', 'Value');
  const trigger = screen.getByTestId('appearance');
  assert.equal(trigger.props.ariaLabel, 'System');
  screen.press(trigger);
  assert.equal(screen.queryAll(node => node.props.role === 'menu' && node.props.ariaLabel === 'Appearance').length, 1);
  screen.press(screen.getByTestId('appearance-Dark'));
  assert.equal(screen.getByTestId('appearance').props.ariaLabel, 'Dark');
});

test('Value: the chosen option is a checked radio item, and choosing another moves the check', async () => {
  const screen = await renderExample('Menu/Menu', 'Value');
  screen.press(screen.getByTestId('appearance'));
  const option = name => screen.getByTestId(`appearance-${name}`);
  assert.equal(option('System').props.role, 'menuitemradio');
  assert.equal(option('System').props.ariaChecked, 1);
  assert.equal(option('Dark').props.ariaChecked, 0);
  screen.press(option('Dark'));
  assert.equal(option('Dark').props.ariaChecked, 1);
  assert.equal(option('System').props.ariaChecked, 0);
});

test('Checkable: a checkbox item flips; a radio item checks one; the check is drawn only', async () => {
  const screen = await renderExample('Menu/Menu', 'Checkable');
  screen.press(screen.getByTestId('view-menu'));
  const completed = screen.getByTestId('show-completed');
  assert.equal(completed.props.role, 'menuitemcheckbox');
  assert.equal(completed.props.ariaLabel, 'Show completed');
  assert.equal(completed.props.ariaChecked, 1);
  assert.ok(completed.children.some(node => node.tag === 'vector' && node.props.ariaHidden), 'a hidden check');
  assert.ok(!screen.getByTestId('show-archived').children.some(node => node.tag === 'vector'), 'no check while off');
  screen.press(completed);
  assert.equal(screen.getByTestId('show-completed').props.ariaChecked, 0);
  screen.press(screen.getByTestId('group-Week'));
  assert.equal(screen.getByTestId('group-Week').props.ariaChecked, 1);
  assert.equal(screen.getByTestId('group-Day').props.ariaChecked, 0);
});

test('keepOpen false on a radio row closes the menu on choice, and on a checkbox row; left unset they keep it open, the trigger opens it again', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { Menu } from '@liulidesign/core/Menu';
    export function render() {
      const sort = useLocal('name');
      const wrap = useLocal(false);
      const grid = useLocal(false);
      return (
        <page>
          <text data-testid="state">{sort.value} {String(wrap.value)} {String(grid.value)}</text>
          <Menu label="View" items={[
            { type: 'radio', label: 'Sort by', value: sort.value, onChange: sort.set, keepOpen: false, options: [{ value: 'name', label: 'Name', 'data-testid': 'name' }, { value: 'date', label: 'Date', 'data-testid': 'date' }] },
            { type: 'checkbox', label: 'Wrap lines', value: wrap.value, onChange: wrap.set, keepOpen: false, 'data-testid': 'wrap' },
            { type: 'checkbox', label: 'Show grid', value: grid.value, onChange: grid.set, 'data-testid': 'grid' },
          ]} data-testid="view"><text>View</text></Menu>
        </page>
      );
    }
  `);
  screen.press(screen.getByTestId('view'));
  screen.press(screen.getByTestId('grid'));
  assert.equal(menus(screen).length, 1, 'a checkable row keeps it open by default');
  screen.press(screen.getByTestId('date'));
  assert.equal(textOf(screen.getByTestId('state')), 'date false true');
  assert.equal(menus(screen).length, 0, 'the radio row closes it');
  screen.press(screen.getByTestId('view'));
  assert.equal(menus(screen).length, 1, 'the trigger opens it again');
  screen.press(screen.getByTestId('wrap'));
  assert.equal(textOf(screen.getByTestId('state')), 'date true true');
  assert.equal(menus(screen).length, 0, 'the checkbox row closes it');
});

test('StateMixed: a set partly on reads as mixed with a dash; a press turns all on, then all off', async () => {
  const screen = await renderExample('Menu/Menu', 'StateMixed');
  screen.press(screen.getByTestId('labels-menu'));
  const all = () => screen.getByTestId('labels-all');
  assert.deepEqual([all().props.ariaChecked, all().props.mixed], [0, 1]);
  const mark = () => JSON.stringify(all().children.find(node => node.tag === 'vector')?.props);
  const dash = mark();
  assert.ok(dash, 'a dash');
  screen.press(all());
  assert.deepEqual([all().props.ariaChecked, all().props.mixed], [1, undefined]);
  assert.notEqual(mark(), dash, 'the check takes the dash’s place');
  assert.equal(screen.getByTestId('label-Travel').props.ariaChecked, 1);
  screen.press(all());
  assert.deepEqual([all().props.ariaChecked, all().props.mixed], [0, undefined]);
  assert.equal(screen.getByTestId('label-Work').props.ariaChecked, 0);
});

test('Grouped: each group is named by its heading, which is not read twice', async () => {
  const screen = await renderExample('Menu/Menu', 'Grouped');
  screen.press(screen.getByTestId('options'));
  const groups = screen.queryAll(node => node.props.role === 'group' && node.children[0]?.tag === 'text');
  assert.deepEqual(groups.map(group => [group.props.ariaLabel, group.children[0].props.ariaHidden]), [['Sort by', 1], ['Show', 1]]);
  assert.equal(screen.queryAll(node => node.props.role === 'menuitemradio').length, 3);
});

test('Submenu, wide: an item opens a second menu named by it, anchored at its side; choosing there runs the action', async () => {
  const screen = await renderExample('Menu/Menu', 'Submenu', { env: { viewport: { width: 1024, height: 768 } } });
  screen.press(screen.getByTestId('note-menu'));
  screen.press(screen.getByTestId('move'));
  const sub = screen.getByTestId('move-panel');
  assert.deepEqual([sub.props.role, sub.props.ariaLabel], ['menu', 'Move to']);
  assert.ok(JSON.stringify(sub.props).includes('inline-end span-block-end'));
  screen.press(screen.getByTestId('move-travel'));
  screen.getByText('In Travel');
});

test('Submenu, wide: a submenu inside a submenu opens beside its own row, and choosing there closes them all', async () => {
  const screen = await renderExample('Menu/Menu', 'Submenu', { env: { viewport: { width: 1024, height: 768 } } });
  screen.press(screen.getByTestId('note-menu'));
  screen.press(screen.getByTestId('move'));
  screen.press(screen.getByTestId('archive'));
  assert.deepEqual(menus(screen).map(menu => menu.props.ariaLabel), ['Note', 'Move to', 'Archive']);
  screen.press(screen.getByTestId('archive-2024'));
  assert.equal(menus(screen).length, 0);
  screen.getByText('In Archive 2024');
});

test('Submenu, narrow: a submenu inside a submenu takes the panel in turn; back and Escape go up one level each', async () => {
  const screen = await renderExample('Menu/Menu', 'Submenu');
  // The rows as read: buttons and named groups, through the plain boxes that hold them.
  const rows = node => node.children.flatMap(child => child.tag === 'button' || child.props.role === 'group' ? [child.props.ariaLabel] : child.props.role === undefined ? rows(child) : []);
  const labels = () => rows(menus(screen)[0].children[0]);
  screen.press(screen.getByTestId('note-menu'));
  screen.press(screen.getByTestId('move'));
  screen.press(screen.getByTestId('archive'));
  assert.equal(menus(screen).length, 1, 'the same panel');
  assert.deepEqual(labels(), ['Back to Move to', 'Archive'], 'the back row names the submenu it goes back to');
  assert.equal(menus(screen)[0].props.ariaLabel, 'Archive');
  screen.press(screen.getByTestId('archive-back'));
  assert.deepEqual(labels(), ['Back to Note', 'Move to']);
  screen.press(screen.getByTestId('archive'));
  assert.equal(screen.escape(), true);
  assert.equal(menus(screen)[0].props.ariaLabel, 'Move to', 'Escape goes up one level');
  screen.escape();
  assert.equal(menus(screen)[0].props.ariaLabel, 'Note');
  screen.press(screen.getByTestId('move'));
  screen.press(screen.getByTestId('archive'));
  screen.press(screen.getByTestId('archive-2025'));
  assert.equal(menus(screen).length, 0);
  screen.getByText('In Archive 2025');
});

test('Submenu, narrow: the submenu takes the panel under a row that goes back; choosing there closes the menu', async () => {
  const screen = await renderExample('Menu/Menu', 'Submenu');
  screen.press(screen.getByTestId('note-menu'));
  const labels = () => menus(screen)[0].children[0].children.filter(node => node.tag === 'button' || node.props.role === 'group').map(node => node.props.ariaLabel);
  assert.deepEqual(labels(), ['Rename', 'Move to', 'Delete']);
  screen.press(screen.getByTestId('move'));
  assert.equal(menus(screen).length, 1, 'the same panel');
  assert.deepEqual(labels(), ['Back to Note', 'Move to'], 'the back row names the menu it goes back to, then the submenu as a group');
  assert.equal(textOf(screen.getByTestId('move-back')), 'Back to Note', 'it reads as it is named');
  assert.equal(menus(screen)[0].props.ariaLabel, 'Move to', 'the menu is named by the submenu it shows');
  assert.equal(screen.getByTestId('move-back').props.ariaExpanded, 1);
  assert.equal(screen.getByTestId('move-back').props.role, 'menuitem', 'reached by the arrow keys like any row');
  screen.press(screen.getByTestId('move-back'));
  assert.deepEqual(labels(), ['Rename', 'Move to', 'Delete']);
  assert.equal(menus(screen)[0].props.ariaLabel, 'Note', 'back at the top, the menu\'s own name');
  screen.press(screen.getByTestId('move'));
  screen.press(screen.getByTestId('move-recipes'));
  assert.equal(menus(screen).length, 0);
  screen.getByText('In Recipes');
});

test('a trigger that is not a Liuli button is wrapped in one plain button that opens the menu', async () => {
  const screen = await renderPage(`
    import { Menu } from '@liulidesign/core/Menu';
    export function render() {
      return <page><Menu label="Account" items={[{ label: 'Sign out', onClick: () => {} }]} data-testid="account"><text>Ana Lima</text></Menu></page>;
    }
  `);
  const trigger = screen.getByTestId('account');
  assert.equal(trigger.tag, 'button');
  assert.equal(screen.queryAll(node => node.tag === 'button').length, 1, 'one focus stop');
  screen.press(trigger);
  assert.equal(screen.getByTestId('account-panel').props.role, 'menu');
});

test('more than one element as the trigger fails, naming the fix', async () => {
  await assert.rejects(async () => {
    await renderPage(`
      import { Menu } from '@liulidesign/core/Menu';
      export function render() {
        return <page><Menu label="Account" items={[{ label: 'Sign out', onClick: () => {} }]}><text>Ana</text><text>Lima</text></Menu></page>;
      }
    `);
  }, /one element as its trigger/);
});

test('a Link mid-sentence is the trigger and opens the menu', async () => {
  const screen = await renderPage(`
    import { Menu } from '@liulidesign/core/Menu';
    import { Link } from '@liulidesign/core/Link';
    export function render() { return <page><text>Due <Menu label="When" data-testid="menu" items={[{ label: 'Move to Monday', onClick: () => {} }]}><Link label="Sunday" data-testid="when" /></Menu>, at six.</text></page>; }
  `);
  const link = screen.getByTestId('when');
  assert.equal(link.tag, 'link');
  assert.equal(screen.queryAll(node => node.tag === 'text' && node.children?.includes(link)).length, 1, 'the link stays in its sentence');
  assert.equal(link.props.ariaExpanded, 0);
  screen.press(link);
  assert.equal(screen.getByTestId('when').props.ariaExpanded, 1);
  assert.equal(screen.queryAll(node => node.props.role === 'menu').length, 1);
});

test('InSentence: the link stays in its sentence and wires the overlay', async () => {
  const screen = await renderExample('Menu/Menu', 'InSentence');
  const link = screen.queryAll(node => node.tag === 'link')[0];
  assert.ok(link, 'a link');
  assert.equal(screen.queryAll(node => node.tag === 'text' && node.children?.includes(link)).length, 1, 'inside the sentence');
  assert.ok(link.props.interestFor || link.props.ariaExpanded === 0, 'wired to its overlay');
});

test('EveryRow: a link row, a submenu, a named group, dividers and a destructive action', async () => {
  const screen = await renderExample('Menu/Menu', 'EveryRow');
  screen.press(screen.getByTestId('data'));
  const top = menus(screen)[0];
  assert.equal(top.props.ariaLabel, 'Note actions');
  const labels = screen.queryAll(node => node.props.role === 'menuitem').map(node => node.props.ariaLabel);
  assert.deepEqual(labels.slice(0, 7), ['Rename', 'Duplicate', 'Note settings', 'Move to', 'Copy link', 'Invite someone', 'Delete']);
  assert.deepEqual([screen.getByTestId('data-settings').tag, screen.getByTestId('data-settings').props.link], ['button', 1], 'a row with to is a link');
  const group = screen.queryAll(node => node.props.role === 'group' && node.props.ariaLabel === 'Share');
  assert.equal(group.length, 1, 'the group is named by its label');
  const invite = screen.queryAll(node => node.props.role === 'menuitem' && node.props.ariaLabel === 'Invite someone')[0];
  assert.equal(invite.props.onClick, undefined, 'a disabled row takes no press');
  screen.press(screen.getByTestId('data-delete'));
  assert.equal(menus(screen).length, 0, 'choosing closes the menu');
});

test('EveryRow: a row with items opens them as its submenu, and choosing there runs the action', async () => {
  const screen = await renderExample('Menu/Menu', 'EveryRow');
  screen.press(screen.getByTestId('data'));
  screen.press(screen.getByTestId('data-move'));
  assert.ok(screen.getByTestId('data-move-panel'));
  screen.press(screen.getByTestId('data-inbox'));
  assert.ok(screen.getByText('Moved to Inbox'));
});

test('items: rows key by their place, so two rows may share a label; two rows with one id are told about', async () => {
  const warned = [];
  const warn = console.warn;
  console.warn = message => warned.push(message);
  try {
    const screen = await renderPage(`
      import { Menu } from '@liulidesign/core/Menu';
      import { Button } from '@liulidesign/core/Button';
      export function render() {
        return <page><Menu label="Devices" items={[
          { type: 'group', label: 'iPad', items: [{ label: 'Remove', onClick: () => {} }] },
          { type: 'group', label: 'Phone', items: [{ label: 'Remove', onClick: () => {} }] },
          { label: 'Rename', id: 'same', onClick: () => {} },
          { label: 'Move', id: 'same', onClick: () => {} },
        ]}><Button label="Devices" data-testid="m" /></Menu></page>;
      }
    `);
    screen.press(screen.getByTestId('m'));
    const labels = screen.queryAll(node => node.props.role === 'menuitem').map(node => node.props.ariaLabel);
    assert.deepEqual(labels, ['Remove', 'Remove', 'Rename', 'Move']);
    assert.ok(warned.some(message => message.includes('two rows have the id "same"')), warned.join('\n'));
  } finally {
    console.warn = warn;
  }
});

test('Basic: the menu is as wide as its widest item, at least 192 pt and at most 90 % of the screen; an item\'s label counts toward that width', async () => {
  const screen = await renderExample('Menu/Menu', 'Basic');
  screen.press(screen.getByTestId('sort'));
  const [menu] = menus(screen);
  assert.deepEqual([menu.props.minWidth, menu.props.maxWidth, menu.props.width], [192, 351, undefined], 'at least 192 pt, at most 90 % of the 390 pt screen');
  const texts = screen.queryAll(node => node.tag === 'text' && ['Name', 'Size'].includes(node.text) && node.parent.parent.props.role === 'menuitem').map(label => label.parent);
  assert.deepEqual(texts.map(text => [text.props.flexBasis, text.props.minWidth]), [[undefined, 0], [undefined, 0]]);
});

test('Shortcuts: a row keeps its label as its name; the shortcut sits after the text and is not read', async () => {
  const screen = await renderExample('Menu/Menu', 'Shortcuts');
  screen.press(screen.getByTestId('edit'));
  const undo = screen.getByTestId('edit-undo');
  assert.equal(undo.props.ariaLabel, 'Undo');
  const end = undo.children.at(-1);
  assert.ok(end.props.ariaHidden);
  assert.match(textOf(end), /⌘\s*Z/);
});

test('to: a row with to is a menu item that is a link button, named by its label', async () => {
  const screen = await renderPage(`
    import { Button } from '@liulidesign/core/Button';
    import { Menu } from '@liulidesign/core/Menu';
    export function render() {
      return <page><Menu label="More" items={[{ label: 'Profile', to: { page: 'profile' }, 'data-testid': 'data' }]}><Button label="More" data-testid="b" /></Menu></page>;
    }
  `);
  screen.press(screen.getByTestId('b'));
  const item = screen.getByTestId('data');
  assert.deepEqual([item.tag, item.props.link, item.props.role, item.props.ariaLabel], ['button', 1, 'menuitem', 'Profile']);
});

test('to: a data row with both onClick and to is refused', async () => {
  await assert.rejects(
    renderPage(`
      import { Button } from '@liulidesign/core/Button';
      import { Menu } from '@liulidesign/core/Menu';
      export function render() {
        return <page><Menu label="M" open onOpenChange={() => {}} items={[{ label: 'Both', onClick: () => {}, to: { page: 'x' } }]}><Button label="M" /></Menu></page>;
      }
    `),
    /takes onClick or to, not both/,
  );
});

test('Repeatable: a repeatable row runs and leaves the menu open; a plain row closes it', async () => {
  const screen = await renderExample('Menu/Menu', 'Repeatable');
  screen.press(screen.getByTestId('zoom'));
  const zoomIn = screen.getByTestId('zoom-in');
  screen.press(zoomIn);
  screen.press(screen.getByTestId('zoom-in'));
  assert.equal(menus(screen).length, 1, 'still open');
  screen.getByText('120%');
  screen.press(screen.getByTestId('zoom-reset'));
  assert.equal(menus(screen).length, 0);
  screen.getByText('100%');
});

test('keepOpen with to is refused, naming why', async () => {
  await assert.rejects(async () => {
    await renderPage(`
      import { Menu } from '@liulidesign/core/Menu';
      export function render() {
        return <page><Menu label="Go" items={[{ label: 'Home', to: { tab: 'home' }, keepOpen: true }]}><text>Go</text></Menu></page>;
      }
    `);
  }, /keepOpen is for onClick/);
});

test('icon column: a row without an icon keeps the icon\'s space when another row has one, so the labels share a start edge', async () => {
  const screen = await renderExample('Menu/Menu', 'Repeatable');
  screen.press(screen.getByTestId('zoom'));
  screen.layout(menus(screen)[0].children[0], { width: 200, height: 140 });
  const lead = id => screen.getByTestId(id).children[0];
  const reset = lead('zoom-reset');
  const box = node => [node.props.width, node.props.height, node.props.shrink];
  assert.deepEqual([reset.tag, reset.props.ariaHidden], ['view', 1], 'a hidden space first');
  assert.deepEqual(box(reset), box(lead('zoom-in')), 'as wide as the icon');
});

test('icon column: a checkable row keeps the space beside an icon row, a submenu\'s panel follows its own rows, and a menu with no icons keeps none', async () => {
  const screen = await renderPage(`
    import { Menu } from '@liulidesign/core/Menu';
    export function render() {
      return <page>
        <Menu label="Plain" data-testid="plain" items={[{ label: 'Copy', onClick: () => {}, 'data-testid': 'copy' }]}><text>Plain</text></Menu>
        <Menu label="Mixed" data-testid="mixed" items={[
          { label: 'Share', icon: 'share', onClick: () => {} },
          { type: 'checkbox', label: 'Pinned', value: false, onChange: () => {}, 'data-testid': 'pinned' },
          { label: 'Move to', 'data-testid': 'move', items: [{ label: 'Inbox', icon: 'folder', onClick: () => {} }, { label: 'Notes', onClick: () => {}, 'data-testid': 'notes' }] },
        ]}><text>Mixed</text></Menu>
      </page>;
    }
  `, { env: { viewport: { width: 1024, height: 768 } } });
  const isSpaced = id => screen.getByTestId(id).children[0].props.ariaHidden === 1;
  screen.press(screen.getByTestId('plain'));
  assert.equal(isSpaced('copy'), false, 'the label first');
  screen.press(screen.getByTestId('mixed'));
  assert.equal(isSpaced('pinned'), true, 'known from the data, before any layout');
  screen.press(screen.getByTestId('move'));
  assert.equal(isSpaced('notes'), true, 'the submenu\'s own icon row');
});

test('drilled, a menu named in the other direction is isolated once in the back row', async () => {
  const screen = await renderPage(`
    import { Menu } from '@liulidesign/core/Menu';
    export function render() {
      return <page><Menu label="\u05ea\u05e4\u05e8\u05d9\u05d8" data-testid="menu" items={[
        { label: 'Move to', 'data-testid': 'move', items: [{ label: 'Notes', onClick: () => {} }] },
      ]}><text>Open</text></Menu></page>;
    }
  `);
  screen.press(screen.getByTestId('menu'));
  screen.press(screen.getByTestId('move'));
  assert.equal(screen.getByTestId('move-back').props.ariaLabel, 'Back to \u2068\u05ea\u05e4\u05e8\u05d9\u05d8\u2069');
});

test('drilled, a submenu under a group heading takes the panel; the group\'s other rows and heading give way', async () => {
  const screen = await renderPage(`
    import { Menu } from '@liulidesign/core/Menu';
    export function render() {
      return <page><Menu label="File" data-testid="menu" items={[
        { type: 'group', label: 'Share', items: [
          { label: 'Copy link', onClick: () => {} },
          { label: 'Send to', 'data-testid': 'send', items: [{ label: 'Mail', onClick: () => {}, 'data-testid': 'mail' }] },
        ] },
      ]}><text>Open</text></Menu></page>;
    }
  `);
  screen.press(screen.getByTestId('menu'));
  screen.press(screen.getByTestId('send'));
  assert.ok(screen.getByTestId('mail'));
  assert.deepEqual(['Copy link', 'Share'].map(text => screen.queryAll(node => textOf(node) === text).length), [0, 0]);
});

test('header and footer sit around the rows and are not rows; with the menu\'s keepOpen an action keeps it open, and a row\'s keepOpen={false} closes it', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { Menu } from '@liulidesign/core/Menu';
    export function render() {
      const zoom = useLocal(100);
      return (
        <page>
          <Menu label="View" keepOpen header={<text>Zoom {zoom.value}%</text>} footer={<text>Ctrl and + also zoom</text>}
            items={[{ label: 'Zoom in', onClick: () => zoom.set(zoom.value + 10), 'data-testid': 'in' }, { label: 'Reset', keepOpen: false, onClick: () => zoom.set(100), 'data-testid': 'reset' }]} data-testid="m">
            <text>View</text>
          </Menu>
        </page>
      );
    }
  `);
  screen.press(screen.getByTestId('m'));
  const panel = screen.getByTestId('m-panel');
  assert.deepEqual(panel.children.map(child => textOf(child)), ['Zoom 100%', 'Zoom inReset', 'Ctrl and + also zoom']);
  screen.press(screen.getByTestId('in'));
  screen.press(screen.getByTestId('in'));
  screen.getByText('Zoom 120%');
  assert.equal(menus(screen).length, 1, 'still open');
  screen.press(screen.getByTestId('reset'));
  assert.equal(menus(screen).length, 0, 'the row closes it');
});

test('Controlled: opened from code, the menu names its trigger as its anchor, so it sits under it', async () => {
  const screen = await renderExample('Menu/Menu', 'Controlled');
  screen.press(screen.getByTestId('controlled-open'));
  const menu = screen.getByTestId('export-panel');
  const trigger = screen.getByTestId('export');
  assert.ok(menu.props.anchorTo, 'the panel is anchored');
  assert.ok(trigger.props.anchorName?.split('\n').includes(menu.props.anchorTo), 'to the trigger');
  screen.press(screen.getByTestId('export-pdf'));
  assert.equal(menus(screen).length, 0, 'choosing closes it, and the app hears');
  screen.getByText('Exported as PDF');
});

test('openOn="context": the children are the target, in a plain wrapper; disabled stops it listening for the ask', async () => {
  const screen = await renderPage(`
    import { Menu } from '@liulidesign/core/Menu';
    export function render() {
      return <page><Menu openOn="context" label="Row" items={[{ label: 'Copy', onClick: () => {} }]} disabled data-testid="row"><text>Row</text></Menu></page>;
    }
  `);
  const row = screen.getByTestId('row');
  assert.equal(row.tag, 'view', 'a wrapper, not a button');
  assert.equal(Object.keys(row.props).some(key => /context/i.test(key)), false, 'disabled: it does not listen for the ask');
});

test('Context: nothing is open until a row is asked for its menu; the row listens for the ask', async () => {
  const screen = await renderExample('Menu/Menu', 'Context');
  assert.equal(menus(screen).length, 0);
  const row = screen.getByTestId('note-coast');
  assert.ok(Object.keys(row.props).some(key => /context/i.test(key)), JSON.stringify(Object.keys(row.props)));
});

const ask = async (screen, id, pointer) => {
  screen.fire(screen.getByTestId(id), 'onContextMenu', JSON.stringify({ pageX: 120, pageY: 200, pointer }));
  await new Promise(resolve => setImmediate(resolve));
};
const status = screen => screen.queryAll(node => node.props.role === 'status').map(node => node.text ?? node.children.map(child => child.text).join('')).join('');

test('Context: from a finger the menu docks over a scrim, clear of both sides alike; an item runs its action and closes it', async () => {
  const screen = await renderExample('Menu/Menu', 'Context');
  await ask(screen, 'note-coast', 'touch');
  const sheet = screen.getByTestId('note-coast-panel');
  assert.notEqual(sheet.props.position, 'fixed', 'placed in its layer: a fixed box stops at the bottom safe area');
  assert.deepEqual([sheet.props.marginLeft, sheet.props.marginRight], ['auto', 'auto'], 'the sheet is as far from one edge as from the other');
  assert.equal(sheet.props.marginBottom, 8, 'glass floats clear of the bottom edge');
  assert.equal(screen.getByTestId('note-coast-panel-backdrop').props.background, 'scrim', 'the page is dimmed under it');
  const remove = screen.queryAll(node => node.tag === 'text' && node.text === 'Delete');
  assert.deepEqual(remove.map(node => node.props.color), ['danger'], 'a destructive item is named in the danger role');
  screen.press(screen.getByTestId('pin-coast'));
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(status(screen), 'Pinned Trip to the coast', 'the action ran');
  assert.equal(menus(screen).length, 0, 'and the menu closed');
});

test('Context: the scrim closes the docked menu and runs nothing; from a mouse the page is not dimmed', async () => {
  const screen = await renderExample('Menu/Menu', 'Context');
  await ask(screen, 'note-reading', 'touch');
  screen.press(screen.getByTestId('note-reading-panel-backdrop'));
  await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual([menus(screen).length, status(screen)], [0, '']);
  await ask(screen, 'note-reading', 'mouse');
  const menu = screen.getByTestId('note-reading-panel');
  assert.equal(menu.props.role, 'menu');
  assert.equal(menu.props.position, 'absolute');
  assert.notEqual(screen.getByTestId('note-reading-panel-backdrop').props.background, 'scrim');
});

test('ContextSubmenu: the rows open on the ask, a link row among them, and run their action', async () => {
  const screen = await renderExample('Menu/Menu', 'ContextSubmenu');
  await ask(screen, 'photo-dunes', 'mouse');
  const labels = screen.queryAll(node => node.props.role === 'menuitem').map(node => node.props.ariaLabel);
  assert.deepEqual(labels.slice(0, 4), ['Add to album', 'Share', 'Album settings', 'Delete']);
  assert.deepEqual([screen.getByTestId('album-settings').tag, screen.getByTestId('album-settings').props.link], ['button', 1], 'a row with to goes to its page');
  screen.press(screen.getByTestId('photo-delete'));
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(status(screen), 'Deleted Dunes at noon');
});

test('Context: at a point the menu is as wide as its widest item, up to 90 % of the screen, so a long label sets its width before it wraps and the menu grows taller with it', async () => {
  const screen = await renderExample('Menu/Menu', 'Context');
  await ask(screen, 'note-coast', 'mouse');
  const menu = screen.getByTestId('note-coast-panel');
  assert.deepEqual([menu.props.minWidth, menu.props.maxWidth, menu.props.width, menu.props.height], [192, 351, undefined, undefined], 'at least 192 pt, at most 90 % of the 390 pt screen');
  const label = screen.queryAll(node => node.tag === 'text' && node.text === 'Pin to top')[0];
  const text = label.parent;
  assert.deepEqual([text.props.flexBasis, text.props.grow, text.props.minWidth], [undefined, 1, 0], 'the label\'s own width counts toward the menu\'s');
  assert.equal(label.parent.parent.props.height, undefined, 'an item has no fixed height: a wrapped label makes it taller');
});

test('ContextSubmenu: from a finger the docked sheet has no room beside a row, so a submenu takes its place under a row back to the menu; Back goes up a level, not out', async () => {
  const screen = await renderExample('Menu/Menu', 'ContextSubmenu');
  await ask(screen, 'photo-dunes', 'touch');
  screen.press(screen.getByTestId('add-album'));
  assert.equal(menus(screen).length, 1, 'one menu in the tree: no second popover');
  const back = screen.getByTestId('add-album-back');
  assert.deepEqual([back.props.ariaLabel, back.props.role], ['Back to Dunes at noon', 'menuitem']);
  assert.equal(screen.getByTestId('add-album-panel').props.ariaLabel, 'Add to album');
  assert.equal(screen.queryAll(node => node.tag === 'text' && node.text === 'Share').length, 0, 'the sheet\'s rows give way');
  screen.escape();
  assert.equal(menus(screen).length, 1, 'back inside the submenu goes up a level');
  assert.equal(screen.queryAll(node => node.tag === 'text' && node.text === 'Share').length, 1, 'the sheet\'s rows again');
  screen.escape();
  assert.equal(menus(screen).length, 0, 'from the top, back closes the sheet');
  await ask(screen, 'photo-dunes', 'touch');
  screen.press(screen.getByTestId('add-album'));
  screen.press(screen.getByTestId('album-holidays'));
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(status(screen), 'Added to Holidays');
});

test('ContextSubmenu: at a point, from a mouse, the submenu opens beside its row', async () => {
  const screen = await renderExample('Menu/Menu', 'ContextSubmenu');
  await ask(screen, 'photo-dunes', 'mouse');
  screen.press(screen.getByTestId('add-album'));
  assert.throws(() => screen.getByTestId('add-album-back'), /no node/, 'no back row');
  assert.equal(screen.getByTestId('add-album-panel').props.role, 'menu', 'its own menu beside the row');
});

test('ContextSubmenu: onOpenChange tells the app the menu is up, and again when it closes, so the row stays marked meanwhile', async () => {
  const screen = await renderExample('Menu/Menu', 'ContextSubmenu');
  const row = () => screen.getByTestId('dunes-row');
  const idle = row().props.background;
  await ask(screen, 'photo-dunes', 'mouse');
  assert.notEqual(row().props.background, idle);
  screen.press(screen.getByTestId('photo-delete'));
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(row().props.background, idle);
});

test('a closed menu builds only its trigger: its rows, their state and its header run when it opens', async () => {
  const screen = await renderPage(`
    import { Menu } from '@liulidesign/core/Menu';
    import { Button } from '@liulidesign/core/Button';
    function Probe() { globalThis.probes = (globalThis.probes ?? 0) + 1; return <text>⌘O</text>; }
    export function render() {
      return <page>
        <Menu label="File" header={<Probe />} items={[{ label: 'Open', onClick: () => {}, endContent: <Probe /> }, { label: 'Close', onClick: () => {} }]}><Button label="File" data-testid="file" /></Menu>
        <Menu openOn="context" label="Row" items={[{ label: 'Rename', onClick: () => {}, endContent: <Probe /> }]}><text data-testid="row">Row</text></Menu>
      </page>;
    }`);
  assert.equal(screen.host.probes ?? 0, 0, 'nothing inside a closed menu runs');
  // Each Menu and its inner form, the trigger's wiring and the Button: no panel, no rows.
  assert.ok(screen.lastRender().components <= 6, `closed: ${screen.lastRender().components} components`);
  screen.press(screen.getByTestId('file'));
  assert.equal(screen.host.probes, 2, 'the header and the row end, in the frame it opens');
  assert.equal(screen.queryAll(node => node.props.role === 'menuitem').length, 2);
});

test('a malformed row is refused while its menu is closed', async () => {
  await assert.rejects(renderPage(`
    import { Menu } from '@liulidesign/core/Menu';
    export function render() { return <page><Menu label="Go" items={[{ label: 'Nowhere' }]}><text>Go</text></Menu></page>; }`), /"Nowhere" needs onClick, to or items/);
});

test('Context: at a point the menu opens toward the inline end, mirrored in right-to-left, and keeps its measured width on the page', async () => {
  const at = async (screen, x) => {
    screen.fire(screen.getByTestId('note-coast'), 'onContextMenu', JSON.stringify({ pageX: x, pageY: 200, pointer: 'mouse' }));
    await new Promise(resolve => setImmediate(resolve));
    return screen.getByTestId('note-coast-panel');
  };
  const ltr = await renderExample('Menu/Menu', 'Context');
  assert.equal((await at(ltr, 120)).props.insetInlineStart, 120);
  ltr.layout(ltr.getByTestId('note-coast-panel'), { width: 300, height: 200 });
  assert.equal((await at(ltr, 200)).props.insetInlineStart, 90, 'a 300 pt menu at 200 of 390 moves in to end at the page\'s edge');
  const rtl = await renderExample('Menu/Menu', 'Context', { env: { direction: 'rtl' } });
  assert.equal((await at(rtl, 300)).props.insetInlineStart, 90, 'its start edge, the right one, at the point: 390 - 300');
});

test('a glass menu on a narrow window eases its height with its reveal, so a submenu does not jump', async () => {
  const screen = await renderPage(`
    import { Menu } from '@liulidesign/core/Menu';
    import { Button } from '@liulidesign/core/Button';
    export function render() {
      return <page><Menu label="More" items={[{ label: 'Move', items: [{ label: 'Inbox', onClick: () => {} }] }]}><Button label="More" data-testid="more" /></Menu></page>;
    }
  `, { viewport: { width: 390, height: 800 } });
  screen.press(screen.getByTestId('more'));
  const { glass, transition } = menus(screen)[0].props;
  assert.equal(glass, 'regular');
  assert.deepEqual(wire(transition).properties, ['size', 'opacity', 'transform']);
});

test('on a phone a glass menu is as round as a sheet and its rows follow; wide, or with a header, it is not', async () => {
  const source = `
    import { Menu } from '@liulidesign/core/Menu';
    import { Button } from '@liulidesign/core/Button';
    const items = [{ label: 'Copy', onClick: () => {}, 'data-testid': 'copy' }];
    export function render() { return <page>
      <Menu label="Plain" items={items}><Button label="Plain" data-testid="plain" /></Menu>
      <Menu label="Headed" glass header={<text>Hi</text>} items={items}><Button label="Headed" data-testid="headed" /></Menu>
    </page>; }
  `;
  const shape = async (env, id) => {
    const screen = await renderPage(source, env);
    screen.press(screen.getByTestId(id));
    return [menus(screen)[0].props.radius, screen.getByTestId('copy').props.radius];
  };
  const phone = { env: { sizeClass: 'compact', viewport: { width: 390, height: 800 } } };
  const [panel, row] = await shape(phone, 'plain');
  assert.ok(Math.abs(panel - 8 - row) < 1, `concentric: ${panel} and ${row}`);
  assert.ok(panel > 30);
  assert.ok((await shape(phone, 'headed'))[0] < 20);
  assert.ok((await shape({ env: { sizeClass: 'regular', viewport: { width: 1024, height: 768 } } }, 'plain'))[0] < 20);
});

test('at a point the menu stays inside the page: it moves up from the point as far as its height asks for', async () => {
  const screen = await renderExample('Menu/Menu', 'Context', { env: { viewport: { width: 1200, height: 900 } } });
  const page = 900;
  const askAt = async pageY => {
    screen.fire(screen.getByTestId('note-coast'), 'onContextMenu', JSON.stringify({ pageX: 20, pageY, pointer: 'mouse' }));
    await new Promise(resolve => setImmediate(resolve));
    return screen.getByTestId('note-coast-panel');
  };
  let menu = await askAt(300);
  screen.layout(menu, { width: 200, height: 120 });
  menu = screen.getByTestId('note-coast-panel');
  assert.equal(menu.props.insetTop, 300, 'where it was asked for, as there is room');
  screen.layout(menu, { width: 200, height: page - 200 });
  menu = screen.getByTestId('note-coast-panel');
  assert.equal(menu.props.insetTop, 192, 'up, 8 clear of the foot');
  screen.layout(menu, { width: 200, height: page - 16 });
  menu = screen.getByTestId('note-coast-panel');
  assert.deepEqual([menu.props.insetTop, menu.props.maxHeight], [8, page - 16], 'as tall as the page has room for');
});

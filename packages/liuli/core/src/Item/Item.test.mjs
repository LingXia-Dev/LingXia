import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { described, hintOf, renderExample, renderPage } from '../testing/harness.mjs';
// Wire props arrive decoded, built in the page's realm; this copies them into the test's.
const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));

test('Navigation: each row is one button named by its title, described by its second line, and runs once', async () => {
  const screen = await renderExample('Item/Item', 'Navigation');
  const row = screen.getByTestId('note-n2');
  assert.equal(row.tag, 'button');
  assert.equal(row.props.ariaLabel, 'Trip to the coast');
  assert.deepEqual(described(screen, row), ['Edited yesterday']);
  assert.ok(row.children.some(node => node.tag === 'vector' && node.props.ariaHidden), 'a hidden chevron');
  assert.equal(row.props.minHeight, 48);
});

test('ItemList: a named list whose rows sit in listitems, plain or pressable', async () => {
  for (const [example, testId, rows] of [['Navigation', 'note-n2', 3], ['Values', 'version', 2]]) {
    const screen = await renderExample('Item/Item', example);
    const [list] = screen.queryAll(node => node.props.role === 'list');
    assert.ok(list.props.ariaLabel, `${example}: the list is named`);
    const items = screen.queryAll(node => node.props.role === 'listitem');
    assert.equal(items.length, rows);
    assert.ok(items.some(item => item.children.includes(screen.getByTestId(testId))), `${example}: the row is a listitem's child`);
  }
});

test('an Item outside an ItemList is not wrapped', async () => {
  const screen = await renderExample('Item/Item', 'WithControl');
  assert.equal(screen.queryAll(node => node.props.role === 'listitem').length, 0);
});

test('a pressable row runs its onClick once per press', async () => {
  const screen = await renderPage(`
    import { Item } from '@liulidesign/core/Item';
    import { useLocal } from '@lingxia/view';
    export function render() {
      const presses = useLocal(0);
      return <page>
        <Item label="Wi-Fi" onClick={() => presses.set(count => count + 1)} data-testid="row" />
        <text data-testid="presses">{String(presses.value)}</text>
      </page>;
    }
  `);
  screen.press(screen.getByTestId('row'));
  screen.rerender({});
  assert.equal(textOf(screen.getByTestId('presses')), '1');
});

test('Values: a plain row is not a button, and its end content stays readable', async () => {
  const screen = await renderExample('Item/Item', 'Values');
  const row = screen.getByTestId('version');
  assert.notEqual(row.tag, 'button');
  assert.equal(row.props.ariaLabel, undefined);
  const end = row.children.at(-1);
  assert.equal(end.props.ariaHidden, undefined);
  assert.equal(textOf(end), '2.4.1');
});

test('WithControl: the control at the end is its own button', async () => {
  const screen = await renderExample('Item/Item', 'WithControl');
  const action = screen.getByTestId('account-action');
  assert.equal(action.props.ariaLabel, 'Sign out');
  screen.press(action);
  assert.equal(screen.getByTestId('account-action').props.ariaLabel, 'Sign in');
  assert.ok(textOf(screen.getByTestId('account')).includes('Signed out'));
});

test('Disabled: takes no press and is described by the reason instead of its second line', async () => {
  const screen = await renderExample('Item/Item', 'Disabled');
  const row = screen.getByTestId('export');
  assert.equal(row.props.onClick, undefined);
  assert.deepEqual(described(screen, row), ['Available once a change is saved']);
  assert.equal(screen.queryAll(node => textOf(node) === 'Download every change as a file').length, 0);
});

test('Destructive: the variant colors the label only', async () => {
  const screen = await renderExample('Item/Item', 'Destructive');
  const row = screen.getByTestId('delete-row');
  assert.equal(row.props.ariaLabel, 'Delete account');
  assert.equal(screen.getByText('Delete account').props.color, 'danger');
  assert.equal(screen.getByText('Removes your notes from every device').props.color, 'text-muted');
});

test('Selection: the chosen row reads as selected, the others as not, and a press moves the choice', async () => {
  const screen = await renderExample('Item/Item', 'Selection');
  const selected = () => ['inbox', 'drafts', 'sent'].map(id => screen.getByTestId(`mailbox-${id}`).props.ariaSelected);
  assert.deepEqual(selected(), [1, 0, 0]);
  screen.press(screen.getByTestId('mailbox-sent'));
  screen.rerender({});
  assert.deepEqual(selected(), [0, 0, 1]);
});

test('a row without selected has no selected state', async () => {
  const screen = await renderExample('Item/Item', 'Navigation');
  assert.equal(screen.getByTestId('note-n1').props.ariaSelected, undefined);
});

test('Swipe: a row with actions slides over them; a reader is offered them by name, and running one closes the row first', async () => {
  const screen = await renderExample('Item/Item', 'Swipe');
  const slide = () => screen.getByTestId('mail-m2-swipe');
  assert.deepEqual(wire(slide().props.drag), { axis: 'x', points: [0, -144], index: 0 }, 'closed, or open by two actions of 72 px');
  assert.equal(slide().props.ariaLabel, 'Ben Okafor');
  assert.equal(slide().props.background, 'surface', 'the row covers its actions while it rests');
  const ids = String(slide().props.ariaActions).split(' ');
  assert.deepEqual(ids.map(id => textOf(screen.queryAll(node => node.props.elementId === id)[0])), ['Flag', 'Delete'], 'offered by their labels');
  const row = screen.getByTestId('mail-m2');
  assert.equal(row.tag, 'button');
  assert.equal(row.parent, slide(), 'the pressable row moves inside the slide');
  const remove = screen.getByTestId('mail-m2-delete');
  assert.deepEqual([remove.props.width, remove.props.background, remove.props.color], [72, 'danger-solid', 'on-danger-solid']);
  assert.equal(remove.children.filter(node => node.tag === 'vector').length, 1, 'an icon over the label');
  screen.press(screen.getByTestId('mail-m2-flag'));
  assert.equal(textOf(screen.getByTestId('mail-m2')).includes('Flagged'), true);
  screen.press(screen.getByTestId('mail-m2-delete'));
  assert.equal(screen.queryAll(node => node.testId === 'mail-m2').length, 0);
  assert.equal(screen.queryAll(node => node.props.role === 'listitem').length, 2);
});

test('ItemList: a title names the list and is drawn once; the line under it follows the rows', async () => {
  const screen = await renderExample('Item/Item', 'Swipe');
  const list = screen.getByTestId('inbox');
  assert.equal(list.props.role, 'list');
  assert.equal(list.props.ariaLabel, 'Inbox');
  const [title, , note] = list.parent.children;
  assert.deepEqual([title.text, title.props.ariaHidden, title.props.color, title.props.fontSize], ['Inbox', 1, 'text-muted', 13]);
  assert.equal(note.text, 'Drag a message to the side to flag or delete it.');
  const plain = await renderExample('Item/Item', 'Selection');
  assert.equal(plain.getByTestId('mailboxes').parent.children.length, 1, 'without a title or a description the list stands alone');
});

test('density: a compact list makes its rows 40 px; a row\'s own density wins', async () => {
  const screen = await renderExample('Item/Item', 'Compact');
  assert.equal(screen.getByTestId('file-Notes.md').props.minHeight, 40);
  const mixed = await renderPage(`
    import { Item, ItemList } from '@liulidesign/core/Item';
    export function render() {
      return <page><ItemList label="L" density="compact"><Item label="A" data-testid="a" /><Item label="B" density="comfortable" data-testid="b" /></ItemList><Item label="C" data-testid="c" /></page>;
    }
  `);
  assert.deepEqual(['a', 'b', 'c'].map(id => mixed.getByTestId(id).props.minHeight), [40, 48, 48]);
});

test('startIcon: an icon by name in a 32 px tinted square before the text, not read', async () => {
  const screen = await renderPage(`
    import { Item } from '@liulidesign/core/Item';
    export function render() { return <page><Item label="Inputs" description="Fields to type in" startIcon="text-input" hasChevron onClick={() => {}} data-testid="row" /></page>; }
  `);
  const slot = screen.getByTestId('row').children[0];
  const tile = slot.children[1];
  assert.deepEqual([tile.props.width, tile.props.height, tile.props.background, slot.props.ariaHidden], [32, 32, 'accent-soft', 1]);
  assert.equal(tile.children[0].tag, 'vector');
});

test('At large text: the end content keeps its width; the text beside it yields and breaks long words', async () => {
  const screen = await renderExample('Item/Item', 'Values');
  const row = screen.getByTestId('version');
  const [text, end] = [row.children.find(node => node.children.some(child => child.text === 'Version')), row.children.at(-1)];
  assert.deepEqual([text.props.minWidth, text.props.basis ?? text.props.flexBasis, end.props.shrink], [0, 0, 0]);
  assert.equal(text.children[0].props.overflowWrap, 'break-word');
  assert.equal(row.props.height, undefined, 'the row grows with its text');
});

test('At large text: the start slot holds an avatar at its own size, never clamping it', async () => {
  const screen = await renderPage(`
    import { Item } from '@liulidesign/core/Item';
    import { Avatar } from '@liulidesign/core/Avatar';
    export function render() { return <page><Item label="Ana Lima" startContent={<Avatar name="Ana Lima" decorative data-testid="al" />} /></page>; }
  `);
  const avatar = screen.getByTestId('al');
  assert.deepEqual([avatar.props.width, avatar.props.height], [40, 40]);
  const slot = screen.queryAll(node => node.children?.includes(avatar))[0];
  assert.deepEqual([slot.props.shrink, slot.props.width, slot.props.height, slot.props.overflow], [0, undefined, undefined, undefined], 'a slot that never shrinks and never clamps');
});

test('a flush list has no border, corners or fill of its own; a list otherwise has all three', async () => {
  const screen = await renderPage(`
    import { Item, ItemList } from '@liulidesign/core/Item';
    export function render() {
      return <page>
        <ItemList label="Framed" data-testid="framed"><Item label="One" /></ItemList>
        <ItemList label="Flush" flush data-testid="flush"><Item label="One" /></ItemList>
      </page>;
    }
  `);
  const edge = node => [node.props.borderTopWidth, node.props.radius, node.props.background];
  assert.deepEqual(edge(screen.getByTestId('framed')), [1, 14, 'surface']);
  assert.deepEqual(edge(screen.getByTestId('flush')), [undefined, undefined, undefined]);
});

test('Links: a row with to is one link button, named by its label and read with its description', async () => {
  const screen = await renderExample('Item/Item', 'Links');
  const row = screen.getByTestId('link-text-input');
  assert.deepEqual([row.tag, row.props.link], ['button', 1]);
  assert.equal(row.props.ariaLabel, 'TextInput');
  assert.equal(typeof row.props.onClick, 'number');
  assert.deepEqual([screen.getByTestId('link-date-input').tag, screen.getByTestId('link-date-input').props.link], ['button', 1]);
});

test('endButton with to: the action is a link of its own; the row keeps its own press', async () => {
  const screen = await renderPage(`
    import { Item } from '@liulidesign/core/Item';
    export function render() {
      return <page><Item label="Lena's tablet" onClick={() => {}} data-testid="row"
        endButton={{ label: "Lena's tablet details", icon: 'info', to: { page: 'device' }, 'data-testid': 'details' }} /></page>;
    }
  `);
  const action = screen.getByTestId('details');
  assert.deepEqual([action.tag, action.props.link], ['button', 1]);
  assert.equal(action.props.ariaLabel, "Lena's tablet details");
  assert.equal(screen.getByTestId('row').tag, 'button');
});

test('Selection: a pressable row is named by its label and described by its end value, which is not read twice', async () => {
  const screen = await renderExample('Item/Item', 'Selection');
  const row = screen.queryAll(node => node.testId?.startsWith('mailbox-') && described(screen, node).length > 0)[0];
  assert.ok(row, 'a mailbox with a count');
  const [value] = described(screen, row);
  assert.match(value, /^\d+$/);
  const end = screen.queryAll(node => node.props.elementId === row.props.ariaDescribedBy.split(' ').at(-1))[0];
  assert.equal(end.props.ariaHidden, 1, 'the value is read as the description, not as a node of its own');
});

test('the second line comes first, then the end value; a value alone is the whole description', async () => {
  const screen = await renderPage(`
    import { Item, ItemList } from '@liulidesign/core/Item';
    export function render() {
      return <page><ItemList label="Inbox"><Item label="Saved replies" description="Kept for this inbox" endContent={<text>1 reply</text>} onClick={() => {}} data-testid="fixed" /><Item label="Saved replies" endContent={<text>1 reply</text>} onClick={() => {}} data-testid="value-only" /></ItemList></page>;
    }
  `);
  assert.deepEqual(described(screen, screen.getByTestId('fixed')), ['Kept for this inbox', '1 reply']);
  assert.deepEqual(described(screen, screen.getByTestId('value-only')), ['1 reply'], 'a value alone: "Saved replies, 1 reply"');
});

test('WithStatus: the badge sits on the name\'s line, never shrinks, and is read after the name, before the second line', async () => {
  const screen = await renderExample('Item/Item', 'WithStatus');
  const row = screen.getByTestId('member-alexandra');
  assert.equal(row.props.ariaLabel, 'Alexandra-Charlotte Montgomery', 'the name alone');
  assert.deepEqual(described(screen, row), ['Away', 'Back on Monday · 3 open tasks']);
  const name = screen.getByText('Alexandra-Charlotte Montgomery');
  assert.equal(name.parent.props.flexDirection, 'row');
  assert.deepEqual([name.props.whiteSpace, name.props.textOverflow, name.props.shrink], ['nowrap', 'ellipsis', 1], 'the name truncates');
  const beside = name.parent.children[1];
  assert.equal(beside.props.shrink, 0, 'the badge is never squeezed');
  assert.equal(beside.props.ariaHidden, 1, 'read once, as the description');
});

test('on a row that is not pressable the badge is read where it stands, after the name', async () => {
  const screen = await renderPage(`
    import { Item, ItemList } from '@liulidesign/core/Item';
    import { Badge } from '@liulidesign/core/Badge';
    export function render() {
      return <page><ItemList label="Plan"><Item label="Fiber 500" labelEnd={<Badge label="Current" />} description="Renews 3 May" data-testid="plan" /></ItemList></page>;
    }
  `);
  const row = screen.getByTestId('plan');
  assert.equal(row.props.ariaDescribedBy, undefined);
  assert.equal(screen.getByText('Current').props.ariaHidden, undefined);
});

test('WithRemove: the end action is its own button, never the row: its own name, not hidden, not read as the row\'s description', async () => {
  const screen = await renderExample('Item/Item', 'WithRemove');
  const row = screen.getByTestId('device-tablet');
  const remove = screen.getByTestId('device-tablet-remove');
  assert.equal(remove.tag, 'button');
  assert.equal(remove.props.ariaLabel, "Remove Lena's tablet");
  assert.equal(remove.props.ariaHidden, undefined);
  assert.equal(row.props.ariaLabel, "Lena's tablet");
  assert.deepEqual(described(screen, row), ['Online · 2 h today'], 'the action is not part of the row\'s description');
  assert.notEqual(remove.props.onClick, row.props.onClick, 'two handlers: pressing the action is not pressing the row');
  screen.press(remove);
  assert.ok(screen.getByText("Removed Lena's tablet"));
  assert.equal(screen.queryAll(node => node.props.text === "Opened Lena's tablet").length, 0);
});

test('WithRemove: the action keeps 32 pt inside the row, reaches the touch minimum around it, and sits at the inline end, neutral', async () => {
  const screen = await renderExample('Item/Item', 'WithRemove');
  const remove = screen.getByTestId('device-tablet-remove');
  assert.deepEqual([remove.props.width, remove.props.height], [32, 32], 'the host grows the touch target to 44, not the row');
  assert.equal(remove.props.color, 'text-muted');
  const row = screen.getByTestId('device-tablet');
  const parts = row.children;
  assert.equal(parts.at(-1), remove, 'last in the row, so at the inline end in either direction');
});

test('WithStop: an action that ends something at once is in danger', async () => {
  const screen = await renderExample('Item/Item', 'WithStop');
  assert.equal(screen.getByTestId('download-coast-stop').props.color, 'danger');
});

test('TitledLists: a list title and its note sit on the card\'s edge, with no inset of their own', async () => {
  const screen = await renderExample('Item/Item', 'TitledLists');
  const title = screen.getByText('Unclaimed tasks');
  const note = screen.getByText('Tasks wait here until someone on the team picks them up.');
  for (const node of [title, note]) assert.equal(node.props.paddingStart ?? node.props.paddingLeft ?? node.props.paddingHorizontal ?? 0, 0);
});

test('RightToLeft: the rows take the page direction; the action keeps its own name', async () => {
  const screen = await renderExample('Item/Item', 'RightToLeft');
  assert.equal(screen.getByTestId('rtl-family').props.direction, 'rtl');
  const action = screen.queryAll(node => node.tag === 'button' && node.props.ariaLabel === 'הסרת הטאבלט של לנה')[0];
  assert.ok(action, 'the end action is its own button');
});

test('WithFacts: each fact is its own text, read in order as the row\'s description, after its name', async () => {
  const screen = await renderExample('Item/Item', 'WithFacts');
  const row = screen.getByTestId('person-ines');
  const [id] = row.props.ariaDescribedBy.split(' ');
  const [node] = screen.queryAll(other => other.props.elementId === id);
  const texts = [];
  const walk = at => at.tag === 'text' ? texts.push(textOf(at)) : at.children?.forEach(walk);
  walk(node);
  assert.deepEqual(texts, ['ines.l@example.com', 'Invited by Oskar Lind to the spring launch project', 'Joined 23 days ago', 'Active yesterday']);
  assert.equal(row.props.ariaDescribedBy.split(' ').length, 1, 'the facts are the whole description');
  assert.deepEqual([node.children.map(child => child.tag), node.props.gap], [['text', 'text', 'text', 'text'], 4], 'each fact its own text, 4 apart, so a wrapped line stays with its fact');
});

test('descriptionLines cuts a string description; a node is drawn as given', async () => {
  const screen = await renderPage(`
    import { Item } from '@liulidesign/core/Item';
    export function render() { return <page><Item label="Note" description="A long line" descriptionLines={2} data-testid="cut" /></page>; }
  `);
  const [text] = screen.queryAll(node => node.tag === 'text' && textOf(node) === 'A long line');
  assert.equal(text.props.textLines, 2);
});

test('WithFacts: the avatar centers on a row of two lines and moves to the first line of a taller one; the chevron stays centered', async () => {
  const screen = await renderExample('Item/Item', 'WithFacts');
  const parts = id => {
    const row = screen.getByTestId(id);
    const [slot, text] = row.children;
    return { row, slot, strut: slot.children[0], text };
  };
  for (const [id, height, along] of [['person-oskar', 40, 'center'], ['person-ines', 98, 'start']]) {
    const { strut } = parts(id);
    assert.deepEqual([strut.text, strut.props.ariaHidden], ['\u200B', 1], 'an unseen one-line strut in the label style');
    screen.layout(strut, { width: 0, height: 22 });
    screen.layout(parts(id).text, { width: 280, height });
    const { row, slot } = parts(id);
    assert.equal(slot.props.alignSelf, along, `${id}: ${height} pt of text`);
    assert.equal(row.children.at(-1).props.alignSelf, undefined, 'the chevron follows the row, centered');
  }
});

test('At large text a trailing detail goes under the name; a control stays at the end', async () => {
  for (const [textScale, isUnder] of [[1.4, false], [2, true]]) {
    const values = await renderExample('Item/Item', 'Values', { env: { textScale } });
    const row = values.getByTestId('version');
    const end = row.children.at(-1);
    assert.equal(textOf(end) === '2.4.1', !isUnder, `the row's last part at ${textScale}`);
    assert.ok(textOf(row).includes('2.4.1'));
    const control = await renderExample('Item/Item', 'WithControl', { env: { textScale } });
    assert.equal(textOf(control.getByTestId('account').children.at(-1)), textOf(control.getByTestId('account-action')), `the control at ${textScale}`);
  }
});

test('Swipe: the row ticks as it comes to rest open or shut', async () => {
  const screen = await renderExample('Item/Item', 'Swipe');
  screen.drag(screen.getByTestId('mail-m2-swipe'), { phase: 'settle', index: 1 });
  assert.equal(screen.haptics(), 'selection');
  assert.equal(JSON.parse(JSON.stringify(screen.getByTestId('mail-m2-swipe').props.drag)).index, 1);
});

test('Reorder: each row ends in a named grip, a drop moves the row with its key, and the move is announced', async () => {
  const screen = await renderExample('Item/Item', 'Reorder');
  const grip = screen.getByTestId('stops-grip-bakery');
  assert.equal(grip.props.reorderHandle, 1);
  assert.equal(grip.props.ariaLabel, 'Move Bakery');
  const list = screen.queryAll(node => node.props.role === 'list')[0];
  screen.reorder(list, 1, 3);
  const labels = screen.queryAll(node => node.props.role === 'listitem').map(item => textOf(item));
  assert.deepEqual(labels, ['Home', 'Library', 'Station', 'Bakery']);
  assert.ok(screen.getByTestId('stops-grip-bakery'), 'the grip keeps its row\'s key');
  const [status] = screen.queryAll(node => node.props.role === 'status');
  assert.equal(textOf(status), 'Moved to place 4 of 4');
});

test('an ItemList without onReorder has no grips and no status', async () => {
  const screen = await renderExample('Item/Item', 'Navigation');
  assert.equal(screen.queryAll(node => node.props.reorderHandle).length, 0);
  assert.equal(screen.queryAll(node => node.props.role === 'status').length, 0);
});

test('a pressable row keeps its Timestamp\'s full moment: read as the row\'s description and shown in a hint', async () => {
  for (const press of ['onClick={() => {}}', "to={{ page: 'thread' }}"]) {
    const screen = await renderPage(`
      import { Item } from '@liulidesign/core/Item';
      import { Timestamp } from '@liulidesign/core/Timestamp';
      export function render() {
        return <page><Item label="Trip planning" ${press} data-testid="thread"
          endContent={<Timestamp value="2026-12-01T09:30" now="2026-12-19T10:00" data-testid="when" />} /></page>;
      }
    `);
    const row = screen.getByTestId('thread');
    const when = screen.getByTestId('when');
    assert.equal(textOf(when), '1 December', `${press}: the short form is drawn`);
    assert.deepEqual(described(screen, row), [when.props.ariaLabel], `${press}: the row is described by the full moment`);
    assert.equal(when.props.ariaLabel, '1 December, 9:30 AM', press);
    const hint = await hintOf(screen, when);
    assert.equal(textOf(hint), when.props.ariaLabel, `${press}: a resting pointer shows it whole`);
  }
});

test('an endButton names itself in a hint, as an icon button anywhere does', async () => {
  const screen = await renderExample('Item/Item', 'WithRemove');
  const remove = screen.getByTestId('device-tablet-remove');
  const hint = await hintOf(screen, remove);
  assert.ok(hint, 'the action has a hint');
  assert.equal(textOf(hint), "Remove Lena's tablet");
});

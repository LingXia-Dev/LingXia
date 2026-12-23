import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample, renderPage } from '../testing/harness.mjs';

const open = async () => {
  const screen = await renderExample('CommandPalette/CommandPalette', 'Commands');
  screen.press(screen.getByTestId('palette-open'));
  return screen;
};
const rows = screen => screen.queryAll(node => node.props.role === 'option');
const highlighted = screen => rows(screen).filter(row => row.props.ariaSelected === 1).map(row => row.testId);

test('Commands: a dialog with a search line over groups of results; the first row is highlighted', async () => {
  const screen = await open();
  const palette = screen.getByTestId('palette');
  assert.deepEqual([palette.props.role, palette.props.ariaLabel], ['dialog', 'Search commands']);
  assert.deepEqual(screen.queryAll(node => node.props.role === 'group').map(group => group.props.ariaLabel), ['Go to', 'Actions']);
  assert.equal(rows(screen).length, 7);
  assert.deepEqual(highlighted(screen), ['palette-all']);
  assert.equal(screen.getByTestId('palette-all').props.ariaLabel, 'All notes, G then A');
});

test('Commands: typing narrows the list, best match first; the arrows move the highlight; Return runs and closes', async () => {
  const screen = await open();
  const search = () => screen.getByTestId('palette-search');
  screen.type(search(), 's');
  assert.deepEqual(rows(screen).map(row => row.testId), ['palette-shared', 'palette-settings', 'palette-all', 'palette-share', 'palette-export'], 'from the start of the label first');
  screen.type(search(), 'sh');
  assert.deepEqual(rows(screen).map(row => row.testId), ['palette-shared', 'palette-share']);
  screen.key(search(), 'ArrowDown');
  assert.deepEqual(highlighted(screen), ['palette-share']);
  screen.key(search(), 'Enter');
  assert.equal(screen.queryAll(node => node.testId === 'palette').length, 0);
  screen.getByText('Last run: share');
});

test('Commands: a keyword finds a row its label does not, ranked after every label match', async () => {
  const screen = await open();
  const search = () => screen.getByTestId('palette-search');
  screen.type(search(), 'inv');
  assert.deepEqual(rows(screen).map(row => row.testId), ['palette-share']);
  screen.type(search(), 'se');
  assert.deepEqual(rows(screen).map(row => row.testId), ['palette-settings', 'palette-share'], 'Settings by its label, then Share by "send"');
  screen.type(search(), 'idd');
  assert.equal(rows(screen).length, 0, 'a keyword matches from the start of a word only');
});

test('Commands: a shortcut is drawn as key caps and read after the label; on a phone it is left out', async () => {
  const wide = await renderExample('CommandPalette/CommandPalette', 'Commands', { env: { sizeClass: 'regular', viewport: { width: 1024, height: 768 } } });
  wide.press(wide.getByTestId('palette-open'));
  assert.equal(wide.getByTestId('palette-new').props.ariaLabel, 'New note, Control Shift N');
  assert.ok(wide.queryAll(node => textOf(node) === 'Ctrl').length > 0);
  const phone = await renderExample('CommandPalette/CommandPalette', 'Commands', { env: { sizeClass: 'compact', viewport: { width: 393, height: 852 } } });
  phone.press(phone.getByTestId('palette-open'));
  assert.equal(phone.getByTestId('palette-new').props.ariaLabel, undefined);
  assert.equal(phone.queryAll(node => textOf(node) === 'Ctrl').length, 0);
});

test('Commands: a row\'s shortcut runs it with the palette closed or open; the app\'s own opens it', async () => {
  const screen = await renderExample('CommandPalette/CommandPalette', 'Commands');
  assert.equal(screen.command('Mod+Shift+N'), true);
  screen.getByText('Last run: new');
  assert.equal(screen.queryAll(node => node.testId === 'palette').length, 0, 'it stays closed');
  assert.equal(screen.command('Mod+K'), true);
  assert.equal(screen.getByTestId('palette').props.role, 'dialog');
  screen.command('Mod+Shift+N');
  assert.equal(screen.queryAll(node => node.testId === 'palette').length, 0, 'run from the open palette, it closes');
  const mac = await renderExample('CommandPalette/CommandPalette', 'Commands', { env: { sizeClass: 'regular', viewport: { width: 1024, height: 768 } } });
  mac.host.__lingxiaOs = 'macos'; // as the host tells the runtime
  mac.command('Mod+K');
  assert.equal(mac.getByTestId('palette-new').props.ariaLabel, 'New note, Command Shift N');
  assert.ok(mac.queryAll(node => textOf(node) === '⌘').length > 0);
});

test('a disabled row\'s shortcut runs nothing', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { CommandPalette } from '@liulidesign/core/CommandPalette';
    const groups = [{ label: 'Go', items: [{ id: 'locked', label: 'Locked', disabled: true, shortcut: 'Mod+L' }, { id: 'inbox', label: 'Inbox', shortcut: 'Mod+I' }] }];
    export function render() {
      const ran = useLocal('-');
      return <page>
        <CommandPalette open={false} onOpenChange={() => {}} label="Go to" groups={groups} onSelect={id => ran.set(id)} />
        <text data-testid="ran">{ran.value}</text>
      </page>;
    }
  `);
  assert.equal(screen.command('Mod+L'), false);
  assert.equal(screen.command('Mod+I'), true);
  assert.equal(textOf(screen.getByTestId('ran')), 'inbox');
});

test('Commands: nothing matching is said', async () => {
  const screen = await open();
  screen.type(screen.getByTestId('palette-search'), 'zzz');
  const note = screen.queryAll(node => node.props.role === 'status' && textOf(node) === 'No commands match');
  assert.equal(note.length, 1);
});

test('Commands: End goes to the last row that can be chosen, past the one that cannot', async () => {
  const screen = await open();
  screen.key(screen.getByTestId('palette-search'), 'End');
  assert.deepEqual(highlighted(screen), ['palette-share']);
});

test('At large text: the button that opens the palette stays inside its card and is not cut', async () => {
  const screen = await renderExample('CommandPalette/CommandPalette', 'Commands');
  const open = screen.getByTestId('palette-open');
  assert.deepEqual([open.props.maxWidthPercent, open.props.height, open.props.minHeight > 0], [100, undefined, true]);
  assert.equal(open.children.find(node => node.tag === 'text').props.whiteSpace, undefined, 'its label wraps only when the button alone is wider than the card');
});

test('a disabled first row is not highlighted; with no row that can be chosen nothing is; closed from outside, it opens again empty', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { CommandPalette } from '@liulidesign/core/CommandPalette';
    const groups = [{ label: 'Go', items: [{ id: 'locked', label: 'Locked', disabled: true }, { id: 'inbox', label: 'Inbox' }, { id: 'trash', label: 'Trash', disabled: true }] }];
    export function render() {
      const open = useLocal(true);
      return <page>
        <button data-testid="toggle" onClick={() => open.set(!open.value)}><text>Toggle</text></button>
        <CommandPalette open={open.value} onOpenChange={next => open.set(next)} label="Go to" groups={groups} onSelect={() => {}} data-testid="p" />
      </page>;
    }
  `);
  const search = () => screen.getByTestId('p-search');
  assert.deepEqual(highlighted(screen), ['p-inbox'], 'the first row that can be chosen');
  screen.key(search(), 'Home');
  screen.key(search(), 'End');
  assert.deepEqual(highlighted(screen), ['p-inbox']);
  screen.type(search(), 'locked');
  assert.deepEqual(highlighted(screen), [], 'only a disabled row matches');
  assert.equal(search().props.ariaActiveDescendant, undefined);
  for (const name of ['Home', 'End', 'ArrowDown']) screen.key(search(), name);
  assert.equal(search().props.ariaActiveDescendant, undefined);
  screen.press(screen.getByTestId('toggle'));
  screen.press(screen.getByTestId('toggle'));
  assert.equal(search().props.inputValue, '', 'the query does not outlive a close from outside');
  assert.deepEqual(highlighted(screen), ['p-inbox']);
});

test('Commands: on a wide screen the footer names the keys, each read by its name', async () => {
  const screen = await renderExample('CommandPalette/CommandPalette', 'Commands', { env: { sizeClass: 'regular' } });
  screen.press(screen.getByTestId('palette-open'));
  const keys = screen.queryAll(node => node.props.role === 'img' || node.props.ariaLabel === 'Escape').map(node => node.props.ariaLabel);
  assert.ok(['Up and down arrows', 'Enter', 'Escape'].every(name => keys.includes(name)), keys.join(', '));
  assert.ok(['Move', 'Choose', 'Close'].every(words => screen.queryAll(node => node.text === words).length === 1));
});

test('Inline: in the page, words before anything is typed, other words when nothing matches; a choice runs and the palette stays', async () => {
  const screen = await renderExample('CommandPalette/CommandPalette', 'Inline');
  const note = () => screen.queryAll(node => node.props.role === 'status').map(textOf);
  assert.deepEqual([screen.getByTestId('people').props.role, screen.getByTestId('people').props.ariaLabel], ['group', 'Find a person']);
  assert.deepEqual(note(), ['Type a name to find someone']);
  screen.type(screen.getByTestId('people-search'), 'zz');
  assert.deepEqual(note(), ['Nobody by that name']);
  screen.type(screen.getByTestId('people-search'), 'r');
  const rui = screen.getByTestId('people-rui');
  assert.equal(rui.props.ariaLabel, 'Rui Costa, Away', 'the face is not read; the badge is read as its label');
  assert.equal(screen.queryAll(node => node.text === 'Away').length, 1, 'the badge is drawn once');
  screen.press(rui);
  assert.ok(screen.getByTestId('people-search'), 'still in the page');
  assert.ok(note().includes('Picked: rui'));
  assert.equal(screen.queryAll(node => node.text === 'Move').length, 0, 'footer={null} leaves the key hints out');
});

test('an app matching on its own hears the query emptied when the palette closes, by a choice, a request or from outside', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { CommandPalette } from '@liulidesign/core/CommandPalette';
    const all = [{ id: 'inbox', label: 'Inbox' }, { id: 'trash', label: 'Trash' }];
    export function render() {
      const open = useLocal(true);
      const typed = useLocal('');
      const groups = [{ label: 'Go', items: all.filter(item => item.label.toLowerCase().includes(typed.value)) }];
      return <page>
        <button data-testid="toggle" onClick={() => open.set(!open.value)}><text>Toggle</text></button>
        <text data-testid="typed">{'[' + typed.value + ']'}</text>
        <CommandPalette open={open.value} onOpenChange={next => open.set(next)} label="Go to" groups={groups} onSelect={() => {}} onQueryChange={typed.set} data-testid="p" />
      </page>;
    }
  `);
  const typed = () => textOf(screen.getByTestId('typed'));
  screen.type(screen.getByTestId('p-search'), 'tr');
  assert.equal(typed(), '[tr]');
  screen.press(screen.getByTestId('p-trash'));
  assert.equal(typed(), '[]', 'a choice closes it and empties the query');
  screen.press(screen.getByTestId('toggle'));
  screen.type(screen.getByTestId('p-search'), 'in');
  screen.escape();
  assert.equal(typed(), '[]', 'and so does a close request');
  screen.press(screen.getByTestId('toggle'));
  screen.type(screen.getByTestId('p-search'), 'in');
  screen.press(screen.getByTestId('toggle'));
  screen.press(screen.getByTestId('toggle'));
  screen.focus(screen.getByTestId('p-search'));
  assert.equal(typed(), '[]', 'closed from outside: the next opening reports it as focus arrives');
  assert.ok(screen.queryAll(node => node.testId === 'p-trash').length === 1, 'every row is listed again');
});

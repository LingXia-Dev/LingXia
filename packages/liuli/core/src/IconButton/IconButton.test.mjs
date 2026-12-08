import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { described, renderExample, renderPage, isSpinner } from '../testing/harness.mjs';

const icon = node => node.children.find(child => child.tag === 'vector');

test('Toolbar: a button named by its label, with nothing drawn but the icon; a press runs it', async () => {
  const screen = await renderExample('IconButton/IconButton', 'Toolbar');
  const like = () => screen.getByTestId('like');
  assert.equal(like().tag, 'button');
  assert.equal(like().props.ariaLabel, 'Like');
  assert.equal(textOf(like()), '', 'no visible text');
  assert.deepEqual(like().children.map(child => child.tag), ['vector']);
  assert.equal(icon(like()).props.ariaHidden, 1);
  assert.deepEqual([like().props.width, like().props.height], [40, 40]);
  assert.equal(like().props.background, '#00000000', 'quiet by default');
  screen.press(like());
  screen.press(like());
  assert.equal(textOf(screen.getByTestId('likes')), '2 likes');
});

test('Variants: Button\'s fills, with the icon in the fill\'s text colour', async () => {
  const screen = await renderExample('IconButton/IconButton', 'Variants');
  assert.deepEqual([screen.getByTestId('add').props.background, screen.getByTestId('add').props.color], ['accent-solid', 'on-accent-solid']);
  assert.equal(screen.getByTestId('quiet').props.background, '#00000000');
});

test('Sizes: 32, 40 and 48 points square, the icon 16, 18 and 20', async () => {
  const screen = await renderExample('IconButton/IconButton', 'Sizes');
  const sizes = ['small', 'medium', 'large'].map(id => screen.getByTestId(id));
  assert.deepEqual(sizes.map(button => [button.props.width, button.props.height]), [[32, 32], [40, 40], [48, 48]]);
  assert.deepEqual(sizes.map(button => icon(button).props.width), [16, 18, 20]);
  assert.ok(sizes.every(button => button.props.shrink === 0));
});

test('states: busy shows the spinner under the same name; disabled reads its reason', async () => {
  const busy = (await renderExample('IconButton/IconButton', 'StateBusy')).getByTestId('busy');
  assert.equal(busy.props.ariaLabel, 'Refresh');
  assert.equal(busy.props.ariaBusy, 1);
  assert.equal(busy.children.filter(isSpinner).length, 1);
  const screen = await renderExample('IconButton/IconButton', 'StateDisabled');
  const disabled = screen.getByTestId('disabled');
  assert.equal(disabled.props.onClick, undefined, 'a disabled button takes no press');
  assert.deepEqual(described(screen, disabled), ['Nothing new to load']);
});

test('InRows: each row\'s button is named with its row, and removes it', async () => {
  const screen = await renderExample('IconButton/IconButton', 'InRows');
  const remove = screen.getByTestId('remove-Notes.txt');
  assert.equal(remove.props.ariaLabel, 'Remove Notes.txt');
  assert.equal(remove.props.width, 32);
  screen.press(remove);
  assert.equal(screen.queryAll(node => node.props.role === 'listitem').length, 2);
});

test('edge: a trailing icon button hangs its inset past the edge, so the drawing meets the content edge', async () => {
  const screen = await renderPage(`
    import { IconButton } from '@liulidesign/core/IconButton';
    export function render() { return <page><IconButton label="More" icon="more" size="md" edge="end" data-testid="more" /></page>; }
  `);
  assert.equal(screen.getByTestId('more').props.marginInlineEnd, -14.75);
});

test('hint: the label shows on hover and focus by default; hasTooltip={false} turns it off; a Tooltip around it is the only hint', async () => {
  const screen = await renderPage(`
    import { IconButton } from '@liulidesign/core/IconButton';
    import { Tooltip } from '@liulidesign/core/Tooltip';
    export function render() {
      return <page><view className="flex-row">
        <IconButton label="Undo" icon="undo" data-testid="undo" />
        <IconButton label="Redo" icon="redo" hasTooltip={false} data-testid="redo" />
        <Tooltip content="Share it" open><IconButton label="Share" icon="share" data-testid="share" /></Tooltip>
        <IconButton label="Settings" icon="settings" to={{ page: 'settings' }} data-testid="settings" />
      </view></page>;
    }
  `);
  assert.ok(screen.getByTestId('undo').props.interestFor);
  assert.equal(screen.getByTestId('redo').props.interestFor, undefined);
  assert.deepEqual([screen.getByTestId('settings').tag, screen.getByTestId('settings').props.link, Boolean(screen.getByTestId('settings').props.interestFor)], ['button', 1, true], 'a link has its hint too');
  // The open Tooltip's wiring reaches the button: no hint of its own sits between them.
  assert.ok(screen.getByTestId('share').props.ariaDescribedBy);
  assert.equal(screen.queryAll(node => node.props.hint === 1).length, 1);
  assert.equal(screen.queryAll(node => node.tag === 'button' && !node.props.link).length, 3, 'no wrapper buttons');
});

test('hint: as a Menu trigger, the one button carries the menu\'s id and test id, opens it, and shows its hint', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { IconButton } from '@liulidesign/core/IconButton';
    import { Menu } from '@liulidesign/core/Menu';
    export function render() {
      const open = useLocal(false);
      return <page><Menu label="More" open={open.value} onOpenChange={open.set} items={[{ id: 'a', label: 'Archive', onClick: () => {} }]} data-testid="menu">
        <IconButton label="More" icon="more" />
      </Menu></page>;
    }
  `);
  const trigger = screen.getByTestId('menu');
  assert.equal(trigger.tag, 'button');
  assert.ok(trigger.props.elementId, 'carries the id an opened-from-code menu sits against');
  assert.ok(trigger.props.interestFor);
  assert.equal(screen.queryAll(node => node.tag === 'button').length, 1);
  screen.press(trigger);
  assert.ok(screen.queryAll(node => node.props.ariaLabel === 'Archive').length > 0);
});

test('a toolbar of icon buttons with hints, and one inside a Provider, does not re-run when state above them changes', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { IconButton } from '@liulidesign/core/IconButton';
    import { Button } from '@liulidesign/core/Button';
    import { ButtonGroup } from '@liulidesign/core/ButtonGroup';
    export function render() {
      const count = useLocal(0);
      return <page>
        <text data-testid="count">{count.value}</text>
        <Button label="Add" data-testid="add" onClick={() => count.set(count.value + 1)} />
        {Array.from({ length: 10 }, (_, i) => <IconButton key={'b' + i} label={'Like ' + i} icon="heart" onClick={() => {}} />)}
        <ButtonGroup variant="secondary"><IconButton label="Grouped" icon="heart" onClick={() => {}} /></ButtonGroup>
      </page>;
    }`);
  screen.press(screen.getByTestId('add'));
  assert.equal(textOf(screen.getByTestId('count')), '1');
  // Before, every IconButton, its Tooltip and its Button ran again: 30.
  assert.ok(screen.lastRender().components <= 3, `${screen.lastRender().components} components`);
});

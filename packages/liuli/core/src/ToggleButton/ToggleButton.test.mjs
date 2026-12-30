import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample, renderPage } from '../testing/harness.mjs';

test('Filters: each toggle is a named button reporting pressed; a press flips it and the list', async () => {
  const screen = await renderExample('ToggleButton/ToggleButton', 'Filters');
  const unread = () => screen.getByTestId('unread');
  assert.equal(unread().tag, 'button');
  assert.equal(unread().props.ariaLabel, 'Unread');
  assert.equal(unread().props.ariaPressed, 0);
  assert.equal(textOf(screen.getByTestId('count')), '4 notes');
  screen.press(unread());
  assert.equal(unread().props.ariaPressed, 1);
  assert.equal(unread().props.background, 'accent-soft');
  assert.equal(textOf(screen.getByTestId('count')), '2 notes');
  screen.press(screen.getByTestId('starred'));
  assert.equal(textOf(screen.getByTestId('count')), '1 note');
  screen.press(unread());
  assert.equal(unread().props.ariaPressed, 0);
  assert.equal(unread().props.ariaLabel, 'Unread', 'the name does not change with the state');
});

test('StateDisabledOn: disabled keeps the pressed state but takes no press', async () => {
  const screen = await renderExample('ToggleButton/ToggleButton', 'StateDisabledOn');
  const button = screen.queryAll(node => node.tag === 'button')[0];
  assert.equal(button.props.ariaPressed, 1);
  assert.equal(button.props.onClick, undefined);
});

test('Sizes: heights come from the control tokens', async () => {
  const screen = await renderExample('ToggleButton/ToggleButton', 'Sizes');
  assert.deepEqual(screen.queryAll(node => node.tag === 'button').map(node => node.props.minHeight), [32, 40, 48]);
});

test('Icons: icon-only toggles are named by their labels; pressedIcon swaps the picture, not the name', async () => {
  const screen = await renderExample('ToggleButton/ToggleButton', 'Icons');
  const mute = () => screen.getByTestId('icons-mute');
  assert.equal(mute().props.ariaLabel, 'Mute');
  assert.equal(JSON.stringify(mute().children).includes('Mute'), false, 'the label is not drawn');
  const before = JSON.stringify(mute().children);
  screen.press(mute());
  assert.equal(mute().props.ariaPressed, 1);
  assert.notEqual(JSON.stringify(mute().children), before, 'the icon changes');
  assert.equal(mute().props.ariaLabel, 'Mute');
  assert.equal(mute().props.width, mute().props.height, 'a square');
  assert.ok(textOf(screen.getByTestId('icons-starred')).includes('Starred'));
});

test('Toolbar: a ghost toggle has no edge or fill while off, like the icon button beside it; on, the soft accent fill', async () => {
  const screen = await renderExample('ToggleButton/ToggleButton', 'Toolbar');
  const italic = screen.getByTestId('toolbar-italic');
  const link = screen.getByTestId('toolbar-link');
  assert.equal(italic.props.background, link.props.background);
  assert.equal(italic.props.borderColor, link.props.borderColor);
  assert.equal(italic.props.shadow, undefined);
  assert.equal(screen.getByTestId('toolbar-bold').props.background, 'accent-soft');
  screen.press(italic);
  assert.equal(screen.getByTestId('toolbar-italic').props.ariaPressed, 1);
  assert.equal(screen.getByTestId('toolbar-italic').props.background, 'accent-soft');
});

test('Group: toggles in a ButtonGroup take its size and each keep their own state', async () => {
  const screen = await renderExample('ToggleButton/ToggleButton', 'Group');
  assert.equal(screen.getByTestId('style').props.role, 'toolbar');
  const pressed = id => screen.getByTestId(`style-${id}`).props.ariaPressed;
  assert.equal(screen.getByTestId('style-bold').props.width, 32, 'the group\'s small square');
  assert.deepEqual(['bold', 'italic'].map(pressed), [1, 0]);
  screen.press(screen.getByTestId('style-italic'));
  assert.deepEqual(['bold', 'italic'].map(pressed), [1, 1]);
});

test('a ToggleButton in a disabled ButtonGroup is disabled', async () => {
  const screen = await renderPage(`
    import { ButtonGroup } from '@liulidesign/core/ButtonGroup';
    import { ToggleButton } from '@liulidesign/core/ToggleButton';
    export function render() { return <page><ButtonGroup label="Style" disabled><ToggleButton label="Bold" value={false} onChange={() => {}} data-testid="b" /></ButtonGroup></page>; }
  `);
  assert.equal(screen.getByTestId('b').props.enabled, 0);
});

test('attached glass toggles show a clear borderless accent fill and on-accent ink when selected', async () => {
  const screen = await renderPage(`
    import { ButtonGroup } from '@liulidesign/core/ButtonGroup';
    import { ToggleButton } from '@liulidesign/core/ToggleButton';
    export function render() { return <page><ButtonGroup label="Style" variant="glass" attached>
      <ToggleButton label="Bold" value onChange={() => {}} data-testid="on" />
      <ToggleButton label="Italic" value={false} onChange={() => {}} data-testid="off" />
    </ButtonGroup></page>; }
  `);
  const on = screen.getByTestId('on').props;
  const off = screen.getByTestId('off').props;
  assert.equal(on.color, 'on-accent');
  assert.equal(off.color, 'text');
  assert.equal(on.background, 'accent');
  assert.notEqual(on.background, off.background);
  assert.equal(on.insetRingWidth, undefined);
  const ring = props => JSON.stringify(props.stateStyles?.focusVisible.ring);
  assert.match(ring(on), /"color":"on-accent"/, 'an accent ring would vanish on the accent fill');
  assert.match(ring(off), /"color":"focus"/);
});

test('an attached prominent group is the accent slab: labels take its ink and the chosen toggle inverts the pair', async () => {
  const screen = await renderPage(`
    import { Button } from '@liulidesign/core/Button';
    import { ButtonGroup } from '@liulidesign/core/ButtonGroup';
    import { ToggleButton } from '@liulidesign/core/ToggleButton';
    export function render() { return <page><ButtonGroup label="Style" variant="glass-prominent" attached data-testid="group">
      <ToggleButton label="Bold" value onChange={() => {}} data-testid="on" />
      <ToggleButton label="Italic" value={false} onChange={() => {}} data-testid="off" />
      <Button label="Clear" data-testid="clear" />
    </ButtonGroup></page>; }
  `);
  const at = id => screen.getByTestId(id).props;
  assert.equal(at('group').glass, 'prominent');
  assert.deepEqual([at('on').color, at('on').background], ['accent', 'on-accent']);
  assert.equal(at('off').color, 'on-accent');
  assert.equal(at('clear').color, 'on-accent');
  assert.equal(at('clear').glass, undefined, 'the group owns the surface');
});

test('a glass toggle that is on carries the accent ink', async () => {
  const screen = await renderPage(`
    import { ToggleButton } from '@liulidesign/core/ToggleButton';
    export function render() { return <page><ToggleButton label="Pin" variant="glass" value onChange={() => {}} data-testid="pin" /></page>; }
  `);
  const { glass, color } = screen.getByTestId('pin').props;
  assert.deepEqual([glass, color], ['prominent', 'on-accent']);
});

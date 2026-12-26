import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample, renderPage } from '../testing/harness.mjs';
// Wire props arrive decoded, built in the page's realm; this copies them into the test's.
const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));

test('ViewOptions: a named trigger opens a panel named by its title, with live controls', async () => {
  const screen = await renderExample('Popover/Popover', 'ViewOptions');
  const trigger = screen.getByTestId('options');
  assert.equal(trigger.tag, 'button');
  assert.equal(trigger.props.ariaLabel, 'View options');
  assert.equal(trigger.props.ariaExpanded, 0);
  assert.equal(screen.queryAll(node => node.testId === 'options-panel').length, 0);
  screen.press(trigger);
  assert.equal(screen.getByTestId('options').props.ariaExpanded, 1);
  const panel = screen.getByTestId('options-panel');
  assert.equal(panel.props.ariaLabel, 'Show in the list');
  assert.equal(panel.props.role, 'dialog');
  assert.equal(panel.props.modal, undefined, 'a non-modal dialog: Tab can leave it');
  assert.equal(screen.queryAll(node => node.props.role === 'heading').map(textOf).includes('Show in the list'), true);
  screen.toggle(screen.getByTestId('dates'));
  assert.equal(textOf(screen.getByTestId('summary')), 'Previews and Dates');
  assert.equal(screen.queryAll(node => node.testId === 'options-panel').length, 1, 'a control inside leaves it open');
  screen.escape();
  assert.equal(screen.queryAll(node => node.testId === 'options-panel').length, 0);
});

test('Share: opens above the trigger, with the gap on its lower side', async () => {
  const screen = await renderExample('Popover/Popover', 'Share');
  screen.press(screen.getByTestId('share'));
  const panel = screen.getByTestId('share-panel');
  assert.equal(panel.props.marginBottom, 6);
  assert.equal(panel.props.marginTop, undefined);
  screen.press(screen.getByTestId('copy'));
  screen.getByText('Copied');
});

test('Beside: the panel is anchored at the end side of the trigger, their tops lined up', async () => {
  const screen = await renderExample('Popover/Popover', 'Beside');
  screen.press(screen.getByTestId('beside'));
  assert.ok(JSON.stringify(screen.getByTestId('beside-panel').props).includes('inline-end span-block-end'));
});

test('a Link mid-sentence opens the panel, anchored to the link', async () => {
  const screen = await renderPage(`
    import { Popover } from '@liulidesign/core/Popover';
    import { Link } from '@liulidesign/core/Link';
    export function render() { return <page><text>Due <Popover label="When" data-testid="due" content={<text>Sunday 18:00</text>}><Link label="Sunday" data-testid="when" /></Popover>, at six.</text></page>; }
  `);
  const link = screen.getByTestId('when');
  assert.equal(link.tag, 'link');
  assert.equal(link.props.ariaExpanded, 0);
  screen.press(link);
  assert.equal(screen.getByTestId('when').props.ariaExpanded, 1);
  assert.equal(screen.getByTestId('due-panel').props.anchorTo, screen.getByTestId('when').props.anchorName);
});

test('InSentence: the link stays in its sentence and wires the overlay', async () => {
  const screen = await renderExample('Popover/Popover', 'InSentence');
  const link = screen.queryAll(node => node.tag === 'link')[0];
  assert.ok(link, 'a link');
  assert.equal(screen.queryAll(node => node.tag === 'text' && node.children?.includes(link)).length, 1, 'inside the sentence');
  assert.ok(link.props.interestFor || link.props.ariaExpanded === 0, 'wired to its overlay');
});

test('Anchored: with `anchor` there is no trigger; the caller opens the panel against that element, and its own closing reaches the caller', async () => {
  const screen = await renderExample('Popover/Popover', 'Anchored');
  assert.throws(() => screen.getByTestId('conflicts'), /no node/, 'no trigger of its own');
  assert.equal(screen.queryAll(node => node.props.role === 'dialog').length, 0);
  screen.press(screen.getByTestId('explain'));
  const panel = screen.getByTestId('conflicts-panel');
  assert.deepEqual([typeof panel.props.anchorTo, panel.props.role, panel.props.ariaLabel], ['string', 'dialog', '3 photos changed in two places'], 'placed against the badge, named by its title');
  screen.escape();
  assert.equal(screen.queryAll(node => node.props.role === 'dialog').length, 0, 'Escape closes it and the caller hears');
  screen.press(screen.getByTestId('explain'));
  assert.equal(screen.queryAll(node => node.props.role === 'dialog').length, 1, 'and it opens again');
});

test('anchored, with no trigger, the panel carries the popover\'s data-* props', async () => {
  const screen = await renderPage(`
    import { Popover } from '@liulidesign/core/Popover';
    export function render() { return <page><view id="spot" /><Popover label="Tip" anchor="spot" open onOpenChange={() => {}} data-testid="tip" data-kind="hint" content={<text>Hi</text>} /></page>; }`);
  assert.deepEqual(wire(screen.getByTestId('tip-panel').props.dataAttributes), { kind: 'hint' });
});

test('Rename: a modal panel with a close button; the button closes a panel the app holds open, and the app hears it', async () => {
  const screen = await renderExample('Popover/Popover', 'Rename');
  screen.press(screen.getByTestId('rename'));
  const panel = () => screen.queryAll(node => node.testId === 'rename-panel')[0];
  assert.ok(panel().props.modal, 'focus and assistive tech stay inside');
  const close = screen.getByTestId('rename-close');
  assert.equal(close.props.ariaLabel, 'Close');
  screen.press(close);
  assert.equal(panel(), undefined);
  screen.press(screen.getByTestId('rename'));
  assert.ok(panel(), 'it opens again: the app followed the close');
  screen.type(screen.getByTestId('rename-input'), 'Weekend shop');
  screen.press(screen.getByTestId('rename-save'));
  assert.equal(panel(), undefined);
  assert.equal(textOf(screen.getByTestId('list-name')), 'Weekend shop');
});

test('TextSize: opening focuses the slider the panel is for, not the reset button before it', async () => {
  const screen = await renderExample('Popover/Popover', 'TextSize');
  const slider = () => screen.getByTestId('text-size-slider');
  screen.press(screen.getByTestId('text-size'));
  assert.equal(slider().props.focusRequest, 1, 'the slider asks for focus as the panel opens');
  assert.equal(screen.getByTestId('text-size-reset').props.focusRequest, undefined);
  screen.escape();
  screen.press(screen.getByTestId('text-size'));
  assert.equal(slider().props.focusRequest, 2, 'and again on each opening');
});

test('Person: openOn="interest" wraps the words in one button that shows a hint panel on interest and on a press', async () => {
  const screen = await renderExample('Popover/Popover', 'Person');
  const trigger = screen.getByTestId('ana');
  assert.equal(trigger.tag, 'button');
  assert.equal(trigger.children[0].tag, 'text', 'the words stay the author\'s own');
  assert.equal(screen.queryAll(node => node.tag === 'button').length, 1, 'one focus stop');
  assert.ok(trigger.props.interestFor, 'shown while a pointer or focus rests on it');
  assert.ok(trigger.props.onClick, 'and by a press');
  screen.press(trigger);
  const panel = screen.getByTestId('ana-panel');
  assert.equal(panel.props.ariaLabel, 'About Ana Lima');
  assert.equal(panel.props.role, 'dialog');
  assert.equal(panel.props.modal, undefined);
});

test('Term: on interest the panel opens at the side of its trigger, whose words are underlined, dotted', async () => {
  const screen = await renderExample('Popover/Popover', 'Term');
  const { textDecorationLine, textDecorationStyle } = screen.getByTestId('seat').props;
  assert.deepEqual([textDecorationLine, textDecorationStyle], ['underline', 'dotted']);
  screen.press(screen.getByTestId('seat'));
  assert.ok(JSON.stringify(screen.getByTestId('seat-panel').props).includes('inline-end'));
});

test('openOn="interest" on a Link mid-sentence shows the panel on interest and on a press', async () => {
  const screen = await renderPage(`
    import { Popover } from '@liulidesign/core/Popover';
    import { Link } from '@liulidesign/core/Link';
    export function render() { return <page><text>Due <Popover openOn="interest" label="Due" data-testid="due" content={<text>Sunday 18:00</text>}><Link label="Sunday" data-testid="when" /></Popover>, at six.</text></page>; }
  `);
  const link = screen.getByTestId('when');
  assert.equal(link.tag, 'link');
  assert.ok(link.props.interestFor);
  screen.press(link);
  assert.equal(screen.getByTestId('when').props.ariaExpanded, 1);
});

test('initialFocus takes the focus when the app opens the panel too, once for each opening', async () => {
  const screen = await renderPage(`
    import { useElement, useLocal } from '@lingxia/view';
    import { Popover } from '@liulidesign/core/Popover';
    import { Button } from '@liulidesign/core/Button';
    export function render() {
      const open = useLocal(false), rename = useElement();
      return <page>
        <button id="toggle" data-testid="toggle" keepFocus onClick={() => open.set(!open.value)}>Toggle</button>
        <Popover anchor="toggle" title="List" open={open.value} onOpenChange={next => open.set(next)} initialFocus={rename} data-testid="list"
          content={<><Button label="Close" /><Button label="Rename" ref={rename} data-testid="rename" /></>} />
      </page>;
    }
  `);
  const asked = () => screen.getByTestId('rename').props.focusRequest ?? 0;
  const toggle = () => screen.press(screen.getByTestId('toggle'));
  const laidOut = height => screen.layout(screen.getByTestId('list-panel'), { width: 200, height });
  toggle();
  laidOut(80);
  const first = asked();
  assert.ok(first > 0, 'the panel is on the page');
  laidOut(120);
  assert.equal(asked(), first, 'a panel that grows leaves the focus where the person put it');
  toggle();
  toggle();
  laidOut(80);
  assert.ok(asked() > first);
});

test('a close the app refuses is no new opening: the focus stays where the person put it', async () => {
  const screen = await renderPage(`
    import { useElement } from '@lingxia/view';
    import { Popover } from '@liulidesign/core/Popover';
    import { Button } from '@liulidesign/core/Button';
    export function render() {
      const rename = useElement();
      return <page>
        <button id="anchor"><text>List</text></button>
        <Popover anchor="anchor" title="List" open onOpenChange={() => {}} initialFocus={rename} data-testid="list"
          content={<Button label="Rename" ref={rename} data-testid="rename" />} />
      </page>;
    }
  `);
  const asked = () => screen.getByTestId('rename').props.focusRequest ?? 0;
  const laidOut = height => screen.layout(screen.getByTestId('list-panel'), { width: 200, height });
  laidOut(80);
  const first = asked();
  assert.ok(first > 0);
  screen.escape();
  laidOut(120);
  assert.equal(asked(), first);
});

test('openOn="interest": disabled leaves the words as they are, with no panel; open shows it from code', async () => {
  const screen = await renderPage(`
    import { Popover } from '@liulidesign/core/Popover';
    export function render() {
      return <page>
        <Popover openOn="interest" label="About Ana" content={<text>Designer</text>} disabled data-testid="off"><text data-testid="ana">Ana</text></Popover>
        <Popover openOn="interest" label="About Rui" content={<text>Engineer</text>} open onOpenChange={() => {}} data-testid="on"><text>Rui</text></Popover>
      </page>;
    }
  `);
  assert.equal(screen.getByTestId('ana').parent.tag, 'page', 'no button wraps the words');
  assert.equal(screen.queryAll(node => node.testId === 'off-panel').length, 0);
  assert.equal(screen.getByTestId('on-panel').props.ariaLabel, 'About Rui');
});

test('openOn="interest": openDelayMs and closeDelayMs reach the hint panel; unset, the View keeps its defaults', async () => {
  const screen = await renderPage(`
    import { Popover } from '@liulidesign/core/Popover';
    export function render() {
      return (
        <page>
          <Popover openOn="interest" label="Ana Lima" content={<text>Designer</text>} openDelayMs={800} data-testid="slow"><text>Ana</text></Popover>
          <Popover openOn="interest" label="Kai Chen" content={<text>Engineer</text>} data-testid="plain"><text>Kai</text></Popover>
        </page>
      );
    }
  `);
  assert.deepEqual(JSON.parse(JSON.stringify(screen.getByTestId('slow').props.interestDelay)), { open: 800 });
  assert.equal(screen.getByTestId('plain').props.interestDelay, undefined);
});

test('initialFocus={false}: the panel opens leaving focus where it was; a modal panel takes it anyway', async () => {
  const screen = await renderPage(`
    import { Popover } from '@liulidesign/core/Popover';
    import { Button } from '@liulidesign/core/Button';
    export function render() {
      return (
        <page>
          <Popover title="Suggestions" content={<Button label="Use" />} initialFocus={false} data-testid="quiet"><Button label="Suggest" /></Popover>
          <Popover title="Options" content={<Button label="Apply" />} data-testid="plain"><Button label="Options" /></Popover>
          <Popover title="Rename" content={<Button label="Save" />} initialFocus={false} modal data-testid="modal"><Button label="Rename" /></Popover>
        </page>
      );
    }
  `);
  screen.press(screen.getByTestId('quiet'));
  assert.equal(screen.getByTestId('quiet-panel').props.noAutoFocus, 1, 'the core leaves focus on the trigger');
  screen.escape();
  screen.press(screen.getByTestId('plain'));
  assert.equal(screen.getByTestId('plain-panel').props.noAutoFocus, undefined);
  screen.escape();
  screen.press(screen.getByTestId('modal'));
  assert.equal(screen.getByTestId('modal-panel').props.noAutoFocus, undefined, 'a modal panel keeps focus inside, so it takes it');
});

test('a Button or an IconButton trigger is the one control: one focus stop, named', async () => {
  const screen = await renderPage(`
    import { Popover } from '@liulidesign/core/Popover';
    import { Button } from '@liulidesign/core/Button';
    import { IconButton } from '@liulidesign/core/IconButton';
    export function render() {
      return <page>
        <Popover label="Engines" content={<text>Pick one</text>}><Button label="New conversation" data-testid="new" /></Popover>
        <Popover label="Engines" content={<text>Pick one</text>}><IconButton icon="add" label="Start" data-testid="start" /></Popover>
      </page>;
    }
  `);
  const buttons = screen.queryAll(node => node.tag === 'button');
  assert.deepEqual(buttons.map(node => [node.testId, node.props.ariaLabel ?? textOf(node)]), [['new', 'New conversation'], ['start', 'Start']]);
  for (const button of buttons) assert.equal(button.props.ariaExpanded, 0, 'the control itself opens the panel');
});

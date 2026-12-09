import { test } from 'node:test';
import assert from 'node:assert/strict';
import { described, renderExample, renderPage } from '../testing/harness.mjs';
// Wire props arrive decoded, built in the page's realm; this copies them into the test's.
const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));

test('OnWords: words are wrapped in one plain button that carries the interest', async () => {
  const screen = await renderExample('Tooltip/Tooltip', 'OnWords');
  const trigger = screen.getByTestId('synced');
  assert.equal(trigger.tag, 'button');
  assert.ok(trigger.props.interestFor);
  assert.equal(trigger.children[0].tag, 'text');
  assert.deepEqual(described(screen, trigger), [], 'not described while the hint is hidden');
});

test('a Link mid-sentence carries the hint and keeps its own press', async () => {
  const screen = await renderPage(`
    import { Tooltip } from '@liulidesign/core/Tooltip';
    import { Link } from '@liulidesign/core/Link';
    export function render() { return <page><text>Due <Tooltip content="Sunday 18:00"><Link label="Sunday" data-testid="when" /></Tooltip>, at six.</text></page>; }
  `);
  const link = screen.getByTestId('when');
  assert.equal(link.tag, 'link');
  assert.ok(link.props.interestFor);
  assert.equal(link.props.ariaExpanded, undefined, 'a hint is not a panel the link opens');
});

test('InSentence: the link stays in its sentence and wires the overlay', async () => {
  const screen = await renderExample('Tooltip/Tooltip', 'InSentence');
  const link = screen.queryAll(node => node.tag === 'link')[0];
  assert.ok(link, 'a link');
  assert.equal(screen.queryAll(node => node.tag === 'text' && node.children?.includes(link)).length, 1, 'inside the sentence');
  assert.ok(link.props.interestFor || link.props.ariaExpanded === 0, 'wired to its overlay');
});

test('OnWords: words that carry a hint are underlined, dotted; a Button or a Link trigger keeps its own look', async () => {
  const screen = await renderExample('Tooltip/Tooltip', 'OnWords');
  const { textDecorationLine, textDecorationStyle, textDecorationColor } = screen.getByTestId('synced').props;
  assert.deepEqual([textDecorationLine, textDecorationStyle, textDecorationColor], ['underline', 'dotted', 'line-strong']);
  const below = await renderExample('Tooltip/Tooltip', 'Below');
  assert.equal(below.queryAll(node => node.tag === 'button' && node.props.textDecorationStyle === 'dotted').length, 0);
});

test('a Button trigger without a test id of its own takes the tooltip\'s, with its data-*; its own wins', async () => {
  const screen = await renderPage(`
    import { Button } from '@liulidesign/core/Button';
    import { Tooltip } from '@liulidesign/core/Tooltip';
    export function render() {
      return <page>
        <Tooltip content="Saves a copy" data-testid="help" data-kind="hint"><Button label="Save" onClick={() => {}} /></Tooltip>
        <Tooltip content="Prints it" data-testid="print-help"><Button label="Print" onClick={() => {}} data-testid="print" /></Tooltip>
      </page>;
    }
  `);
  const save = screen.getByTestId('help');
  assert.deepEqual([save.tag, save.props.ariaLabel, wire(save.props.dataAttributes).kind], ['button', 'Save', 'hint']);
  assert.equal(screen.getByTestId('print').props.ariaLabel, 'Print');
  assert.equal(screen.queryAll(node => node.testId === 'print-help').length, 0);
});

test('a Tooltip as the trigger of a Popover or Menu: the one button opens the panel and shows the hint', async () => {
  const screen = await renderPage(`
    import { IconButton } from '@liulidesign/core/IconButton';
    import { Popover } from '@liulidesign/core/Popover';
    import { Menu } from '@liulidesign/core/Menu';
    import { Tooltip } from '@liulidesign/core/Tooltip';
    export function render() {
      return <page><view className="flex-row">
        <Popover label="Insert" content={<text>Blocks</text>}>
          <Tooltip content="Insert"><IconButton label="Insert" icon="add" data-testid="insert" /></Tooltip>
        </Popover>
        <Menu label="More" items={[{ id: 'a', label: 'A', onClick: () => {} }]}>
          <Tooltip content="More"><IconButton label="More" icon="more" data-testid="more" /></Tooltip>
        </Menu>
      </view></page>;
    }
  `);
  for (const [id, shown] of [['insert', 'Blocks'], ['more', 'A']]) {
    assert.ok(screen.getByTestId(id).props.interestFor, `${id} shows its hint`);
    assert.equal(screen.queryAll(node => (node.props.text ?? node.text) === shown).length, 0);
    screen.press(screen.getByTestId(id));
    assert.ok(screen.queryAll(node => (node.props.text ?? node.text) === shown || node.props.ariaLabel === shown).length > 0, `${id} opens its panel`);
    screen.escape?.();
  }
  assert.equal(screen.queryAll(node => node.tag === 'button').length, 2, 'no wrapper button around either');
});

test('Labelled: with the labels drawn the hints are off, and the buttons stay as they are', async () => {
  const screen = await renderExample('Tooltip/Tooltip', 'Labelled');
  assert.ok(screen.getByTestId('tool-undo').props.interestFor, 'an icon button names itself in a hint');
  screen.toggle(screen.getByTestId('labels'), true);
  const undo = screen.getByTestId('tool-undo');
  assert.deepEqual([undo.props.interestFor, undo.props.ariaLabel], [undefined, 'Undo']);
  assert.equal(screen.queryAll(node => node.props.role === 'tooltip').length, 0);
});

test('open shows the hint from code, describing the trigger meanwhile; onOpenChange hears it close', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { Tooltip } from '@liulidesign/core/Tooltip';
    import { IconButton } from '@liulidesign/core/IconButton';
    function Page() {
      const open = useLocal(true);
      return <Tooltip content="Filters" open={open.value} onOpenChange={open.set} data-testid="filter"><IconButton label="Filters" icon="filter" data-testid="filter" /></Tooltip>;
    }
    export function render() { return <page><Page /></page>; }
  `);
  const hints = () => screen.queryAll(node => node.testId === 'filter-panel');
  assert.equal(hints().length, 1, 'shown from code');
  assert.ok(screen.getByTestId('filter').props.ariaDescribedBy, 'the shown hint describes its trigger');
  screen.escape();
  assert.equal(hints().length, 0, 'Escape closing it reaches the app, which closes it');
  assert.equal(screen.getByTestId('filter').props.ariaDescribedBy, undefined);
});

test('openDelayMs and closeDelayMs reach the hint, which times interest by them; unset, the View keeps its defaults', async () => {
  const screen = await renderPage(`
    import { Tooltip } from '@liulidesign/core/Tooltip';
    import { Button } from '@liulidesign/core/Button';
    export function render() {
      return (
        <page>
          <Tooltip content="Synced a minute ago" openDelayMs={0} closeDelayMs={1200}><Button label="Synced" data-testid="quick" /></Tooltip>
          <Tooltip content="Synced a minute ago"><Button label="Synced" data-testid="plain" /></Tooltip>
        </page>
      );
    }
  `);
  assert.deepEqual(wire(screen.getByTestId('quick').props.interestDelay), { open: 0, close: 1200 });
  assert.equal(screen.getByTestId('plain').props.interestDelay, undefined);
});

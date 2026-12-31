import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { hintOf, renderExample, renderPage, isSpinner } from '../testing/harness.mjs';
// Wire props arrive decoded, built in the page's realm; this copies them into the test's.
const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));
// A wire prop as text, to match against: a structured one is its JSON.
const text = value => typeof value === 'string' ? value : JSON.stringify(value);

test('Variants: each button is named by its label and is not busy at rest', async () => {
  const screen = await renderExample('Button/Button', 'Variants');
  const buttons = screen.queryAll(node => node.tag === 'button');
  assert.deepEqual(buttons.map(node => node.props.ariaLabel), ['Save changes', 'Preview', 'Pause sync', 'Skip', 'Delete draft']);
  assert.ok(buttons.every(node => !node.props.ariaBusy));
  const primary = screen.getByTestId('primary');
  assert.equal(primary.props.background, 'accent-solid');
  assert.equal(primary.props.color, 'on-accent-solid');
});

test('Sizes: heights come from the control tokens', async () => {
  const screen = await renderExample('Button/Button', 'Sizes');
  const heights = screen.queryAll(node => node.tag === 'button').map(node => node.props.minHeight);
  assert.deepEqual(heights, [32, 40, 48]);
});

test('DisabledWithReason: the name stays the label; the reason is its description only while disabled', async () => {
  const screen = await renderExample('Button/Button', 'DisabledWithReason');
  const button = () => screen.getByTestId('continue');
  assert.equal(button().props.ariaLabel, 'Continue');
  assert.equal(button().props.onClick, undefined, 'a disabled button takes no press');
  assert.equal(button().props.ariaDisabled, 1, 'disabled, but kept in the Tab order to explain itself');
  const reason = screen.queryAll(node => node.props.elementId === button().props.ariaDescribedBy);
  assert.equal(reason.length, 1);
  assert.equal(textOf(reason[0]), 'Accept the terms first');
  assert.equal(reason[0].props.ariaHidden, 1, 'read once, as the description');
  screen.press(screen.getByTestId('toggle-terms'));
  assert.equal(button().props.ariaLabel, 'Continue');
  assert.equal(button().props.ariaDescribedBy, undefined);
  assert.equal(screen.queryAll(node => textOf(node) === 'Accept the terms first').length, 0);
});

test('DisabledWithReason: the reason is also a hint, not read again; a press does nothing until the button is enabled', async () => {
  const screen = await renderExample('Button/Button', 'DisabledWithReason');
  const button = () => screen.getByTestId('continue');
  const hint = await hintOf(screen, button());
  assert.deepEqual([textOf(hint), hint.children[0].props.ariaHidden], ['Accept the terms first', 1]);
  assert.equal(button().props.background, 'text/6', 'it looks disabled');
  assert.throws(() => screen.press(button()), /has no onClick/, 'a press reaches nothing');
  screen.press(screen.getByTestId('toggle-terms'));
  assert.deepEqual([button().props.ariaDisabled, button().props.interestFor], [undefined, undefined]);
});

test('clickAction: busy with a spinner until the action settles, and presses meanwhile are ignored', async () => {
  const screen = await renderPage(`
    import { Button } from '@liulidesign/core/Button';
    let settle: () => void = () => {};
    let calls = 0;
    const action = () => { calls++; return new Promise<void>(resolve => { settle = resolve; }); };
    export function render() {
      return <page>
        <Button label="Publish" clickAction={action} data-testid="publish" />
        <button data-testid="settle" onClick={() => settle()}>Settle</button>
        <text data-testid="calls">{String(calls)}</text>
      </page>;
    }
  `);
  screen.press(screen.getByTestId('publish'));
  assert.equal(screen.getByTestId('publish').props.ariaBusy, 1);
  assert.ok(screen.getByTestId('publish').children.some(isSpinner), 'spinner');
  assert.equal(screen.getByTestId('publish').props.ariaLabel, 'Publish', 'the name holds while busy');
  screen.press(screen.getByTestId('publish'));
  screen.press(screen.getByTestId('settle'));
  await new Promise(resolve => setImmediate(resolve));
  screen.rerender({});
  assert.equal(screen.getByTestId('publish').props.ariaBusy, undefined);
  assert.equal(screen.getByText('1').tag, 'text', 'the action ran once');
});

test('disabled: a neutral fill with muted text for every variant, never a faded accent', async () => {
  const screen = await renderPage(`
    import { Button } from '@liulidesign/core/Button';
    export function render() {
      return <page>
        <Button label="A" variant="primary" disabled data-testid="primary" />
        <Button label="B" variant="destructive" disabled data-testid="destructive" />
        <Button label="C" disabled data-testid="secondary" />
        <Button label="D" variant="primary" data-testid="enabled" />
      </page>;
    }
  `);
  for (const id of ['primary', 'destructive', 'secondary']) {
    const button = screen.getByTestId(id);
    assert.deepEqual([button.props.background, button.props.color, button.props.opacity], ['text/6', 'text-muted', undefined], id);
  }
  const enabled = screen.getByTestId('enabled');
  assert.equal(enabled.props.borderTopWidth, screen.getByTestId('primary').props.borderTopWidth, 'same box size either way');
});

test('a content-width button in a column sits at the start, and its label stays centered', async () => {
  const screen = await renderExample('Button/Button', 'DisabledWithReason');
  assert.equal(screen.getByTestId('continue').children[0].props.textAlign, 'center');
  assert.equal(screen.getByTestId('toggle-terms').props.alignSelf, 'start');
});

test('link: accent text at regular weight, no fill at rest', async () => {
  const screen = await renderExample('Button/Button', 'VariantLink');
  const link = screen.getByTestId('forgot');
  assert.equal(link.props.color, 'accent');
  assert.equal(screen.getByText('Forgot password?').props.fontWeight, 400);
});

test('WithIcons: a start icon comes before the label and an end icon after it, both by name and unread; the label stays the name', async () => {
  const screen = await renderExample('Button/Button', 'WithIcons');
  const parts = id => screen.getByTestId(id).children.map(child => child.tag);
  assert.deepEqual(parts('new-note'), ['vector', 'text']);
  assert.deepEqual(parts('continue-on'), ['text', 'vector']);
  const icon = screen.getByTestId('new-note').children[0];
  assert.deepEqual([icon.props.ariaHidden, icon.props.width], [1, 18]);
  assert.equal(screen.getByTestId('new-note').props.ariaLabel, 'New note');
  assert.match(text(screen.getByTestId('continue-on').children[1].props.vectorSource), /M5 12h14/, 'the set\'s arrow');
});

test('Floating: a raised shadow from the class, in place of the variant\'s hairline one', async () => {
  const button = (await renderExample('Button/Button', 'Floating')).getByTestId('floating');
  assert.deepEqual(wire(button.props.boxShadow).map(layer => layer.blur), [2, 24]);
});

test('At large text: rows of buttons wrap; a button grows in height and its neighbors never squeeze it', async () => {
  for (const example of ['Variants', 'Hero', 'VariantsEveryday', 'Specimen']) {
    const screen = await renderExample('Button/Button', example);
    const button = screen.queryAll(node => node.tag === 'button')[0];
    const row = screen.queryAll(node => node.children.includes(button))[0];
    assert.equal(row.props.flexWrap, 'wrap', example);
    assert.deepEqual([button.props.shrink, button.props.maxWidthPercent, button.props.height, button.props.minHeight > 0], [0, 100, undefined, true], example);
    assert.equal(button.children.find(node => node.tag === 'text').props.numberOfLines, undefined, example);
  }
});

test('edge: a ghost button at the end of a row hangs its padding past the edge, and an end icon its drawing\'s inset too', async () => {
  const screen = await renderPage(`
    import { Button } from '@liulidesign/core/Button';
    import { IconButton } from '@liulidesign/core/IconButton';
    export function render() {
      return <page>
        <Button label="System" variant="ghost" size="sm" endIcon="chevron-down" edge="end" data-testid="menu" />
        <Button label="Edit" variant="ghost" size="md" edge="end" data-testid="edit" />
        <Button label="Back" variant="ghost" size="sm" startIcon="chevron-start" edge="start" data-testid="back" />
        <Button label="Plain" variant="ghost" size="sm" data-testid="plain" />
        <IconButton label="More" icon="more" size="sm" edge="end" data-testid="square" />
      </page>;
    }
  `);
  const margins = id => { const { marginInlineStart, marginInlineEnd } = screen.getByTestId(id).props; return [marginInlineStart, marginInlineEnd]; };
  assert.deepEqual(margins('menu'), [undefined, -16.33]);
  assert.deepEqual(margins('edit'), [undefined, -17]);
  assert.deepEqual(margins('back'), [-16.33, undefined]);
  assert.deepEqual(margins('plain'), [undefined, undefined]);
  assert.deepEqual(margins('square'), [undefined, -11.33], 'a square hangs its inset around the glyph, plus the drawing\'s');
  // A row is measured without the hang, so capping an edge button at 100% of it would wrap a short label.
  for (const id of ['menu', 'edit', 'back', 'square']) assert.equal(screen.getByTestId(id).props.maxWidthPercent, undefined, id);
  assert.equal(screen.getByTestId('plain').props.maxWidthPercent, 100);
});

test('tonal: a soft ink fill with no edge or shadow, firmer pressed; disabled keeps the fill and mutes the label', async () => {
  const screen = await renderExample('Button/Button', 'Variants');
  const tonal = screen.getByTestId('tonal');
  assert.equal(tonal.props.background, 'text/6');
  assert.equal(tonal.props.borderColor, '#00000000');
  assert.equal(tonal.props.boxShadow, undefined);
  const disabled = await renderPage(`
    import { Button } from '@liulidesign/core/Button';
    export function render() { return <page><Button label="Turn off" variant="tonal" disabled data-testid="off" /></page>; }
  `);
  assert.equal(disabled.getByTestId('off').props.background, 'text/6');
});

test('ToPage: with to the button is one link button, named by its label, that a press opens', async () => {
  const link = (await renderExample('Button/Button', 'ToPage')).getByTestId('to-settings');
  assert.deepEqual([link.tag, link.props.link], ['button', 1]);
  assert.equal(link.props.ariaLabel, 'Open settings');
  assert.equal(typeof link.props.onClick, 'number');
});

test('clickAction: a rejection is logged with the component and label, an abort is not, and the button is no longer busy', async () => {
  const screen = await renderPage(`
    import { Button } from '@liulidesign/core/Button';
    import { IconButton } from '@liulidesign/core/IconButton';
    const fail = () => Promise.reject(new Error('offline'));
    const aborted = () => Promise.reject(Object.assign(new Error('Page reset'), { name: 'AbortError', code: 'E_ABORT' }));
    export function render() {
      return <page>
        <Button label="Publish" clickAction={fail} data-testid="publish" />
        <IconButton label="Refresh" icon="refresh" clickAction={fail} data-testid="refresh" />
        <Button label="Send then close" clickAction={aborted} data-testid="aborted" />
      </page>;
    }
  `);
  const logged = [];
  const original = console.error;
  console.error = (...parts) => { logged.push(parts); };
  try {
    screen.press(screen.getByTestId('publish'));
    screen.press(screen.getByTestId('refresh'));
    screen.press(screen.getByTestId('aborted'));
    for (let turn = 0; turn < 3; turn++) await new Promise(resolve => setImmediate(resolve));
  } finally {
    console.error = original;
  }
  screen.rerender({});
  assert.deepEqual(logged.map(([message, error]) => [message, error?.message]), [
    ['Liuli Button "Publish": the action failed', 'offline'],
    ['Liuli IconButton "Refresh": the action failed', 'offline'],
  ]);
  assert.deepEqual(['publish', 'refresh', 'aborted'].map(id => screen.getByTestId(id).props.ariaBusy), [undefined, undefined, undefined]);
});

test('keepFocus: a format bar button, an icon button, a toggle or a segment, leaves the editor editing', async () => {
  const screen = await renderPage(`
    import { Button } from '@liulidesign/core/Button';
    import { IconButton } from '@liulidesign/core/IconButton';
    import { SegmentedControl } from '@liulidesign/core/SegmentedControl';
    import { ToggleButton } from '@liulidesign/core/ToggleButton';
    export function render() { return <page>
      <SegmentedControl label="Size" keepFocus value="s" onChange={() => {}} items={[{ value: 's', label: 'S' }, { value: 'm', label: 'M' }]} data-testid="size" />
      <Button label="Plain" onClick={() => {}} data-testid="plain" />
      <IconButton label="Link" icon="link" keepFocus onClick={() => {}} data-testid="icon" />
      <ToggleButton label="Bold" icon="bold" labelHidden keepFocus value={false} onChange={() => {}} data-testid="toggle" />
    </page>; }`);
  assert.ok(!screen.getByTestId('plain').props.keepFocus, 'a button takes focus as usual');
  assert.equal(screen.getByTestId('icon').props.keepFocus, 1);
  assert.equal(screen.getByTestId('toggle').props.keepFocus, 1);
  assert.equal(screen.getByTestId('size-m').props.keepFocus, 1);
});

test('id: another element names the button by it, as a plot offers it as an action', async () => {
  const screen = await renderPage(`
    import { Button } from '@liulidesign/core/Button';
    export function render() {
      return <page>
        <view aria-label="Plot" onPointer={() => {}} aria-actions="plot-reset" data-testid="plot" />
        <Button id="plot-reset" label="Back to start" onClick={() => {}} data-testid="reset" />
      </page>;
    }
  `);
  const named = screen.queryAll(node => node.props.elementId === screen.getByTestId('plot').props.ariaActions);
  assert.deepEqual(named.map(node => node.testId), ['reset']);
});

test('a label that wraps centers each line in a centered button; in a vertical group, where buttons start together, its lines start too', async () => {
  // A wrapped label's box is the button's whole content width, so only its own alignment places the lines.
  // A long button in a column looked ragged with centered lines beside its start-aligned neighbors.
  const screen = await renderPage(`
    import { Button } from '@liulidesign/core/Button';
    import { ButtonGroup } from '@liulidesign/core/ButtonGroup';
    export function render() {
      return <page>
        <view className="w-30"><Button label="Change address" data-testid="alone" /></view>
        <view className="w-40">
          <ButtonGroup label="Arrange" orientation="vertical">
            <Button label="Group" data-testid="short" />
            <Button label="Bring to the front of every layer" data-testid="long" />
          </ButtonGroup>
        </view>
      </page>;
    }
  `);
  const label = id => screen.getByTestId(id).children.find(node => node.tag === 'text').props.textAlign;
  assert.deepEqual([label('alone'), label('short'), label('long')], ['center', 'start', 'start']);
  assert.deepEqual(['short', 'long'].map(id => screen.getByTestId(id).props.justify), ['start', 'start'], 'the group starts its buttons');
});

test('expanded: a button that shows and hides something in place reads as expanded or collapsed; without it, as neither', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { Button } from '@liulidesign/core/Button';
    import { IconButton } from '@liulidesign/core/IconButton';
    export function render() {
      const open = useLocal(false);
      return <page>
        <Button label="Filters" expanded={open.value} onClick={() => open.set(!open.value)} data-testid="filters" />
        <IconButton label="Details" icon="chevron-down" expanded={open.value} onClick={() => {}} data-testid="details" />
        <Button label="Save" data-testid="save" />
        <IconButton label="Close" icon="close" data-testid="close" />
      </page>;
    }
  `);
  const read = () => ['filters', 'details', 'save', 'close'].map(id => screen.getByTestId(id).props.ariaExpanded);
  assert.deepEqual(read(), [0, 0, undefined, undefined]);
  screen.press(screen.getByTestId('filters'));
  assert.deepEqual(read(), [1, 1, undefined, undefined]);
});

test('LinkedGlass keeps one material identity across two actions', async () => {
  const screen = await renderExample('Button/Button', 'LinkedGlass');
  const play = screen.getByTestId('play');
  const id = play.props.glassId;
  assert.ok(id);
  assert.equal(play.props.glass, 'regular');
  screen.press(play);
  const pause = screen.getByTestId('pause');
  assert.equal(pause.props.glassId, id);
  assert.equal(pause.props.glass, 'regular');
  screen.press(pause);
  assert.equal(screen.getByTestId('play').props.glassId, id);
});

test('glassTint colors the glass its variant asks for', async () => {
  const screen = await renderExample('Button/Button', 'LiquidGlass');
  const share = screen.getByTestId('glass-prominent');
  assert.equal(share.props.glass, 'prominent');
  assert.equal(share.props.glassTint, 'info');
});

test('prominent glass carries the accent ink, and drops the accent while disabled', async () => {
  const screen = await renderPage(`
    import { Button } from '@liulidesign/core/Button';
    export function render() { return <page>
      <Button label="Post" variant="glass-prominent" data-testid="on" />
      <Button label="Post" variant="glass-prominent" disabled data-testid="off" />
    </page>; }
  `);
  const [on, off] = ['on', 'off'].map(id => screen.getByTestId(id).props);
  assert.deepEqual([on.glass, on.color], ['prominent', 'on-accent']);
  assert.deepEqual([off.glass, off.color], ['regular', 'text-muted']);
});

test('a glass button is a capsule at every size', async () => {
  const screen = await renderPage(`
    import { Button } from '@liulidesign/core/Button';
    export function render() { return <page>
      {['sm', 'md', 'lg'].map(size => <Button key={size} label="Post" variant="glass" size={size} data-testid={size} />)}
      <Button label="Post" variant="glass-prominent" data-testid="prominent" />
      <Button label="Post" data-testid="solid" />
    </page>; }
  `);
  const radius = id => screen.getByTestId(id).props.radius;
  for (const id of ['sm', 'md', 'lg', 'prominent']) assert.ok(radius(id) > 100, id);
  assert.ok(radius('solid') < 20, 'only glass is a capsule');
});

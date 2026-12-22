import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { described, renderExample, renderPage } from '../testing/harness.mjs';
// Wire props arrive decoded, built in the page's realm; this copies them into the test's.
const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));

// What the region reads out: its message, without the hidden icon line.
const announced = node => node.children.filter(child => child.props.ariaHidden !== 1).map(textOf).join('');

const mark = node => node.children.length > 0 && JSON.stringify(node).includes('M20 6 9 17l-5-5');

test('Basic: named by the label, described by the help text; toggling draws and removes the mark', async () => {
  const screen = await renderExample('Checkbox/Checkbox', 'Basic');
  const box = () => screen.getByTestId('digest');
  assert.equal(box().props.checked, 1);
  assert.equal(box().props.ariaLabel, 'Weekly digest');
  assert.deepEqual(described(screen, box()), ['A summary of your notes every Monday.']);
  assert.ok(mark(box()));
  screen.toggle(box(), false);
  assert.equal(box().props.checked, 0);
  assert.ok(!mark(box()));
});

test('Controlled: required and invalid until checked; the error is the description', async () => {
  const screen = await renderExample('Checkbox/Checkbox', 'Controlled');
  const region = () => screen.queryAll(node => node.props.role === 'status')[0];
  const terms = () => screen.getByTestId('terms');
  assert.equal(announced(region()), 'Accept the terms to create the account.');
  assert.equal(terms().props.ariaRequired, 1);
  assert.equal(terms().props.ariaInvalid, 1);
  assert.deepEqual(described(screen, terms()), ['Accept the terms to create the account.']);
  screen.toggle(terms(), true);
  assert.equal(terms().props.checked, 1);
  assert.equal(terms().props.ariaInvalid, undefined);
  assert.equal(terms().props.ariaDescribedBy, undefined);
  assert.equal(announced(region()), '');
});

test('Sizes: three independent boxes', async () => {
  const screen = await renderExample('Checkbox/Checkbox', 'Sizes');
  assert.deepEqual(screen.queryAll(node => node.tag === 'checkbox').map(node => node.props.checked), [0, 1, 0]);
});

test('the status message starts under the label, past the box and the row gap', async () => {
  const screen = await renderExample('Checkbox/Checkbox', 'Controlled');
  const region = screen.queryAll(node => node.props.role === 'status')[0];
  const row = screen.getByTestId('terms').children[0];
  const box = row.children[0].children[1];
  // The box's width in the box's type, plus the row's gap, as an `em` padding.
  const [, times] = box.props.width;
  const [, startTimes, plus] = region.props.paddingInlineStart ?? region.props.paddingLeft;
  assert.deepEqual([startTimes, plus, region.props.fontSize], [times, row.props.gap, box.props.fontSize]);
  const control = screen.getByTestId('terms').props;
  const margin = control.marginLeft ?? control.marginInlineStart;
  const padding = control.paddingLeft ?? control.paddingInlineStart;
  assert.ok(padding > 0, 'the focus fill reaches past the box');
  assert.equal(margin + padding, 0, 'no net inset before the box');
});

test('StateMixed: a dash on the filled box, read as mixed', async () => {
  const box = (await renderExample('Checkbox/Checkbox', 'StateMixed')).getByTestId('mixed');
  assert.deepEqual([box.props.mixed, wire(box.props.dataAttributes).state], [1, 'mixed']);
});

test('At large text: the box keeps its size and shape, never squeezed by its label', async () => {
  const screen = await renderExample('Checkbox/Checkbox', 'Sizes');
  const lines = screen.queryAll(node => node.props.ariaHidden === 1 && node.children?.[1]?.props.borderTopWidth === 2);
  assert.equal(lines.length, 3);
  for (const line of lines) {
    const { shrink, width, height } = line.children[1].props;
    assert.equal(shrink, 0);
    // A square in `em` of the label's type: it grows with the text, never squeezed.
    assert.ok(Array.isArray(width) && String(width) === String(height));
  }
});

test('At large text: the box is centered on the label\'s first line, in a line box of the label\'s type', async () => {
  const screen = await renderExample('Checkbox/Checkbox', 'Sizes');
  const lines = screen.queryAll(node => node.props.ariaHidden === 1 && node.children?.[1]?.props.borderTopWidth === 2);
  for (const line of lines) {
    const [ghost, box] = line.children;
    assert.deepEqual([line.props.flexDirection, line.props.align, line.props.shrink], ['row', 'center', 0]);
    assert.equal(ghost.tag, 'text');
    assert.equal(ghost.text, '\u200B', 'a zero-width run: nothing drawn, no layer');
    assert.equal(ghost.props.opacity, undefined);
    const label = screen.queryAll(node => node.tag === 'text' && node !== ghost && node.props.fontSize === ghost.props.fontSize && node.props.lineHeight === ghost.props.lineHeight);
    assert.ok(label.length > 0, 'the ghost has the label\'s font size and line height');
    assert.equal(box.props.marginTop, undefined, 'no fixed nudge: the line centers it');
  }
});

test('StateDisabled: checked reads as off-but-checked, a neutral fill and a muted mark, not a faded accent', async () => {
  const screen = await renderExample('Checkbox/Checkbox', 'StateDisabled');
  const box = screen.queryAll(node => node.props.borderTopWidth === 2)[0];
  assert.deepEqual([box.props.background, box.props.color], ['text/20', 'text-muted']);
  assert.equal(screen.queryAll(node => node.tag === 'checkbox')[0].props.opacity, undefined, 'the row is not faded');
});

const savedPage = component => `
  import { useLocal } from '@lingxia/view';
  import { ${component} } from '@liulidesign/core/${component}';
  let finish: (ok: boolean) => void = () => {};
  let calls = 0;
  const action = () => { calls++; return new Promise<void>((resolve, reject) => { finish = ok => (ok ? resolve() : reject(Error('offline'))); }); };
  export function render() {
    const on = useLocal(false);
    return <page>
      <${component} label="Share usage data" description="Saved to your account." bind={on} changeAction={action} data-testid="saved" />
      <button data-testid="ok" onClick={() => finish(true)}>Ok</button>
      <button data-testid="fail" onClick={() => finish(false)}>Fail</button>
      <text data-testid="calls">{String(calls)}</text>
    </page>;
  }
`;

test('changeAction: flips at once, busy but not disabled, holds further presses, and keeps the value on success', async () => {
  const screen = await renderPage(savedPage('Checkbox'));
  screen.toggle(screen.getByTestId('saved'), true);
  const busy = screen.getByTestId('saved');
  assert.deepEqual([busy.props.checked, busy.props.ariaBusy, busy.props.enabled], [1, 1, undefined]);
  assert.throws(() => screen.toggle(screen.getByTestId('saved'), false), /did not update value/, 'a press while saving is held off');
  assert.equal(screen.getByTestId('saved').props.checked, 1);
  screen.press(screen.getByTestId('ok'));
  await new Promise(resolve => setImmediate(resolve));
  screen.rerender({});
  const done = screen.getByTestId('saved');
  assert.deepEqual([done.props.checked, done.props.ariaBusy], [1, undefined]);
  assert.equal(screen.getByText('1').tag, 'text', 'the action ran once');
});

test('changeAction: a failure flips back and is said in the status line, as a description, until the next change', async () => {
  const screen = await renderPage(savedPage('Checkbox'));
  const errors = [];
  const original = console.error;
  console.error = (...args) => errors.push(args.join(' '));
  try {
    screen.toggle(screen.getByTestId('saved'), true);
    screen.press(screen.getByTestId('fail'));
    await new Promise(resolve => setImmediate(resolve));
    screen.rerender({});
  } finally {
    console.error = original;
  }
  const control = screen.getByTestId('saved');
  assert.deepEqual([control.props.checked, control.props.ariaBusy], [0, undefined]);
  assert.deepEqual(described(screen, control), ['Saved to your account.', "That didn't work. Try again."]);
  screen.toggle(screen.getByTestId('saved'), true);
  assert.deepEqual(described(screen, screen.getByTestId('saved')), ['Saved to your account.']);
});

test('readOnly: shows its state and takes focus, but a press does not change it; the box loses only its raised edge', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { Checkbox } from '@liulidesign/core/Checkbox';
    export function render() {
      const on = useLocal(true);
      const off = useLocal(false);
      const changes = useLocal(0);
      return (
        <page>
          <Checkbox label="Included in your plan" readOnly value={on.value} onChange={next => { on.set(next); changes.set(changes.value + 1); }} data-testid="on" />
          <Checkbox label="Priority support" readOnly value={off.value} onChange={next => { off.set(next); changes.set(changes.value + 1); }} data-testid="off" />
          <Checkbox label="Newsletter" value={off.value} onChange={next => off.set(next)} data-testid="free" />
          <text data-testid="changes">{String(changes.value)}</text>
        </page>
      );
    }
  `);
  const box = id => screen.getByTestId(id).children[0].children[0].children[1];
  assert.deepEqual([screen.getByTestId('on').props.readOnly, screen.getByTestId('on').props.checked, screen.getByTestId('on').props.enabled], [1, 1, undefined], 'read-only, not disabled');
  assert.throws(() => screen.press(screen.getByTestId('on')), /has no onClick/, 'a press reaches nothing');
  assert.deepEqual([screen.getByTestId('on').props.checked, screen.getByTestId('changes').text], [1, '0']);
  assert.ok(mark(screen.getByTestId('on')), 'still drawn checked');
  assert.equal(box('on').props.background, 'accent-solid', 'the state keeps its full strength');
  assert.deepEqual([box('off').props.boxShadow, box('free').props.boxShadow !== undefined], [undefined, true]);
  assert.equal(screen.getByTestId('on').props.stateStyles?.hover, undefined);
  assert.ok(screen.getByTestId('free').props.stateStyles?.hover);
});

test('marks: hasRequiredMark, optionalLabel and a FormLayout\'s marks="optional" mark the label as a Field\'s are', async () => {
  const screen = await renderPage(`
    import { Checkbox } from '@liulidesign/core/Checkbox';
    import { FormLayout } from '@liulidesign/core/FormLayout';
    export function render() {
      return <page>
        <Checkbox label="Terms" required hasRequiredMark={false} value={false} onChange={() => {}} data-testid="unmarked" />
        <Checkbox label="Tips" optionalLabel="if you like" value={false} onChange={() => {}} data-testid="own" />
        <FormLayout marks="optional">
          <Checkbox label="Accept" required value={false} onChange={() => {}} data-testid="required" />
          <Checkbox label="Newsletter" value={false} onChange={() => {}} data-testid="optional" />
        </FormLayout>
      </page>;
    }
  `);
  const shown = id => textOf(screen.getByTestId(id));
  assert.equal(shown('unmarked').includes('*'), false, 'no asterisk when hasRequiredMark is false');
  assert.deepEqual(described(screen, screen.getByTestId('own')), ['if you like']);
  assert.equal(shown('required').includes('*'), false, 'marks="optional" leaves required ones unmarked');
  assert.deepEqual([shown('optional').includes('optional'), described(screen, screen.getByTestId('optional'))], [true, ['optional']], 'and says "optional" on the others');
});

test('info: an info button beside the checkbox, not inside its press target, named by the info label', async () => {
  const screen = await renderPage(`
    import { Checkbox } from '@liulidesign/core/Checkbox';
    export function render() {
      return <page><Checkbox label="Share usage" info={{ label: 'About usage data', content: 'Counts only.' }} value={false} onChange={() => {}} data-testid="usage" /></page>;
    }
  `);
  const box = screen.getByTestId('usage');
  const tip = screen.queryAll(node => node.tag === 'button' && node.props.ariaLabel === 'About usage data');
  assert.equal(tip.length, 1);
  const inside = (node, target) => node === target || node.children.some(child => inside(child, target));
  assert.equal(inside(box, tip[0]), false);
  assert.equal(box.parent, tip[0].parent, 'beside the checkbox');
});

test('WithInfo: with a description, the info button follows a label that fits on one line, and holds the row\'s end when the label wraps', async () => {
  const screen = await renderExample('Checkbox/Checkbox', 'WithInfo');
  const fill = () => screen.getByTestId('backup').parent;
  const line = () => fill().parent.children[1];
  const label = () => screen.queryAll(node => node.tag === 'text' && textOf(node) === 'Back up originals')[0];
  const size = (width, maxContentWidth = width) => ({ width, height: 22, minContentWidth: 40, maxContentWidth });
  const lay = labelWidth => {
    screen.layout(fill().parent, size(300));
    screen.layout(fill(), size(264));
    screen.layout(label().parent, size(232));
    screen.layout(label(), size(232, labelWidth));
    screen.layout(line(), size(32));
  };
  lay(130);
  // Past the box and its gap (32), the label (130) and the row's gap (4).
  assert.equal(line().props.insetInlineStart, 166);
  lay(250);
  assert.equal(line().props.insetInlineStart, undefined, 'wrapping, it keeps the row\'s end');
});

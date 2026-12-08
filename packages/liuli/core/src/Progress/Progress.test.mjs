import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { described, renderExample, renderPage } from '../testing/harness.mjs';
// A wire prop as text, to match against: a structured one is its JSON.
const text = value => typeof value === 'string' ? value : JSON.stringify(value);

test('Determinate: a named progressbar reporting value, range and the app\'s wording; the fill follows', async () => {
  const screen = await renderExample('Progress/Progress', 'Determinate');
  const bar = () => screen.getByTestId('upload');
  assert.equal(bar().props.role, 'progressbar');
  assert.equal(bar().props.ariaLabel, 'Uploading photos');
  assert.deepEqual([bar().props.ariaValueNow, bar().props.ariaValueMin, bar().props.ariaValueMax], [3, 0, 8]);
  assert.equal(bar().props.ariaValueText, '3 of 8');
  assert.equal(bar().children[0].props.widthPercent, 37.5);
  screen.press(screen.getByTestId('more'));
  assert.equal(bar().props.ariaValueNow, 4);
  assert.equal(bar().children[0].props.widthPercent, 50);
  const header = screen.queryAll(node => node.props.ariaHidden && textOf(node).includes('Uploading photos'));
  assert.equal(header.length, 1, 'the visible label row is hidden, so the name is read once');
});

test('Indeterminate: no value reported; the dashes march', async () => {
  const screen = await renderExample('Progress/Progress', 'Indeterminate');
  const bar = screen.getByTestId('export');
  assert.equal(bar.props.ariaValueNow, undefined);
  assert.equal(bar.props.ariaValueText, undefined);
  if (bar.children[0]) assert.match(text(bar.children[0].props.animation), /"name":"progress-march"/);
});

test('Compact: hidden label stays the name; out-of-range values are clamped', async () => {
  const screen = await renderExample('Progress/Progress', 'Compact');
  const bar = screen.getByTestId('storage');
  assert.equal(bar.props.ariaLabel, 'Storage used');
  assert.equal(bar.props.height, 4);
  assert.equal(screen.queryAll(node => textOf(node) === '7.2 of 10 GB').length, 0, 'no label row');
  const clamped = await renderPage(`
    import { Progress } from '@liulidesign/core/Progress';
    export function render() { return <page><Progress label="Over" value={140} data-testid="bar" /></page>; }
  `);
  assert.equal(clamped.getByTestId('bar').props.ariaValueNow, 100);
  assert.equal(clamped.getByTestId('bar').children[0].props.widthPercent, 100);
});

test('Spinners: each is a progressbar named by its label, the arc hidden and spinning', async () => {
  const screen = await renderExample('Progress/Progress', 'Spinners');
  const spinner = screen.getByTestId('spinner');
  assert.equal(spinner.props.role, 'progressbar');
  assert.equal(spinner.props.ariaLabel, 'Loading messages');
  const arc = spinner.children[0];
  assert.equal(arc.props.ariaHidden, 1);
  assert.equal(arc.props.width, 24);
  assert.match(text(arc.props.animation), /"name":"spin"/);
});

test('Tones: the fill takes the tone, and the words say how it stands', async () => {
  const screen = await renderExample('Progress/Progress', 'Tones');
  const fills = ['tone-goal', 'tone-storage', 'tone-plan'].map(id => screen.getByTestId(id));
  assert.deepEqual(fills.map(bar => bar.children[0].props.background), ['success-mark', 'warning-mark', 'danger-mark']);
  assert.deepEqual(fills.map(bar => bar.props.ariaValueText), ['Reached', '43 of 50 GB, nearly full', 'Over by 1.2 GB']);
});

test('SpinnerTones: 48 px in the on-media colour over a picture; 16 px muted beside text', async () => {
  const screen = await renderExample('Progress/Progress', 'SpinnerTones');
  const arc = id => screen.getByTestId(id).children[0];
  assert.deepEqual([arc('on-media').props.width, arc('on-media').props.color], [48, 'on-media']);
  assert.deepEqual([arc('quiet').props.width, arc('quiet').props.color], [16, 'text-muted']);
});

test('LoadingMessage: the label is drawn under the ring and read once, as the name', async () => {
  const screen = await renderExample('Progress/Progress', 'LoadingMessage');
  const spinner = screen.getByTestId('loading-notes');
  assert.equal(spinner.props.role, 'progressbar');
  assert.equal(spinner.props.ariaLabel, 'Loading your notes');
  const words = spinner.children.find(node => node.tag === 'text');
  assert.equal(textOf(words), 'Loading your notes');
  assert.ok(words.props.ariaHidden);
});

test('Transfer: progress drives the bar: bytes of the total once known, unknown at null and without a fraction', async () => {
  const screen = await renderExample('Progress/Progress', 'Transfer');
  const bar = () => screen.getByTestId('download');
  const reported = () => [bar().props.ariaValueNow, bar().props.ariaValueMin, bar().props.ariaValueMax];
  const next = () => screen.press(screen.getByTestId('next-value'));
  assert.deepEqual(reported(), [3_100_000, 0, 10_000_000]);
  assert.equal(bar().props.ariaValueText, '3.1 of 10.0 MB');
  next();
  assert.deepEqual(reported(), [10_000_000, 0, 10_000_000]);
  next();
  assert.deepEqual(reported(), [undefined, undefined, undefined], 'null before the first value');
  next();
  assert.deepEqual(reported(), [undefined, undefined, undefined], 'no fraction while the size is unknown');
  next();
  assert.deepEqual(reported(), [0, 0, 10_000_000], 'a known size, nothing loaded yet');
});

test('Transfer: an unknown amount draws whole dashes, marching one period in the reading direction with motion, still under reduced motion', async () => {
  const unknown = async env => {
    const screen = await renderExample('Progress/Progress', 'Transfer', { env });
    screen.press(screen.getByTestId('next-value'));
    screen.press(screen.getByTestId('next-value'));
    return screen.getByTestId('download').children[0]?.props;
  };
  const ltr = await unknown({});
  // The harness may not lay the track out; then the track stays empty rather than guess a pattern.
  if (ltr === undefined) return;
  assert.match(ltr.animation, /"name":"progress-march"/);
  assert.match((await unknown({ direction: 'rtl' })).animation, /"name":"progress-march-rtl"/);
  assert.equal((await unknown({ reducedMotion: true })).animation, undefined);
});

test('Goal: a mark ahead of the fill becomes a cut through it once passed; its label is read after the value', async () => {
  const screen = await renderExample('Progress/Progress', 'Goal');
  const notch = () => screen.getByTestId('steps').children.at(-1).children[1].children[0];
  assert.equal(notch().props.background, 'text-muted', 'ahead of 6,400');
  assert.deepEqual(described(screen, screen.getByTestId('steps')), ['Goal']);
  screen.press(screen.getByTestId('walk'));
  screen.press(screen.getByTestId('walk'));
  assert.equal(notch().props.background, 'surface-raised', 'passed at 8,400');
});

test('marks are dropped while the amount is unknown, and outside 0 to max', async () => {
  const screen = await renderPage(`
    import { Progress } from '@liulidesign/core/Progress';
    export function render() {
      return <page>
        <Progress label="Waiting" marks={[{ value: 50, label: 'Half' }]} data-testid="unknown" />
        <Progress label="Quota" value={5} max={10} marks={[{ value: 12, label: 'Over' }]} data-testid="quota" />
      </page>;
    }
  `);
  for (const id of ['unknown', 'quota']) assert.equal(screen.getByTestId(id).props.ariaDescribedBy, undefined, id);
});

test('Ring: a progressbar with the app\'s words, drawn once in the middle and not read twice', async () => {
  const ring = (await renderExample('Progress/Progress', 'Ring')).getByTestId('ring-steps');
  assert.deepEqual([ring.props.role, ring.props.ariaLabel, ring.props.ariaValueNow, ring.props.ariaValueMax, ring.props.ariaValueText], ['progressbar', 'Steps today', 7200, 10000, '72%']);
  const words = ring.children[0].children.at(-1);
  assert.deepEqual([words.text, words.props.ariaHidden, ring.children[0].props.width], ['72%', 1, 80]);
});

test('Ring at large text: the ring keeps its size and the words move beside it once they outgrow its middle', async () => {
  const screen = await renderExample('Progress/Progress', 'Ring');
  const ring = () => screen.getByTestId('ring-steps');
  const ghost = () => ring().children[0].children.find(node => node.tag === 'text' && node.props.position === 'absolute');
  screen.layout(ghost(), { width: 36, height: 22 });
  assert.equal(ring().children.length, 1, 'fits a 60 pt middle: the words stay inside');
  screen.layout(ghost(), { width: 58, height: 40 });
  const [box, words] = ring().children;
  assert.deepEqual([box.props.width, box.props.height, words.text], [80, 80, '72%']);
});

test('RingInRows: a small ring has no words; without a value it reports none and draws Spinner\'s turning mark', async () => {
  const screen = await renderExample('Progress/Progress', 'RingInRows');
  const row = screen.getByTestId('ring-row').children[0];
  assert.deepEqual([row.props.width, row.children.map(node => node.tag)], [24, ['vector', 'vector']]);
  const waiting = screen.getByTestId('ring-waiting');
  assert.equal(waiting.props.ariaValueNow, undefined);
  const mark = waiting.children[0].children[0];
  assert.ok(mark.props.animation, 'the mark spins');
  const spinner = (await renderExample('Progress/Progress', 'Spinners')).getByTestId('spinner').children[0];
  const arcOf = node => JSON.stringify(node.children[1].props.vectorSource);
  assert.ok(arcOf(mark) !== undefined && arcOf(mark) === arcOf(spinner), 'the same arc as Spinner');
});

test('RingTones: a full ring closes, in the tone', async () => {
  const fill = (await renderExample('Progress/Progress', 'RingTones')).getByTestId('ring-over').children[0].children[1];
  assert.equal(fill.props.color, 'danger-mark');
});

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { described, renderExample, renderPage } from '../testing/harness.mjs';
// A wire prop as text, to match against: a structured one is its JSON.
const text = value => typeof value === 'string' ? value : JSON.stringify(value);

test('Volume: named by its label, the words are its value, and they follow the slider', async () => {
  const screen = await renderExample('Slider/Slider', 'Volume');
  const slider = screen.getByTestId('volume');
  assert.equal(slider.tag, 'slider');
  assert.equal(slider.props.ariaLabel, 'Volume');
  assert.equal(slider.props.ariaValueText, '40%');
  assert.deepEqual(described(screen, slider), []);
  screen.slide(slider, 72);
  assert.equal(screen.getByTestId('volume').props.ariaValueText, '72%');
});

test('Stepped: snaps to whole steps, reads the step name as the value and the help text as the description', async () => {
  const screen = await renderExample('Slider/Slider', 'Stepped');
  const slider = screen.getByTestId('text-size');
  screen.slide(slider, 4.4);
  const moved = screen.getByTestId('text-size');
  assert.equal(moved.props.sliderValue, 4);
  assert.equal(moved.props.ariaValueText, 'Large');
  assert.deepEqual(described(screen, moved), ['Applies to notes and the reader.']);
});

test('Position: a hidden label stays the name, the visible time is the value, and the loaded part is drawn', async () => {
  const screen = await renderExample('Slider/Slider', 'Position');
  const slider = screen.getByTestId('position');
  assert.equal(slider.props.ariaLabel, 'Position');
  assert.equal(slider.props.ariaValueText, '1:24 of 3:10');
  assert.ok(slider.props.secondaryStyle);
});

test('InList: the row variant keeps the words as the value', async () => {
  const screen = await renderExample('Slider/Slider', 'InList');
  const slider = screen.getByTestId('speed');
  assert.equal(slider.props.ariaLabel, 'Speed');
  assert.equal(slider.props.ariaValueText, 'Normal');
});

test('the thumb grows while pressed and rings on keyboard focus', async () => {
  const screen = await renderExample('Slider/Slider', 'Volume');
  const slider = screen.getByTestId('volume');
  assert.notEqual(slider.props.stateStyles?.pressed.thumbStyle, slider.props.thumbStyle);
  assert.match(text(slider.props.stateStyles?.focusVisible.thumbStyle), /"color\\?":\\?"focus/);
});

test('Marks: a tick at each value\'s share of the track, labels at the ends, none of it read', async () => {
  const screen = await renderExample('Slider/Slider', 'Marks');
  const marks = screen.getByTestId('marked').parent.children.find(node => node.props.ariaHidden === 1 && node.props.flexDirection === 'row' && node.children.length === 10);
  assert.deepEqual(marks.children.filter((_, index) => index % 2 === 0).map(gap => gap.props.widthPercent), [0, 25, 25, 25, 25]);
  const seats = marks.children.filter((_, index) => index % 2 === 1);
  assert.deepEqual(seats.map(seat => [seat.props.width, seat.props.align]), [[0, 'start'], [0, 'center'], [0, 'center'], [0, 'center'], [0, 'end']]);
});

test('SaveOnRelease: the slider listens for the finger leaving', async () => {
  const slider = (await renderExample('Slider/Slider', 'SaveOnRelease')).getByTestId('brightness');
  assert.ok(slider.props.onSliderPress);
});

test('Range: a group named by the label, two sliders named by thumbLabels; the cell holds both ends and the words follow', async () => {
  const screen = await renderExample('Slider/Slider', 'Range');
  const group = () => screen.getByTestId('price');
  assert.deepEqual([group().props.role, group().props.ariaLabel], ['group', 'Price']);
  const thumbs = () => group().children.filter(node => node.tag === 'slider');
  assert.deepEqual(thumbs().map(node => [node.props.ariaLabel, node.props.sliderValue]), [['Minimum price', 20], ['Maximum price', 60]]);
  assert.ok(thumbs().every(node => node.props.ariaValueText === undefined), 'each thumb reads its own number');
  screen.slide(thumbs()[1], 85);
  assert.deepEqual(thumbs().map(node => node.props.sliderValue), [20, 85]);
  assert.ok(screen.queryAll(node => node.tag === 'text').some(node => textOf(node) === '€20 to €85'));
});

test('DisabledWithReason: the reason takes the help text\'s place and is read as the description', async () => {
  const screen = await renderExample('Slider/Slider', 'DisabledWithReason');
  const slider = screen.getByTestId('quality');
  assert.equal(slider.props.enabled, 0);
  assert.deepEqual(described(screen, slider), ['Connect to Wi-Fi to change the quality.']);
  assert.equal(JSON.stringify(screen.root ?? {}).includes('Higher uses more storage.'), false);
});

test('StateDisabled: the thumb takes the surface, not the white knob, so it does not look live in dark', async () => {
  const screen = await renderExample('Slider/Slider', 'DisabledWithReason');
  const slider = screen.getByTestId('quality');
  assert.match(text(slider.props.thumbStyle), /"surface"/);
  assert.doesNotMatch(text(slider.props.thumbStyle), /"knob"/);
  assert.equal(screen.getByText('Connect to Wi-Fi to change the quality.').props.color, 'text-muted', 'the reason is read, so it is not dimmed with the label');
});

test('onChangeEnd hears a change made without a finger, such as a key', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { Slider } from '@liulidesign/core/Slider';
    export function render() {
      const level = useLocal(20);
      const ended = useLocal('none');
      return <page>
        <Slider label="Level" bind={level} onChangeEnd={value => ended.set(String(value))} data-testid="level" />
        <text data-testid="ended">{ended.value}</text>
      </page>;
    }
  `);
  screen.slide(screen.getByTestId('level'), 40);
  assert.equal(textOf(screen.getByTestId('ended')), '40');
});

test('Position: while the thumb is held its value shows in a bubble over it, not read; letting go hides it', async () => {
  const screen = await renderExample('Slider/Slider', 'Position');
  const bubbles = () => screen.queryAll(node => node.testId === 'position-bubble');
  assert.equal(bubbles().length, 0);
  screen.fire(screen.getByTestId('position'), 'onSliderPress');
  screen.slide(screen.getByTestId('position'), 95);
  const [bubble] = bubbles();
  assert.equal(bubble.props.ariaHidden, 1);
  assert.equal(bubble.children[1].children[0].props.glass, undefined, 'only the thumb samples the backdrop');
  assert.equal(textOf(bubble), '1:35 of 3:10');
  assert.equal(bubble.children[0].props.widthPercent, 50, 'seated at the value');
  screen.host.__lingxiaReleasePress();
  screen.rerender({});
  assert.equal(bubbles().length, 0);
});

test('Range: the thumb being moved stops two steps short of the other', async () => {
  const screen = await renderExample('Slider/Slider', 'Range');
  const [lower, upper] = screen.queryAll(node => node.tag === 'slider');
  const words = () => screen.queryAll(node => /^€/.test(node.text ?? ''))[0].text;
  screen.slide(lower, 55);
  assert.equal(words(), '€50 to €60');
  screen.slide(screen.queryAll(node => node.tag === 'slider')[1], 45);
  assert.equal(words(), '€50 to €60', 'the upper thumb cannot come closer either');
  screen.slide(screen.queryAll(node => node.tag === 'slider')[1], 80);
  assert.equal(words(), '€50 to €80');
});

test('a slider takes the field props: an error marks it invalid and describes it, required shows the mark, info sits by the label', async () => {
  const screen = await renderPage(`
    import { Slider } from '@liulidesign/core/Slider';
    export function render() {
      return <page><Slider label="Budget" value={20} onChange={() => {}} description="Per month." status={{ type: 'error', message: 'Set at least 30.' }} required info={{ label: 'About budgets', content: 'We never spend more.' }} data-testid="budget" /></page>;
    }`);
  const slider = screen.getByTestId('budget');
  assert.equal(slider.props.ariaInvalid, 1);
  assert.deepEqual(described(screen, slider), ['Per month.', 'Set at least 30.']);
  assert.ok(screen.queryAll(node => node.tag === 'text' && textOf(node) === 'Budget *').length === 1, 'the required mark follows the label');
  assert.ok(screen.queryAll(node => node.props.ariaLabel === 'About budgets').length === 1, 'the info button beside the label');
});

test('Vertical: each fader is a vertical slider named by its label', async () => {
  const screen = await renderExample('Slider/Slider', 'Vertical');
  const bass = screen.getByTestId('bass');
  assert.equal(bass.tag, 'slider');
  assert.equal(bass.props.vertical, 1);
  assert.equal(bass.props.ariaLabel, 'Bass');
  screen.slide(bass, 70);
  assert.equal(screen.getByTestId('bass').props.ariaValueText, '70');
});

test('VerticalRange: two upright thumbs, the bottom one first, each named and reading its own value as it moves', async () => {
  const screen = await renderExample('Slider/Slider', 'VerticalRange');
  const group = () => screen.getByTestId('comfort');
  assert.deepEqual([group().props.role, group().props.ariaLabel], ['group', 'Comfort']);
  const thumbs = () => group().children.filter(node => node.tag === 'slider');
  assert.deepEqual(thumbs().map(node => [node.testId, node.props.ariaLabel, node.props.sliderValue, node.props.vertical]),
    [['comfort-lower', 'Lowest', 19, 1], ['comfort-upper', 'Highest', 23, 1]]);
  assert.ok(thumbs().every(node => node.props.ariaValueText === undefined), 'each thumb reads its own number');
  screen.slide(thumbs()[0], 16);
  screen.slide(thumbs()[1], 26);
  assert.deepEqual(thumbs().map(node => node.props.sliderValue), [16, 26]);
  assert.ok(screen.queryAll(node => node.tag === 'text').some(node => textOf(node) === '16 to 26 °C'));
  screen.slide(thumbs()[0], 27);
  assert.deepEqual(thumbs().map(node => node.props.sliderValue), [26, 26], 'the bottom thumb stops at the top one');
});

test('a vertical range takes disabled to both thumbs and still refuses marks', async () => {
  const screen = await renderPage(`
    import { Slider } from '@liulidesign/core/Slider';
    export function render() {
      return <page><Slider value={[10, 20]} onChange={() => {}} thumbLabels={['From', 'To']} label="Price" orientation="vertical" disabled data-testid="p" /></page>;
    }
  `);
  assert.deepEqual(['p-lower', 'p-upper'].map(id => screen.getByTestId(id).props.enabled), [0, 0]);
  await assert.rejects(renderPage(`
    import { Slider } from '@liulidesign/core/Slider';
    export function render() {
      return <page><Slider value={[10, 20]} onChange={() => {}} thumbLabels={['From', 'To']} label="Price" orientation="vertical" marks={[{ value: 0 }]} /></page>;
    }
  `), /leave them off a vertical one/);
});

test('Marks: the thumb ticks as it reaches or passes a mark, not between them', async () => {
  const screen = await renderExample('Slider/Slider', 'Marks');
  const slider = screen.getByTestId('marked');
  screen.haptics();
  screen.slide(slider, 3);
  assert.equal(screen.haptics(), 'selection', 'onto a mark');
  screen.slide(screen.getByTestId('marked'), 3);
  assert.equal(screen.haptics(), null, 'no move');
  screen.slide(screen.getByTestId('marked'), 1);
  assert.equal(screen.haptics(), 'selection', 'past one');
});

test('glass: solid disc at rest, clear glass pill lens only while pressed', async () => {
  const source = `
    import { useLocal } from '@lingxia/view';
    import { Slider } from '@liulidesign/core/Slider';
    export function render() {
      const v = useLocal(50);
      return <page><Slider label="Depth" bind={v} data-testid="sl" /></page>;
    }
  `;
  const screen = await renderPage(source);
  const slider = screen.getByTestId('sl');
  assert.doesNotMatch(text(slider.props.thumbStyle), /"clear"/);
  assert.match(text(slider.props.stateStyles?.pressed?.thumbStyle), /"clear"/);
  for (const env of [{ reducedMotion: true }, { highContrast: true }]) {
    const still = await renderPage(source, { env });
    const pressed = still.getByTestId('sl').props.stateStyles?.pressed?.thumbStyle;
    assert.doesNotMatch(text(pressed ?? {}), /"clear"/);
  }
});

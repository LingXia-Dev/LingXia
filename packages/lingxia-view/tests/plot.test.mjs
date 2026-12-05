import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, describe, reset, dispatch, prepare, discard, useLocal } from '../src/internal.js';
import { audit } from '../compiler/index.mjs';
import { tree, rendered } from './support/wire.mjs';
const view = { data: {}, env: {} };
const plot = overrides => h('plot', { 'aria-label': 'Revenue', kind: 'bar', values: [10, 20], colors: ['chart-1'], style: { height: 180 }, ...overrides });

test('line marker emphasis has a bounded append-only property', () => {
  for (const markerEmphasisScale of [1,1.1,4]) {
    reset();
    assert.equal(rendered(()=>plot({kind:'line',markerEmphasisScale}),view).props.plotMarkerEmphasisScale,markerEmphasisScale);
  }
  for (const props of [{kind:'bar',markerEmphasisScale:1.1},{kind:'pie',markerEmphasisScale:1.1},
    ...[0.9,4.1,NaN,Infinity,'1.1',null].map(markerEmphasisScale=>({kind:'line',markerEmphasisScale}))]) {
    reset();assert.throws(()=>describe(()=>plot(props),view),/VIEW_PLOT/);
  }
});

test('plot uses append-only wire fields with bounded JSON arrays', () => {
  reset();
  const { tag, props } = rendered(() => plot({ kind: 'pie' }), view);
  assert.equal(tag, 'plot');
  assert.deepEqual([props.plotValues, props.plotColors, props.plotKind], [[10, 20], ['chart-1'], 'pie']);
  assert.deepEqual(audit('const view = <plot kind="line" aria-label="Trend" values={[1,2]} colors={["chart-2"]} />;', 'plot.tsx'), []);
});

test('plot series take any colour: chart-1..5 by default, short hex widened, a bad one dropped', () => {
  reset();
  assert.deepEqual(rendered(() => plot({ colors: undefined }), view).props.plotColors, ['chart-1', 'chart-2', 'chart-3', 'chart-4', 'chart-5']);
  assert.deepEqual(rendered(() => plot({ colors: ['#f00', 'oklch(0.6 0.2 250)', 'accent/40'] }), view).props.plotColors, ['#ff0000', '#0081f1', 'accent/40']);
  // Off a device a dropped colour throws, so a test sees it; on one it is logged and left off.
  for (const colors of [['url(file)'], ['brand'], ['currentColor']])
    assert.throws(() => describe(() => plot({ colors }), view), /VIEW_COLOR: a plot colour: .+; it was left off/);
  assert.deepEqual(audit('const v = <plot kind="bar" aria-label="A" values={[1]} colors={["#123456"]} />;', 'plot.tsx'), []);
  assert.match(audit('const v = <plot kind="bar" aria-label="A" values={[1]} colors={["#12345"]} />;', 'plot.tsx')[0], /^plot\.tsx:1:65: VIEW_COLOR: a plot colour: /);
});

test('invalid plot data, palette and children fail before commit', () => {
  for (const props of [
    { 'aria-label': '' }, { 'aria-label': '   ' },
    { 'aria-label': 'a\0b' }, { 'aria-label': 'a'.repeat(1025) },
    { kind: 'scatter' }, { values: [] }, { values: Array(129).fill(1) },
    { values: [NaN] }, { values: [1e10] }, { kind: 'pie', values: [-1] },
    { colors: [] }, { colors: Array(17).fill('chart-1') },
    { kind: 'line', smooth: 1 }, { kind: 'line', area: 'yes' },
    { smooth: true }, { kind: 'pie', area: true },
    { onSelect: true }, { selectedIndex: 2 }, { selectedIndex: -2 },
    { selectedIndex: 0.5 }, { selectedIndex: '0' },
  ]) {
    reset(); assert.throws(() => describe(() => plot(props), view), /VIEW_PLOT/);
  }
  reset();
  assert.throws(() => describe(() => h('plot', { 'aria-label': 'Revenue', kind: 'bar', values: [1], colors: ['chart-2'] }, 'child'), view), /VIEW_CHILD/);
});

test('selection delivers bounded numeric indices only from committed handles', () => {
  reset();
  let calls = [];
  const render = () => {
    const selected = useLocal(-1);
    return plot({ selectedIndex: selected.value, onSelect: index => { calls.push(index); selected.set(index); } });
  };
  const fields = wire => tree(wire).props;
  let output = fields(describe(render, view));
  const old = output.onPlotSelect;
  assert.equal(output.plotSelectedIndex, -1);
  for (const value of [undefined, '1', true, NaN, Infinity, -2, 2, 0.5]) dispatch(old, value);
  assert.deepEqual(calls, []);
  assert.equal(dispatch(old, 1), true);
  output = fields(describe(render, view));
  assert.equal(output.plotSelectedIndex, 1);
  assert.equal(dispatch(old, 0), false);
  const pending = fields(prepare(render, view)).onPlotSelect;
  discard();
  assert.equal(dispatch(pending, 0), false);
  assert.equal(dispatch(output.onPlotSelect, 0), true);
  assert.deepEqual(calls, [1, 0]);
  output = fields(describe(render, view));
  assert.equal(dispatch(output.onPlotSelect, -1), true);
  output = fields(describe(render, view));
  assert.equal(output.plotSelectedIndex, -1);
  assert.deepEqual(calls, [1, 0, -1]);
});

test('smooth area fields are optional and share the expanded geometry budget', () => {
  reset();
  const { props } = rendered(() => plot({ kind: 'line', smooth: true, area: true }), view);
  assert.equal(props.plotSmooth, 1); assert.equal(props.plotArea, 1);
  assert.deepEqual(audit('const v = <plot kind="line" aria-label="Trend" values={[1,2]} colors={["chart-2"]} smooth area />;', 'plot.tsx'), []);
  reset();
  assert.throws(() => describe(() => h('view', {}, Array.from({ length: 8 }, (_, i) =>
    plot({ key: String(i), kind: 'line', smooth: true, area: true, values: Array(128).fill(1) }))), view), /plot geometry budget/);
});

test('many individually valid plots share one geometry budget', () => {
  reset();
  assert.throws(() => describe(() => h('view', {}, Array.from({ length: 64 }, (_, i) => plot({ key: String(i), kind: 'pie' }))), view), /plot geometry budget/);
});

test('explicit plot domains encode exact bounds and reject misleading scales', () => {
  reset();
  const { props } = rendered(() => plot({domainMin: 0, domainMax: 30}), view);
  assert.equal(props.plotDomainMin, 0); assert.equal(props.plotDomainMax, 30);
  for (const props of [
    {domainMin: 0}, {domainMax: 30}, {domainMin: 0, domainMax: 10},
    {domainMin: 10, domainMax: 30}, {domainMin: 20, domainMax: 20},
    {domainMin: -Infinity, domainMax: 30}, {domainMin: 0, domainMax: NaN},
    {domainMin: '0', domainMax: 30}, {domainMin: 0, domainMax: 1e10},
    {kind: 'pie', domainMin: 0, domainMax: 30},
  ]) { reset(); assert.throws(() => describe(() => plot(props), view), /VIEW_PLOT/); }
});

test('rounded bar paths share the frame geometry budget', () => {
  reset();
  assert.throws(() => describe(() => h('view', {}, Array.from({length:17}, (_, i) =>
    plot({key:String(i),values:Array(128).fill(1)}))), view), /plot geometry budget/);
});


test('pie layout encodes normalized geometry and rejects unsupported layouts', () => {
  const pieLayout = { center: [0.5, 0.44], innerRadius: 0.4, outerRadius: 0.68 };
  reset();
  assert.deepEqual(rendered(() => plot({ kind: 'pie', pieLayout }), view).props.plotPieLayout, pieLayout);
  for (const emphasisScale of [0, 5, 64]) {
    reset();
    const layout = {...pieLayout, emphasisScale};
    assert.deepEqual(rendered(() => plot({kind:'pie',pieLayout:layout}),view).props.plotPieLayout, layout);
  }
  for (const layout of [null, {}, {...pieLayout, center: [0.5]}, {...pieLayout, center: [0, Infinity]},
    {...pieLayout, innerRadius: -1}, {...pieLayout, outerRadius: 1.1}, {...pieLayout, innerRadius: 0.68},
    {...pieLayout, outerRadius: '0.7'}, {...pieLayout, unknown: 1},
    ...[-1,65,Infinity,NaN,'5',null].map(emphasisScale => ({...pieLayout,emphasisScale}))]) {
    reset(); assert.throws(() => describe(() => plot({kind:'pie',pieLayout:layout}),view), /VIEW_PLOT/);
  }
  reset(); assert.throws(() => describe(() => plot({pieLayout}),view), /VIEW_PLOT/);
});

import { test, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { h, listTag, describe, configureClasses, reset } from '../src/internal.js';
import { rendered } from './support/wire.mjs';
import { mergeStyle } from '../src/style/lower.js';
import { elements } from '../src/generated/contract.js';

afterEach(() => configureClasses([]));
const style = (value, tag = 'view') => rendered(() => h(tag, { style: value })).props;
const rejects = (value, pattern, tag = 'view') => assert.throws(() => describe(() => h(tag, { style: value }), {}), pattern);

test('a number out of range clamps and warns once in dev, stays quiet in release; non-numbers and NaN still fail', () => {
  reset();
  const warnings = [];
  globalThis.__lingxiaWarn = message => warnings.push(message);
  try {
    assert.equal(style({ flexGrow: 20000 }).grow, 16384);
    assert.equal(style({ flexGrow: 20000 }).grow, 16384);
    assert.equal(style({ width: -1 }).width, 0);
    assert.equal(style({ marginTop: -20000 }).marginTop, -16384);
    assert.deepEqual(warnings, [
      'VIEW_STYLE_VALUE: flexGrow takes a number from 0 to 16384; got 20000; clamped to 16384',
      'VIEW_STYLE_VALUE: width takes a number from 0 to 16384; got -1; clamped to 0',
      'VIEW_STYLE_VALUE: marginTop takes a number from -16384 to 16384; got -20000; clamped to -16384',
    ]);
  } finally { delete globalThis.__lingxiaWarn; }
  // Release build: no __lingxiaWarn, still clamps without throwing.
  reset();
  assert.equal(style({ flexGrow: 20000 }).grow, 16384);
  rejects({ flexGrow: 'big' }, /VIEW_STYLE_VALUE: flexGrow takes a number from 0 to 16384; got "big"$/m);
  rejects({ width: NaN }, /VIEW_STYLE_VALUE: width takes a number from 0 to 16384; got NaN$/m);
  rejects({ width: Infinity }, /VIEW_STYLE_VALUE: width takes a number from 0 to 16384; got Infinity$/m);
});

test('any refused value names what the property takes and what it got', () => {
  rejects({ opacity: 1.5 }, /VIEW_STYLE_VALUE: opacity takes a number from 0 to 1; got 1\.5$/m);
  rejects({ zIndex: 2.5 }, /VIEW_STYLE_VALUE: zIndex takes a whole number from -10000 to 10000; got 2\.5$/m);
  rejects({ alignItems: 'middle' }, /VIEW_STYLE_VALUE: alignItems takes one of .*center.*; got "middle"$/m);
  rejects({ rotate: '45deg' }, /VIEW_STYLE_VALUE: rotate takes degrees from -36000 to 36000; got "45deg"$/m);
  rejects({ lineClamp: 0 }, /VIEW_STYLE_VALUE: lineClamp takes a whole number of lines from 1 to 1024; got 0$/m, 'text');
  rejects({ objectFit: 'stretch' }, /VIEW_STYLE_VALUE: objectFit takes cover, contain or fill; got "stretch"$/m, 'image');
  rejects({ gridColumn: '1 / 2 / 3' }, /VIEW_STYLE_VALUE: gridColumn takes start \/ end; got "1 \/ 2 \/ 3"$/m);
  const cyclic = {}; cyclic.self = cyclic;
  rejects({ width: 10n }, /VIEW_STYLE_VALUE: width takes a number from 0 to 16384; got bigint$/m);
  rejects({ width: cyclic }, /VIEW_STYLE_VALUE: width takes a number from 0 to 16384; got object$/m);
});

test('dimensions lower lengths, percentages, viewport units and sizing keywords', () => {
  assert.equal(style({ width: 100 }).width, 100);
  for (const name of ['width', 'height', 'minWidth', 'minHeight', 'maxWidth', 'maxHeight']) {
    assert.equal(style({ [name]: '72%' })[`${name}Percent`], 72);
    assert.equal(style({ [name]: -1 })[name], 0);
    assert.equal(style({ [name]: '16385%' })[`${name}Percent`], 16384);
    for (const value of [NaN, Infinity, null, '-1%', '2px', '1e2%', '50 %', '10%junk'])
      rejects({ [name]: value }, /VIEW_STYLE_VALUE/);
  }
  assert.equal(style({ height: 'auto' }).heightAuto, 1);
  assert.equal(style({ width: 'fit-content' }).widthKeyword, 'fit-content');
  assert.equal(style({ minWidth: 'fit-content' }).minWidthKeyword, 'fit-content');
  assert.equal(style({ maxHeight: 'min-content' }).maxHeightKeyword, 'min-content');
  rejects({ flexBasis: 'fit-content' }, /VIEW_STYLE_VALUE/);
  const viewport = rendered(() => h('view', { style: { width: '100vw', height: '50vh' } }), { env: { viewport: { width: 360, height: 800 } } }).props;
  assert.deepEqual([viewport.width, viewport.height], [360, 400]);
  rejects({ widthPercent: 50 }, /VIEW_STYLE: unknown style property widthPercent/);
});

test('flex basis encodes auto, logical lengths and percentages without mixing them', () => {
  for (const value of ['auto', '0%', '50%', 0, 48]) assert.equal(style({ flexBasis: value }).flexBasis, value);
  assert.equal(style({ flexBasis: -1 }).flexBasis, 0);
  assert.equal(style({ flexBasis: 16385 }).flexBasis, 16384);
  for (const value of [Infinity, NaN, '-1%', '1e2%', 'auto ', '10px', 'content', null]) rejects({ flexBasis: value }, /VIEW_STYLE_VALUE/);
});

test('CSS names lower to the native box: colors, radii, flex factors and alignment', () => {
  const props = style({ backgroundColor: 'surface', borderRadius: 8, borderTopLeftRadius: 2, flexGrow: 1, flexShrink: 0,
    alignItems: 'flex-start', justifyContent: 'space-between', alignSelf: 'flex-end' }, 'view');
  assert.deepEqual([props.background, props.radius, props.radiusTopLeft, props.radiusTopRight, props.grow, props.shrink, props.align, props.justify, props.alignSelf],
    ['surface', 8, 2, 8, 1, 0, 'start', 'between', 'end']);
  assert.deepEqual([style({ justifyContent: 'space-around' }).justify, style({ justifyContent: 'space-evenly' }).justify], ['around', 'evenly']);
  for (const value of [{ alignItems: 'space-between' }, { justifyContent: 'stretch' }, { alignSelf: 'auto' }, { alignItems: 1 }]) rejects(value, /VIEW_STYLE_VALUE/);
  for (const value of [{ alignItems: 'center' }, { justifyContent: 'flex-end' }])
    assert.throws(() => describe(() => h(listTag, { count: 0, row: () => h('text', {}, 'row'), style: value }), {}), /is not supported on <list>/);
});

test('longhands win over shorthands regardless of declaration order', () => {
  const props = style({ paddingTop: 2, padding: 8, marginLeft: 'auto', margin: 4, borderBottomWidth: 3, borderWidth: 1 });
  assert.deepEqual([props.paddingTop, props.paddingRight, props.marginLeft, props.marginTop, props.borderBottomWidth, props.borderTopWidth],
    [2, 8, 'auto', 4, 3, 1]);
  for (const name of ['padding', 'paddingTop', 'paddingRight', 'paddingBottom', 'paddingLeft']) {
    const wire = name === 'padding' ? 'paddingTop' : name;
    assert.equal(style({ [name]: -1 })[wire], 0);
    assert.equal(style({ [name]: 16385 })[wire], 16384);
    for (const value of [Infinity, NaN, '12', null, true]) rejects({ [name]: value }, /VIEW_STYLE_VALUE/);
  }
  rejects({ margin: 'x' }, /VIEW_STYLE_VALUE/);
  assert.equal(style({ marginTop: -8 }).marginTop, -8);
});

test('positioning, layering and clipping are native box properties', () => {
  const props = style({ position: 'absolute', inset: 0, right: '10%', zIndex: 3, overflow: 'hidden' });
  assert.deepEqual([props.position, props.insetTop, props.insetRight, props.insetLeft, props.zIndex, props.overflow], ['absolute', 0, '10%', 0, 3, 'hidden']);
  assert.equal(style({ position: 'fixed' }).position, 'fixed');
  assert.equal(style({ position: 'sticky', top: 0 }).position, 'sticky');
  for (const value of [{ position: 'static' }, { zIndex: 1.5 }, { zIndex: 10001 }, { top: 'auto' }, { overflow: 'scroll' }]) rejects(value, /VIEW_STYLE_VALUE/);
});

test('outer shadows, gradients and backdrop filters are bounded composite values', () => {
  assert.deepEqual(style({ boxShadow: [{ offsetY: 2, blur: 4 }] }).boxShadow, [{ offsetX: 0, offsetY: 2, blur: 4, spread: 0, color: 'currentColor' }]);
  for (const value of [null, {}, 'red', [{ inset: true }], [{ blur: -1 }], [{ blur: 257 }], [{ spread: 1025 }], [{ offsetX: null }], Array(9).fill({})])
    rejects({ boxShadow: value }, /VIEW_SHADOW: boxShadow takes 'none' or 0\.\.8 layers of \{ offsetX\?: -1024\.\.1024.*a color \}; got /);
  assert.equal(style({ boxShadow: [{ color: 'red' }] }).boxShadow[0].color, '#ff0000');
  rejects({ boxShadow: [{ color: 'redd' }] }, /VIEW_COLOR: a shadow: 'redd' is not a color; did you mean 'red'/);
  rejects({ ring: { outer: { width: -1 } } }, /VIEW_SHADOW: ring takes 'none' or \{ outer\?: .*a color.*?\}; got \{"outer":\{"width":-1\}\}/);
  assert.equal(style({ boxShadow: 'none' }).boxShadow, 'none');
  const gradient = { direction: 'right', stops: [{ offset: 0, color: '#ff0000' }, { offset: 1, color: '#0000ff80' }] };
  assert.deepEqual(style({ backgroundImage: gradient }).backgroundGradient, { ...gradient, colorSpace: 'srgb' });
  for (const value of [null, 'red', {}, { ...gradient, angle: 30 }, { ...gradient, unknown: true }, { ...gradient, colorSpace: 'hsl' }, { ...gradient, stops: [] }])
    rejects({ backgroundImage: value }, /VIEW_GRADIENT/);
  const stops = [{ offset: 0, color: '#ff0000' }, { offset: 1, color: '#0000ff' }];
  for (const value of [{ kind: 'radial', shape: 'circle', size: 'closest-side', at: [0.25, 0.75], stops }, { kind: 'conic', from: 90, at: [0.5, 0.5], stops }])
    assert.deepEqual(style({ backgroundImage: value }).backgroundGradient, { ...value, colorSpace: 'srgb' });
  for (const value of [{ kind: 'radial', angle: 30, stops }, { kind: 'conic', shape: 'circle', stops }, { kind: 'linear', at: [0, 0], stops },
    { kind: 'radial', stops: [{ offset: -0.1, color: '#ff0000' }, stops[1]] }, { kind: 'conic', stops: [stops[0], { offset: 1.5, color: '#0000ff' }] }, { kind: 'repeating', stops }])
    rejects({ backgroundImage: value }, /VIEW_GRADIENT/);
  const filter = style({ backdropFilter: 'blur(12px) saturate(150%)' });
  assert.deepEqual([filter.backdropBlur, filter.backdropSaturation], [12, 1.5]);
  for (const value of ['blur(65px)', 'saturate(17)', 'blur(4)', 'invert(1)', 4, null]) rejects({ backdropFilter: value }, /VIEW_STYLE_VALUE/);
  rejects({ maskImage: 'fade' }, /VIEW_STYLE_VALUE: maskImage takes 'none' or 1\.\.4 layers of .*?; got "fade"$/m);
  rejects({ transition: { properties: ['opacity'], durationMs: 0 } }, /VIEW_STYLE_VALUE: transition takes 'none' or \{ properties: 1\.\.\d+ of .*?, durationMs: 1\.\.\d+ or duration step.*ease step \}; got \{"properties":\["opacity"\],"durationMs":0/m);
});

test('static transform style keys lower to one bounded wire transform', () => {
  assert.deepEqual(style({ translate: 4, rotate: 30, scale: 2, transformOrigin: [0, 1] }).transform,
    { translate: [4, 0], rotate: 30, scale: [2, 2], origin: [0, 1] });
  assert.deepEqual(style({ translate: ['-50%', 3] }).transform, { translate: ['-50%', 3] });
  for (const value of [{ translate: '2000%' }, { rotate: 'x' }, { scale: [1, 1, 1] }, { scale: 1e4 }, { transformOrigin: 0.5 }, { translate: [1, 'a'] }])
    rejects(value, /VIEW_STYLE_VALUE/);
});

test('a later physical edge replaces an earlier flow-relative one on the side it maps to, by direction', () => {
  assert.deepEqual(mergeStyle('ltr', { marginInlineStart: 4 }, { marginLeft: 8 }), { marginLeft: 8 });
  assert.deepEqual(mergeStyle('rtl', { marginInlineStart: 4 }, { marginLeft: 8 }), { marginInlineStart: 4, marginLeft: 8 });
  assert.deepEqual(mergeStyle('rtl', { paddingRight: 2 }, { paddingInlineStart: 6 }), { paddingInlineStart: 6 });
  assert.deepEqual(mergeStyle('ltr', { paddingInlineEnd: 6 }, { padding: 1 }), { padding: 1 });
  assert.deepEqual(mergeStyle('ltr', { borderStartStartRadius: 3 }, { borderRadius: 5 }), { borderRadius: 5 });
});

test('the inline and block shorthands set both flow-relative or both block edges; a longhand beside one wins', () => {
  const lowered = style({ paddingInline: 4, paddingBlock: 2, marginInline: 'auto', marginBlock: 6, insetInline: '10%', insetBlock: 3, paddingInlineEnd: 9 });
  assert.deepEqual([lowered.paddingInlineStart, lowered.paddingInlineEnd, lowered.paddingTop, lowered.paddingBottom], [4, 9, 2, 2]);
  assert.deepEqual([lowered.marginInlineStart, lowered.marginInlineEnd, lowered.marginTop, lowered.marginBottom], ['auto', 'auto', 6, 6]);
  assert.deepEqual([lowered.insetInlineStart, lowered.insetInlineEnd, lowered.insetTop, lowered.insetBottom], ['10%', '10%', 3, 3]);
  assert.equal(lowered.paddingLeft, undefined);
  assert.deepEqual(mergeStyle('ltr', { paddingLeft: 2, paddingInlineEnd: 3 }, { paddingInline: 5 }), { paddingInline: 5 });
});

test('userSelect applies to static text; an editor refuses it and takes an inherited one', () => {
  assert.equal(style({ userSelect: 'all' }, 'text').userSelect, 'all');
  for (const tag of ['input', 'textarea']) {
    assert.ok(!elements[tag].style.includes('userSelect'), tag);
    assert.throws(() => style({ userSelect: 'text' }, tag), new RegExp(`userSelect is not supported on <${tag}>`));
    assert.doesNotThrow(() => rendered(() => h('view', { style: { userSelect: 'text' } }, h(tag, { value: 'a' }))));
  }
});

test('textWrap is for static text; an editor takes the inherited one without complaint', () => {
  assert.equal(style({ textWrap: 'balance' }, 'text').textWrap, 'balance');
  for (const tag of ['input', 'textarea']) {
    assert.ok(!elements[tag].style.includes('textWrap'), tag);
    assert.throws(() => style({ textWrap: 'pretty' }, tag), new RegExp(`textWrap is not supported on <${tag}>`));
  }
  assert.doesNotThrow(() => rendered(() => h('view', { style: { textWrap: 'pretty' } }, h('textarea', { value: 'a' }))));
  rejects({ textWrap: 'nowrap' }, /VIEW_STYLE_VALUE/, 'text');
});

test('the root says the gap beside Chinese is on, for its page alone; its own style wins', () => {
  const root = rendered(() => h('view', {}, h('text', {}, 'a')));
  assert.equal(root.props.textAutospace, 'normal');
  assert.equal(root.children[0].props.textAutospace, undefined);
  for (const tag of ['page', 'scroll', 'text', 'textarea']) assert.equal(rendered(() => h(tag, {})).props.textAutospace, 'normal', tag);
  assert.equal(style({ textAutospace: 'no-autospace' }).textAutospace, 'no-autospace');
  assert.ok(!elements.select.style.includes('textAutospace'));
  rejects({ textAutospace: 'no-autospace' }, /textAutospace is not supported on <select>/, 'select');
  assert.equal(rendered(() => h('select', { value: 'a', options: [{ value: 'a', label: 'a' }], 'aria-label': 'a' })).props.textAutospace, undefined);
});

test('typography: CSS line-height multipliers inherit and recompute per font size', () => {
  const root = rendered(() => h('view', { style: { fontSize: 10, lineHeight: 1.5 } }, h('text', { style: { fontSize: 20 } }, 'big'), h('text', {}, 'small')));
  assert.equal(root.props.lineHeight, 15);
  assert.deepEqual(root.children.map(child => child.props.lineHeight), [30, 15]);
  assert.equal(style({ lineHeight: '24px' }, 'text').lineHeight, 24);
  assert.equal(style({ fontSize: 20, letterSpacing: '0.1em' }, 'text').letterSpacing, 2);
  assert.equal(style({ fontFamily: 'monospace', fontWeight: 650 }, 'text').fontFamily, 'mono');
  assert.equal(style({ fontWeight: 'bold' }, 'text').fontWeight, 700);
  for (const value of [{ lineHeight: 0 }, { lineHeight: Infinity }, { lineHeight: '24' }]) rejects(value, /VIEW_STYLE_VALUE/, 'text');
  for (const value of [{ fontWeight: 0 }, { fontWeight: 1001 }, { fontFamily: 'mono' }, { fontFamily: 'Brand, cursive' }]) rejects(value, /VIEW_FONT/, 'text');
  // A unitless number is a multiple of the font size; past 4 it clamps at run time and warns once in dev.
  assert.equal(style({ fontSize: 10, lineHeight: 4 }, 'text').lineHeight, 40);
  reset();
  const lhWarnings = [];
  globalThis.__lingxiaWarn = message => lhWarnings.push(message);
  try {
    assert.equal(style({ fontSize: 10, lineHeight: 24 }, 'text').lineHeight, 40);
    assert.equal(style({ fontSize: 10, lineHeight: 24 }, 'text').lineHeight, 40);
    assert.deepEqual(lhWarnings, ['VIEW_STYLE_VALUE: lineHeight 24 is a multiple of the font size (24×), not a length; write "24px", or a leading-* class; clamped to 4']);
  } finally { delete globalThis.__lingxiaWarn; }
  rejects({ fontFamily: 'Arial' }, /VIEW_FONT: Arial is not declared with @font-face/, 'text');
  assert.equal(style({ fontFamily: 'serif' }, 'text').fontFamily, 'serif');
  const text = style({ textTransform: 'uppercase', whiteSpace: 'nowrap', textOverflow: 'ellipsis', textDecorationLine: 'underline' }, 'text');
  assert.deepEqual([text.textTransform, text.whiteSpace, text.textOverflow, text.textDecorationLine], ['uppercase', 'nowrap', 'ellipsis', 'underline']);
  const line = style({ textDecorationLine: 'underline', textDecorationStyle: 'dotted', textDecorationColor: 'accent/50' }, 'text');
  assert.deepEqual([line.textDecorationStyle, line.textDecorationColor], ['dotted', 'accent/50']);
  assert.equal(style({ textDecorationColor: 'currentColor' }, 'text').textDecorationColor, 'currentColor');
  rejects({ textDecorationStyle: 'wavy' }, /VIEW_STYLE_VALUE/, 'text');
  assert.equal(style({ textDecorationColor: 'red' }, 'text').textDecorationColor, '#ff0000');
  rejects({ textDecorationColor: '#12345' }, /VIEW_COLOR: textDecorationColor: /, 'text');
});

test('opacity, placeholder and scroll axes accept only their element and range', () => {
  for (const opacity of [0, 0.25, 1]) assert.equal(style({ opacity }).opacity, opacity);
  for (const opacity of [-0.01, 1.01, NaN, Infinity, '0.5', null, true]) rejects({ opacity }, /VIEW_STYLE_VALUE/);
  assert.equal(style({ placeholderColor: 'text-muted/50' }, 'input').placeholderColor, 'text-muted/50');
  for (const value of [null, 1, true, {}]) rejects({ placeholderColor: value }, /VIEW_COLOR: placeholderColor: a color is a string/, 'input');
  rejects({ placeholderColor: 'text-muted' }, /not supported on <view>/);
  assert.equal(style({ overflowX: 'auto' }, 'scroll').scrollAxis, 'horizontal');
  rejects({ overflowX: 'auto' }, /VIEW_STYLE: overflowX is not supported on <view>/);
});

test('every style property is checked against the element that renders it', () => {
  for (const [tag, name, value] of [['text', 'alignItems', 'center'], ['text', 'gap', 4], ['image', 'color', 'text'],
    ['vector', 'fontSize', 12], ['view', 'lineClamp', 2], ['checkbox', 'flexDirection', 'row'], ['slider', 'fontSize', 12]])
    rejects({ [name]: value }, new RegExp(`VIEW_STYLE: ${name} is not supported on <${tag}>`), tag);
  rejects({ unknownThing: 1 }, /VIEW_STYLE: unknown style property unknownThing/);
});

const rules = list => configureClasses(list.map(([name, style, when = {}]) => ({ name, when, style })));

test('active and hover variants become paint deltas whatever the primary pointer', () => {
  rules([['bg-surface', { backgroundColor: 'surface' }], ['active:bg-line-strong', { backgroundColor: 'line-strong' }, { state: 'active' }],
    ['hover:bg-accent', { backgroundColor: 'accent' }, { state: 'hover' }], ['active:p-2', { paddingTop: 8 }, { state: 'active' }]]);
  const touch = rendered(() => h('button', { className: 'bg-surface active:bg-line-strong hover:bg-accent' }, 'Go'), { env: { pointer: 'coarse' } });
  assert.deepEqual(touch.props.stateStyles.pressed, { background: 'line-strong' });
  // A coarse device can still have a mouse plugged in; touch never hovers.
  assert.deepEqual(touch.props.stateStyles.hover, { background: 'accent' });
  const mouse = rendered(() => h('button', { className: 'bg-surface hover:bg-accent' }, 'Go'), { env: { pointer: 'fine' } });
  assert.deepEqual(mouse.props.stateStyles.hover, { background: 'accent' });
  assert.throws(() => describe(() => h('view', { className: 'active:bg-line-strong' }), {}), /VIEW_STYLE: active: requires a control, not <view>/);
  assert.throws(() => describe(() => h('button', { className: 'active:p-2' }, 'x'), {}), /active: supports paint properties only, not paddingTop/);
});

test('data-* variants match the element own data-* props, layout included', () => {
  rules([['p-1', { paddingTop: 4 }], ['data-[state=open]:p-4', { paddingTop: 16 }, { data: ['state', 'open'] }],
    ['data-active:bg-accent', { backgroundColor: 'accent' }, { data: ['active'] }]]);
  const node = props => rendered(() => h('view', { className: 'p-1 data-[state=open]:p-4 data-active:bg-accent', ...props })).props;
  assert.deepEqual([node({}).paddingTop, node({}).background], [4, undefined]);
  assert.equal(node({ 'data-state': 'open' }).paddingTop, 16);
  assert.equal(node({ 'data-state': 'closed' }).paddingTop, 4);
  assert.equal(node({ 'data-active': true }).background, 'accent');
  assert.equal(node({ 'data-active': false }).background, undefined);
  assert.throws(() => describe(() => h('view', { 'data-x': {} }), {}), /VIEW_PROP: data-x must be a string, number or boolean/);
  assert.throws(() => describe(() => h('view', { 'dataX': 1 }), {}), /VIEW_PROP: dataX is not a property/);
});

test('has-checked and has-disabled follow descendants; focus-within reaches native', () => {
  rules([['has-checked:bg-accent', { backgroundColor: 'accent' }, { state: 'hasChecked' }],
    ['has-disabled:opacity-50', { opacity: 0.5 }, { state: 'hasDisabled' }],
    ['focus-within:bg-danger', { backgroundColor: 'danger' }, { state: 'focusWithin' }], ['has-checked:p-2', { paddingTop: 8 }, { state: 'hasChecked' }]]);
  const card = (checked, disabled) => rendered(() => h('view', { style: { flexDirection: 'row' }, className: 'has-checked:bg-accent has-disabled:opacity-50' },
    h('view', {}, h('checkbox', { value: checked, onChange() {}, 'aria-label': 'x' }), h('input', { value: '', disabled })))).props;
  // The core applies has-checked: while a descendant control reads checked, bound or not.
  assert.deepEqual([card(false, false).background, card(true, false).background], [undefined, undefined]);
  assert.deepEqual(card(false, false).stateStyles.hasChecked, { background: 'accent' });
  assert.equal(card(false, true).opacity, 0.5);
  assert.ok(rendered(() => h('view', { className: 'focus-within:bg-danger' }, h('input', { value: '' }))).props.stateStyles?.focusWithin);
  assert.throws(() => describe(() => h('view', { className: 'has-checked:p-2' }), {}), /has-checked: supports paint properties only, not paddingTop/);
});

test('focus-visible reaches native on focusable elements and is refused elsewhere', () => {
  rules([['focus-visible:bg-accent', { backgroundColor: 'accent' }, { state: 'focusVisible' }]]);
  assert.ok(rendered(() => h('button', { className: 'focus-visible:bg-accent', onClick() {} }, 'Go')).props.stateStyles?.focusVisible);
  assert.ok(rendered(() => h('input', { className: 'focus-visible:bg-accent', value: '' })).props.stateStyles?.focusVisible);
  assert.throws(() => describe(() => h('view', { className: 'focus-visible:bg-accent' }), {}), /focusVisible: requires an element that takes focus, not <view>/);
});

test('disabled variants replace the cascade only while disabled', () => {
  rules([['opacity-100', { opacity: 1 }], ['disabled:opacity-50', { opacity: 0.5 }, { state: 'disabled' }]]);
  const render = disabled => () => h('button', { className: 'opacity-100 disabled:opacity-50', disabled }, 'Save');
  assert.equal(rendered(render(false)).props.opacity, 1);
  assert.equal(rendered(render(true)).props.opacity, 0.5);
});

test('space and divide rules style every child but the last, below the child own classes', () => {
  rules([['space-y-4', { marginTop: 0, marginBottom: 16 }, { children: true }], ['divide-y', { borderTopWidth: 0, borderBottomWidth: 1 }, { children: true }],
    ['mb-1', { marginBottom: 4 }]]);
  const root = rendered(() => h('view', { className: 'space-y-4 divide-y' }, h('text', {}, 'a'), h('text', { className: 'mb-1' }, 'b'), h('text', {}, 'c')));
  assert.deepEqual(root.children.map(child => child.props.marginBottom), [16, 4, undefined]);
  assert.deepEqual(root.children.map(child => child.props.borderBottomWidth), [1, 1, undefined]);
});

test('out-of-range percentage string literals fail audit, runtime values clamp, and className clamp warns per element', async () => {
  const { audit } = await import('../compiler/index.mjs');
  const problems = audit('export function render(){return <view style={{ width: "20000%", left: "-20000%" }} />}', 'page.tsx');
  assert.match(problems.join('\n'), /VIEW_STYLE_VALUE: width takes a number from 0 to 16384; got 20000/);
  assert.match(problems.join('\n'), /VIEW_STYLE_VALUE: left takes a number from -16384 to 16384; got -20000/);

  rules([['w-huge', { width: 20000 }]]);
  const warns = [];
  const prev = globalThis.__lingxiaWarn;
  globalThis.__lingxiaWarn = msg => warns.push(msg);
  try {
    rendered(() => h('view', {},
      h('view', { key: 'a', className: 'w-huge' }),
      h('view', { key: 'b', className: 'w-huge' }),
    ));
    assert.equal(warns.length, 2);
  } finally { globalThis.__lingxiaWarn = prev; }
});

test('one color grammar in every slot: CSS colors lower to hex, roles and color-mix stay live', () => {
  const props = style({ backgroundColor: '#f00', color: 'oklch(0.6 0.2 250)', borderColor: 'color-mix(in oklab, accent 30%, surface)', borderWidth: 1 }, 'view');
  assert.deepEqual([props.background, props.borderColor], ['#ff0000', 'color-mix(in oklab, accent 30%, surface 70%)']);
  assert.equal(style({ color: 'rgb(255 0 0 / 50%)' }, 'text').color, '#ff000080');
  assert.equal(style({ color: 'light-dark(#fff, text)' }, 'text').color, 'light-dark(#ffffff,text)');
  rejects({ color: 'rgb(from red r g b)' }, /VIEW_COLOR: color: relative color syntax .* is valid CSS but not supported/, 'text');
});

test('a color computed at run time that the grammar refuses is dropped on a device, logged once, and rings its node in dev', t => {
  const host = globalThis.__lingxiaViewHost;
  const errors = [];
  const error = console.error;
  globalThis.__lingxiaViewHost = { ...host, version: 'test' };
  console.error = message => errors.push(message);
  t.after(() => { globalThis.__lingxiaViewHost = host; console.error = error; });
  reset();
  const bad = `#${'12'}`;
  const props = style({ backgroundColor: bad, opacity: 0.5 });
  assert.equal(props.background, undefined, 'the color is left off');
  assert.equal(props.opacity, 0.5, 'the rest of the style stays');
  assert.ok(props.ring, 'dev rings the node that lost a value');
  style({ backgroundColor: bad });
  assert.equal(errors.length, 1);
  assert.match(errors[0], /^VIEW_COLOR: backgroundColor: .*backgroundColor was left off its node/);
});

test('text sizes in em and % follow the parent, as CSS; the font shorthand sets its longhands', () => {
  const root = rendered(() => h('view', { style: { fontSize: 10 } }, h('text', { style: { fontSize: '1.5em' } }, 'a'), h('text', { style: { fontSize: '200%' } }, 'b')));
  assert.deepEqual(root.children.map(child => child.props.fontSize), [15, 20]);
  const text = style({ font: 'italic small-caps 600 18px/1.5 serif' }, 'text');
  assert.deepEqual([text.fontStyle, text.fontVariantCaps, text.fontWeight, text.fontSize, text.lineHeight, text.fontFamily],
    ['italic', 'small-caps', 600, 18, 27, 'serif']);
  assert.equal(style({ font: '16px serif', fontWeight: 300 }, 'text').fontWeight, 300, 'a longhand in the same style wins');
  assert.equal(style({ fontStyle: 'oblique 12deg' }, 'text').fontStyle, 'oblique 12');
  assert.equal(style({ fontStretch: 'condensed' }, 'text').fontStretch, 75);
  assert.deepEqual([style({ fontFamily: 'system-ui' }, 'text').fontFamily, style({ fontFamily: 'ui-monospace' }, 'text').fontFamily], ['ui-sans', 'ui-mono']);
  assert.equal(style({ lineHeight: 'normal' }, 'text').lineHeight, 0);
});

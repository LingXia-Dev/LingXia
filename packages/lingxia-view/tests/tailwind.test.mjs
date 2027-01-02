import { test } from 'node:test';
import assert from 'node:assert/strict';
import { compileUtilities } from '../compiler/tailwind.mjs';
import { classesReadTheme, configureClasses, resolveClasses } from '../src/style/classes.js';
import { describe, h, listTag, prepare, discard } from '../src/internal.js';
import { rendered as renderedSteps, decode as decodeSteps, byText, points } from './support/wire.mjs';

// Values as the host resolves them under the built-in pack; scales.test.mjs covers the step references.
const rendered = (...args) => points(renderedSteps(...args));
const decode = (...args) => points(decodeSteps(...args));

// Tailwind rules lower to CSS-named style; rendering then lowers that to the native box.
const classStyle = (name, env) => points(resolveClasses(name, env)?.base ?? {});
const use = async (names, theme) => configureClasses(await compileUtilities(new Set(names), theme));
const env = (appearance = 'light', width = 400) => ({ appearance, viewport: { width, height: 800 } });
const node = (tag, props, view = {}) => rendered(() => h(tag, props, ...(tag === 'text' ? ['x'] : [])), view).props;

test('flex direction follows utility cascade, responsive rules and explicit style', async () => {
  await use(['flex', 'inline-flex', 'flex-col', 'md:flex-row', 'flex-row-reverse', 'flex-col-reverse']);
  assert.deepEqual(classStyle('flex flex-col md:flex-row', env('light', 360)), { display: 'flex', flexDirection: 'column' });
  assert.deepEqual(classStyle('md:flex-row flex-col flex', env('light', 900)), { display: 'flex', flexDirection: 'row' });
  assert.equal(node('view', { className: 'flex-col', style: { flexDirection: 'row-reverse' } }).flexDirection, 'row-reverse');
  assert.equal(classStyle('flex-col-reverse').flexDirection, 'column-reverse');
  const view = rendered(() => h('view', { className: 'flex flex-col' }, h('text', {}, 'Hello')));
  assert.deepEqual([view.tag, view.props.display, view.props.flexDirection], ['view', 'flex', 'column']);
  // As in CSS, `flex` alone lays out a row; without it a `<view>` or `<page>` is a column.
  assert.equal(rendered(() => h('view', { className: 'flex' }, h('text', {}, 'a'))).props.flexDirection, 'row');
  assert.equal(rendered(() => h('view', { className: 'inline-flex' }, h('text', {}, 'a'))).props.flexDirection, 'row');
  assert.equal(rendered(() => h('page', { className: 'flex' }, h('text', {}, 'a'))).props.flexDirection, 'row');
  assert.equal(rendered(() => h('view', {}, h('text', {}, 'a'))).props.flexDirection, undefined);
  assert.throws(() => describe(() => h('view', { className: 'flex-col', style: { display: 'grid', gridTemplateColumns: 2 } }), {}), /VIEW_CLASS_ELEMENT: flex-col does not apply to <view className="grid">; use grid-flow-col/);
});

test('display utilities, fixed positioning and dynamic viewport units lower to defined native semantics', async () => {
  await use(['hidden', 'block', 'inline-flex', 'inline-block', 'md:hidden', 'contents', 'table', 'fixed', 'sticky', 'h-dvh', 'min-h-svh', 'max-h-lvh', 'w-dvw', 'h-[50dvh]']);
  assert.deepEqual(classStyle('hidden'), { display: 'none' });
  assert.deepEqual(classStyle('block md:hidden', env('light', 900)), { display: 'none' });
  for (const name of ['block', 'inline-flex', 'inline-block']) assert.equal(classStyle(name).display, name);
  assert.equal(node('text', { className: 'hidden' }).display, 'none');
  assert.equal(node('image', { src: 'a.png', className: 'hidden' }).display, 'none');
  assert.throws(() => classStyle('table'), /VIEW_CLASS/);
  assert.equal(classStyle('sticky').position, 'sticky');
  assert.equal(classStyle('fixed').position, 'fixed');
  assert.deepEqual([classStyle('h-dvh').height, classStyle('min-h-svh').minHeight, classStyle('max-h-lvh').maxHeight, classStyle('w-dvw').width, classStyle('h-[50dvh]').height],
    ['100vh', '100vh', '100vh', '100vw', '50vh']);
  assert.equal(node('view', { className: 'h-dvh' }, { env: { viewport: { width: 400, height: 700 } } }).height, 700);
});

test('contents lays a view out in its parent and refuses what needs a box', async () => {
  await use(['contents', 'p-2', 'text-sm', 'text-red-500', 'hover:text-red-500', 'space-y-2', 'divide-y', 'gap-2', 'grid']);
  assert.deepEqual(classStyle('contents'), { display: 'contents' });
  const pair = rendered(() => h('view', { className: 'grid gap-2' },
    h('view', { className: 'contents text-sm text-red-500', role: 'listitem', 'aria-label': 'Owner' }, h('text', {}, 'Owner'), h('text', {}, 'Ada'))));
  assert.equal(pair.children[0].props.display, 'contents');
  assert.equal(pair.children[0].props.role, 'listitem');
  assert.throws(() => node('view', { className: 'contents p-2' }), /VIEW_STYLE: display: contents draws no box and takes only text styles; padding\w* goes on its children/);
  assert.throws(() => node('view', { className: 'contents', style: { width: 10 } }), /takes only text styles; width goes on/);
  assert.throws(() => node('text', { className: 'contents' }), /applies only to <view>, not <text>/);
  assert.throws(() => node('view', { className: 'contents', onPointer() {} }), /put onPointer on its children/);
  assert.throws(() => node('view', { className: 'contents', tabIndex: -1 }), /put tabIndex on its children/);
  assert.throws(() => node('view', { className: 'contents hover:text-red-500' }), /put hover: on its children/);
  assert.throws(() => node('view', { className: 'contents', ref: {} }), /put ref on its children/);
  // Wherever the contents child sits, the last included.
  for (const spacing of ['space-y-2', 'divide-y']) for (const last of [false, true]) {
    const pair = () => h('view', { className: 'contents' }, h('text', {}, 'a'));
    assert.throws(() => rendered(() => h('view', { className: spacing }, ...(last ? [h('text', {}, 'b'), pair()] : [pair(), h('text', {}, 'b')]))),
      /space-\*\/divide-\* with a display: contents child: use gap/);
  }
});

test('static transforms compose per-axis variables, origins and rotations; skew and 3D fail', async () => {
  await use(['translate-x-2', '-translate-y-1/2', 'translate-[10px_20%]', 'rotate-45', '-rotate-90', 'scale-95', '-scale-x-100', 'scale-y-50',
    'origin-top-left', 'origin-[25%_75%]', 'skew-x-6', 'rotate-x-45', 'transform', 'active:scale-95', 'md:rotate-180']);
  assert.deepEqual(classStyle('translate-x-2 -translate-y-1/2').translate, [8, '-50%']);
  assert.deepEqual(classStyle('-translate-y-1/2 translate-x-2'), classStyle('translate-x-2 -translate-y-1/2'));
  assert.deepEqual(classStyle('translate-[10px_20%]').translate, [10, '20%']);
  assert.deepEqual(classStyle('-scale-x-100').scale, [-1, 1]);
  assert.deepEqual(classStyle('scale-95 scale-y-50').scale, [.95, .5]);
  assert.deepEqual([classStyle('-rotate-90').rotate, classStyle('rotate-45 md:rotate-180', env('light', 900)).rotate], [-90, 180]);
  assert.deepEqual([classStyle('origin-top-left').transformOrigin, classStyle('origin-[25%_75%]').transformOrigin], [[0, 0], [.25, .75]]);
  assert.throws(() => classStyle('transform'), /apply without it/);
  for (const name of ['skew-x-6', 'rotate-x-45']) assert.throws(() => classStyle(name), /only translate, rotate and scale/);
  assert.deepEqual(node('view', { className: 'translate-x-2 rotate-45 -scale-x-100 origin-top-left' }).transform,
    { translate: [8, 0], rotate: 45, scale: [-1, 1], origin: [0, 0] });
  // Transforms are paint, so pressed states may scale.
  assert.deepEqual(rendered(() => h('button', { className: 'active:scale-95' }, 'Go')).props.stateStyles.pressed.transform, { scale: [0.95, 0.95] });
});

test('numeric variants compose across classes and white-space keeps CSS keywords', async () => {
  await use(['tabular-nums', 'slashed-zero', 'normal-nums', 'oldstyle-nums', '[font-variant-numeric:tabular-nums_ordinal]',
    'whitespace-pre-line', 'whitespace-pre-wrap', 'whitespace-pre', 'whitespace-nowrap', 'whitespace-break-spaces', 'break-all']);
  assert.equal(classStyle('tabular-nums slashed-zero').fontVariantNumeric, 'slashed-zero tabular-nums');
  assert.equal(classStyle('slashed-zero tabular-nums').fontVariantNumeric, 'slashed-zero tabular-nums');
  assert.equal(classStyle('tabular-nums normal-nums').fontVariantNumeric, 'normal');
  assert.equal(node('text', { className: '[font-variant-numeric:tabular-nums_ordinal]' }).fontVariantNumeric, 'ordinal tabular-nums');
  for (const name of ['pre-line', 'pre-wrap', 'pre', 'nowrap']) assert.equal(classStyle(`whitespace-${name}`).whiteSpace, name);
  assert.throws(() => classStyle('whitespace-break-spaces'), /VIEW_CLASS/);
  assert.equal(classStyle('break-all').wordBreak, 'break-all');
  assert.throws(() => describe(() => h('text', { style: { fontVariantNumeric: 'tabular-nums proportional-nums' } }, '1'), {}), /VIEW_STYLE_VALUE/);
  assert.throws(() => describe(() => h('text', { style: { fontVariantNumeric: 'small-caps' } }, '1'), {}), /VIEW_STYLE_VALUE/);
});

test('text-wrap utilities lower to textWrap, and text-nowrap names its replacement', async () => {
  await use(['text-wrap', 'text-balance', 'text-pretty']);
  assert.deepEqual(['text-wrap', 'text-balance', 'text-pretty'].map(name => classStyle(name)),
    [{ textWrap: 'wrap' }, { textWrap: 'balance' }, { textWrap: 'pretty' }]);
  const [rule] = await compileUtilities(new Set(['text-nowrap']));
  assert.match(rule.error.message, /use whitespace-nowrap/);
});

test('text-autospace utilities lower to textAutospace', async () => {
  await use(['text-autospace', 'text-no-autospace']);
  assert.deepEqual(['text-autospace', 'text-no-autospace'].map(name => classStyle(name)),
    [{ textAutospace: 'normal' }, { textAutospace: 'no-autospace' }]);
  assert.equal(node('textarea', { className: 'text-no-autospace' }).textAutospace, 'no-autospace');
});

test('overlays have their own surface role', async () => {
  await use(['bg-surface-overlay']);
  assert.equal(node('view', { className: 'bg-surface-overlay' }).background, 'surface-overlay');
});

test('aspect ratios, ch widths, current-color backgrounds, overscroll and select-none lower or fail by name', async () => {
  await use(['aspect-square', 'aspect-video', 'aspect-[4/3]', 'aspect-auto', 'max-w-[60ch]', 'w-[10ch]', 'min-w-[5ch]', 'h-[10ch]', 'bg-current', 'overscroll-contain',
    'overscroll-y-none', 'select-none', 'select-text', 'select-all']);
  assert.deepEqual([classStyle('aspect-square').aspectRatio, classStyle('aspect-video').aspectRatio, classStyle('aspect-[4/3]').aspectRatio], [1, 16 / 9, 4 / 3]);
  assert.equal(node('view', { className: 'aspect-video', style: { aspectRatio: 'auto' } }).aspectRatio, undefined);
  assert.equal(node('text', { className: 'max-w-[60ch]' }).maxWidthCh, 60);
  assert.equal(node('input', { className: 'w-[10ch]' }).widthCh, 10);
  assert.equal(node('input', { className: 'min-w-[5ch]' }).minWidthCh, 5);
  assert.throws(() => describe(() => h('view', { className: 'h-[10ch]' }), {}), /VIEW_STYLE_VALUE: height/);
  assert.equal(node('view', { className: 'bg-current' }).background, 'currentColor');
  assert.equal(node('scroll', { className: 'overscroll-contain' }).overscroll, 'contain');
  assert.equal(node('scroll', { className: 'overscroll-y-none' }).overscroll, 'none');
  assert.throws(() => describe(() => h('view', { className: 'overscroll-contain' }), {}), /VIEW_CLASS_ELEMENT: overscroll-contain does not apply to <view>; it applies to <scroll>, <List>/);
  assert.deepEqual(['select-none', 'select-text', 'select-all'].map(name => classStyle(name).userSelect), ['none', 'text', 'all']);
  assert.equal(node('text', { className: 'select-text' }).userSelect, 'text');
});

test('CSS grid utilities lower to tracks, placements, alignment and order; named lines and areas fail', async () => {
  await use(['grid', 'grid-cols-3', 'grid-rows-[auto_1fr]', 'grid-cols-[repeat(auto-fit,minmax(7.5rem,1fr))]', 'col-span-2', 'col-start-2',
    'col-end-4', 'row-span-full', 'grid-flow-col-dense', 'auto-rows-fr', 'place-items-center', 'content-between', 'place-self-end',
    'order-2', 'order-first', 'grid-cols-[[a]_1fr]', 'grid-cols-[subgrid]', '[grid-template-areas:"a_b"]']);
  assert.deepEqual(classStyle('grid grid-cols-3'), { display: 'grid', gridTemplateColumns: 'repeat(3, minmax(0, 1fr))' });
  assert.equal(classStyle('grid-cols-[repeat(auto-fit,minmax(7.5rem,1fr))]').gridTemplateColumns, 'repeat(auto-fit,minmax(120px,1fr))');
  const item = node('view', { className: 'col-span-2 col-end-4 row-span-full place-self-end order-first' });
  assert.deepEqual([item.gridColumn, item.gridRow, item.alignSelf, item.justifySelf, item.order], ['span 2 / 4', '1 / -1', 'end', 'end', -9999]);
  assert.equal(node('view', { className: 'col-start-2' }).gridColumn, '2');
  const box = node('view', { className: 'grid grid-flow-col-dense auto-rows-fr place-items-center content-between' });
  assert.deepEqual([box.display, box.gridAutoFlow, box.gridAutoRows, box.align, box.justifyItems, box.alignContent],
    ['grid', 'column-dense', 'minmax(0, 1fr)', 'center', 'center', 'between']);
  for (const name of ['grid-cols-[[a]_1fr]', 'grid-cols-[subgrid]']) assert.throws(() => classStyle(name), /named lines, subgrid and calc/);
  assert.throws(() => classStyle('[grid-template-areas:"a_b"]'), /VIEW_CLASS/);
});

test('min-[...] breakpoints switch on at their width, not one point before', async () => {
  await use(['grid', 'grid-cols-1', 'min-[360px]:grid-cols-2']);
  const classes = 'grid grid-cols-1 min-[360px]:grid-cols-2';
  assert.equal(classStyle(classes, env('light', 359)).gridTemplateColumns, 'repeat(1, minmax(0, 1fr))');
  assert.equal(classStyle(classes, env('light', 360)).gridTemplateColumns, 'repeat(2, minmax(0, 1fr))');
});

test('contrast-more: applies only under high contrast, on the node and on the part it names', async () => {
  await use(['bg-surface', 'contrast-more:bg-line-strong', 'track:bg-line', 'contrast-more:track:bg-line-strong']);
  const classes = 'bg-surface contrast-more:bg-line-strong track:bg-line contrast-more:track:bg-line-strong';
  const style = highContrast => resolveClasses(classes, { ...env(), highContrast }).base;
  assert.deepEqual(style(false), { backgroundColor: 'surface', trackPart: { backgroundColor: 'line' } });
  assert.deepEqual(style(true), { backgroundColor: 'line-strong', trackPart: { backgroundColor: 'line-strong' } });
  assert.deepEqual(resolveClasses('contrast-more:track:bg-line-strong', { ...env(), highContrast: true }).base, { trackPart: { backgroundColor: 'line-strong' } });
  assert.deepEqual(resolveClasses('contrast-more:track:bg-line-strong', env()).base, {});
});

test('-safe alignment utilities keep the plain value and mark each property safe', async () => {
  const names = ['justify-center-safe', 'justify-end-safe', 'items-center-safe', 'items-end-safe', 'self-center-safe', 'self-end-safe',
    'content-center-safe', 'content-end-safe', 'justify-items-center-safe', 'justify-items-end-safe', 'justify-self-center-safe',
    'justify-self-end-safe', 'place-items-center-safe', 'place-content-center-safe', 'place-self-center-safe', 'justify-center', 'grid'];
  await use(names);
  assert.equal(classStyle('justify-center-safe').justifyContent, 'safe center');
  const safe = className => { const props = node('view', { className }); return [props.justify ?? props.align ?? props.alignSelf ?? props.alignContent ?? props.justifyItems ?? props.justifySelf, props.alignSafe]; };
  assert.deepEqual(safe('justify-center-safe'), ['center', 1]);
  assert.deepEqual(safe('justify-end-safe'), ['end', 1]);
  assert.deepEqual(safe('items-center-safe'), ['center', 2]);
  assert.deepEqual(safe('items-end-safe'), ['end', 2]);
  assert.deepEqual(safe('self-center-safe'), ['center', 4]);
  assert.deepEqual(safe('self-end-safe'), ['end', 4]);
  assert.deepEqual(safe('content-center-safe'), ['center', 8]);
  assert.deepEqual(safe('content-end-safe'), ['end', 8]);
  assert.deepEqual(safe('grid justify-items-center-safe'), ['center', 16]);
  assert.deepEqual(safe('grid justify-items-end-safe'), ['end', 16]);
  assert.deepEqual(safe('justify-self-center-safe'), ['center', 32]);
  assert.deepEqual(safe('justify-self-end-safe'), ['end', 32]);
  const place = node('view', { className: 'grid place-items-center-safe place-content-center-safe' });
  assert.deepEqual([place.align, place.justifyItems, place.alignContent, place.justify, place.alignSafe], ['center', 'center', 'center', 'center', 2 | 16 | 8 | 1]);
  const self = node('view', { className: 'place-self-center-safe' });
  assert.deepEqual([self.alignSelf, self.justifySelf, self.alignSafe], ['center', 'center', 4 | 32]);
  // The later class wins whole, safety included.
  assert.equal(node('view', { className: 'justify-center-safe justify-center' }).alignSafe, undefined);
  assert.deepEqual([node('view', { style: { alignItems: 'safe flex-end' } }).align, node('view', { style: { alignItems: 'safe flex-end' } }).alignSafe], ['end', 2]);
  assert.throws(() => describe(() => h('view', { style: { justifyContent: 'safe space-between' } }), {}), /VIEW_STYLE_VALUE: justifyContent/);
});

test('*: places every child of a grid, so children overlap in one cell', async () => {
  await use(['grid', '*:col-start-1', '*:row-start-1', 'col-start-2', 'p-2']);
  const stack = rendered(() => h('view', { className: 'grid *:col-start-1 *:row-start-1' },
    h('text', {}, 'Back'), h('view', { className: 'p-2' }, h('text', {}, 'Front'))));
  assert.deepEqual(stack.children.map(child => [child.props.gridColumn, child.props.gridRow]), [['1', '1'], ['1', '1']]);
  assert.equal(stack.children[1].props.paddingTop, 8);
  assert.equal(stack.children[1].children[0].props.gridColumn, undefined, 'only direct children');
  // The parent's `*:` wins over a child's own placement, as the variant does in CSS.
  assert.equal(rendered(() => h('view', { className: 'grid *:col-start-1' }, h('view', { className: 'col-start-2' }))).children[0].props.gridColumn, '1');
});

test('flow-relative utilities stay logical on the wire and rtl:/ltr: follow the inherited direction', async () => {
  await use(['ps-4', 'pe-2', 'ms-auto', 'me-1', 'start-0', 'end-2', 'border-s-2', 'rounded-s-lg', 'rounded-ee-md', 'text-start',
    'rtl:-scale-x-100', 'ltr:ml-2', 'rtl:mr-2', 'pl-1', 'px-3']);
  const props = node('view', { className: 'ps-4 pe-2 ms-auto start-0 border-s-2 rounded-s-lg rounded-ee-md' });
  assert.deepEqual([props.paddingInlineStart, props.paddingInlineEnd, props.marginInlineStart, props.insetInlineStart, props.borderInlineStartWidth],
    [16, 8, 'auto', 0, 2]);
  assert.deepEqual([props.radiusStartStart, props.radiusEndStart, props.radiusEndEnd], [10, 10, 8]);
  assert.deepEqual(classStyle('rtl:-scale-x-100', { direction: 'ltr' }), {});
  assert.deepEqual(classStyle('rtl:-scale-x-100', { direction: 'rtl' }).scale, [-1, 1]);
  const tree = rendered(() => h('view', { dir: 'rtl' }, h('vector', { className: 'rtl:-scale-x-100 ltr:ml-2', paths: [{ d: 'M0 0h1' }] }),
    h('view', { dir: 'ltr' }, h('view', { className: 'rtl:mr-2 ltr:ml-2' }))));
  assert.equal(tree.props.direction, 'rtl');
  assert.deepEqual(tree.children[0].props.transform.scale, [-1, 1]);
  assert.equal(tree.children[0].props.marginLeft, undefined);
  assert.deepEqual([tree.children[1].children[0].props.marginLeft, tree.children[1].children[0].props.marginRight], [8, undefined]);
  assert.equal(rendered(() => h('view', { className: 'rtl:mr-2' }), { env: { direction: 'rtl' } }).props.marginRight, 8);
  assert.throws(() => describe(() => h('view', { dir: 'sideways' }), {}), /VIEW_PROP: dir/);
  assert.equal(rendered(() => h('input', { value: '', dir: 'auto' })).props.direction, 'auto');
});

test('list rows take the direction of the subtree the list sits in', async () => {
  await use(['rtl:mr-2', 'ltr:ml-2']);
  const tree = rendered(() => h('view', { dir: 'rtl' }, h(listTag, { count: 1, row: () => h('view', { className: 'rtl:mr-2 ltr:ml-2' }) })));
  const row = tree.children[0].children[0].children[0];
  assert.deepEqual([row.props.marginRight, row.props.marginLeft], [8, undefined]);
});

test('plain sibling boxes of one class string resolve once yet keep their own key and position', async () => {
  await use(['w-3', 'translate-y-8', 'space-y-2', 'first:pt-1', 'last:pb-2']);
  const tree = renderedSteps(() => h('view', { className: 'space-y-2' }, ...['a', 'b', 'c', 'd'].map(key => h('view', { key, className: 'w-3 translate-y-8' }))));
  assert.deepEqual(tree.children.map(child => child.key), ['a', 'b', 'c', 'd']);
  // The parent's spacing reaches every child but the last, which resolves on its own.
  const props = tree.children.map(child => JSON.stringify(child.props));
  assert.deepEqual([props[1], props[2]], [props[0], props[0]]);
  assert.notEqual(props[3], props[0]);
  assert.equal(tree.children[3].props.marginBottom, undefined);
  // Classes that read the sibling position still resolve per position.
  const positioned = renderedSteps(() => h('view', {}, ...['a', 'b', 'c'].map(key => h('view', { key, className: 'first:pt-1 last:pb-2' }))));
  assert.deepEqual(positioned.children.map(child => [child.props.paddingTop !== undefined, child.props.paddingBottom !== undefined]),
    [[true, false], [false, false], [false, true]]);
});

test('structural variants match sibling position, list rows and emptiness; DOM-state variants name the TS alternative', async () => {
  await use(['first:pt-1', 'last:pb-2', 'odd:bg-surface', 'even:bg-text', 'only:p-4', 'empty:hidden', 'first:hover:p-3', 'md:first:pt-3',
    'has-[input]:p-2', 'data-[state=open]:p-2', 'aria-checked:p-2']);
  const tree = rendered(() => h('view', {}, ...['a', 'b', 'c'].map(key => h('text', { key, className: 'first:pt-1 last:pb-2 odd:bg-surface even:bg-text' }, key))));
  const rows = tree.children.map(child => [child.props.paddingTop, child.props.paddingBottom, child.props.background]);
  assert.deepEqual(rows, [[4, undefined, 'surface'], [undefined, undefined, 'text'], [undefined, 8, 'surface']]);
  assert.equal(rendered(() => h('view', {}, h('text', { className: 'only:p-4' }, 'x'))).children[0].props.paddingTop, 16);
  assert.equal(rendered(() => h('view', {}, false, h('text', { className: 'only:p-4' }, 'x'), null)).children[0].props.paddingTop, 16);
  // Holes keep their slot in identity but never count as siblings.
  const holes = rendered(() => h('view', {}, false, h('text', { className: 'first:pt-1' }, 'a'), null, h('text', { className: 'last:pb-2' }, 'b')));
  assert.deepEqual(holes.children.map(child => [child.props.paddingTop, child.props.paddingBottom, child.props.childSlot]),
    [[4, undefined, '1'], [undefined, 8, '3']]);
  assert.equal(rendered(() => h('view', {}, h('text', {}, 'a'), h('text', {}, 'b'))).children[1].props.childSlot, undefined,
    'a child at its rendered position sends no slot');
  assert.equal(rendered(() => h('view', { className: 'empty:hidden' })).props.display, 'none');
  assert.equal(rendered(() => h('view', { className: 'empty:hidden' }, h('text', {}, 'x'))).props.display, undefined);
  const page = () => h(listTag, { count: 3, row: i => h('text', { className: 'first:pt-1 last:pb-2' }, String(i)) });
  const texts = decode(prepare(page, {}, { root: { start: 0, end: 3, leading: 0, trailing: 0 } })).filter(node => node.tag === 'text').map(node => node.props);
  discard();
  assert.deepEqual([texts[0].paddingTop, texts[2].paddingBottom, texts[1].paddingTop], [4, 8, undefined]);
  for (const [name, hint] of [['has-[input]:p-2', /has-\* supports :checked, :disabled and :focus of a descendant/], ['aria-checked:p-2', /set aria-\* props/]])
    assert.throws(() => classStyle(name), hint);
  assert.deepEqual(classStyle('data-[state=open]:p-2'), {}, 'no data-state prop: the rule does not apply');
});

test('horizontal overflow lowers only onto scroll containers', async () => {
  await use(['overflow-x-auto', 'md:overflow-x-auto', 'overflow-hidden']);
  assert.deepEqual(classStyle('overflow-x-auto'), { overflowX: 'auto' });
  assert.deepEqual(classStyle('md:overflow-x-auto', env('light', 320)), {});
  assert.deepEqual(classStyle('md:overflow-x-auto', env('light', 900)), { overflowX: 'auto' });
  assert.equal(node('scroll', { className: 'overflow-x-auto' }).scrollAxis, 'horizontal');
  assert.throws(() => describe(() => h('view', { style: { flexDirection: 'row' }, className: 'overflow-x-auto' }), {}), /VIEW_CLASS_ELEMENT: overflow-x-auto does not apply to <view>; it applies to <scroll>/);
  assert.equal(node('view', { style: { flexDirection: 'row' }, className: 'overflow-hidden' }).overflow, 'hidden');
});

test('alignment keeps CSS values until rendering', async () => {
  await use(['items-baseline', 'self-baseline', 'justify-between', 'justify-around', 'justify-evenly', 'items-start']);
  assert.deepEqual(classStyle('items-baseline self-baseline'), { alignItems: 'baseline', alignSelf: 'baseline' });
  assert.deepEqual(classStyle('justify-around'), { justifyContent: 'space-around' });
  const row = node('view', { style: { flexDirection: 'row' }, className: 'items-start justify-evenly' });
  assert.deepEqual([row.align, row.justify], ['start', 'evenly']);
  assert.doesNotThrow(() => describe(() => h('view', { style: { flexDirection: 'row' }, className: 'items-baseline' }, h('text', { className: 'self-baseline' }, 'Price')), {}));
});

test('cached class cascades isolate mutations, typography and environments', async () => {
  await use(['p-4', 'leading-relaxed', 'tracking-wider', 'shadow-sm', 'text-danger', 'dark:tracking-widest', 'md:p-8']);
  const classes = 'p-4 leading-relaxed tracking-wider shadow-sm text-danger dark:tracking-widest md:p-8';
  const first = resolveClasses(classes, env());
  first.base.boxShadow[0].color = '#123456'; first.base.paddingTop = 900;
  const second = node('text', { className: classes, style: { fontSize: 20 } }, { env: env() });
  assert.equal(second.paddingTop, 16); assert.equal(second.lineHeight, 32.5); assert.equal(second.letterSpacing, 1);
  assert.notEqual(second.boxShadow[0].color, '#123456');
  const dark = classStyle(classes, env('dark', 900));
  assert.equal(dark.paddingTop, 32); assert.notEqual(dark.letterSpacing, classStyle(classes, env()).letterSpacing);
  assert.equal(dark.color, 'danger');
  configureClasses([]); assert.throws(() => classStyle(classes), /was not compiled/);
});

test('flex growth, basis and shorthands retain independent cascade values', async () => {
  await use(['grow', 'basis-0', 'basis-auto', 'basis-1/2', 'basis-12', 'flex-1', 'flex-auto', 'flex-none', 'flex-initial', 'md:basis-12']);
  assert.deepEqual(classStyle('grow'), { flexGrow: 1 });
  assert.deepEqual(classStyle('grow basis-0'), { flexGrow: 1, flexBasis: 0 });
  assert.deepEqual(classStyle('flex-1'), { flexGrow: 1, flexShrink: 1, flexBasis: '0%' });
  assert.deepEqual(classStyle('flex-auto'), { flexGrow: 1, flexShrink: 1, flexBasis: 'auto' });
  assert.deepEqual(classStyle('flex-none'), { flexGrow: 0, flexShrink: 0, flexBasis: 'auto' });
  assert.deepEqual(classStyle('flex-initial'), { flexGrow: 0, flexShrink: 1, flexBasis: 'auto' });
  assert.equal(classStyle('basis-1/2').flexBasis, '50%');
  assert.equal(classStyle('basis-1/2 md:basis-12', env('light', 900)).flexBasis, 48);
  // The class written later wins a conflict, as tailwind-merge resolves it.
  assert.equal(classStyle('flex-1 basis-auto').flexBasis, 'auto');
  assert.equal(classStyle('basis-auto flex-1').flexBasis, '0%');
  assert.equal(node('view', { className: 'basis-12', style: { flexBasis: '25%' } }).flexBasis, '25%');
});

test('percentages, fractions, viewport units and sizing keywords preserve relative layout', async () => {
  await use(['w-full', 'w-1/2', 'h-1/3', 'max-w-[72%]', 'min-h-full', 'md:w-1/2', 'gap-[10%]', 'w-screen', 'h-screen', 'w-fit', 'w-auto', 'min-w-min', 'min-h-fit', 'max-w-max', 'max-h-min']);
  const { height, ...rest } = classStyle('w-full h-1/3 max-w-[72%] min-h-full');
  assert.deepEqual(rest, { width: '100%', maxWidth: '72%', minHeight: '100%' });
  assert.ok(Math.abs(parseFloat(height) - 100 / 3) < 1e-5);
  assert.equal(classStyle('w-full md:w-1/2', env('light', 800)).width, '50%');
  assert.deepEqual(classStyle('w-screen h-screen'), { width: '100vw', height: '100vh' });
  const screen = node('view', { className: 'w-screen h-screen' }, { env: { viewport: { width: 390, height: 844 } } });
  assert.deepEqual([screen.width, screen.height], [390, 844]);
  assert.equal(node('view', { className: 'w-fit' }).widthKeyword, 'fit-content');
  const keywords = node('view', { className: 'min-w-min min-h-fit max-w-max max-h-min' });
  assert.deepEqual([keywords.minWidthKeyword, keywords.minHeightKeyword, keywords.maxWidthKeyword, keywords.maxHeightKeyword],
    ['min-content', 'fit-content', 'max-content', 'min-content']);
  assert.deepEqual(classStyle('w-auto'), { width: 'auto' });
  assert.throws(() => classStyle('gap-[10%]'), /VIEW_CLASS/);
});

test('margins, positioning, layering and line clamps are native utilities', async () => {
  await use(['m-2', 'mx-auto', '-mt-1', 'relative', 'absolute', 'inset-0', 'inset-x-4', 'top-1/2', 'z-10', 'truncate', 'line-clamp-3', 'grid', 'grid-cols-3', 'object-cover', 'object-top-left', 'object-bottom', 'object-[25%_75%]']);
  assert.deepEqual(classStyle('m-2 mx-auto -mt-1'), { marginTop: -4, marginRight: 'auto', marginBottom: 8, marginLeft: 'auto' });
  assert.deepEqual(classStyle('absolute inset-0 inset-x-4 z-10'), { position: 'absolute', top: 0, right: 16, bottom: 0, left: 16, zIndex: 10 });
  assert.equal(classStyle('top-1/2').top, '50%');
  assert.deepEqual(classStyle('truncate'), { overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' });
  assert.equal(node('input', { className: 'truncate' }).textOverflow, 'ellipsis');
  assert.deepEqual(classStyle('line-clamp-3'), { overflow: 'hidden', lineClamp: 3 });
  assert.equal(node('text', { className: 'line-clamp-3' }).textLines, 3);
  assert.equal(node('view', { className: 'grid grid-cols-3' }).gridTemplateColumns, 'repeat(3, minmax(0, 1fr))');
  assert.equal(node('image', { src: 'a.png', className: 'object-cover' }).imageFit, 'cover');
  assert.deepEqual(node('image', { src: 'a.png', className: 'object-top-left' }).imagePosition, [0, 0]);
  assert.deepEqual(node('image', { src: 'a.png', className: 'object-bottom' }).imagePosition, [0.5, 1]);
  assert.deepEqual(node('image', { src: 'a.png', className: 'object-[25%_75%]' }).imagePosition, [0.25, 0.75]);
  assert.throws(() => describe(() => h('view', { className: 'line-clamp-3' }), {}), /VIEW_CLASS_ELEMENT: line-clamp-3 does not apply to <view>; it applies to <text>/);
});

test('space and divide utilities target non-last children', async () => {
  await use(['space-y-2', 'space-x-3', 'divide-y', 'divide-line', 'gap-x-2', 'gap-y-4']);
  assert.deepEqual(points(resolveClasses('space-y-2').children), { marginTop: 0, marginBottom: 8 });
  assert.deepEqual(points(resolveClasses('space-x-3').children), { marginInlineStart: 0, marginInlineEnd: 12 });
  const list = rendered(() => h('view', { className: 'space-y-2 divide-y divide-line' }, h('text', {}, 'a'), h('text', {}, 'b')));
  assert.deepEqual(list.children.map(child => [child.props.marginBottom, child.props.borderBottomWidth]), [[8, 1], [undefined, undefined]]);
  assert.equal(list.children[0].props.borderColor, 'line');
  assert.deepEqual(classStyle('gap-x-2 gap-y-4'), { columnGap: 8, rowGap: 16 });
});

test('state variants lower to state styles and disabled replaces the cascade', async () => {
  await use(['bg-surface', 'active:bg-surface-sunken', 'hover:bg-surface-sunken', 'disabled:opacity-50', 'focus:bg-danger', 'focus-visible:ring-2']);
  const states = resolveClasses('bg-surface active:bg-surface-sunken hover:bg-surface-sunken disabled:opacity-50', { pointer: 'fine' });
  assert.deepEqual(Object.keys(states.active), ['backgroundColor']);
  assert.deepEqual(Object.keys(states.hover), ['backgroundColor']);
  assert.equal(states.disabled.opacity, 0.5);
  assert.ok(resolveClasses('hover:bg-surface-sunken', { pointer: 'coarse' }).hover, 'a coarse device can still hover with a mouse');
  const button = rendered(() => h('button', { className: 'bg-surface active:bg-surface-sunken disabled:opacity-50', disabled: true }, 'Save')).props;
  assert.deepEqual([button.opacity, button.stateStyles?.pressed, button.enabled], [0.5, undefined, 0]);
  assert.ok(rendered(() => h('input', { className: 'focus:bg-danger' })).props.stateStyles.focus.background);
  assert.deepEqual(resolveClasses('focus-visible:ring-2').focusVisible.ring, { outer: { width: 2, offset: 0, color: 'currentColor' } });
  assert.ok(rendered(() => h('button', { className: 'focus-visible:ring-2' }, 'Save')).props.stateStyles.focusVisible);
});

test('read-only: replaces the cascade while read-only, and disabled: also matches aria-disabled', async () => {
  await use(['opacity-100', 'read-only:opacity-70', 'disabled:opacity-50', 'active:bg-surface-sunken', 'track:bg-line', 'read-only:track:bg-line-strong',
    'checked:track:bg-success', 'read-only:p-2']);
  const toggle = props => rendered(() => h('switch', { 'aria-label': 'Wi-Fi', value: true, className: 'opacity-100 read-only:opacity-70 disabled:opacity-50 track:bg-line read-only:track:bg-line-strong checked:track:bg-success', ...props })).props;
  const pairs = flat => Object.values(Object.fromEntries(flat.reduce((out, v, i, all) => (i % 2 ? out : [...out, [v, all[i + 1]]]), [])));
  assert.equal(toggle({ onChange() {} }).opacity, 1);
  const locked = toggle({ readOnly: true });
  assert.equal(locked.opacity, 0.7);
  assert.ok(pairs(locked.trackStyle).includes('line-strong'), 'a part takes read-only: whole');
  const plain = rendered(() => h('switch', { 'aria-label': 'Wi-Fi', value: true, readOnly: true, className: 'read-only:opacity-70 track:bg-line checked:track:bg-success' })).props;
  assert.ok(pairs(plain.stateStyles.checked.trackStyle).includes('success'), 'checked: still lays over the read-only look');
  assert.equal(toggle({ readOnly: true, disabled: true }).opacity, 0.5, 'disabled wins');
  assert.equal(rendered(() => h('input', { 'aria-label': 'Name', value: 'Ada', readOnly: true, className: 'read-only:p-2' })).props.paddingTop, 8, 'read-only: may change layout, as disabled: does');
  const button = rendered(() => h('button', { 'aria-disabled': true, className: 'opacity-100 disabled:opacity-50 active:bg-surface-sunken' }, 'Save')).props;
  assert.deepEqual([button.opacity, button.stateStyles?.pressed], [0.5, undefined]);
});

test('starting and exit variants lower to presence states', async () => {
  await use(['opacity-100', 'starting:opacity-0', 'exit:opacity-0', 'exit:translate-y-2', 'starting:p-2']);
  const states = resolveClasses('opacity-100 starting:opacity-0 exit:opacity-0 exit:translate-y-2');
  assert.equal(states.starting.opacity, 0);
  assert.equal(states.exit.opacity, 0);
  const panel = rendered(() => h('view', { className: 'opacity-100 starting:opacity-0 exit:opacity-0' })).props;
  assert.deepEqual([panel.stateStyles.starting, panel.stateStyles.exit], [{ opacity: 0 }, { opacity: 0 }], 'opacity 0, wire-encoded');
  assert.throws(() => rendered(() => h('view', { className: 'starting:p-2' })), /starting: supports paint properties only, not paddingTop/);
});

test('touch-target-none keeps a control to its own box on the wire', async () => {
  await use(['touch-target-none', 'touch-target-auto']);
  assert.equal(classStyle('touch-target-none').touchTarget, 'none');
  assert.equal(classStyle('touch-target-none touch-target-auto').touchTarget, 'auto');
  assert.equal(node('button', { className: 'touch-target-none', onClick() {} }).touchTarget, 'none');
});

test('transition-layout adds layout motion to whatever transition-* sets', async () => {
  await use(['transition-layout', 'transition-opacity', 'duration-300', 'transition-none']);
  assert.deepEqual(classStyle('transition-layout').transition.properties, ['layout']);
  const both = classStyle('transition-opacity transition-layout duration-300').transition;
  assert.deepEqual([both.properties, both.durationMs], [['opacity', 'layout'], 300]);
  assert.equal(classStyle('transition-none').transition, 'none');
});

test('transition-size and a transition of width or height animate the box size beside the rest', async () => {
  await use(['transition-size', 'transition-layout', 'transition-opacity', 'transition-[height]', 'transition-[width,opacity]', 'duration-300']);
  assert.deepEqual(classStyle('transition-size').transition.properties, ['size']);
  assert.deepEqual(classStyle('transition-[height]').transition.properties, ['size']);
  assert.deepEqual(classStyle('transition-[width,opacity]').transition.properties, ['size', 'opacity']);
  const all = classStyle('transition-opacity transition-layout transition-size duration-300').transition;
  assert.deepEqual([all.properties, all.durationMs], [['opacity', 'layout', 'size'], 300]);
  assert.deepEqual(classStyle('transition-[height] transition-size').transition.properties, ['size']);
});

test('bg-clip-text paints a text background through its glyphs, on <text> only', async () => {
  await use(['bg-clip-text', 'bg-clip-border', 'text-transparent', 'bg-linear-to-r', 'from-accent', 'to-danger']);
  assert.deepEqual(classStyle('bg-clip-text'), { backgroundClip: 'text' });
  const text = rendered(() => h('text', { className: 'bg-clip-text text-transparent bg-linear-to-r from-accent to-danger' }, 'Thinking')).props;
  assert.equal(text.backgroundClip, 'text');
  assert.ok(text.backgroundGradient);
  assert.throws(() => describe(() => h('view', { className: 'bg-clip-text' }), {}), /VIEW_CLASS_ELEMENT: bg-clip-text does not apply to <view>; it applies to <text>/);
});

test('mask edge fades and linear mask-image lower to intersected alpha fades', async () => {
  await use(['mask-t-from-80%', 'mask-b-to-4', 'mask-[linear-gradient(to_bottom,transparent_0,#000_1rem)]', 'mask-none', 'mask-radial-from-50%', 'mask-[radial-gradient(#000,transparent)]']);
  assert.deepEqual(classStyle('mask-t-from-80% mask-b-to-4').maskImage, [
    { to: 'top', stops: [{ alpha: 1, offset: 0.8 }, { alpha: 0, offset: 1 }] },
    { to: 'bottom', stops: [{ alpha: 1, offset: 0 }, { alpha: 0, px: 16 }] },
  ]);
  assert.deepEqual(classStyle('mask-[linear-gradient(to_bottom,transparent_0,#000_1rem)]').maskImage, [{ to: 'bottom', stops: [{ alpha: 0, px: 0 }, { alpha: 1, px: 16 }] }]);
  assert.equal(classStyle('mask-t-from-80% mask-none').maskImage, 'none');
  const wire = rendered(() => h('view', { className: 'mask-b-to-4' })).props.maskImage;
  assert.deepEqual(wire, [{ to: 'bottom', stops: [{ offset: 0, alpha: 1 }, { px: 16, alpha: 0 }] }]);
  assert.throws(() => classStyle('mask-radial-from-50%'), /radial and conic masks/);
  assert.throws(() => classStyle('mask-[radial-gradient(#000,transparent)]'), /only linear-gradient fades/);
});

test('blur utilities and filter: blur() lower to a subtree blur; other filters are refused', async () => {
  await use(['blur-md', 'blur-[10px]', 'blur-none', '[filter:blur(4px)]', 'brightness-50', '[filter:grayscale(1)]', 'blur-[100px]']);
  assert.deepEqual(classStyle('blur-md'), { filter: 'blur(12px)' });
  assert.equal(rendered(() => h('view', { className: 'blur-[10px]' })).props.filterBlur, 10);
  assert.equal(rendered(() => h('view', { className: 'blur-none' })).props.filterBlur, 0);
  assert.equal(rendered(() => h('view', { className: '[filter:blur(4px)]' })).props.filterBlur, 4);
  assert.throws(() => classStyle('brightness-50'), /sets nothing/);
  assert.throws(() => classStyle('[filter:grayscale(1)]'), /only blur/);
  assert.throws(() => describe(() => h('view', { className: 'blur-[100px]' }), {}), /VIEW_STYLE_VALUE: filter/);
});

test('an underline takes a dotted or dashed style and its own color; wavy and thickness fail by name', async () => {
  await use(['underline', 'decoration-dotted', 'decoration-dashed', 'decoration-solid', 'decoration-accent/50', 'decoration-danger', 'decoration-current']);
  assert.deepEqual(classStyle('decoration-dotted'), { textDecorationStyle: 'dotted' });
  assert.deepEqual(classStyle('decoration-dashed'), { textDecorationStyle: 'dashed' });
  assert.deepEqual(classStyle('decoration-solid'), { textDecorationStyle: 'solid' });
  assert.deepEqual(classStyle('decoration-accent/50'), { textDecorationColor: 'accent/50' });
  assert.deepEqual(classStyle('decoration-current'), { textDecorationColor: 'currentColor' });
  const props = node('text', { className: 'underline decoration-dotted decoration-accent/50' });
  assert.deepEqual([props.textDecorationLine, props.textDecorationStyle, props.textDecorationColor], ['underline', 'dotted', 'accent/50']);
  const run = rendered(() => h('text', {}, 'Read the ', h('link', { onClick() {}, className: 'decoration-dashed decoration-danger' }, 'terms')));
  const link = run.children.find(child => child.props.textDecorationStyle !== undefined);
  assert.deepEqual([link.props.textDecorationStyle, link.props.textDecorationColor], ['dashed', 'danger'], 'a link styles its own underline');
  const errors = Object.fromEntries((await compileUtilities(new Set(['decoration-wavy', 'decoration-2', 'underline-offset-2']))).map(rule => [rule.name, rule.error?.message]));
  assert.deepEqual(errors, { 'decoration-wavy': 'text-decoration-style: wavy', 'decoration-2': 'text-decoration-thickness: 2px', 'underline-offset-2': 'text-underline-offset: 2px' });
});

test('text utilities: transform, decoration, nowrap, alignment and families', async () => {
  const aligns = ['left', 'center', 'right', 'start', 'end', 'justify'];
  await use(['uppercase', 'capitalize', 'underline', 'line-through', 'no-underline', 'whitespace-nowrap', 'font-mono', 'font-sans', 'font-serif',
    '[font-family:monospace]', '[font-family:Custom,sans-serif]', 'italic', 'not-italic', ...aligns.map(value => `text-${value}`)]);
  for (const value of aligns) assert.deepEqual(classStyle(`text-${value}`), { textAlign: value });
  assert.deepEqual(classStyle('uppercase'), { textTransform: 'uppercase' });
  assert.deepEqual(classStyle('underline'), { textDecorationLine: 'underline' });
  assert.deepEqual(classStyle('no-underline'), { textDecorationLine: 'none' });
  assert.deepEqual(classStyle('line-through'), { textDecorationLine: 'line-through' });
  assert.deepEqual(classStyle('whitespace-nowrap'), { whiteSpace: 'nowrap' });
  assert.deepEqual(classStyle('font-mono'), { fontFamily: 'monospace' });
  assert.deepEqual(classStyle('font-sans'), { fontFamily: 'sans-serif' });
  assert.deepEqual(classStyle('[font-family:monospace]'), { fontFamily: 'monospace' });
  assert.equal(node('text', { className: 'font-mono' }).fontFamily, 'mono');
  assert.deepEqual([classStyle('italic'), classStyle('not-italic')], [{ fontStyle: 'italic' }, { fontStyle: 'normal' }]);
  assert.deepEqual(classStyle('font-serif'), { fontFamily: 'serif' });
  assert.throws(() => classStyle('[font-family:Custom,sans-serif]'), /Custom is not declared with @font-face/);
});

test('outer shadows preserve layers, color overrides, variants and CSS order', async () => {
  const names = ['shadow-sm', 'shadow-lg', 'shadow-none', 'shadow-danger/40', 'md:shadow-none'];
  const rules = await compileUtilities(new Set(names));
  assert.deepEqual(rules.filter(rule => rule.error), []);
  configureClasses(rules);
  assert.deepEqual(classStyle('shadow-lg').boxShadow, [
    { offsetX: 0, offsetY: 10, blur: 15, spread: -3, color: 'shadow/10' },
    { offsetX: 0, offsetY: 4, blur: 6, spread: -4, color: 'shadow/10' },
  ]);
  const classes = 'shadow-sm shadow-danger/40 md:shadow-none';
  const style = classStyle(classes, env());
  assert.deepEqual(style, classStyle(classes.split(' ').reverse().join(' '), env()));
  assert.equal(style.boxShadow.length, 2);
  assert.equal(style.boxShadow[0].color, 'danger/40');
  assert.equal(style.boxShadow[0].color, style.boxShadow[1].color);
  assert.equal(classStyle(classes, env('light', 800)).boxShadow[0].color, '#00000000');
  assert.deepEqual(classStyle('shadow-danger/40'), {});
  const [palette, dark] = await compileUtilities(new Set(['shadow-red-500', 'dark:shadow-accent']));
  assert.deepEqual([palette.error, dark.error.message], [undefined, 'roles follow appearance; drop dark:'], 'a palette color is a color; dark: is refused only on a role');
  assert.equal(node('view', { className: classes, style: { boxShadow: 'none' } }, { env: env() }).boxShadow, 'none');
});

test('arbitrary outer shadows retain currentColor and reject unsupported or excessive geometry', async () => {
  await use(['shadow-[0_2px_4px]', 'shadow-[2px_4px_0_3px_#ff0000]', 'shadow-[0_0_257px_black]', 'inset-shadow-sm', '[box-shadow:var(--tw-shadow)]', '[box-shadow:1_2_red]']);
  assert.deepEqual(classStyle('shadow-[0_2px_4px]').boxShadow, [{ offsetX: 0, offsetY: 2, blur: 4, spread: 0, color: 'currentColor' }]);
  assert.deepEqual(classStyle('shadow-[2px_4px_0_3px_#ff0000]').boxShadow, [{ offsetX: 2, offsetY: 4, blur: 0, spread: 3, color: '#ff0000' }]);
  for (const name of ['shadow-[0_0_257px_black]', 'inset-shadow-sm', '[box-shadow:var(--tw-shadow)]', '[box-shadow:1_2_red]'])
    assert.throws(() => classStyle(name), /VIEW_CLASS/);
});

test('shadow tokens and arbitrary variables expand to every layer they hold in each appearance', async () => {
  const theme = `@theme inline { --shadow-card: var(--card-shadow); }
    :root { --card-shadow: 0 1px 2px #0000001a, 0 4px 8px hsl(220 13% 20% / .1); --elev: 0 1px 2px #0002, 0 4px 8px #0003; --nine: ${Array(9).fill('0 1px 2px #000').join(', ')}; }
    [data-theme='dark'] { --card-shadow: 0 0 0 1px #ffffff1a; }`;
  await use(['shadow-card', 'shadow-[var(--elev)]', '[box-shadow:var(--elev)]', 'shadow-[var(--nine)]', 'shadow-danger'], theme);
  assert.deepEqual(classStyle('shadow-card', env()).boxShadow.map(layer => layer.offsetY), [1, 4]);
  assert.deepEqual(classStyle('shadow-card', env('dark')).boxShadow, [{ offsetX: 0, offsetY: 0, blur: 0, spread: 1, color: '#ffffff1a' }]);
  // Black layers take the theme's shadow ink at their own alpha.
  assert.deepEqual(classStyle('shadow-[var(--elev)]').boxShadow.map(layer => layer.color), ['shadow/13', 'shadow/20']);
  assert.deepEqual(classStyle('[box-shadow:var(--elev)]').boxShadow.length, 2);
  // A layer Tailwind did not wrap in --tw-shadow-color keeps its own color, as in CSS.
  assert.equal(classStyle('shadow-[var(--elev)] shadow-danger').boxShadow[0].color, 'shadow/13');
  assert.equal(classStyle('shadow-card', env()).boxShadow[1].color.startsWith('#'), true, 'a tinted layer keeps its color');
  assert.throws(() => classStyle('shadow-[var(--nine)]'), /too many box shadows/);
});

test('rings are strokes beside the shadows: an offset is a gap a role may fill, an inset ring sits inside', async () => {
  await use(['ring-2', 'ring-0', 'ring-accent/30', 'shadow-lg', 'shadow-none', 'focus:ring-2', 'focus:ring-accent/30', 'ring-offset-2', 'ring-offset-surface',
    'inset-ring-2', 'inset-ring-line', 'ring-inset', '[box-shadow:none]', 'focus-visible:ring-offset-2']);
  const style = classStyle('ring-2 ring-accent/30 shadow-lg');
  assert.equal(style.boxShadow.length, 2, 'the shadow keeps its own layers');
  assert.deepEqual(style.ring, { outer: { width: 2, offset: 0, color: 'accent/30' } });
  assert.deepEqual(classStyle('ring-2 shadow-none').ring.outer.width, 2);
  assert.deepEqual(classStyle('ring-2 ring-offset-2').ring, { outer: { width: 2, offset: 2, color: 'currentColor' } });
  assert.deepEqual(classStyle('ring-2 ring-offset-2 ring-offset-surface').ring.outer.offsetColor, 'surface');
  assert.deepEqual(classStyle('inset-ring-2 inset-ring-line').ring, { inner: { width: 2, color: 'line' } });
  assert.deepEqual(classStyle('ring-2 inset-ring-2').ring, { outer: { width: 2, offset: 0, color: 'currentColor' }, inner: { width: 2, color: 'currentColor' } });
  assert.equal(classStyle('ring-0').ring, 'none');
  assert.equal(classStyle('ring-2 [box-shadow:none]').ring, 'none');
  assert.deepEqual(classStyle('focus:ring-2 focus:ring-accent/30'), {});
  assert.equal(resolveClasses('focus:ring-2 focus:ring-accent/30').focus.ring.outer.width, 2);
  assert.equal(resolveClasses('ring-2 focus-visible:ring-offset-2').focusVisible.ring.outer.offset, 2);
  assert.throws(() => classStyle('ring-inset'), /use inset-ring/);
  assert.deepEqual(node('view', { className: 'ring-2 ring-offset-2' }).ring, { outer: { width: 2, offset: 2, color: 'currentColor' } });
});

test('gradient utilities compose across classes using Tailwind cascade and theme', async () => {
  const names = ['bg-linear-to-br', 'bg-linear-to-r/srgb', 'from-danger', 'via-success', 'to-accent', 'from-80%', 'via-10%', 'to-20%', 'md:bg-none', 'bg-surface'];
  const rules = await compileUtilities(new Set(names));
  assert.deepEqual(rules.filter(rule => rule.error), []);
  configureClasses(rules);
  const classes = 'bg-surface bg-linear-to-br from-danger via-success to-accent from-80% via-10% to-20% md:bg-none';
  const style = classStyle(classes, env());
  assert.deepEqual(style, classStyle(classes.split(' ').reverse().join(' '), env()));
  assert.equal(style.backgroundColor, 'surface');
  assert.equal(style.backgroundImage.direction, 'bottom-right');
  assert.equal(style.backgroundImage.colorSpace, 'oklab');
  assert.deepEqual(style.backgroundImage.stops.map(stop => stop.offset), [.8, .8, .8]);
  assert.equal(classStyle(classes, env('dark')).backgroundImage.stops[0].color, 'danger');
  assert.equal(classStyle(classes, env('light', 800)).backgroundImage, 'none');
  assert.equal(classStyle('bg-linear-to-r/srgb from-danger to-accent').backgroundImage.colorSpace, 'srgb');
  assert.deepEqual(classStyle('from-danger'), {});
});

test('gradient defaults, transparency, negative stops and unsupported spaces are explicit', async () => {
  await use(['bg-linear-45', 'from-danger/50', 'to-accent', 'from-[-10%]', 'to-[120%]', 'bg-linear-to-r/hsl', 'via-[12px]']);
  const gradient = classStyle('bg-linear-45 from-danger/50 from-[-10%] to-accent to-[120%]').backgroundImage;
  assert.equal(gradient.angle, 45);
  assert.equal(gradient.stops[0].offset, -.1);
  assert.equal(gradient.stops[1].offset, 1.2);
  assert.equal(gradient.stops[0].color, 'danger/50');
  assert.equal(classStyle('bg-linear-45 from-danger/50').backgroundImage.stops[1].color, '#00000000');
  assert.equal(classStyle('bg-linear-45').backgroundImage, 'none');
  for (const name of ['bg-linear-to-r/hsl', 'via-[12px]']) assert.throws(() => classStyle(name), /VIEW_CLASS/);
});

test('radial, conic and complete CSS gradients lower from utilities, arbitrary values and theme tokens', async () => {
  const theme = `@theme { --gradient-hero: linear-gradient(135deg, #ffffff, #000000 80%); }
    :root { --glow: radial-gradient(circle at top, #ff000080, transparent 70%); }`;
  await use(['bg-radial', 'bg-radial-[at_25%_75%]', 'bg-conic-180', 'bg-conic', 'from-danger', 'to-accent',
    'bg-[radial-gradient(circle_closest-side_at_left_top,#fff,#000_50%,#f00)]', 'bg-[image:var(--glow)]', 'bg-(image:--gradient-hero)',
    'bg-[conic-gradient(from_90deg,#fff_0deg,#000_0.5turn)]', 'bg-[repeating-linear-gradient(#fff,#000)]', 'bg-[radial-gradient(#fff_10px,#000)]',
    'bg-[linear-gradient(at_top,#fff,#000)]', 'bg-linear-45'], theme);
  const radial = classStyle('bg-radial-[at_25%_75%] from-danger to-accent').backgroundImage;
  assert.deepEqual([radial.kind, radial.at, radial.stops.length], ['radial', [.25, .75], 2]);
  assert.equal(classStyle('bg-radial from-danger to-accent').backgroundImage.colorSpace, 'oklab');
  assert.deepEqual(classStyle('bg-conic-180 from-danger to-accent').backgroundImage.from, 180);
  assert.deepEqual(classStyle('bg-[radial-gradient(circle_closest-side_at_left_top,#fff,#000_50%,#f00)]').backgroundImage, {
    kind: 'radial', shape: 'circle', size: 'closest-side', at: [0, 0], colorSpace: 'srgb',
    stops: [{ offset: 0, color: '#ffffff' }, { offset: .5, color: '#000000' }, { offset: 1, color: '#ff0000' }],
  });
  const glow = classStyle('bg-[image:var(--glow)]').backgroundImage;
  assert.deepEqual([glow.shape, glow.at, glow.stops.map(stop => stop.offset)], ['circle', [.5, 0], [0, .7]]);
  const hero = classStyle('bg-(image:--gradient-hero)').backgroundImage;
  assert.deepEqual([hero.kind, hero.angle, hero.stops[1].offset], [undefined, 135, .8]);
  assert.deepEqual(classStyle('bg-[conic-gradient(from_90deg,#fff_0deg,#000_0.5turn)]').backgroundImage.stops.map(stop => stop.offset), [0, .5]);
  // Both set one background-image: the class written later wins.
  const mixed = 'bg-(image:--gradient-hero) bg-linear-45 from-danger to-accent';
  assert.equal(classStyle(mixed).backgroundImage.angle, 45);
  assert.equal(classStyle('bg-linear-45 bg-(image:--gradient-hero) from-danger to-accent').backgroundImage.angle, 135);
  for (const [name, message] of [['bg-[repeating-linear-gradient(#fff,#000)]', /background-image/], ['bg-[radial-gradient(#fff_10px,#000)]', /percentages/],
    ['bg-[linear-gradient(at_top,#fff,#000)]', /linear gradients do not take at/]])
    assert.throws(() => classStyle(name), message);
});

test('dashed and dotted borders follow the border-style variable whatever the class order', async () => {
  await use(['border', 'border-2', 'border-t-4', 'border-dashed', 'border-dotted', 'border-solid', '[border-top-style:dashed]', 'md:border-dotted']);
  for (const classes of ['border border-dashed', 'border-dashed border', 'border-t-4 border-dashed'])
    assert.equal(classStyle(classes).borderStyle, 'dashed', classes);
  assert.equal(classStyle('border').borderStyle, undefined);
  assert.equal(classStyle('border-2 border-dashed md:border-dotted', env('light', 900)).borderStyle, 'dotted');
  assert.equal(node('view', { className: 'border border-dotted' }).borderStyle, 'dotted');
  assert.throws(() => classStyle('[border-top-style:dashed]'), /per-edge border styles/);
});

test('radii: infinite radius clamps and corners cascade under shorthands', async () => {
  await use(['rounded-full', 'rounded-none', 'rounded-3xl', 'rounded-br-md', 'rounded-t-none', 'rounded-br-full', '[width:calc(infinity*1px)]']);
  assert.deepEqual(classStyle('rounded-full'), { borderRadius: 16384 });
  assert.deepEqual(classStyle('rounded-none'), { borderRadius: 0 });
  assert.deepEqual(classStyle('rounded-3xl rounded-br-md'), { borderRadius: 28, borderBottomRightRadius: 8 });
  assert.deepEqual(classStyle('rounded-br-md rounded-3xl'), { borderRadius: 28 }, 'a later shorthand clears the corner');
  assert.deepEqual(classStyle('rounded-3xl rounded-t-none'), { borderRadius: 28, borderTopLeftRadius: 0, borderTopRightRadius: 0 });
  assert.equal(classStyle('rounded-br-full').borderBottomRightRadius, 16384);
  const inline = node('view', { className: 'rounded-3xl rounded-br-md', style: { borderRadius: 8 } });
  assert.deepEqual([inline.radius, inline.radiusBottomRight], [8, 8], 'an inline shorthand resets class longhands');
  assert.throws(() => classStyle('[width:calc(infinity*1px)]'), /VIEW_CLASS/);
});

test('real Tailwind utilities lower to native dimensions, typography and colors', async () => {
  await use(['p-6', 'gap-2', 'text-sm', 'font-semibold', 'rounded-xl', 'bg-accent/80', 'opacity-50']);
  assert.deepEqual(classStyle('p-6 gap-2 text-sm font-semibold rounded-xl opacity-50'), {
    paddingTop: 24, paddingRight: 24, paddingBottom: 24, paddingLeft: 24, gap: 8, fontSize: 13, lineHeight: 18,
    fontWeight: 600, borderRadius: 14, opacity: .5,
  });
  assert.equal(node('text', { className: 'text-sm' }).lineHeight, 18);
  assert.equal(classStyle('bg-accent/80').backgroundColor, 'accent/80');
});

test('conflicts go to the class written later; variants keep Tailwind order and respond to viewport and appearance', async () => {
  await use(['gap-2', 'md:gap-4', 'bg-surface', 'dark:p-1', 'p-4', 'p-2', 'pl-1', 'md:p-8']);
  assert.equal(classStyle('p-4 p-2').paddingLeft, 8);
  assert.equal(classStyle('md:gap-4 gap-2', env('light', 900)).gap, 16, 'a later base class does not beat a breakpoint');
  assert.equal(classStyle('p-2 p-4').paddingLeft, 16);
  assert.deepEqual(classStyle('gap-2 md:gap-4 bg-surface', env('light', 767)), { gap: 8, backgroundColor: 'surface' });
  assert.deepEqual(classStyle('gap-2 md:gap-4 bg-surface dark:p-1', env('dark', 768)), { gap: 16, backgroundColor: 'surface', paddingTop: 4, paddingRight: 4, paddingBottom: 4, paddingLeft: 4 });
  assert.equal(classStyle('pl-1 md:p-8', env('light', 900)).paddingLeft, 32);
});

test('custom theme tokens and arbitrary values retain Tailwind semantics', async () => {
  await use(['bg-accent', 'rounded-pill', 'rounded-xl', 'h-[50px]', 'text-[17px]'], '@theme { --color-accent: #007aff; --radius-pill: 16px; --radius-xl: 40px; }');
  // A project theme cannot redefine a role or a scale slot: the pack decides those; its own tokens stay its own.
  assert.deepEqual(classStyle('bg-accent rounded-pill h-[50px] text-[17px]'), { backgroundColor: 'accent', borderRadius: 16, height: 50, fontSize: 17 });
  assert.deepEqual(classStyle('rounded-xl'), { borderRadius: 14 });
});

test('unsupported rendering and missing dynamic candidates fail visibly', async () => {
  const rules = await compileUtilities(new Set(['backdrop-invert', 'transition-[padding]', 'skew-y-3', 'group-hover:underline', '@container', 'container', 'p-4']));
  const errors = Object.fromEntries(rules.filter(rule => rule.error).map(rule => [rule.name, rule.error]));
  assert.deepEqual(Object.keys(errors).sort(), ['@container', 'backdrop-invert', 'container', 'group-hover:underline', 'skew-y-3', 'transition-[padding]']);
  assert.ok(Object.values(errors).every(error => error.category === 'unsupported'));
  assert.match(errors['transition-[padding]'].message, /animates layout/);
  configureClasses(rules);
  for (const name of ['backdrop-invert', 'transition-[padding]', '@container', 'container', 'p-8']) assert.throws(() => classStyle(name), /VIEW_CLASS/);
  assert.throws(() => classStyle(false), /className must be a string/);
  assert.deepEqual(classStyle(undefined), {});
  assert.deepEqual(classStyle('p-4'), { paddingTop: 16, paddingRight: 16, paddingBottom: 16, paddingLeft: 16 });
});

test('stylesheets cannot silently discard browser selectors or imports', async () => {
  for (const css of [':root { color: red; }', '@import "tailwindcss";', '.card .title { padding: 12px; }'])
    await assert.rejects(compileUtilities(new Set(['p-4']), css), /VIEW_CSS/);
});

test('role classes keep their role in every appearance and refuse dark:; fixed colors lower to hex', async () => {
  await use(['bg-surface/80', 'text-muted', 'text-accent', 'dark:text-on-accent', 'text-white', 'bg-[#123456]'], '@theme inline { --color-surface: #ffffff; }');
  for (const theme of ['light', 'dark']) assert.deepEqual(classStyle('bg-surface/80 text-muted', { theme }), { backgroundColor: 'surface/80', color: 'text-muted' });
  assert.equal(classStyle('text-accent', { appearance: 'dark' }).color, 'accent');
  assert.throws(() => classStyle('dark:text-on-accent'), /VIEW_CLASS: dark:text-on-accent: roles follow appearance; drop dark:/);
  assert.deepEqual([classStyle('text-white'), classStyle('bg-[#123456]')], [{ color: '#ffffff' }, { backgroundColor: '#123456' }]);
});

test('a class whose colors differ by appearance lowers once, painted by look; other differences stay twins', async () => {
  const css = `@theme inline { --shadow-sm: 0 1px 2px 0 var(--tint); --radius-card: var(--round); }
    :root { --tint: rgb(0 0 0 / 0.05); --round: 4px; } [data-theme='dark'] { --tint: rgb(0 0 0 / 0.35); --round: 2px; }`;
  const rules = await compileUtilities(new Set(['shadow-sm', 'rounded-card']), css);
  const shadow = rules.filter(rule => rule.name === 'shadow-sm');
  assert.equal(shadow.length, 1);
  assert.equal(shadow[0].when.appearance, undefined);
  assert.equal(shadow[0].shadow.layers[0].color, 'light-dark(shadow/5,shadow/35)');
  assert.deepEqual(rules.filter(rule => rule.name === 'rounded-card').map(rule => rule.when.appearance), ['light', 'dark']);
  configureClasses(rules.filter(rule => rule.name === 'shadow-sm'));
  assert.equal(classesReadTheme(), false);
  assert.equal(node('view', { className: 'shadow-sm' }).boxShadow[0].color, 'light-dark(shadow/5,shadow/35)');
});

test('palette rules obey source order and diagnose invalid variables in either appearance', async () => {
  await use(['rounded-card'], `
    @theme inline { --radius-card: var(--round); }
    [data-theme="dark"] { --round: 2px; }
    :root { --round: 4px; }
    [data-theme="light"] { --round: 6px; }
  `);
  assert.equal(classStyle('rounded-card', { appearance: 'dark' }).borderRadius, 4);
  assert.equal(classStyle('rounded-card', { appearance: 'light' }).borderRadius, 6);
  for (const value of ['var(--missing)', 'var(--round)']) {
    await use(['rounded-card'], `@theme inline { --radius-card: var(--round); } :root { --round: 4px; } [data-theme="dark"] { --round: ${value}; }`);
    assert.throws(() => classStyle('rounded-card', { appearance: 'light' }), /VIEW_CLASS.*(?:unresolved|cyclic)/);
  }
  for (const css of ['[data-theme="dark"] { color-scheme: light; }', '[data-theme="dark"] { --fill: black !important; }'])
    await assert.rejects(compileUtilities(new Set(['p-4']), css), /VIEW_CSS/);
  await assert.rejects(compileUtilities(new Set(['p-4']), '@theme { @keyframes 1spin { to { opacity: 0 } } }'), /VIEW_ANIMATION/);
});

test('relative line height and tracking follow font size across components and lists', async () => {
  await use(['text-sm', 'leading-normal', 'leading-5', 'text-[20px]', 'text-[21px]', 'text-[10px]', 'tracking-widest', 'tracking-tight', 'tracking-normal', 'tracking-[-1px]']);
  // A pack's leading is a fixed height: a larger inline size keeps it.
  assert.equal(node('text', { className: 'text-sm', style: { fontSize: 21 } }).lineHeight, 18);
  const nested = rendered(() => h('view', { className: 'leading-normal' }, h('text', { className: 'text-[20px]' }, 'child')));
  assert.equal(nested.children[0].props.lineHeight, 30, 'a multiplier follows the child\'s size');
  assert.equal(node('text', { className: 'leading-5', style: { fontSize: 21 } }).lineHeight, 20);
  assert.equal(node('text', { className: 'leading-normal', style: { fontSize: 20 } }).lineHeight, 30);
  assert.equal(node('text', { className: 'text-sm', style: { lineHeight: '40px' } }).lineHeight, 40);
  const Label = ({ children }) => h('text', { className: 'text-[21px]' }, children);
  const texts = decode(describe(() => h('view', { className: 'leading-normal' }, h(Label, {}, 'child'), h(listTag, { count: 1, row: () => h(Label, {}, 'row') })), {}))
    .filter(record => record.tag === 'text');
  assert.deepEqual(texts.map(text => text.props.lineHeight), [31.5, 31.5]);
  assert.equal(node('text', { className: 'text-[10px] tracking-widest' }).letterSpacing, 1);
  assert.equal(node('text', { className: 'text-[10px] tracking-tight' }).letterSpacing, -0.25);
  assert.deepEqual([classStyle('tracking-normal').letterSpacing, classStyle('tracking-[-1px]').letterSpacing], ['0em', -1]);
});

test('padding, borders and word breaking keep shorthand, axis, edge and variant semantics', async () => {
  await use(['p-2', 'px-6', 'py-3', 'pl-1', 'md:p-4', 'dark:px-3', '[padding:1px_2px_3px_4px]', 'border', 'border-4', 'border-t-2', 'border-x-8',
    'border-accent/50', 'border-current', 'border-dashed', 'border-none', 'break-all', 'break-normal', 'wrap-anywhere', 'h-auto', 'min-h-[42px]', 'max-h-[120px]']);
  const names = 'pl-1 px-6 p-2 py-3 md:p-4 dark:px-3';
  assert.deepEqual(classStyle(names, env('light', 600)), { paddingTop: 12, paddingRight: 8, paddingBottom: 12, paddingLeft: 8 });
  assert.deepEqual(classStyle(names, env('light', 800)), { paddingTop: 16, paddingRight: 16, paddingBottom: 16, paddingLeft: 16 });
  assert.deepEqual(classStyle(names, env('dark', 800)), { paddingTop: 16, paddingRight: 12, paddingBottom: 16, paddingLeft: 12 });
  assert.deepEqual(classStyle('[padding:1px_2px_3px_4px]'), { paddingTop: 1, paddingRight: 2, paddingBottom: 3, paddingLeft: 4 });
  const inline = node('view', { className: 'px-6 py-3', style: { paddingLeft: 7, padding: 5 } });
  assert.deepEqual([inline.paddingTop, inline.paddingRight, inline.paddingLeft], [5, 5, 7]);
  assert.deepEqual(classStyle('border'), { borderTopWidth: 1, borderRightWidth: 1, borderBottomWidth: 1, borderLeftWidth: 1 });
  assert.equal(classStyle('border-4 border-t-2').borderTopWidth, 2);
  assert.deepEqual(classStyle('border-x-8'), { borderLeftWidth: 8, borderRightWidth: 8 });
  assert.equal(classStyle('border-current').borderColor, 'currentColor');
  assert.equal(classStyle('border-accent/50').borderColor, 'accent/50');
  assert.throws(() => classStyle('border-none'), /VIEW_CLASS/);
  assert.deepEqual(classStyle('break-normal'), { wordBreak: 'normal', overflowWrap: 'normal' });
  assert.equal(classStyle('wrap-anywhere').overflowWrap, 'anywhere');
  const textarea = rendered(() => h('textarea', { className: 'h-auto min-h-[42px] max-h-[120px]', value: 'hello' })).props;
  assert.deepEqual([textarea.heightAuto, textarea.height, textarea.heightPercent, textarea.minHeight], [1, undefined, undefined, 42]);
});

test('backdrop variables compose through CSS order, variants and disabling', async () => {
  const names = ['backdrop-blur-xl', 'backdrop-blur-none', 'backdrop-saturate-180', 'md:backdrop-filter-none', 'dark:backdrop-blur-sm', 'backdrop-brightness-125',
    'backdrop-blur-[65px]', 'backdrop-saturate-[1700%]', '[backdrop-filter:blur(20px)_saturate(180%)]', '[backdrop-filter:saturate(180%)_blur(20px)]'];
  await use(names);
  const classes = 'backdrop-blur-xl backdrop-saturate-180 md:backdrop-filter-none dark:backdrop-blur-sm';
  assert.deepEqual(classStyle(classes, env()), { backdropFilter: 'blur(24px) saturate(1.8)' });
  assert.deepEqual(classStyle(classes.split(' ').reverse().join(' '), env()), classStyle(classes, env()));
  assert.deepEqual(classStyle(classes, env('dark')), { backdropFilter: 'blur(8px) saturate(1.8)' });
  assert.deepEqual(classStyle(classes, env('light', 900)), {});
  assert.deepEqual(classStyle('backdrop-blur-none'), {});
  const filter = node('view', { className: '[backdrop-filter:blur(20px)_saturate(180%)]' });
  assert.deepEqual([filter.backdropBlur, filter.backdropSaturation], [20, 1.8]);
  for (const name of ['backdrop-brightness-125', 'backdrop-blur-[65px]', 'backdrop-saturate-[1700%]', '[backdrop-filter:saturate(180%)_blur(20px)]'])
    assert.throws(() => classStyle(name), /VIEW_CLASS/);
});

test('placeholder color remains separate from text across theme and viewport', async () => {
  await use(['text-accent', 'placeholder:text-muted/30', 'md:placeholder:text-danger', 'placeholder:font-bold', 'placeholder:bg-danger']);
  const names = 'text-accent placeholder:text-muted/30 md:placeholder:text-danger';
  const light = classStyle(names, env()), dark = classStyle(names, env('dark'));
  assert.equal(light.placeholderColor, 'text-muted/30');
  assert.equal(dark.placeholderColor, 'text-muted/30');
  assert.equal(light.color, dark.color);
  assert.notEqual(classStyle(names, env('light', 900)).placeholderColor, light.placeholderColor);
  for (const name of ['placeholder:font-bold', 'placeholder:bg-danger']) assert.throws(() => classStyle(name), /placeholder supports only color/);
});

test('editor focus paint preserves cascade order without affecting base style', async () => {
  await use(['bg-surface', 'focus:bg-danger', 'md:focus:bg-accent', 'focus:shadow-lg', 'focus:placeholder:text-muted', 'focus:p-4']);
  const classes = 'bg-surface focus:bg-danger md:focus:bg-accent focus:shadow-lg';
  assert.deepEqual(classStyle(classes, env()), { backgroundColor: 'surface' });
  const focus = resolveClasses(classes, env()).focus;
  assert.ok(focus.boxShadow.length);
  assert.notEqual(focus.backgroundColor, resolveClasses(classes, env('light', 900)).focus.backgroundColor);
  assert.deepEqual(focus, resolveClasses(classes.split(' ').reverse().join(' '), env()).focus);
  assert.throws(() => classStyle('focus:placeholder:text-muted'), /VIEW_CLASS/);
  assert.throws(() => describe(() => h('input', { className: 'focus:p-4' }), {}), /focus: supports paint properties only/);
  assert.throws(() => describe(() => h('button', { className: 'focus:bg-danger' }, 'x'), {}), /focus: requires an editor/);
});

test('cursor-* lowers to one field, and active:cursor-* to the cursor any element shows while held', async () => {
  await use(['cursor-col-resize', 'cursor-grab', 'active:cursor-grabbing', 'hover:cursor-pointer', 'focus-within:cursor-text', 'active:bg-danger']);
  assert.deepEqual(classStyle('cursor-col-resize'), { cursor: 'col-resize' });
  const pan = node('view', { className: 'cursor-grab active:cursor-grabbing', onPointer() {} });
  assert.deepEqual([pan.cursor, pan.cursorActive, pan.stateStyles], ['grab', 'grabbing', undefined]);
  const button = node('button', { className: 'active:cursor-grabbing active:bg-danger', onClick() {} });
  assert.equal(button.cursorActive, 'grabbing');
  assert.equal(button.cursor, undefined);
  assert.equal(node('button', { className: 'active:cursor-grabbing', disabled: true, onClick() {} }).cursorActive, undefined);
  for (const name of ['hover:cursor-pointer', 'focus-within:cursor-text'])
    assert.throws(() => describe(() => h('view', { className: name }), {}), /supports paint properties only, not cursor/);
  assert.throws(() => describe(() => h('view', { className: 'active:bg-danger' }), {}), /active: requires a control/);
});

test('every Tailwind breakpoint matches, including the escaped 2xl', async () => {
  await use(['sm:p-1', 'md:p-2', 'lg:p-3', 'xl:p-4', '2xl:p-5']);
  const at = width => classStyle('sm:p-1 md:p-2 lg:p-3 xl:p-4 2xl:p-5', env('light', width)).paddingTop;
  assert.deepEqual([at(700), at(800), at(1100), at(1300), at(1600)], [4, 8, 12, 16, 20]);
});

test('relative variants, undrawn properties and no-op utilities fail with what to write instead', async () => {
  const rules = new Map((await compileUtilities(new Set(['*:p-2', '**:p-2', 'in-focus:p-2', 'group-hover:p-2', 'peer-checked:p-2',
    'cursor-ew-resize', 'cursor-wait', 'outline-2', 'sepia', 'translate-z-4', 'scale-z-50', 'transform', 'transform-cpu',
    'drop-shadow-red-500', 'text-shadow-red-500', 'mask-radial-at-center', 'space-x-reverse', 'divide-y-reverse', 'select-auto'])))
    .map(rule => [rule.name, rule.error?.message]));
  const expect = {
    '*:p-2': /places grid children only .*each child/, '**:p-2': /descendant variants/, 'in-focus:p-2': /ancestor-state variants .*focus-within:/,
    'group-hover:p-2': /group-\*\/peer-\*/, 'peer-checked:p-2': /group-\*\/peer-\*/, 'cursor-ew-resize': /use cursor-col-resize/, 'cursor-wait': /cursors are cursor-auto, .*cursor-row-resize/,
    'outline-2': /ring-\*/, sepia: /sets nothing/,
    'translate-z-4': /3D transforms/, 'scale-z-50': /3D transforms/, transform: /apply without it/, 'transform-cpu': /apply without it/,
    'drop-shadow-red-500': /shadow-<color>/, 'text-shadow-red-500': /text shadows/, 'mask-radial-at-center': /radial and conic masks/,
    'space-x-reverse': /gap-\*/, 'divide-y-reverse': /gap-\*/, 'select-auto': /select-text or select-none/,
  };
  for (const [name, pattern] of Object.entries(expect)) {
    assert.match(rules.get(name) ?? '', pattern, name);
    assert.doesNotMatch(rules.get(name), /transitions/, name);
  }
});

test('justify-self-start and -end place grid items like justify-items', async () => {
  await use(['justify-self-start', 'justify-self-end', 'justify-self-center']);
  assert.deepEqual(['start', 'end', 'center'].map(edge => classStyle(`justify-self-${edge}`).justifySelf), ['start', 'end', 'center']);
});

test('elevation shadows take the theme shadow ink; literal tints and transparent layers stay', async () => {
  await use(['shadow-md', 'shadow-xs']);
  assert.deepEqual(classStyle('shadow-md').boxShadow.map(layer => layer.color), ['shadow/10', 'shadow/10']);
  assert.deepEqual(classStyle('shadow-xs').boxShadow.map(layer => layer.color), ['shadow/5']);
});

// A web app's theme layer ported to View tokens: its classes are `@utility` rules.
test('theme @utility classes lower like utilities, with background and border shorthands', async () => {
  const theme = `@theme inline { --color-card: var(--color-surface); --color-primary: var(--color-accent); }
:root { --card-shadow: 0 1px 2px rgb(0 0 0 / 6%); }
[data-theme='dark'] { --card-shadow: none; }
@utility hero { background: radial-gradient(120% 90% at 50% 0%, color-mix(in srgb, var(--color-primary) 10%, transparent) 0%, transparent 58%), var(--color-card); }
@utility brand { background-image: linear-gradient(135deg, var(--color-primary) 0%, var(--color-chart-1) 100%); }
@utility ring-soft { border: 1px solid color-mix(in srgb, var(--color-primary) 30%, transparent); }
@utility numeric { font-variant-numeric: tabular-nums; }
@utility density-compact {}`;
  const rules = await compileUtilities(new Set(['hero', 'brand', 'ring-soft', 'numeric', 'density-compact', 'group', 'shadow-[var(--card-shadow)]', 'unknown-marker']), theme);
  const rule = (name, when) => rules.find(r => r.name === name && (!when || r.when?.appearance === when));
  assert.equal(rule('hero').style.backgroundColor, 'surface');
  assert.deepEqual(rule('hero').gradient.fixed, { kind: 'radial', at: [0.5, 0], radii: [1.2, 0.9], colorSpace: 'srgb', stops: [{ offset: 0, color: 'accent/10' }, { offset: 0.58, color: '#00000000' }] });
  assert.deepEqual(rule('brand').gradient.fixed.stops.map(stop => stop.color), ['accent', 'chart-1']);
  assert.deepEqual([rule('ring-soft').style.borderTopWidth, rule('ring-soft').style.borderStyle, rule('ring-soft').style.borderColor], [1, 'solid', 'accent/30']);
  assert.equal(rule('numeric').numeric.fixed, 'tabular-nums');
  for (const marker of ['density-compact', 'group']) assert.deepEqual(rule(marker).style, {});
  assert.equal(rule('unknown-marker'), undefined);
  assert.deepEqual(rule('shadow-[var(--card-shadow)]', 'dark').shadow.layers, []);
  await assert.rejects(compileUtilities(new Set(['x']), '@utility x { &:hover { color: red; } }'), /VIEW_CSS: @utility x takes declarations only/);
});

// Tailwind themes write classes as plain rules or in `@layer components`; each is that `@utility`.
test('plain .class rules and @layer components classes are theme utilities', async () => {
  const theme = `@theme inline { --color-primary: var(--color-accent); }
.brand { background-image: linear-gradient(135deg, var(--color-primary) 0%, var(--color-chart-1) 100%); }
@layer components { .numeric { font-variant-numeric: tabular-nums; } }`;
  const rules = await compileUtilities(new Set(['brand', 'numeric']), theme);
  assert.deepEqual(rules.find(r => r.name === 'brand').gradient.fixed.stops.map(stop => stop.color), ['accent', 'chart-1']);
  assert.equal(rules.find(r => r.name === 'numeric').numeric.fixed, 'tabular-nums');
  await assert.rejects(compileUtilities(new Set(['x']), '.card > .title { color: red; }'), /VIEW_CSS: expected @theme, :root or \[data-theme\] tokens, @utility, or a plain \.class rule/);
});

test('safe-area env() is zero inside a page; max() and min() fold; a font stack ends at its first generic', async () => {
  const rules = await compileUtilities(new Set(['pb-[max(1.5rem,env(safe-area-inset-bottom))]', 'w-[min(10px,2rem)]', 'w-[max(10px,50%)]', 'font-brand', 'font-ui', 'sr-only']),
    `@theme { --font-brand: 'Songti SC', ui-serif, serif; --font-ui: system-ui, -apple-system, 'PingFang SC', sans-serif; }`);
  const rule = name => rules.find(r => r.name === name);
  assert.equal(rule('pb-[max(1.5rem,env(safe-area-inset-bottom))]').style.paddingBottom, 24);
  assert.equal(rule('w-[min(10px,2rem)]').style.width, 10);
  assert.match(rule('w-[max(10px,50%)]').error.message, /unsupported calculation/);
  // An installed face differs between platforms, so a stack names only declared faces before its generic.
  assert.match(rule('font-brand').error.message, /Songti SC is not declared with @font-face/);
  assert.equal(rule('font-ui').style.fontFamily, 'system-ui');
  // Visually hidden, still read: opacity leaves semantics.
  assert.deepEqual([rule('sr-only').style.position, rule('sr-only').style.opacity], ['absolute', 0]);
});

test('group-active: paints while the enclosing control is pressed', async () => {
  await use(['group', 'group-active:scale-95', 'group-active:opacity-50']);
  const button = rendered(() => h('button', { className: 'group', onClick() {} }, h('view', { className: 'group-active:scale-95 group-active:opacity-50' })));
  const child = button.children[0].props;
  assert.ok(child.stateStyles?.groupPressed, 'the child carries its group-pressed paint');
  assert.equal(button.props.stateStyles?.pressed, undefined);
});

test('[text-align:match-parent] and its style value reach the wire; another word is refused as written', async () => {
  await use(['[text-align:match-parent]', 'text-center']);
  const root = rendered(() => h('view', {}, h('text', { className: '[text-align:match-parent]' }, 'a'), h('text', { style: { textAlign: 'match-parent' } }, 'b'),
    h('text', { className: '[text-align:match-parent] text-center' }, 'c')));
  assert.deepEqual(root.children.map(child => child.props.textAlign), ['match-parent', 'match-parent', 'center'], 'a later class wins');
  const [rule] = await compileUtilities(new Set(['[text-align:parent]']), '');
  assert.ok(rule.error, 'a class with a wrong word fails the build');
  assert.throws(() => rendered(() => h('text', { style: { textAlign: 'parent' } }, 'x')), /VIEW_STYLE_VALUE.*textAlign/);
});

test('dir="auto" takes the direction of the content\'s first strong character', () => {
  const root = rendered(() => h('view', {}, h('text', { dir: 'auto' }, '42 שלום world'), h('text', { dir: 'auto' }, '123 hello'),
    h('view', { style: { flexDirection: 'row' }, dir: 'auto' }, h('text', {}, 'مرحبا')), h('text', { dir: 'auto' }, '123')));
  assert.deepEqual(root.children.map(child => child.props.direction), ['rtl', 'ltr', 'rtl', undefined]);
  assert.throws(() => rendered(() => h('text', { dir: 'up' }, 'x')), /VIEW_PROP: dir must be "ltr", "rtl" or "auto"/);
});

// cva components merge the caller's className after their own, as tailwind-merge does.
test('a caller class overrides a component class of the same property; variants stay separate', async () => {
  await use(['h-10', 'px-4', 'rounded-md', 'bg-accent', 'text-on-accent', 'rounded-full', 'px-2', 'bg-danger', 'active:bg-accent', 'p-2', 'p-[3px]', 'md:px-6']);
  const component = 'h-10 px-4 rounded-md bg-accent text-on-accent active:bg-accent md:px-6';
  const merged = resolveClasses(`${component} rounded-full px-2 bg-danger`, env('light', 400));
  assert.deepEqual(points([merged.base.borderRadius, merged.base.paddingLeft, merged.base.backgroundColor, merged.base.color]), [16384, 8, 'danger', 'on-accent']);
  assert.equal(merged.active.backgroundColor, 'accent', 'the pressed variant is not overridden by a base class');
  assert.equal(classStyle(`${component} px-2`, env('light', 900)).paddingLeft, 24, 'nor is a breakpoint');
  assert.equal(classStyle('p-2 p-[3px]').paddingTop, 3, 'arbitrary values take part');
  assert.equal(classStyle('p-[3px] p-2').paddingTop, 8);
});

test('a gradient sweep: a sized background layer and a background-position keyframe', async () => {
  const theme = `@theme inline { @keyframes sweep { from { background-position: 100% 0; } to { background-position: -150% 0; } } }
@utility sweep { background: linear-gradient(90deg, var(--color-muted) 40%, var(--color-text) 50%, var(--color-muted) 60%) 0 0 / 250% 100%; animation: sweep 1.8s linear infinite; }`;
  const [rule] = await compileUtilities(new Set(['sweep']), theme);
  assert.deepEqual([rule.gradient.fixed.layerSize, rule.gradient.fixed.layerPosition], [[2.5, 1], [0, 0]]);
  assert.deepEqual(rule.style.animation.backgroundPosition, { x: [{ offset: 0, value: 1 }, { offset: 1, value: -1.5 }], y: [{ offset: 0, value: 0 }, { offset: 1, value: 0 }] });
  await assert.rejects(async () => { const [bad] = await compileUtilities(new Set(['half']), `@theme inline { @keyframes half { 50% { background-position: 0 0; } } }
@utility half { animation: half 1s; }`); if (bad.error) throw Error(bad.error.message); }, /from and to/);
});

test('children under different line-height multipliers do not share a lowered style', async () => {
  await use(['font-bold']);
  const root = rendered(() => h('view', {},
    h('view', { style: { fontSize: 10, lineHeight: 1.5 } }, h('text', { className: 'font-bold' }, 'a')),
    h('view', { style: { fontSize: 10, lineHeight: 2 } }, h('text', { className: 'font-bold' }, 'b'))));
  assert.deepEqual(['a', 'b'].map(text => byText(root, text).props.lineHeight), [15, 20]);
});

test('slider parts lower to part records, and a state before the part carries it whole', async () => {
  await use(['track:h-1', 'track:bg-line', 'thumb:size-4', 'thumb:bg-surface', 'active:thumb:size-5', 'hover:thumb:bg-accent',
    'focus-visible:thumb:ring-2', 'disabled:range:bg-line', 'thumb:active:size-4', 'thumb:p-2', 'thumb:transition', 'range:shadow-md']);
  const slider = (className, extra = {}, view) => rendered(() => h('slider', { 'aria-label': 'Volume', value: 40, className, ...extra }), view).props;
  const pairs = flat => Object.fromEntries(flat.reduce((out, v, i, all) => (i % 2 ? out : [...out, [v, all[i + 1]]]), []));
  const base = slider('track:h-1 track:bg-line thumb:size-4 thumb:bg-surface active:thumb:size-5 focus-visible:thumb:ring-2');
  assert.equal(Object.values(pairs(base.trackStyle)).join(','), '4,line');
  assert.deepEqual(Object.values(pairs(base.thumbStyle)).sort(), [16, 16, 'surface'].sort());
  assert.deepEqual(Object.values(pairs(base.stateStyles.pressed.thumbStyle)).sort(), [20, 20, 'surface'].sort());
  assert.ok(base.stateStyles.focusVisible);
  assert.ok(slider('hover:thumb:bg-accent').stateStyles.hover);
  assert.ok(slider('disabled:range:bg-line', { disabled: true }).rangeStyle);
  for (const [name, message] of [['thumb:active:size-4', /a state goes before the part: active:thumb:/], ['thumb:p-2', /thumb: takes bg-\*/],
    ['thumb:transition', /eases its own state changes over 150 ms/], ['range:shadow-md', /range: takes bg-\*, h-\* and rounded-\*/]])
    assert.throws(() => describe(() => h('slider', { 'aria-label': 'x', className: name }), {}), message);
  assert.throws(() => describe(() => h('view', { className: 'thumb:size-4' }), {}), /VIEW_/);
});

test('checked: lowers to a checked style the core lays over a switch part, and a track takes a width there', async () => {
  await use(['track:w-11', 'track:h-6', 'track:bg-line', 'checked:track:bg-success', 'thumb:size-5', 'active:thumb:w-6', 'checked:thumb:bg-on-accent', 'active:track:bg-line-strong']);
  const pairs = flat => Object.values(Object.fromEntries(flat.reduce((out, v, i, all) => (i % 2 ? out : [...out, [v, all[i + 1]]]), [])));
  const classes = 'track:w-11 track:h-6 track:bg-line checked:track:bg-success thumb:size-5 checked:thumb:bg-on-accent';
  const toggle = (value, className = classes) => rendered(() => h('switch', { 'aria-label': 'Wi-Fi', value, onChange() {}, className })).props;
  const off = toggle(false), on = toggle(true);
  // The base is the unchecked look whatever the value; the core reads `checked` and lays the style over it.
  assert.deepEqual(pairs(on.trackStyle).sort(), [24, 44, 'line'].sort());
  assert.deepEqual(off.trackStyle, on.trackStyle);
  assert.deepEqual(off.stateStyles.checked, on.stateStyles.checked);
  // Each part it changes arrives whole, since the core replaces a field, never a piece of one.
  assert.deepEqual(pairs(on.stateStyles.checked.trackStyle).sort(), [24, 44, 'success'].sort());
  assert.ok(pairs(on.stateStyles.checked.thumbStyle).includes('on-accent') && pairs(on.stateStyles.checked.thumbStyle).includes(20));
  // A press may style a part checked: leaves alone, and is then the same checked or not.
  const pressed = toggle(true, 'track:w-11 track:h-6 track:bg-line checked:track:bg-success thumb:size-5 active:thumb:w-6');
  assert.ok(pairs(pressed.stateStyles.pressed.thumbStyle).includes(24));
  // So may a press that overrides all checked: sets on that part: its whole track is the same either way.
  assert.ok(pairs(toggle(true, `${classes} active:track:bg-line-strong`).stateStyles.pressed.trackStyle).includes('line-strong'));
  // A press that keeps some of the checked paint would replace it, so it is refused.
  assert.throws(() => describe(() => h('switch', { 'aria-label': 'x', value: true, onChange() {}, className: `${classes} active:thumb:w-6` }), {}),
    /checked: and active: style the same part/);
});

test('a slider takes a secondary value and reads its aria-valuetext', () => {
  const props = rendered(() => h('slider', { 'aria-label': 'Seek', value: 10, bufferedValue: 140, max: 100, 'aria-valuetext': '0:10 of 1:40' })).props;
  assert.deepEqual([props.sliderSecondary, props.ariaValueText], [100, '0:10 of 1:40']);
  assert.throws(() => describe(() => h('slider', { 'aria-label': 'x', bufferedValue: 'a' }), {}), /bufferedValue must be a finite number/);
});

test('text-[1.5em] and leading-[1.5em] are the parent\'s size, as CSS, not the element\'s own', async () => {
  await use(['text-[1.5em]', 'text-[150%]', 'leading-[1.5em]']);
  const root = rendered(() => h('view', { style: { fontSize: 10 } }, h('text', { className: 'text-[1.5em]' }, 'a'), h('text', { className: 'text-[150%] leading-[1.5em]' }, 'b')));
  assert.deepEqual(root.children.map(child => child.props.fontSize), [15, 15]);
  assert.equal(root.children[1].props.lineHeight, 22.5, 'a line height in em is its own font size');
});

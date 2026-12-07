import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, commit, reset, useLocal } from '../src/internal.js';
import { decode } from './support/wire.mjs';

const render = view => { const out = decode(prepare(view, { env: {} })); commit(); return out; };
const byId = (nodes, id) => nodes.find(node => node.testId === id);
const fails = (view, pattern) => { reset(); assert.throws(() => prepare(view, { env: {} }), pattern); };

test('an editor\'s runs flatten into spans under it that spell its value, nested spans included', () => {
  reset();
  const view = () => {
    const draft = useLocal('a **bold** end');
    return h('page', {},
      h('textarea', { bind: draft, 'aria-label': 'Body', 'data-testid': 'b' },
        'a ', h('span', { style: { fontWeight: 700 } }, h('span', { style: { color: '#888888' } }, '**'), 'bold', h('span', { style: { color: '#888888' } }, '**')), ' end'),
      h('input', { value: 'plain', 'aria-label': 'Line', 'data-testid': 'i' }, 'plain'));
  };
  const nodes = render(view);
  const body = byId(nodes, 'b');
  assert.equal(body.props.inputValue, 'a **bold** end');
  assert.equal(body.text ?? '', '', 'the editor itself carries no text');
  assert.deepEqual(body.children.map(run => [run.tag, run.text]), [['span', 'a '], ['span', '**'], ['span', 'bold'], ['span', '**'], ['span', ' end']]);
  assert.ok(body.children[1].props.color && body.children[1].props.fontWeight, 'an inner run layers over the outer span');
  assert.deepEqual(byId(nodes, 'i').children.map(run => run.text), ['plain'], 'a plain string is a run too');
});

test('runs that do not spell the value throw VIEW_PROP at the first differing offset', () => {
  fails(() => h('page', {}, h('textarea', { value: 'hello world', 'aria-label': 'B' }, 'hello', h('span', {}, ' wrld'))),
    /VIEW_PROP: the runs of <textarea> spell "rld" where its value has "orld" at offset 7/);
  // Runs kept from an older value: built in an effect, not in render.
  fails(() => h('page', {}, h('input', { value: 'abc', 'aria-label': 'B' }, h('span', {}, 'ab'))), /spell "" where its value has "c" at offset 2/);
});

test('runs need a value, a text-like input and no link', () => {
  fails(() => h('page', {}, h('textarea', { 'aria-label': 'B' }, 'x')), /VIEW_PROP: runs on <textarea> describe its value; give it value or bind/);
  fails(() => h('page', {}, h('input', { type: 'password', value: 'x', 'aria-label': 'P' }, 'x')), /VIEW_PROP: <input type="password"> shows a mask; it takes no runs/);
  fails(() => h('page', {}, h('input', { type: 'number', value: '1', 'aria-label': 'N' }, '1')), /VIEW_PROP: <input type="number"> shows its own form of the value/);
  fails(() => h('page', {}, h('textarea', { value: 'see docs', 'aria-label': 'B' }, 'see ', h('link', { onClick() {} }, 'docs'))),
    /VIEW_PROP: a <link> cannot sit in an editor; style the run and offer the link from the caret/);
  reset();
  render(() => h('page', {}, h('input', { type: 'search', value: 'key:value', 'aria-label': 'S' }, h('span', { style: { color: '#0000ff' } }, 'key:'), 'value')));
});

test('an empty value has no runs, and a span outside text or an editor still throws', () => {
  reset();
  const nodes = render(() => h('page', {}, h('textarea', { value: '', placeholder: 'Write', 'aria-label': 'B', 'data-testid': 'b' })));
  assert.equal(byId(nodes, 'b').children.length, 0);
  fails(() => h('page', {}, h('view', {}, h('span', {}, 'x'))), /VIEW_TEXT: <span> belongs inside <text>/);
});

test('a run that ends inside a surrogate pair throws VIEW_PROP', () => {
  fails(() => h('page', {}, h('input', { value: 'a\u{1f600}b', 'aria-label': 'B' }, h('span', {}, 'a\ud83d'), '\ude00b')),
    /VIEW_PROP: a run of <input> ends inside a character at offset 2/);
});

test('a shorthand run carries its group: the span that holds it, or itself at top level', () => {
  reset();
  const s = text => h('span', { shorthand: true }, text);
  const nodes = render(() => h('page', {},
    h('textarea', { value: 'a **b *i*** \\* x', 'aria-label': 'B', 'data-testid': 'b' },
      'a ', h('span', {}, s('**'), 'b ', h('span', {}, s('*'), 'i', s('*')), s('**')), ' ', s('\\'), '* x')));
  const runs = byId(nodes, 'b').children;
  assert.deepEqual(runs.map(run => [run.text, run.props.shorthand ?? null]), [
    ['a ', null], ['**', [2, 11]], ['b ', null], ['*', [6, 9]], ['i', null], ['*', [6, 9]], ['**', [2, 11]],
    [' ', null], ['\\', [12, 13]], ['* x', null],
  ]);
});

test('two marks that meet share an edge, so a caret between them touches both', () => {
  reset();
  const s = text => h('span', { shorthand: true }, text);
  const nodes = render(() => h('page', {},
    h('input', { value: '**a**`b`', 'aria-label': 'B', 'data-testid': 'b' },
      h('span', {}, s('**'), 'a', s('**')), h('span', {}, s('`'), 'b', s('`')))));
  const groups = byId(nodes, 'b').children.map(run => run.props.shorthand).filter(Boolean);
  assert.deepEqual(groups, [[0, 5], [0, 5], [5, 8], [5, 8]]);
});

test('a span inside a shorthand span is shorthand of the same group; shorthand nests no shorthand', () => {
  reset();
  const nodes = render(() => h('page', {},
    h('textarea', { value: 'x[y]', 'aria-label': 'B', 'data-testid': 'b' },
      'x', h('span', {}, h('span', { shorthand: true }, h('span', { style: { color: '#888888' } }, '[')), 'y', h('span', { shorthand: true }, ']')))));
  assert.deepEqual(byId(nodes, 'b').children.map(run => run.props.shorthand ?? null), [null, [1, 4], null, [1, 4]]);
  fails(() => h('page', {}, h('textarea', { value: '**', 'aria-label': 'B' }, h('span', { shorthand: true }, h('span', { shorthand: true }, '**')))),
    /VIEW_PROP: a shorthand <span> cannot sit inside another/);
});

test('shorthand belongs to an editor\'s runs and is a boolean', () => {
  fails(() => h('page', {}, h('text', {}, h('span', { shorthand: true }, '**'))), /VIEW_PROP: shorthand goes on a <span> inside an editor's runs/);
  fails(() => h('page', {}, h('input', { value: '*', 'aria-label': 'B' }, h('span', { shorthand: 1 }, '*'))), /VIEW_PROP: shorthand is a boolean/);
});

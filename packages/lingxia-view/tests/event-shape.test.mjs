import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, commit, dispatch, reset } from '../src/internal.js';
import { decode } from './support/wire.mjs';

const render = view => { const out = decode(prepare(view, { env: {} })); commit(); return out; };
const byId = (nodes, id) => nodes.find(node => node.testId === id);

test('a handler with nothing to say still gets the time the host took the event', () => {
  reset();
  const seen = [];
  const note = name => event => seen.push([name, event]);
  const nodes = render(() => h('page', {},
    h('image', { 'data-testid': 'picture', src: 'a.png', alt: 'A', onLoad: note('load'), onError: note('error') }),
    h('view', { 'data-testid': 'leave', onPointerLeave: note('leave') }),
    h('view', { 'data-testid': 'hover', onPointerEnter: note('enter') })));
  dispatch(byId(nodes, 'picture').props.onImageLoad, undefined, 11);
  dispatch(byId(nodes, 'picture').props.onImageError, JSON.stringify({ code: 'E_NOT_SUPPORTED', reason: 'imageFormatUnsupported', message: 'Bmp' }), 12);
  dispatch(byId(nodes, 'leave').props.onPointerLeave, undefined, 13);
  dispatch(byId(nodes, 'hover').props.onPointerEnter, undefined, 14);
  assert.deepEqual(seen, [['load', { timeStamp: 11 }], ['error', { error: { name: 'LxError', code: 'E_NOT_SUPPORTED', reason: 'imageFormatUnsupported', message: 'Bmp' }, timeStamp: 12 }], ['leave', { timeStamp: 13 }], ['enter', { timeStamp: 14 }]]);
});

test('a value reaches its handler inside the event, beside its time', () => {
  reset();
  const seen = [];
  const nodes = render(() => h('page', {},
    h('input', { 'data-testid': 'name', 'aria-label': 'Name', value: '', onSubmit: event => seen.push(event) }),
    h('view', { 'data-testid': 'days', role: 'grid', 'aria-label': 'Days', onPageTurn: event => seen.push(event) },
      h('view', { role: 'row' }, h('button', { role: 'gridcell', onClick() {} }, '1'))),
    h('scroll', { 'data-testid': 'feed', scrollEdgeAction: event => seen.push(event) }, h('text', {}, 'x'))));
  dispatch(byId(nodes, 'name').props.onSubmit, 'Ada', 21);
  dispatch(byId(nodes, 'days').props.onPage, 'next', 22);
  dispatch(byId(nodes, 'feed').props.scrollEdgeAction, JSON.stringify({ edge: 'end', at: true }), 23);
  assert.deepEqual(seen, [{ value: 'Ada', timeStamp: 21 }, { direction: 'next', timeStamp: 22 }, { edge: 'end', at: true, reason: 'scroll', timeStamp: 23 }]);
});

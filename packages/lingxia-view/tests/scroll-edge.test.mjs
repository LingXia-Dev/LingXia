import { test, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, commit, dispatch, reset, takeHandlerFailure } from '../src/internal.js';
import { decode } from './support/wire.mjs';

beforeEach(() => { reset(); takeHandlerFailure(); });

const render = view => { const out = decode(prepare(view, { env: {} })); commit(); return out; };
const edge = (nodes, at, reason = 'scroll', edge = 'end') =>
  dispatch(nodes.find(node => node.testId === 'feed').props.scrollEdgeAction, JSON.stringify({ edge, at, reason }), 5);
const flush = () => new Promise(resolve => setImmediate(resolve));

function feed(handler) {
  return () => h('page', {}, h('scroll', { 'data-testid': 'feed', scrollEdgeAction: handler }, h('text', {}, 'rows')));
}

test('a pending load is not asked again; when it settles a layout report owed meanwhile is told once', async () => {
  const seen = [];
  let settle;
  const nodes = render(feed(event => { seen.push([event.at, event.reason]); return new Promise(resolve => { settle = resolve; }); }));
  edge(nodes, true);
  edge(nodes, true, 'layout');
  edge(nodes, true, 'layout');
  assert.deepEqual(seen, [[true, 'scroll']], 'nothing while the load is pending');
  settle();
  await flush();
  assert.deepEqual(seen, [[true, 'scroll'], [true, 'layout']], 'still at the end after the rows came: asked once more');
  settle();
  await flush();
  assert.equal(seen.length, 2, 'nothing owed after the second load');
});

test('a load that settles with nothing owed, or after the scroll left the edge, asks nothing', async () => {
  const seen = [];
  let settle;
  const nodes = render(feed(event => { seen.push([event.at, event.reason]); return new Promise(resolve => { settle = resolve; }); }));
  edge(nodes, true);
  settle();
  await flush();
  assert.deepEqual(seen, [[true, 'scroll']]);
  edge(nodes, true, 'layout');
  edge(nodes, false);
  settle();
  await flush();
  assert.deepEqual(seen, [[true, 'scroll'], [true, 'layout'], [false, 'scroll']], 'the edge it left is told on settle');
});

test('a load that rejects still frees its edge, and the rejection fails the handler', async () => {
  const seen = [];
  let fail;
  const nodes = render(feed(event => { seen.push(event.reason); return new Promise((_, reject) => { fail = reject; }); }));
  edge(nodes, true);
  edge(nodes, true, 'layout');
  fail(Error('offline'));
  await flush();
  assert.match(takeHandlerFailure(), /scrollEdgeAction.*offline/);
  assert.deepEqual(seen, ['scroll', 'layout']);
});

test('a scroll unmounted while its load is pending is not asked again', async () => {
  const seen = [];
  let settle, shown = true;
  const view = () => h('page', {}, shown ? h('scroll', { 'data-testid': 'feed', scrollEdgeAction: event => { seen.push(event.reason); return new Promise(resolve => { settle = resolve; }); } }, h('text', {}, 'rows')) : null);
  const nodes = render(view);
  edge(nodes, true);
  edge(nodes, true, 'layout');
  shown = false;
  render(view);
  settle();
  await flush();
  assert.deepEqual(seen, ['scroll']);
});

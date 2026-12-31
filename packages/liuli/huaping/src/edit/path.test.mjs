import { test } from 'node:test';
import assert from 'node:assert/strict';
import { DEFAULT_STYLE } from './create.ts';
import { lineOf, newPath, pathLine, withPoint } from './path.ts';
import { roughMeter } from '../geometry/text.ts';
import { byId, flow } from '../testing/make.mjs';

const ground = (style = {}) => ({ drawing: flow(), style: { ...DEFAULT_STYLE, ...style }, reach: 8, meter: roughMeter });
const through = (path, points, on = ground()) => points.reduce((state, point) => (state.isDone ? state : withPoint(on, state.path, point)), { path, isDone: false });

test('a line closes on its first point, and a second press on the last ends it', () => {
  const closed = through(newPath('line', [0, 500], DEFAULT_STYLE), [[100, 500], [100, 600], [2, 501]]);
  assert.ok(closed.isDone);
  const { points } = lineOf(ground(), closed.path);
  assert.deepEqual([points.length, points.at(-1)], [4, [0, 0]]);
  const ended = through(newPath('line', [0, 500], DEFAULT_STYLE), [[100, 500], [101, 500]]);
  assert.deepEqual([ended.isDone, ended.path.points.length], [true, 2]);
  assert.equal(lineOf(ground(), newPath('line', [0, 500], DEFAULT_STYLE)), null);
});

test('an arrow ends on the shape it reaches and is attached to both', () => {
  const drawing = flow();
  const middle = id => { const { x, y, width, height } = byId(drawing, id); return [x + width / 2, y + height / 2]; };
  const [x, y] = middle('login');
  const { path, isDone } = through(newPath('arrow', [x, y], DEFAULT_STYLE), [[x, y + 200], middle('session')]);
  assert.ok(isDone);
  const line = lineOf(ground(), path);
  assert.deepEqual([line.startBinding.elementId, line.endBinding.elementId], ['login', 'session']);
  assert.equal(pathLine(ground(), newPath('arrow', [x, y + 200], DEFAULT_STYLE), middle('session')).targetId, 'session');
});

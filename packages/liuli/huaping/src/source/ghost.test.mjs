import assert from 'node:assert/strict';
import { test } from 'node:test';
import { deleteOps, moveOps, styleOps } from '../edit/edit.ts';
import { roughMeter } from '../geometry/text.ts';
import { sketch } from '../schema/index.ts';
import { ghostOf } from './ghost.ts';
import { flow, run, shape } from '../testing/make.mjs';

test('a suggested fill is shown under the words and shapes that stand over it', () => {
  const drawing = run(flow(), [{ op: 'add', elements: [shape('far', 'rectangle', 2000, 0, 50, 50)] }]);
  const label = drawing.elements.find(({ containerId }) => containerId === 'login');
  const ghost = ghostOf(drawing, { ops: [{ op: 'update', id: 'login', set: { backgroundColor: '#ffc9c9' } }], at: 0 });
  assert.deepEqual(ghost.put.map(({ id }) => id), ['login']);
  assert.deepEqual(ghost.ids, ['login']);
  const shown = ghost.shown.map(({ id }) => id);
  assert.ok(shown.indexOf(label.id) > shown.indexOf('login'));
  assert.ok(!shown.includes('far'));
});

test('a change of words says the new ones, and a shape that only lost an arrow is no change', () => {
  const drawing = flow();
  const label = drawing.elements.find(({ containerId }) => containerId === 'login');
  const [step, ...rest] = ghostOf(drawing, { ops: [{ op: 'update', id: label.id, set: { originalText: 'Sign in', text: 'Sign in' } }], at: 0 }).steps;
  assert.deepEqual([step.id, step.kind, step.words, step.to, rest.length], ['login', 'words', 'Login', 'Sign in', 0]);
  const gone = ghostOf(drawing, { ops: deleteOps(drawing, ['arrow']), at: 0 });
  assert.deepEqual([gone.put.length, gone.replaced.size, gone.ids], [0, 0, ['arrow']]);
});

test('what moves with its frame is one step with it, and one of its own only for what else becomes of it', () => {
  const drawing = sketch().shape('card', 'rectangle', [40, 40, 100, 60], { text: 'Card' }).shape('note', 'ellipse', [40, 140, 100, 60]).frame('sprint', 'Sprint', { around: ['card', 'note'] }).drawing();
  const move = moveOps(drawing, ['sprint'], 0, 500);
  const stepsOf = ops => ghostOf(drawing, { ops, at: 0 }).steps.map(({ id, kind }) => [id, kind]);
  const [frame] = stepsOf(move);
  assert.deepEqual(stepsOf(move), [frame]);
  assert.equal(frame[0], 'sprint');
  assert.deepEqual(stepsOf([...move, ...styleOps(drawing, ['card'], { strokeColor: '#e03131' }, roughMeter)]).map(([id]) => id).sort(), ['card', 'sprint']);
  assert.deepEqual(stepsOf(moveOps(drawing, ['card'], 0, 20)).map(([id]) => id), ['card'], 'by itself it is its own');
});

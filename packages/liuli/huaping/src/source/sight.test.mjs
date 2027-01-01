// What a person cannot see counts as gone: a suggestion that would bring that about is not simply taken.
import { it } from 'node:test';
import assert from 'node:assert/strict';
import { PAPER } from '../schema/defaults.ts';
import { sketch } from '../schema/index.ts';
import { hidingOf, sightOf } from './sight.ts';

const box = { backgroundColor: '#ffec99', fillStyle: 'solid' };
/** Changed as a file may hold it, or as an agent may ask for it. */
const plan = (draw, more = {}) => {
  const { elements, ...drawing } = draw(sketch()).drawing();
  return { ...drawing, elements: elements.map(element => ({ ...element, ...more[element.id] })) };
};
const words = (at = [20, 20]) => draw => draw.text('it', 'Words', at);
const over = (style, place = [0, 0, 300, 200]) => draw => words()(draw).shape('top', 'rectangle', place, { ...box, ...style });

for (const [what, drawing, hiding] of [
  ['words on the paper', plan(words()), null],
  ['words without opacity', plan(words(), { it: { opacity: 0 } }), 'own'],
  ['words in no color', plan(words(), { it: { strokeColor: 'transparent' } }), 'own'],
  ['words in the color of the paper', plan(words(), { it: { strokeColor: PAPER } }), 'around'],
  ['words of no size', plan(words(), { it: { width: 0, height: 0 } }), 'own'],
  ['a shape of no size', plan(draw => draw.shape('it', 'rectangle', [0, 0, 100, 100]), { it: { width: 0, height: 0 } }), 'own'],
  ['a line without a height', plan(draw => draw.line('it', [[0, 0], [200, 0]])), null],
  ['words behind a full shape', plan(over({})), 'around'],
  ['words behind a hatched shape', plan(over({ fillStyle: 'hachure' })), null],
  ['words behind a shape half as strong', plan(over({ opacity: 50 })), null],
  ['words that a full shape covers in part', plan(over({}, [40, 0, 300, 200])), null],
  ['words before a full shape', plan(draw => words()(draw.shape('under', 'rectangle', [0, 0, 300, 200], box))), null],
  ['words in the color of the shape they are on', plan(draw => words()(draw.shape('under', 'rectangle', [0, 0, 300, 200], box)), { it: { strokeColor: '#ffec98' } }), 'around'],
  ['a box in no color but its fill', plan(draw => draw.shape('it', 'rectangle', [0, 0, 100, 100], { ...box, strokeColor: 'transparent' })), null],
  ['words that say something else than they hold', plan(words(), { it: { text: 'Other' } }), 'apart'],
  ['words cut off by their frame', plan(draw => words([900, 20])(draw.frame('frame', 'Frame', [0, 0, 300, 200])), { it: { frameId: 'frame' } }), 'apart'],
  ['words in a frame without opacity', plan(draw => words()(draw.frame('frame', 'Frame', [0, 0, 300, 200])), { it: { frameId: 'frame' }, frame: { opacity: 0 } }), 'own'],
])
  it(`${what}: ${hiding ? `hidden, ${hiding}` : 'seen'}`, () => {
    assert.equal(hidingOf(drawing.elements.find(({ id }) => id === 'it'), sightOf(drawing)), hiding);
  });

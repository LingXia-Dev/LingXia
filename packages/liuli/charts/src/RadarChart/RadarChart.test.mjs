import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample } from '../testing/harness.mjs';

const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));
const paths = (screen, id) => wire(screen.getByTestId(`${id}-web`).props.vectorSource).paths;
const keyed = (screen, id, prefix) => paths(screen, id).filter(path => path.key?.startsWith(prefix));
const spokes = screen => screen.queryAll(node => node.props.role === 'listitem').map(node => textOf(node));

test('Players: a shape per series over rings at round steps to the given top; every spoke is read with each value', async () => {
  const screen = await renderExample('RadarChart/RadarChart', 'Players');
  assert.equal(keyed(screen, 'players', 'ring-').length, 4, 'rings at 2.5, 5, 7.5 and 10');
  assert.deepEqual(paths(screen, 'players').filter(path => ['ana', 'ben'].includes(path.key)).map(path => path.stroke), ['chart-1', 'chart-2']);
  assert.deepEqual(spokes(screen).slice(0, 2), ['Speed: Ana 8, Ben 6', 'Accuracy: Ana 6, Ben 9']);
  // The top of the web is Speed's score: 8 of 10 of the rim (37 units) out along the spoke pointing up.
  const ana = paths(screen, 'players').find(path => path.key === 'ana');
  assert.match(ana.d, /^M50 20\.4L/);
});

test('Players: a tap near a spoke chooses it and reads its values out; again lets it go; the reading lists choose too', async () => {
  const screen = await renderExample('RadarChart/RadarChart', 'Players');
  const web = () => screen.getByTestId('players-web');
  const tap = (x, y) => screen.pointer(web(), { phase: 'up', x, y, width: 288, height: 288 });
  tap(150, 40);
  assert.match(textOf(screen.queryAll(node => node.props.role === 'status')[0]), /^Speed.*8.*6/);
  assert.equal(keyed(screen, 'players', 'dot-').length, 2, 'each series\' point on the spoke is marked');
  tap(150, 40);
  assert.equal(keyed(screen, 'players', 'dot-').length, 0);
  screen.press(screen.getByTestId('players-spoke-Strategy'));
  assert.equal(screen.getByTestId('players-spoke-Strategy').props.ariaPressed, 1);
  tap(5, 5);
  assert.equal(keyed(screen, 'players', 'dot-').length, 2, 'a tap past the web and its names chooses nothing');
});

test('Players: the legend hides a series, and the reading drops it', async () => {
  const screen = await renderExample('RadarChart/RadarChart', 'Players');
  screen.press(screen.getByTestId('players-legend-ben'));
  assert.equal(paths(screen, 'players').some(path => path.key === 'ben'), false);
  assert.equal(spokes(screen)[0], 'Speed: 8');
});

test('Single: the rim is the first round step that holds the largest value', async () => {
  const screen = await renderExample('RadarChart/RadarChart', 'Single');
  // Steps of 2.5: 8.5 needs a rim at 10, four rings.
  assert.equal(keyed(screen, 'coffee', 'ring-').length, 4);
  assert.equal(spokes(screen)[0], 'Acidity: 7.5');
});

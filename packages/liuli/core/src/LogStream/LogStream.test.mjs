import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample, renderPage } from '../testing/harness.mjs';
import { ansiRuns, ansiText } from './ansi.ts';

const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));
const list = screen => screen.getByTestId('build-list');
const anchor = screen => wire(list(screen).props.listAnchor);
// The keys of the lines shown; the List draws rows only as they come into view.
const lines = screen => wire(list(screen).props.listItemKeys);
const zh = { env: { language: 'zh-CN' } };

test('ansiRuns: color and weight codes split the line, a reset ends them, and other escape codes are dropped', () => {
  assert.deepEqual(ansiRuns('plain'), [{ text: 'plain' }]);
  assert.deepEqual(ansiRuns('\x1b[1;31mfail\x1b[0m: \x1b[92mok\x1b[39m.'), [
    { text: 'fail', isBold: true, color: 'danger' },
    { text: ': ' },
    { text: 'ok', color: 'success' },
    { text: '.' },
  ]);
  assert.deepEqual(ansiRuns('\x1b[38;5;208morange\x1b[m \x1b[2Kdone\x1b]0;title\x07'), [{ text: 'orange done' }]);
  assert.equal(ansiText('\x1b[33mwarn\x1b[0m here'), 'warn here');
});

// One line at a time: the first row is the one the List draws before it is laid out.
const oneLine = async (level, text) => renderPage(`
  import { LogStream } from '@liulidesign/core/LogStream';
  export function render() {
    return <page><LogStream label="Build output" items={[{ id: 'a', time: Date.UTC(2026, 0, 12, 9, 41, 3, 805), level: ${JSON.stringify(level)}, source: 'test', text: ${JSON.stringify(text)} }]} data-testid="log" /></page>;
  }`, { env: { timeZone: 'UTC' } });

test('a line is named by its level in words, time, source and text; its codes become colors and a level that needs attention tints the row', async () => {
  const error = await oneLine('error', '\x1b[31m✗ checkout total includes tax\x1b[0m: expected 21.40');
  const row = error.getByTestId('log-a');
  assert.equal(error.getByTestId('log-list').props.ariaLabel, 'Build output');
  assert.equal(row.props.ariaLabel, 'Errors, 09:41:03.805, test, ✗ checkout total includes tax: expected 21.40');
  assert.equal(textOf(row), '09:41:03.805 ERROR [test] ✗ checkout total includes tax: expected 21.40');
  assert.equal(row.children.find(run => textOf(run) === '✗ checkout total includes tax').props.color, 'danger');
  const info = await oneLine('info', 'ready');
  assert.equal(row.props.background, 'danger-soft', 'an error row is tinted');
  assert.equal(info.getByTestId('log-a').props.background, undefined, 'an info row is not');
});

test('Live: the level toggles and the search narrow the lines, the search marks its match, and nothing left says so', async () => {
  const screen = await renderExample('LogStream/LogStream', 'Live');
  assert.equal(lines(screen).length, 24);
  screen.press(screen.getByTestId('build-levels-debug'));
  screen.press(screen.getByTestId('build-levels-info'));
  assert.equal(lines(screen).length, 6, 'the 3 warnings and 3 errors');
  screen.type(screen.getByTestId('build-search'), 'TAX');
  assert.deepEqual(lines(screen), ['l6', 'l14', 'l22']);
  const match = screen.getByTestId('build-l6').children.find(run => textOf(run) === 'tax');
  assert.equal(match.props.background, 'accent-soft', 'the match is marked');
  screen.type(screen.getByTestId('build-search'), 'zebra');
  assert.equal(textOf(screen.getByTestId('build-empty')), 'No lines match');
});

test('Live: at the end it follows new lines; read up, it holds and counts them, and the button goes back', async () => {
  const screen = await renderExample('LogStream/LogStream', 'Live');
  assert.equal(anchor(screen).index, 23);
  screen.press(screen.getByTestId('write'));
  assert.equal(anchor(screen).index, 27);
  screen.fire(list(screen), 'scrollEdgeAction', JSON.stringify({ edge: 'end', at: false }));
  screen.press(screen.getByTestId('write'));
  assert.equal(anchor(screen).index, 27);
  assert.equal(screen.getByTestId('build-latest').props.ariaLabel, 'Jump to the latest line, 4 new');
  screen.press(screen.getByTestId('build-latest'));
  assert.equal(anchor(screen).index, 31);
});

test('Live: scrolled down from the first line, the top edge fades; back at it, it is sharp', async () => {
  const screen = await renderExample('LogStream/LogStream', 'Live');
  const mask = () => JSON.stringify(list(screen).props).includes('mask');
  assert.equal(mask(), false);
  screen.fire(list(screen), 'scrollEdgeAction', JSON.stringify({ edge: 'start', at: false }));
  assert.equal(mask(), true);
  screen.fire(list(screen), 'scrollEdgeAction', JSON.stringify({ edge: 'start', at: true }));
  assert.equal(mask(), false);
});

test('Live: pause holds new lines back and says how many wait; resuming shows them', async () => {
  const screen = await renderExample('LogStream/LogStream', 'Live');
  const pause = () => screen.getByTestId('build-pause');
  assert.equal(pause().props.ariaLabel, 'Pause the log');
  screen.press(pause());
  screen.press(screen.getByTestId('write'));
  screen.press(screen.getByTestId('write'));
  assert.equal(lines(screen).length, 24);
  assert.equal(pause().props.ariaLabel, 'Resume the log, 8 new lines');
  screen.press(pause());
  assert.equal(lines(screen).length, 32);
});

test('paused, the log holds its lines while the oldest are dropped, and still counts the new ones', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { LogStream } from '@liulidesign/core/LogStream';
    const line = n => ({ id: 'l' + n, time: 0, level: 'info', text: 'line ' + n });
    export function render() {
      const items = useLocal([1, 2, 3].map(line));
      const next = useLocal(4);
      // A capped log: each new line drops the oldest.
      const write = () => { items.set([...items.value.slice(1), line(next.value)]); next.set(next.value + 1); };
      return <page><button data-testid="write" onClick={write}>Write</button><LogStream label="Build" items={items.value} hasTimestamps={false} data-testid="build" /></page>;
    }`);
  screen.press(screen.getByTestId('build-pause'));
  screen.press(screen.getByTestId('write'));
  screen.press(screen.getByTestId('write'));
  assert.deepEqual(lines(screen), ['l3']);
  assert.equal(screen.getByTestId('build-pause').props.ariaLabel, 'Resume the log, 2 new lines');
});

test('Plain and Empty: no toolbar or times when turned off; an empty log says so, in the page language', async () => {
  const plain = await renderExample('LogStream/LogStream', 'Plain');
  assert.throws(() => plain.getByTestId('install-levels'));
  assert.match(textOf(plain.getByTestId('install-l1')), /^INFO  \[build\] Compiling/);
  const empty = await renderExample('LogStream/LogStream', 'Empty', zh);
  assert.equal(textOf(empty.getByTestId('deploy-empty')), '还没有日志');
  assert.equal(empty.getByTestId('deploy-levels-error').props.ariaLabel ?? textOf(empty.getByTestId('deploy-levels-error')), '错误');
});

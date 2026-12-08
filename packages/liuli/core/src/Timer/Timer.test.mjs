import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample } from '../testing/harness.mjs';

test('Countdown: minutes and two-digit seconds in steady digits, read in words, muted at zero', async () => {
  const screen = await renderExample('Timer/Timer', 'Countdown');
  const timer = () => screen.getByTestId('countdown');
  assert.deepEqual([timer().text, timer().props.ariaLabel, timer().props.fontVariantNumeric, timer().props.color], ['2:05', '2 minutes 5 seconds left', 'tabular-nums', 'text']);
  for (let i = 0; i < 9; i++) screen.press(screen.getByTestId('skip'));
  assert.deepEqual([timer().text, timer().props.color], ['0:00', 'text-muted']);
});

test('Inline: hours appear from an hour on', async () => {
  const screen = await renderExample('Timer/Timer', 'Inline');
  assert.deepEqual([screen.getByTestId('expires').text, screen.getByTestId('call').text], ['4:32', '1:12:05']);
});

test('At large text: the digits stay on one line, and the rows around them wrap', async () => {
  const countdown = await renderExample('Timer/Timer', 'Countdown');
  assert.equal(countdown.getByTestId('countdown').props.whiteSpace, 'nowrap');
  const skip = countdown.getByTestId('skip');
  assert.equal(countdown.queryAll(node => node.children.includes(skip))[0].props.flexWrap, 'wrap', 'Reset moves under Skip rather than past the card');
  const inline = await renderExample('Timer/Timer', 'Inline');
  for (const id of ['expires', 'call']) {
    const timer = inline.getByTestId(id);
    assert.deepEqual([timer.props.whiteSpace, inline.queryAll(node => node.children.includes(timer))[0].props.flexWrap], ['nowrap', 'wrap'], id);
  }
});

test('SelfCounting: since counts up and until counts down, each second, and a countdown stops at zero', async () => {
  const screen = await renderExample('Timer/Timer', 'SelfCounting', { now: Date.UTC(2026, 11, 2, 9, 0, 0) });
  const shown = id => textOf(screen.getByTestId(id));
  assert.deepEqual([shown('since'), shown('until')], ['0:00', '5:00']);
  screen.advance(65_000);
  assert.deepEqual([shown('since'), shown('until')], ['1:05', '3:55']);
  screen.advance(10 * 60_000);
  assert.deepEqual([shown('since'), shown('until')], ['11:05', '0:00']);
});

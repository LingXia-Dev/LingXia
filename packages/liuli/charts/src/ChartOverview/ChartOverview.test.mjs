import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample } from '../testing/harness.mjs';

const rowsShown = screen => screen.queryAll(node => node.props.role === 'listitem').length;

test('Zoom: the range names the window in words, and its strip veils the rows outside it', async () => {
  const screen = await renderExample('ChartOverview/ChartOverview', 'Zoom');
  assert.ok(textOf(screen.getByTestId('overview').parent.parent).includes('Mar 2 – Apr 30'));
  const [before, after, frame] = screen.getByTestId('overview-strip').children.slice(1);
  assert.equal(before.props.widthPercent, Math.round((60 / 119) * 10000) / 100);
  assert.equal(after.props.insetLeft, '100%');
  assert.equal(frame.props.insetLeft, before.props.widthPercent + '%');
  assert.equal(rowsShown(screen), 60);
});

test('Zoom: a drag across the chart zooms into the days brushed; a tap leaves the window as it is', async () => {
  const screen = await renderExample('ChartOverview/ChartOverview', 'Zoom');
  const plot = screen.getByTestId('visits-plot');
  const box = { width: 300, height: 176, pointerType: 'mouse' };
  screen.pointer(plot, { phase: 'down', x: 4, y: 80, ...box });
  screen.pointer(plot, { phase: 'move', x: 150, y: 80, ...box });
  screen.pointer(screen.getByTestId('visits-plot'), { phase: 'move', x: 296, y: 80, ...box });
  assert.ok(screen.queryAll(node => node.tag === 'vector' && JSON.stringify(node.props.vectorSource ?? '').includes('brush')).length === 1, 'the span is shaded as it is dragged');
  screen.pointer(screen.getByTestId('visits-plot'), { phase: 'up', x: 150, y: 80, ...box });
  // From the first day shown, Mar 2, to the row nearest halfway along: the thirty-first.
  assert.equal(rowsShown(screen), 31);
  assert.ok(textOf(screen.getByTestId('overview').parent.parent).includes('Mar 2 – Apr 1'));
  const tap = screen.getByTestId('visits-plot');
  screen.pointer(tap, { phase: 'down', x: 100, y: 80, ...box });
  screen.pointer(screen.getByTestId('visits-plot'), { phase: 'up', x: 100, y: 80, ...box });
  assert.equal(rowsShown(screen), 31);
});

test('Zoom: a drag along the strip pans the window, keeping its span, and stops at the ends', async () => {
  const screen = await renderExample('ChartOverview/ChartOverview', 'Zoom');
  const strip = () => screen.getByTestId('overview-strip');
  const box = { y: 20, width: 238, height: 40, pointerType: 'mouse' };
  // 120 rows over 238 points: two points a row. Back 40 rows from Mar 2.
  screen.pointer(strip(), { phase: 'down', x: 200, ...box });
  screen.pointer(strip(), { phase: 'move', x: 120, ...box });
  assert.equal(rowsShown(screen), 60);
  const shown = textOf(screen.getByTestId('overview').parent.parent);
  assert.ok(!shown.includes('Mar 2 – Apr 30'), shown);
  // Past the start it rests there, still 60 rows.
  screen.pointer(strip(), { phase: 'move', x: -400, ...box });
  screen.pointer(strip(), { phase: 'up', x: -400, ...box });
  assert.equal(rowsShown(screen), 60);
  const [before] = strip().children.slice(1);
  assert.equal(before.props.widthPercent ?? 0, 0);
});

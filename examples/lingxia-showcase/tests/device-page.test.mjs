import assert from 'node:assert/strict';
import { test } from 'node:test';
import { renderPage } from './render-page.mjs';

test('device metadata renders the model when the market name is empty', async t => {
  const { screen, sync } = await renderPage(t, 'device', {
    device: { info: { model: 'M-42', marketName: '', brand: 'Acme', os: 'android', osVersion: '15' } },
  });
  assert.equal(screen.queryByTestId('device-info'), null);
  screen.click(screen.getByTestId('device-get-info'));
  await sync();
  assert.ok(screen.getByText('Acme'));
  assert.ok(screen.getByText('android'));
  assert.ok(screen.getByText('15'));
  assert.equal(screen.getAllByText('M-42').length, 2);
});

test('screen refresh replaces stale dimensions and shows missing scale', async t => {
  const samples = [{ width: 390, height: 844, scale: 2.125 }, { width: 844, height: 391, scale: null }];
  const { screen, sync } = await renderPage(t, 'device', {
    device: { screen: { get: () => samples.shift() } },
  }, { type: 'screen' });
  for (const expected of [['390px', '844px', '2.13'], ['844px', '391px', '--']]) {
    screen.click(screen.getByTestId('device-screen-get-info'));
    await sync();
    for (const text of expected) assert.ok(screen.getByText(text));
  }
  assert.equal(screen.queryByText('390px'), null);
  assert.equal(screen.queryByText('2.13'), null);
});

test('network refresh clears old addresses on disconnect', async t => {
  const samples = [{ ipv4: ['192.0.2.1', '192.0.2.2'], ipv6: ['2001:db8::1'] }, { ipv4: [], ipv6: [] }];
  const { screen, sync } = await renderPage(t, 'device', {
    network: { status: { get: () => samples.shift() } },
  }, { type: 'localIP' });
  const refresh = async () => {
    screen.click(screen.getByTestId('device-network-get-info'));
    await sync();
  };
  await refresh();
  assert.ok(screen.getByText('192.0.2.1, 192.0.2.2'));
  assert.ok(screen.getByText('2001:db8::1'));
  await refresh();
  assert.equal(screen.queryByText(/192\.0\.2|2001:db8/), null);
  assert.equal(screen.getAllByText('--').length, 2);
});

test('haptic controls send the selected style and recover from host refusal', async t => {
  const calls = [];
  const { screen, sync } = await renderPage(t, 'device', {
    device: { async haptics(style) {
      calls.push(style);
      if (style === 'short') throw new Error('haptics unavailable');
    } },
  }, { type: 'vibrate' });
  screen.click(screen.getByTestId('device-vibrate-short'));
  await sync();
  assert.ok(screen.getByText('Request failed'));
  screen.click(screen.getByTestId('device-vibrate-long'));
  await sync();
  assert.deepEqual(calls, ['short', 'long']);
  assert.equal(screen.queryByText('Request failed'), null);
});

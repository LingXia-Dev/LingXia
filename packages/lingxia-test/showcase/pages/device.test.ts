import type { TestApp } from '@lingxia/test';
import { expect, test } from '@lingxia/test';
import { waitForElementText } from '../helpers/page.js';
import { bindFixture, eventually, specNamespace } from '../helpers/poll.js';
import { SHOWCASE_APP_ID } from '../helpers/app.js';

interface DevicePageState {
  deviceInfo: { os?: string } | null;
  screenInfo: { width?: number; height?: number; scale?: number } | null;
  networkInfo: {
    connected?: boolean;
    networkType?: string;
    ipv4?: string[];
    ipv6?: string[];
  } | null;
  networkListening: boolean;
}

async function deviceState(app: TestApp): Promise<DevicePageState> {
  return app.logic.eval(({ pageStack }): DevicePageState => {
    const page = pageStack().find((candidate) => candidate.route.includes('/device/'));
    const data = (page?.data ?? {}) as Partial<DevicePageState>;
    return {
      deviceInfo: data.deviceInfo ?? null,
      screenInfo: data.screenInfo ?? null,
      networkInfo: data.networkInfo ?? null,
      networkListening: !!data.networkListening,
    };
  });
}

async function waitForState(
  app: TestApp,
  predicate: (state: DevicePageState) => boolean,
): Promise<DevicePageState> {
  return eventually(deviceState.bind(null, app), predicate, {
    describe: 'device page state',
    timeoutMs: 30_000,
  });
}

test("render device and screen API results after real UI actions", { id: "DEVICE-001", covers: ['lx.device.info', 'lx.device.screen.get'], app: SHOWCASE_APP_ID }, async (t) => {
  const { app } = bindFixture(t, "DEVICE-001");

  await app.nav.reset({ page: 'device', params: { type: 'device' } });
  let page = (await app.page({ name: 'device' }, { timeout: 30_000 })).view;
  await page.testId('device-get-info').waitFor({ timeout: 30_000 });
  await page.testId("device-get-info").click();
  const device = await waitForState(app, (state) => !!state.deviceInfo?.os);
  await expect(page.testId('device-info')).toContainText(device.deviceInfo!.os!, { timeout: 30_000 });

  // A relaunch replaces the page instance: bind the new one.
  await app.nav.reset({ page: 'device', params: { type: 'screen' } });
  page = (await app.page({ name: 'device' }, { timeout: 30_000 })).view;
  await page.testId('device-screen-get-info').waitFor({ timeout: 30_000 });
  await page.testId("device-screen-get-info").click();
  const screen = await waitForState(
    app,
    (state) => !!state.screenInfo
      && Number(state.screenInfo.width) > 0
      && Number(state.screenInfo.height) > 0
      && Number(state.screenInfo.scale) > 0,
  );
  await page.testId('device-screen').waitFor({ timeout: 30_000 });
  expect(Number(screen.screenInfo?.width)).toBeGreaterThan(0);
});

test("keep network query and listener behavior equivalent across renderers", { id: "DEVICE-002", covers: ['lx.network.status.get'], app: SHOWCASE_APP_ID }, async (t) => {
  const { app } = bindFixture(t, "DEVICE-002");

  for (const type of ['networkType', 'localIP'] as const) {
    await app.nav.reset({ page: 'device', params: { type } });
    const network = (await app.page({ name: 'device' }, { timeout: 30_000 })).view;
    await network.testId('device-network-get-info').waitFor({ timeout: 30_000 });
    await network.testId("device-network-get-info").click();
    const state = await waitForState(
      app,
      (candidate) => typeof candidate.networkInfo?.connected === 'boolean'
        && !!candidate.networkInfo?.networkType,
    );
    for (const address of [state.networkInfo?.ipv4, state.networkInfo?.ipv6]) {
      expect(address === null || typeof address === 'string').toBeTruthy();
    }
    expect(await network.testId('device-network').textContent()).not.toBe('');
  }

  await app.nav.reset({ page: 'device', params: { type: 'networkStatus' } });
  const page = (await app.page({ name: 'device' }, { timeout: 30_000 })).view;
  await page.testId('device-network-listen-start').waitFor({ timeout: 30_000 });
  await page.testId("device-network-listen-start").click();
  await waitForState(app, (state) => state.networkListening);
  await waitForElementText(
    t,
    page,
    '[data-testid="device-network-listening"]',
    (text) => text.includes('Yes'),
    30_000,
  );

  await page.testId("device-network-listen-stop").click();
  await waitForState(app, (state) => !state.networkListening);
  await waitForElementText(
    t,
    page,
    '[data-testid="device-network-listening"]',
    (text) => text.includes('No'),
    30_000,
  );
});

test('the level, the compass and the shake follow the phone', { id: 'DEVICE-003', covers: ['page.sensors', 'SensorDriver.pose', 'SensorDriver.shake'], app: SHOWCASE_APP_ID }, async (t) => {
  const { app } = bindFixture(t, 'DEVICE-003');
  const supported = await app.logic.eval(({ lx }) => lx.supports('device.sensors.compass') && lx.supports('device.sensors.shake'));
  if (!supported) t.skip('this host has no compass or cannot tell a shake');

  await app.nav.reset({ page: 'device', params: { type: 'sensors' } });
  const page = (await app.page({ name: 'device' }, { timeout: 30_000 })).view;
  const degrees = async (list: string) => {
    const text = (await page.testId(list).textContent()) ?? '';
    return [...text.matchAll(/(-?[\d.]+)°/g)].map(([, value]) => Math.round(Number(value)) + 0);
  };
  for (const [pitchDeg, rollDeg] of [[30, 0], [-30, 0], [0, 20], [10, -20]] as const) {
    await t.sensors.pose({ pitchDeg, rollDeg });
    await expect.poll(() => degrees('sensor-motion'), { timeout: 5_000 }).toEqual([pitchDeg, rollDeg]);
  }

  await page.testId('sensor-mode-compass').click();
  await t.sensors.pose({ pitchDeg: 20, headingDeg: 90 });
  await expect.poll(() => degrees('sensor-heading'), { timeout: 5_000 }).toEqual([90]);

  await t.sensors.shake();
  await expect(page.testId('sensor-vectors')).toContainText('#1 ', { timeout: 5_000 });
});

test('publishes every device mode in the rendered API menu', {
  timeout: 60_000,
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const app = t.app;
  await app.nav.reset({ page: 'api' });
  const api = (await app.page({ name: 'api' }, { timeout: 30_000 })).view;
  await api.testId('api-device-section').waitFor({ state: 'visible', timeout: 30_000 });
  await api.testId("api-device-section").click();
  await api.testId('api-device-section').waitFor({ state: 'visible', timeout: 30_000 });

  const labels = [
    'Device Info',
    'Screen Info',
    'Vibration',
    'Phone Call',
    'Device Orientation',
    'Network Type',
    'Local IP Address',
    'Network Status Listener',
    'WiFi',
  ];
  for (const label of labels) {
    await expect(api.css('div, span, button').filter({ hasText: label }).first()).toBeAttached({ timeout: 15_000 });
  }
});

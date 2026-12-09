import { test } from '@lingxia/test';
import { attachShot } from '@lingxia/test/showcase/helpers/poll.js';
import type {
  DesktopAxNode,
  DesktopDriver,
  DesktopWindowInfo,
} from '@lingxia/logic/automation';
import { runtimePlatform } from '@lingxia/test/showcase/helpers/platform.js';

function locationPrompt(windows: readonly DesktopWindowInfo[]): DesktopWindowInfo | undefined {
  return windows.find((window) => (
    window.visible && window.process.toLocaleLowerCase() === 'corelocationagent'
  ));
}

function allowButton(nodes: readonly DesktopAxNode[]): DesktopAxNode | undefined {
  return nodes.find((node) => {
    const name = node.name.trim().toLocaleLowerCase();
    return name.startsWith('allow')
      || name === 'ok'
      || (name.includes('允许') && !name.startsWith('不'));
  });
}

/**
 * Whether this prompt window closed. CoreLocationAgent may show another window after it;
 * that one is a prompt of its own, answered by the caller's next pass.
 */
async function waitForPromptToClose(
  desktop: DesktopDriver,
  prompt: DesktopWindowInfo,
  timeoutMs = 5_000,
): Promise<boolean> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const windows = await desktop.windows();
    if (!windows.some((window) => window.id === prompt.id && window.visible)) return true;
    await new Promise<void>((resolve) => setTimeout(() => resolve(), 100));
  }
  return false;
}

async function allowLocation(
  desktop: DesktopDriver,
  prompt: DesktopWindowInfo,
  permissions: { accessibility: boolean; input: boolean },
): Promise<void> {
  if (!permissions.accessibility) {
    throw new Error('macOS location permission requires Accessibility access for automation');
  }

  const buttons = await desktop.ax.query({
    window: prompt.id,
    match: 'role:button',
    all: true,
  });
  const allow = allowButton(buttons);
  if (!allow) throw new Error('Could not find Allow in the macOS location permission dialog');

  console.info(`Accepting the macOS location permission dialog with AXPress on "${allow.name}"`);
  await desktop.ax.invoke({
    window: prompt.id,
    match: `id:${allow.id}`,
  });
  if (await waitForPromptToClose(desktop, prompt)) {
    console.info('The macOS location permission dialog closed after AXPress');
    return;
  }

  if (!permissions.input) {
    throw new Error('AXPress did not close the macOS location permission dialog');
  }

  await desktop.window.focus({ window: prompt.id });
  console.info('AXPress did not close the dialog; retrying with a foreground pointer click');
  await desktop.pointer.click({
    at: [
      allow.rect.x + Math.floor(allow.rect.w / 2),
      allow.rect.y + Math.floor(allow.rect.h / 2),
    ],
  });
  if (!await waitForPromptToClose(desktop, prompt)) {
    throw new Error('Allow was invoked, but the macOS location permission dialog stayed open');
  }
  console.info('The macOS location permission dialog closed after the pointer click');
}

const targetPlatform = globalThis.__LINGXIA_AUTOMATION_HOST__?.control?.platform?.toLocaleLowerCase();
test.configure({ skip: targetPlatform && targetPlatform !== 'macos' ? 'macOS only' : undefined });
const promptAppearanceGraceMs = 5_000;

test('handles the macOS location permission sheet when it appears', {
  id: 'MACOS-LOCATION-001',
  covers: ['lx.device.location', 'DesktopDriver.windows', 'DesktopAx.query', 'DesktopAx.invoke'],
}, async (t) => {
  const auto = t.automation;
  const app = auto.lxapp();
  // This case claims lx.device.location; a silent pass elsewhere would credit it falsely.
  const platform = await runtimePlatform(app);
  if (platform !== 'macos') throw new Error(`macOS location case ran against ${platform || 'unknown'}`);
  const doctor = await auto.desktop.doctor();
  const { permissions } = doctor;

  await app.nav.reset({ page: 'location' });
  const location = await app.page({ name: 'location' }, { timeout: 30_000 });
  const request = location.view.css('button').first();
  await request.waitFor({ state: 'visible', timeout: 30_000 });
  await request.click();

  // Budget: CoreLocation may only settle via its own ~10s timeout on hosts
  // with no position fix, and a settled request still holds a 5s window for
  // a late permission dialog.
  const deadline = Date.now() + 25_000;
  let requestStarted = false;
  let promptHandled = false;
  let requestSettledAt: number | undefined;
  while (Date.now() < deadline) {
    const prompt = locationPrompt(await auto.desktop.windows());
    if (prompt) {
      console.info(`Detected the macOS location permission dialog (${prompt.id})`);
      if (doctor.capabilities.screenshot && permissions.screenRecording) {
        const screenshot = await auto.desktop.screenshot({ window: prompt.id });
        await attachShot(t, 'macos-location-permission.png', {
          mimeType: 'image/png',
          base64: screenshot.base64,
        });
      }
      await allowLocation(auto.desktop, prompt, permissions);
      promptHandled = true;
    }

    const view = location.view;
    const located = await view.testId('location-result').count() > 0;
    const status = located ? '' : await view.testId('location-status').textContent();
    // Anything but the loading and idle lines is the failure the page shows.
    const loading = status === 'Getting location...';
    const state = { loading, located, error: loading || status === 'No location data available' ? '' : status };
    requestStarted ||= state.loading;
    const requestSettled = !state.loading
      && (state.located || state.error.length > 0);
    if (requestSettled) {
      if (locationPrompt(await auto.desktop.windows())) {
        throw new Error('Location request settled while its macOS permission dialog stayed open');
      }
      if (promptHandled) return;

      requestSettledAt ??= Date.now();
      // CoreLocation can return a cached fix before its authorization dialog
      // is composited. Do not let that response turn a still-pending prompt
      // into a passing test; keep watching long enough for the system window
      // to appear and require allowLocation() to close it if it does.
      if (Date.now() - requestSettledAt >= promptAppearanceGraceMs) {
        console.info('No macOS location permission dialog appeared after the request settled');
        return;
      }
    } else {
      requestSettledAt = undefined;
    }
    await new Promise<void>((resolve) => setTimeout(() => resolve(), 250));
  }
  throw new Error(
    requestStarted
      ? promptHandled
        ? 'Location request did not settle after the macOS permission dialog was accepted'
        : 'Location request did not settle; its macOS permission dialog did not appear'
      : 'Location request was not started by the page click',
  );
});

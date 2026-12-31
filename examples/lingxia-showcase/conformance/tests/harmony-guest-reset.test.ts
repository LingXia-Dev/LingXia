import { expect, test } from '@lingxia/test';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { harmonyDevice } from '@lingxia/test/showcase/helpers/harmony-device.js';
import { surface } from './harmony-screen';
import { CONFORMANCE_APP_ID } from './conformance.js';

test('resetting a newly opened Harmony guest leaves one ready page and returns focus to the same host page', {
  id: 'HARMONY-GUEST-RESET-001', app: SHOWCASE_APP_ID, start: { page: 'home' },
  covers: ['LxAppManager.current', 'LxAppManager.list'],
  requires: { args: ['harmonyDevice'] }, reason: 'checks the native surface during rapid guest window replacement',
  timeout: 60_000,
}, async t => {
  const { lxapps } = t.automation;
  const device = harmonyDevice(t);
  const guests = async () => (await lxapps.list()).filter(app => app.appId === CONFORMANCE_APP_ID);
  // The manager may keep a closed record until deferred destruction.
  const waitClosed = () => expect.poll(async () => (await guests()).filter(app =>
    app.status !== 'closed' || app.inStack || app.pageStack.length || app.currentPage)).toEqual([]);
  async function cleanup() {
    if ((await guests()).some(app => app.status !== 'closed' && app.status !== 'closing')) {
      await lxapps.close({ app: CONFORMANCE_APP_ID });
    }
    await waitClosed();
  }
  t.defer(cleanup);
  await cleanup();
  const host = await t.app.nav.current();
  expect(host.instanceId).toBeTruthy();
  await expect(t.app.view.testId('home-page')).toBeVisible();
  const rounds: { sessionId: number; instanceId: string }[] = [];
  t.defer(() => t.attach('guest-reset-rounds', rounds));
  for (let i = 1; i <= 3; i++) {
    await t.step('open, reset and close guest ' + i, async () => {
      // Do not query the initial page: reset must race its first XComponent bind.
      await lxapps.open({ appId: CONFORMANCE_APP_ID });
      const guest = t.automation.lxapp(CONFORMANCE_APP_ID);
      const page = await guest.nav.reset({ page: 'home' }, { waitUntil: 'ready' });
      expect(page.name).toBe('home');
      expect(page.ready).toBe(true);
      if (!page.instanceId) throw new Error('guest page missing instance ID');
      await expect.poll(async () => (await lxapps.current()).appId).toBe(CONFORMANCE_APP_ID);
      const target = guest.view.testId('lab-recovery-break');
      await expect(target).toBeVisible();
      expect((await guest.nav.stack()).map(p => p.instanceId)).toEqual([page.instanceId]);
      const active = (await guests()).filter(app => app.status !== 'closed');
      expect(active.length).toBe(1);
      expect(active[0]!.inStack).toBe(true);
      const { sessionId } = active[0]!;
      expect(sessionId).toBeGreaterThan(0);
      // A quick reopen reuses the Logic session until deferred destruction.
      // Its page instance must still be new.
      expect(rounds.map(r => r.instanceId)).not.toContain(page.instanceId);
      rounds.push({ sessionId, instanceId: page.instanceId });

      // A host or stale page can also expose a nonempty XComponent. Hit the
      // replacement page through the OS and check which instance handled it.
      const { left, top, scale } = await surface(t, guest);
      const box = await target.boundingBox();
      await device.click(Math.round(left + (box.x + box.width / 2) * scale),
        Math.round(top + (box.y + box.height / 2) * scale));
      await expect(guest.view.testId('spec-break-shown')).toBeVisible();
      const stack = await guest.nav.stack();
      expect(stack.map(p => p.name)).toEqual(['home', 'spec-break']);
      expect(stack[0]!.instanceId).toBe(page.instanceId);

      await lxapps.close({ app: CONFORMANCE_APP_ID });
      await waitClosed();
      await expect.poll(async () => (await lxapps.current()).appId).toBe(SHOWCASE_APP_ID);
      expect((await t.app.nav.current()).instanceId).toBe(host.instanceId);
      await expect(t.app.view.testId('home-page')).toBeVisible();
    });
  }
});

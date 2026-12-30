import { openDemo } from '../open-demo';
import { expect, test } from '@lingxia/test';
import { rawAutomation } from '@lingxia/test/runner';
import { bindFixture, expectReject } from '@lingxia/test/showcase/helpers/poll.js';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';

test("expose only host automation authority in the test runtime", { id: "AUT-000", covers: ['lx.automation'], app: SHOWCASE_APP_ID }, (t) => {
    const testLx = lx as unknown as Record<string, unknown>;
    const scope = globalThis as Record<string, unknown>;
    expect(typeof testLx.automation).toBe('function');
    expect(testLx.app).toBeUndefined();
    expect(testLx.env).toBeUndefined();
    expect(testLx.storage).toBeUndefined();
    expect(scope.App).toBeUndefined();
    expect(scope.Page).toBeUndefined();
    expect(scope.getApp).toBeUndefined();
    expect(scope.getCurrentPages).toBeUndefined();
    expect(scope.process).toBeUndefined();
    expect(scope.window).toBeUndefined();
    expect(scope.document).toBeUndefined();
  });

test("select and inspect the current lxapp", { id: "AUT-001", covers: ['Automation.lxapp', 'LxAppDriver.info', 'LxAppDriver.pages'], app: SHOWCASE_APP_ID }, async (t) => {
  const { app } = bindFixture(t, "AUT-001");

    const info = await app.info();
    const pages = await app.pages();

    expect(info.appId).toBe(SHOWCASE_APP_ID);
    expect(typeof info.appName).toBe('string');
    expect(info.pagesCount).toBe(info.pageEntries.length);
    expect(Object.keys(info).some((key) => key.includes('_'))).toBeFalsy();
    expect('appid' in info).toBeFalsy();
    const listed = (await t.automation.lxapps.list()).find((item) => item.appId === info.appId);
    expect(listed?.appName).toBe(info.appName);
    expect(Object.keys(listed ?? {}).some((key) => key.includes('_'))).toBeFalsy();
    expect(pages.some((page) => page.name === 'todo')).toBeTruthy();
  });

test("reject re-entrant self-eval from the app Logic runtime", { id: "AUT-005", covers: ['LxAppDriver.eval'], app: SHOWCASE_APP_ID }, async (t) => {
  const { app } = bindFixture(t, "AUT-005");

    const rejection = await app.logic.eval({ timeout: 15_000 }, async ({ lx }) => {
      // The raw driver's `{ script }` eval is what this spec is about.
      try {
        await lx.automation().lxapp().eval({ script: 'true', timeoutMs: 1_000 });
        return { rejected: false };
      } catch (error) {
        const failure = error as { code?: string; message?: string } | null;
        return {
          rejected: true,
          code: String(failure?.code || ''),
          message: String(failure?.message || error),
        };
      }
    });

    expect(rejection.rejected).toBeTruthy();
    expect(rejection.code).toBe('E_INVALID_ARG');
    expect(rejection.message).toContain('cannot eval the calling app');
  });

test("evaluate across the Logic boundary", { id: "AUT-002", covers: ['LxAppDriver.eval'], app: SHOWCASE_APP_ID }, async (t) => {
  const { app } = bindFixture(t, "AUT-002");

    // The raw driver's `{ script }` eval is what this spec covers.
    expect(await rawAutomation().lxapp(SHOWCASE_APP_ID).eval({ script: '21 * 2' })).toBe(42);
  });

test("read the host surface plan with JavaScript-shaped fields", { id: "AUT-003", covers: ['LxAppDriver.surfaceLayout'], app: SHOWCASE_APP_ID }, async (t) => {
  const { app } = bindFixture(t, "AUT-003");

    const layout = await app.surfaceLayout();
    const rootId = layout.mainSwitcher.rootSurfaceId;
    if (rootId !== undefined) {
      const root = layout.mainSwitcher.items.find((item) => item.surfaceId === rootId);
      expect(root?.root).toBeTruthy();
      if (root?.target.kind !== 'lxapp') {
        throw new Error(`expected an lxapp root, got ${root?.target.kind ?? 'missing'}`);
      }
      expect(root.target.appId).toBe(SHOWCASE_APP_ID);
    } else {
      expect(layout.mainSwitcher.items.some((item) => item.root)).toBeFalsy();
    }
    const serialized = JSON.stringify(layout);
    expect(serialized.includes('"app_id"')).toBeFalsy();
    expect(serialized.includes('"surface_id"')).toBeFalsy();
    expect(serialized.includes('"active_id"')).toBeFalsy();
  });

test("wait for every page element state", {
  id: "AUT-004", covers: ['PageDriver.waitFor'], app: SHOWCASE_APP_ID, start: { page: 'home' },
}, async ({ app }) => {
  // The raw driver distinguishes a hidden match from a detached one.
  const page = rawAutomation().lxapp(SHOWCASE_APP_ID).page;
  const name = { page: 'home', css: '[data-testid="home-name"]' };
  const greet = { page: 'home', css: '[data-testid="home-greet"]' };
  await page.waitFor({ ...name, state: 'editable' });

  // Application data must keep names that happen to resemble driver fields.
  const customData = { aria_label: 'custom', rect: { center_x: 7 }, items: [{ text_truncated: false }] };
  expect(await app.logic.eval((_, value) => value, customData)).toEqual(customData);

  const match = await page.query(name);
  if (!match.exists) throw new Error('home input missing after editable wait');
  expect(match.ariaLabel).toBeTruthy();
  expect(match.textTruncated).toBeFalsy();
  expect(match.valueTruncated).toBeFalsy();
  expect(typeof match.rect.centerX).toBe('number');
  expect(typeof match.rect.viewportWidth).toBe('number');
  expect(Object.keys(match).some(key => key.includes('_'))).toBeFalsy();
  expect(Object.keys(match.rect).some(key => key.includes('_'))).toBeFalsy();
  const matches = await page.query({ ...name, all: true });
  expect(matches.items[0]?.rect).toEqual(match.rect);

  await page.waitFor({ ...greet, state: 'visible' });
  await expectReject(
    () => page.waitFor({ ...greet, state: 'enabled', timeoutMs: 100 }),
    { code: 'E_TIMEOUT' });
  await expectReject(
    () => page.waitFor({ ...name, page: 'not-a-showcase-page', state: 'detached' }),
    { message: 'unknown page name' });
  await Promise.all([
    page.waitFor({ ...greet, state: 'enabled' }),
    app.view.testId('home-name').fill('AUT-004'),
  ]);
  await expect(app.view.testId('home-greet')).toBeEnabled();

  const layout = openDemo('show');
  await app.nav.go(layout);
  const label = { ...layout, css: '[data-testid="lab-display-hidden"]' };
  const toggle = app.view.testId('lab-display-toggle');
  await page.waitFor({ ...label, state: 'visible' });
  await Promise.all([page.waitFor({ ...label, state: 'hidden' }), toggle.click()]);
  await page.waitFor({ ...label, state: 'attached' });
  await Promise.all([page.waitFor({ ...label, state: 'visible' }), toggle.click()]);

  const body = { ...layout, css: '[data-testid="lab-disclosure-body"]' };
  const summary = app.view.testId('lab-disclosure-licenses-summary');
  await expect(summary).not.toBeExpanded();
  await page.waitFor({ ...body, state: 'detached' });
  await expectReject(
    () => page.waitFor({ ...body, state: 'hidden', timeoutMs: 100 }),
    { code: 'E_TIMEOUT' });
  await Promise.all([page.waitFor({ ...body, state: 'attached' }), summary.click()]);
  await expect(summary).toBeExpanded();
  await Promise.all([page.waitFor({ ...body, state: 'detached' }), summary.click()]);
  await expect(summary).not.toBeExpanded();
});

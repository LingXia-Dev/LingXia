import { expect, test } from '@lingxia/test';
import { CONFORMANCE_APP_ID } from './conformance.js';
import type specOrphan from '../pages/spec-orphan/index';

// An overlay goes with the control that opened it.
test('a date picker closes when its field leaves the page', { covers: ['view:picker', 'view:dialog'], app: CONFORMANCE_APP_ID, start: { page: 'spec-orphan' } }, async (t) => {
  const view = t.app.view;
  await view.testId('lab-orphan-date').click();
  await expect(view.testId('lx-picker')).toBeVisible();
  // The picker covers the page on a phone, so no press reaches the toggle: the field goes as a
  // pane switch would take it.
  const page = await t.app.page<typeof specOrphan>({ name: 'spec-orphan' });
  await page.invoke('toggle', {});
  await expect(view.testId('lab-orphan-gone')).toBeVisible();
  await expect(view.testId('lx-picker')).not.toBeAttached();
  await view.testId('lab-orphan-toggle').click();
  await expect(view.testId('lab-orphan-date')).toBeVisible();
  await expect(view.testId('lx-picker')).not.toBeAttached();
});

import { expect, test } from '@lingxia/test';

// A closed Details mounts no body: Tab from the closed row's summary cannot land on the control
// inside it, and opening the row brings the control.
test('details: Tab from a closed row skips the control inside its body', {
  id: 'DETAILS-CLOSED-FOCUS-001', start: { page: 'details' }, timeout: 60_000,
}, async (t) => {
  const view = t.app.view;
  const summary = view.testId('form-summary');
  const inside = view.testId('form-name');
  await summary.press('Tab');
  await expect(summary).not.toBeFocused();
  await expect(inside).toHaveCount(0);
  await summary.click();
  await expect(inside).toBeVisible();
});

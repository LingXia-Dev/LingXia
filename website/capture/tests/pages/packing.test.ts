import { expect, test } from '@lingxia/test';

test('packing an item checks it off', {
  start: { page: 'packing' },
}, async ({ app }) => {
  const item = (name: string) =>
    app.view.getByRole('button', { name });
  await item('Stove and fuel').click();
  await expect(item('Stove and fuel ✓')).toBeVisible();
});

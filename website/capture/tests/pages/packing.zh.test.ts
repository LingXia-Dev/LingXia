import { expect, test } from '@lingxia/test';

test('收拾一件，就打上勾', {
  start: { page: 'packing' },
}, async ({ app }) => {
  const item = (name: string) =>
    app.view.getByRole('button', { name });
  await item('炉子和燃料').click();
  await expect(item('炉子和燃料 ✓')).toBeVisible();
});

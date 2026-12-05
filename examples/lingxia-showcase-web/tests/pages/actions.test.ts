import { APP_ID } from '../support/app.js';
import { expect, test } from '@lingxia/test';
import type { PageDefinition } from '@lingxia/logic/page';
import { waitForCurrentPage, waitForElementAttribute } from '../support/page.js';

interface ActionsData {
  count: number;
  name: string;
  streamEnd: 'none' | 'finished' | 'canceled';
}

test('the Actions page calls page Logic: values, state, pending, errors and a stream', {
  id: 'ACTIONS-PAGE-001',
  app: APP_ID,
}, async (t) => {
  const app = t.app;
  await app.nav.reset({ page: 'home' });
  const home = (await app.page({ name: 'home' }, { timeout: 30_000 })).view;
  await home.testId('home-actions').click();
  await waitForCurrentPage(app, 'actions', 30_000);
  const page = await app.page<PageDefinition<ActionsData>>({ name: 'actions' }, { timeout: 30_000 });
  const view = page.view;
  await view.testId('actions-page').waitFor({ timeout: 30_000 });

  await t.step('call and return', async () => {
    await view.testId('actions-quote-tea').click();
    await expect(view.testId('actions-quote-result')).toHaveText('2 × tea = 9.00');
    await view.testId('actions-quote-coffee').click();
    await expect(view.testId('actions-quote-result')).toHaveText('3 × coffee = 9.75');
  });

  await t.step('an action updates state and the View follows', async () => {
    const before = (await page.data()).count;
    await view.testId('actions-increment').click();
    await view.testId('actions-add-five').click();
    await expect(view.testId('actions-count')).toHaveText(String(before + 6));
    expect((await page.data()).count).toBe(before + 6);

    const name = `Ada ${Date.now() % 1000}`;
    await view.testId('actions-name-input').fill(name);
    await waitForElementAttribute(view, '[data-testid="actions-name-input"]', 'data-controlled-value', name);
    await view.testId('actions-rename').click();
    await expect(view.testId('actions-name')).toHaveText(name);
    expect((await page.data()).name).toBe(name);
  });

  await t.step('an async action shows pending until it resolves', async () => {
    await view.testId('actions-greet').click();
    await expect(view.testId('actions-greet')).toBeDisabled();
    await expect(view.testId('actions-greet')).toHaveText('Waiting for Logic…');
    await waitForElementAttribute(view, '[data-testid="actions-greet-result"]', 'data-status', 'done', 5_000);
    await expect(view.testId('actions-greet-result')).toContainText('Hello, ');
    await expect(view.testId('actions-greet')).toBeEnabled();
  });

  await t.step('a thrown error reaches the View with its code and data', async () => {
    await view.testId('actions-find-ok').click();
    await expect(view.testId('actions-find-result')).toHaveText('#1: 2 × tea');

    await view.testId('actions-find-missing').click();
    await waitForElementAttribute(view, '[data-testid="actions-find-result"]', 'data-status', 'failed');
    await expect(view.testId('actions-error-code')).toHaveText('E_ORDER_NOT_FOUND');
    await expect(view.testId('actions-error-message')).toContainText('no order 404');
    await expect(view.testId('actions-error-order')).toHaveText('order #404');

    await view.testId('actions-find-crash').click();
    await expect(view.testId('actions-error-code')).toHaveText('E_INTERNAL');
  });

  await t.step('a stream reports progress, cancels, and finishes', async () => {
    await view.testId('actions-stream-start').click();
    await t.waitFor(() => view.testId('actions-stream-step').textContent(), {
      until: (text) => Number(text) >= 1,
      timeout: 5_000,
    });
    await view.testId('actions-stream-cancel').click();
    await waitForElementAttribute(view, '[data-testid="actions-stream-status"]', 'data-status', 'canceled');
    await expect(view.testId('actions-stream-end')).toHaveText('canceled', { timeout: 5_000 });
    expect(Number(await view.testId('actions-stream-step').textContent())).toBeLessThan(10);

    await view.testId('actions-stream-start').click();
    await waitForElementAttribute(view, '[data-testid="actions-stream-status"]', 'data-status', 'done', 10_000);
    await expect(view.testId('actions-stream-step')).toHaveText('10');
    await expect(view.testId('actions-stream-end')).toHaveText('finished', { timeout: 5_000 });
  });
});

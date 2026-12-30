import { test } from 'node:test';
import assert from 'node:assert/strict';
import { world } from '../testing/editor.mjs';
import { createDocument, paragraph, plainText } from '../schema/internal.ts';

for (const format of ['json', 'markdown']) test(format + ' a refusal gives back the field spelling, even after reopening', async () => {
  const copy = async page => {
    page.screen.press(page.screen.getByText('Copy the text').parent);
    await page.settle();
    return page.screen.clipboard.at(-1).text;
  };
  for (const text of ['5*3*2', '1. Inbox', 'C:\\temp\\path', 'Use a_b = 5 < 7', 'fresh **apples**', 'Call +44 20', 'plain words here  ']) {
    const app = world(format, createDocument({ blocks: [paragraph('Draft')] }));
    const page = await app.start({ beforeApply: () => ({ accept: false, message: 'Locked' }) });
    await page.into('Draft');
    page.screen.type(page.field(), text);
    await page.settle();
    await page.key('Escape');
    await page.rest(700);
    assert.equal(await copy(page), text);
    page.close();
    await page.rest(700);
    const next = await app.start();
    assert.equal(await copy(next), text);
    next.screen.press(next.screen.getByText('Insert below').parent);
    await next.settle();
    const runs = next.doc().blocks.at(-1).runs;
    assert.equal(plainText(runs), text.replaceAll('**', ''));
    if (text.includes('**')) assert.ok(runs.at(-1).bold);
  }
});

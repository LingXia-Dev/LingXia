import { expect, test, type Fixture } from '@lingxia/test';
import { isPhone, openFile, type Editor } from './editor';

test.configure({ app: 'jinshu-showcase', timeout: 90_000, pageHealth: { blank: false, frameGap: false } });

const mode = (t: Fixture, name: string) => t.app.view.getByRole('radio', { name }).first().click();
const editable = (t: Fixture) => t.app.view.getByRole('button', { name: /^编辑正文/ });
const shown = (t: Fixture, words: string) => t.app.view.css('[role="list"]').filter({ hasText: words }).first();

test('words being typed are there on turning to reading and back', async t => {
  const doc = await openFile(t, '第一段\n\n第二段\n');
  await doc.edit('第一段', 'end');
  await doc.type('改');
  await mode(t, '阅读');
  await expect(shown(t, '第一段改')).toBeVisible();
  await expect(editable(t)).toHaveCount(0);
  await mode(t, '编辑');
  await expect(t.app.view.getByRole('button', { name: /：第一段改$/ })).toBeAttached();
  await doc.is('第一段改\n\n第二段\n');
});

test('one step of the history is taken back, the later one stays', async t => {
  const doc = await openFile(t, '第一段\n\n第二段\n');
  for (const words of ['第一段', '第二段']) {
    await doc.edit(words, 'end');
    await doc.type('改');
    await doc.done();
  }
  await doc.is('第一段改\n\n第二段改\n');
  await doc.press('修改记录');
  const steps = t.app.view.getByRole('dialog').getByRole('button', { name: '撤销' });
  await expect(steps).toHaveCount(2);
  await steps.last().click();
  await doc.is('第一段\n\n第二段改\n');
});

/** Runs one of the showcase's agent drills on the open document. */
async function drill(t: Fixture, doc: Editor, id: string) {
  const start = t.app.view.testId(`drill-${id}`);
  if (await isPhone(t)) {
    await t.app.view.testId('doc-more').click();
    await doc.item('模拟 Agent');
  } else await t.app.view.testId('assistant-open').click();
  await start.click();
}

test('what an agent suggests is accepted or refused by the person, one by one', async t => {
  const doc = await openFile(t, '先受权再用\n\n这一部份\n\n没错\n');
  await drill(t, doc, 'typos');
  const accept = t.app.view.getByRole('button', { name: '接受这处修改' });
  await expect(accept.first()).toBeVisible({ timeout: 15_000 });
  expect(await doc.text()).toBe('先受权再用\n\n这一部份\n\n没错\n');
  await accept.first().click();
  await doc.is('先授权再用\n\n这一部份\n\n没错\n');
  await t.app.view.getByRole('button', { name: '拒绝' }).last().click();
  await expect(t.app.view.getByRole('button', { name: /^(接受|拒绝)/ })).toHaveCount(0);
  expect(await doc.text()).toBe('先授权再用\n\n这一部份\n\n没错\n');
});

test('an agent changing the paragraph being typed in takes no letter from it', async t => {
  const doc = await openFile(t, '第一段\n\n第二段\n');
  await drill(t, doc, 'focus');
  await t.app.feedback.view.css('[aria-label="允许"]').first().click();
  await doc.edit('第一段', 'end');
  await doc.type('我正在写');
  await expect(t.app.view.getByRole('button', { name: /^接受/ }).first()).toBeAttached({ timeout: 15_000 });
  await expect(doc.field).toBeFocused();
  await doc.type('还没写完');
  await doc.is('第一段我正在写还没写完\n\n第二段\n');
});

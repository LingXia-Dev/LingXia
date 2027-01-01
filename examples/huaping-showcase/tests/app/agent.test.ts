import { expect, test, type Fixture } from '@lingxia/test';
import { expectOnCard, isPhone, openBoard, openOwn, three } from './board';

test.configure({ app: 'huaping-showcase', timeout: 120_000, pageHealth: { blank: false, frameGap: false } });

/** What the page says came of the call. */
const said = async (t: Fixture, words: RegExp) => {
  const latest = t.app.view.testId('drill-latest');
  // On a phone the sheet steps aside when something is asked.
  const isAside = (await isPhone(t)) && !(await latest.count());
  if (isAside) await t.app.view.testId('drill-open').click();
  await expect(latest).toContainText(words);
  if (isAside) await t.app.view.getByRole('button', { name: '关闭' }).first().click();
};

test('what an agent suggests waits, and goes in or away as the person says', async t => {
  const board = await openBoard(t, three());
  const { view } = t.app;
  const run = async (id: string) => {
    if (!(await view.testId(`drill-${id}`).count())) await view.testId('drill-open').click();
    await view.testId(`drill-${id}`).click();
  };
  await run('suggest');
  const accept = view.testId('board-suggestion-accept');
  await expect(accept).toBeVisible({ timeout: 10_000 });
  await board.until(elements => elements.length === 3, 'the file has none of it yet');
  await accept.click();
  await board.until(elements => elements.some(({ type }) => type === 'stickynote'), 'taken, it is in the file');
  await board.undo();
  await expect(accept).toBeVisible();
  await view.testId('board-suggestion-reject').click();
  await expect(accept).toHaveCount(0);
  await board.until(elements => elements.length === 3, 'turned down, nothing is left of it');
});

test('several suggestions are gone through one by one, and taken all at once, which one undo takes back', async t => {
  const board = await openBoard(t, three());
  const { view } = t.app;
  for (let i = 0; i < 2; i++) {
    if (!(await view.testId('drill-suggest').count())) await view.testId('drill-open').click();
    await view.testId('drill-suggest').click();
    await expect(board.part('suggestion')).toBeVisible({ timeout: 10_000 });
    await expectOnCard(t, 'suggestion', ['suggestion-reject', 'suggestion-accept']);
  }
  const notice = board.part('suggestion');
  await expect(notice).toContainText('第 1 条，共 2 条');
  // The agent's panel beside it leaves a desktop's board too narrow for all the tools: they scroll, on one line.
  expect((await board.part('tool').boundingBox()).height).toBeLessThan(64);
  await board.part('suggestion-next').click();
  await expect(notice).toContainText('第 2 条，共 2 条');
  await board.part('suggestion-more').click();
  await view.getByRole('menuitem', { name: '全部接受' }).click();
  await board.until(elements => elements.filter(({ type }) => type === 'stickynote').length === 2, 'both are in');
  await expect(notice).toHaveCount(0);
  await board.undo();
  await board.until(elements => elements.length === 3, 'one undo takes both back');
  await expect(notice).toContainText('共 2 条');
  await board.part('suggestion-more').click();
  await view.getByRole('menuitem', { name: '全部拒绝' }).click();
  await expect(notice).toHaveCount(0);
  await board.until(elements => elements.length === 3, 'turned down, nothing of them is left');
});

test('an agent draws at once only when the person lets it, and one undo takes that back', async t => {
  const board = await openBoard(t, three());
  const { view, dialogs } = t.app;
  await view.testId('drill-open').click();
  await dialogs.answerNextModal({ confirm: false });
  await view.testId('drill-direct').click();
  await said(t, /你没有允许/);
  expect(await board.until(() => true, '')).toHaveLength(3);
  if (await isPhone(t)) await view.testId('drill-open').click();
  await dialogs.answerNextModal({ confirm: true });
  await view.testId('drill-direct').click();
  await board.until(elements => elements.length === 6, 'the note, its words and the arrow are there');
  if (await isPhone(t)) await view.testId('drill-open').click();
  await dialogs.answerNextModal({ confirm: true });
  await view.testId('drill-undo').click();
  await board.until(elements => elements.length === 3, 'it took back its own');
});

test('what an agent drew at once is taken back by the person', async t => {
  const board = await openBoard(t, three());
  const { view, dialogs } = t.app;
  await view.testId('drill-open').click();
  await dialogs.answerNextModal({ confirm: true });
  await view.testId('drill-direct').click();
  await board.until(elements => elements.length === 6, 'the note, its words and the arrow are there');
  await board.part('agent-undo').click();
  await board.until(elements => elements.length === 3, 'all of it is gone');
  await expect(board.part('agent')).toHaveCount(0);
});

test('an agent that waits hears the answer', async t => {
  await openBoard(t, three());
  const { view } = t.app;
  await view.testId('drill-open').click();
  await view.testId('drill-outcome').click();
  await said(t, /在等你的回答/);
  await view.testId('board-suggestion-accept').click();
  await said(t, /已收到：你接受了全部建议/);
});

test('an agent hears which change the person left out', async t => {
  const board = await openBoard(t, three());
  const { view } = t.app;
  await view.testId('drill-open').click();
  await view.testId('drill-outcome').click();
  await board.part('review-each').click();
  await board.part('review-next').click();
  await board.part('review-keep').click();
  await board.part('review-finish').click();
  await board.part('suggestion-reject').click();
  await said(t, /已收到：你接受了部分建议。\s*未接受的元素：.+/);
  await board.until(elements => elements.some(item => item.type === 'stickynote') && !elements.some(item => item.type === 'arrow'), 'only the note was accepted');
});

test('in the list a suggestion that waits is not unsaved work', async t => {
  const { view } = t.app;
  await openOwn(t, 'ideas');
  await view.testId('drill-open').click();
  await view.testId('drill-suggest').click();
  const reject = view.testId('board-suggestion-reject');
  await expect(reject).toBeVisible({ timeout: 10_000 });
  await view.testId('back').click();
  await expect(view.testId('suggested-ideas')).toHaveCount(1);
  await expect(view.testId('unsaved-ideas')).toHaveCount(0);
  await openOwn(t, 'ideas');
  await reject.click();
  await view.testId('back').click();
  await expect(view.testId('suggested-ideas')).toHaveCount(0);
});

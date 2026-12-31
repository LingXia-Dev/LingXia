import { expect, test } from '@lingxia/test';
import { byId, openBoard, still, three } from './board';

test.configure({ app: 'huaping-showcase', timeout: 120_000, pageHealth: { blank: false, frameGap: false } });

test('a link is completed, refused with a reason, opened from the menu and taken off', async t => {
  const board = await openBoard(t, three());
  const { view, dialogs } = t.app;
  await board.tap([60, 40]);
  await board.menu('link');
  await board.part('link-field').fill('看这里');
  await board.part('link-done').click();
  await expect(board.part('link')).toContainText('这不是网址或邮箱地址');
  await board.part('link-field').fill('example.com/plan');
  await board.part('link-done').click();
  await expect(board.part('link-field')).toHaveCount(0);
  expect(byId(await board.until(elements => byId(elements, 'a').link !== null, 'the link is in the file'), 'a').link).toBe('https://example.com/plan');
  await dialogs.answerNextModal({ confirm: false });
  await board.menu('openLink');
  await expect.poll(async () => (await dialogs.modals()).map(({ message }) => message)).toEqual(['https://example.com/plan']);
  await board.menu('link');
  await board.part('link-remove').click();
  await board.until(elements => byId(elements, 'a').link === null, 'it is gone');
});

test('on a board that is only read, a press on a shape with a link asks to open it', async t => {
  const { view, dialogs } = t.app;
  const board = await openBoard(t, { ...three(), elements: three().elements.map(element => (element.id === 'a' ? { ...element, link: 'https://example.com/plan' } : element)) });
  await view.getByRole('radio', { name: '查看' }).first().click();
  await expect(board.part('tool')).toHaveCount(0);
  await still(t);
  await dialogs.answerNextModal({ confirm: false });
  const { x, y, width, height } = await board.part('a').boundingBox();
  await view.tap([x + width / 2, y + height / 2]);
  await expect.poll(async () => (await dialogs.modals()).map(({ message }) => message)).toEqual(['https://example.com/plan']);
});

for (const mode of ['read', 'edit'] as const)
  test(`a page opens at the element it is given, to ${mode}`, async t => {
    const { view } = t.app;
    // One of 3,000 elements: with all of them in sight its words could not be read.
    await t.app.nav.reset({ page: 'board', params: { board: 'large', mode, at: 's777' } });
    const target = view.testId('board-s777');
    await expect(target).toBeInViewport({ timeout: 20_000 });
    await still(t);
    const [one, page] = [await target.boundingBox(), await view.testId('board').boundingBox()];
    expect(one.width).toBeGreaterThan(70);
    expect(Math.abs(one.x + one.width / 2 - (page.x + page.width / 2))).toBeLessThan(page.width / 4);
    expect(Math.abs(one.y + one.height / 2 - (page.y + page.height / 2))).toBeLessThan(page.height / 4);
  });

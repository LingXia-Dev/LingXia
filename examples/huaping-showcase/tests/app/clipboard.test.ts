import { expect, test } from '@lingxia/test';
import { sketch } from '@liulidesign/huaping/schema';
import { byId, canReadClipboard, isTouch, openBoard, pair, three } from './board';

test.configure({ app: 'huaping-showcase', timeout: 120_000, pageHealth: { blank: false, frameGap: false } });

test('shapes copied on one board are pasted on another, with the arrow between them', async t => {
  // The third keeps the middle of the board, where the menu opens, clear of the arrow.
  const from = await openBoard(t, sketch(pair()).shape('low', 'ellipse', [180, 360, 180, 100]).drawing());
  await from.boardMenu([270, 230], 'selectAll');
  await from.menu('copy');
  const to = await openBoard(t, three());
  await to.boardMenu([60, 230], 'paste');
  const all = await to.until(elements => elements.length === 9, 'the shapes, their labels and the arrow are there');
  const arrow = all.find(({ type }) => type === 'arrow') as unknown as { startBinding: { elementId: string }; endBinding: { elementId: string } };
  const made = all.slice(3).filter(({ type }) => type === 'rectangle').map(({ id }) => id);
  expect([arrow.startBinding.elementId, arrow.endBinding.elementId].sort()).toEqual([...made].sort());
  expect(made).not.toContain('one');
  await to.undo();
  await to.until(elements => elements.length === 3, 'one undo takes all of it back');
});

test('cut leaves nothing behind, and pasting brings it back', async t => {
  const board = await openBoard(t, three());
  await board.tap([260, 100]);
  await board.menu('cut');
  await board.until(elements => elements.length === 2, 'it is gone');
  await board.boardMenu([60, 230], 'paste');
  await board.until(elements => elements.length === 3 && elements.some(({ type }) => type === 'ellipse'), 'it is back');
});

test('words from another app become a text', async t => {
  if (!(await canReadClipboard(t))) t.skip('the app may not read the clipboard here');
  const board = await openBoard(t, three());
  await t.app.logic.eval(({ lx }) => lx.clipboard.writeText('从别处来的一句话'));
  await board.boardMenu([60, 230], 'paste');
  const all = await board.until(elements => elements.length === 4, 'the text is there');
  expect((all.find(({ type }) => type === 'text') as unknown as { originalText: string }).originalText).toBe('从别处来的一句话');
});

test('a copied look goes on another shape', async t => {
  const board = await openBoard(t, three());
  await board.tap([60, 40]);
  await board.style('fill-pink');
  await board.until(elements => byId(elements, 'a').backgroundColor === '#ffc9c9', 'it is pink');
  await board.menu('copyStyle');
  await board.tap([260, 100]);
  await board.menu('pasteStyle');
  await board.until(elements => byId(elements, 'b').backgroundColor === '#ffc9c9', 'so is the other one');
});

test('rows of a spreadsheet and the text of a flowchart are pasted as shapes, and one undo leaves the words', async t => {
  if (!(await canReadClipboard(t))) t.skip('the app may not read the clipboard here');
  const board = await openBoard(t);
  const paste = async (text: string) => {
    await t.app.logic.eval(({ lx }, words) => lx.clipboard.writeText(words), text);
    await board.boardMenu([60, 230], 'paste');
  };
  await paste('名称\t天数\n草稿\t2');
  await board.until(elements => elements.filter(({ type }) => type === 'rectangle').length === 4, 'four cells');
  await board.undo();
  await board.until(elements => elements.length === 1 && elements[0].type === 'text', 'the words');
  await board.undo();
  await board.until(elements => !elements.length, 'nothing');
  await paste('flowchart TD\n  A[下单] --> B{有货吗?}\n  B -->|有| C[发货]\n  B -->|没有| D[等待]\n  D --> B');
  const all = await board.until(elements => elements.filter(({ type }) => type === 'arrow').length === 4, 'four arrows');
  expect(all.filter(({ type }) => type === 'arrow').every(arrow => (arrow as unknown as { endBinding: unknown }).endBinding)).toBe(true);
  await board.undo();
  await board.until(elements => elements.length === 1 && elements[0].type === 'text', 'its words');
});

test('the text of a sequence diagram is pasted as participants and messages, and one undo leaves the words', async t => {
  if (!(await canReadClipboard(t))) t.skip('the app may not read the clipboard here');
  const board = await openBoard(t);
  await t.app.logic.eval(({ lx }) => lx.clipboard.writeText('sequenceDiagram\n  actor 用户\n  用户->>+服务: 登录\n  服务->>服务: 核对密码\n  alt 正确\n    服务-->>-用户: 欢迎\n  else 错误\n    服务--x用户: 请重试\n  end\n  Note over 用户,服务: 每天一次'));
  await board.boardMenu([60, 230], 'paste');
  const all = await board.until(elements => elements.filter(({ type }) => type === 'arrow').length === 4, 'four messages');
  expect(all.filter(({ type }) => type === 'ellipse').length).toBe(1);
  expect(all.filter(({ type }) => type === 'arrow').every(arrow => (arrow as unknown as { endBinding: unknown }).endBinding)).toBe(true);
  await board.undo();
  await board.until(elements => elements.length === 1 && elements[0].type === 'text', 'its words');
});

test('the keys of a desktop copy and cut as the menu does', async t => {
  if (await isTouch(t)) t.skip('needs a hardware keyboard');
  const board = await openBoard(t, three());
  await board.tap([60, 40]);
  await board.key('Mod+C');
  // A test cannot press the key for pasting: the system hands over what is pasted.
  await board.boardMenu([60, 230], 'paste');
  await board.until(elements => elements.length === 4, 'there is a copy');
  await board.key('Mod+X');
  await board.until(elements => elements.length === 3, 'it is cut');
  await board.boardMenu([60, 230], 'paste');
  await board.until(elements => elements.length === 4, 'and pasted again');
});

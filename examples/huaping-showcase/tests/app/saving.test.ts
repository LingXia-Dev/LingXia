import { expect, test } from '@lingxia/test';
import { parseDrawing, sketch } from '@liulidesign/huaping/schema';
import { dropFile, expectOnCard, idsOf, isTouch, openBoard, openOwn, pair, still, three } from './board';

test.configure({ app: 'huaping-showcase', timeout: 120_000, pageHealth: { blank: false, frameGap: false } });

test('what the board does not know stays in the file when something else is changed', async t => {
  const board = await openBoard(t, pair());
  await board.leave();
  const file = JSON.parse(await board.file());
  file.elements[0].customData = { task: 'T-12' };
  file.elements[0].somethingNew = { deep: [1, 2] };
  file.elements.push({ ...file.elements[1], id: 'unknown', type: 'hologram', index: 'a9', boundElements: [], x: 900 });
  file.appState = { ...file.appState, gridSize: 20, theme: 'dark' };
  file.later = 'kept';
  await t.app.logic.eval(async ({ lx }, body, was) => {
    for (const handle of await lx.fs.handles()) {
      // A run that was stopped may have left one whose file is gone.
      const read = await handle.readText().catch(() => null);
      if (read?.text === was) await handle.write(body, { baseVersion: read.version });
    }
  }, JSON.stringify(file), await board.file());
  await board.openAgain();
  await board.move([390, 20], [390, 160]);
  await expect.poll(async () => JSON.parse(await board.file()).elements.find((each: { id: string }) => each.id === 'two').y > 100, { timeout: 12_000 }).toBe(true);
  const now = JSON.parse(await board.file());
  expect(now.later).toBe('kept');
  expect([now.appState.gridSize, now.appState.theme]).toEqual([20, 'dark']);
  const { customData, somethingNew } = now.elements.find((each: { id: string }) => each.id === file.elements[0].id);
  expect({ customData, somethingNew }).toEqual({ customData: { task: 'T-12' }, somethingNew: { deep: [1, 2] } });
  expect(now.elements.find((each: { id: string }) => each.id === 'unknown')).toEqual(file.elements[file.elements.length - 1]);
});

test('leaving at once with something just drawn loses none of it', async t => {
  const board = await openBoard(t, three());
  await board.tool('rectangle');
  await board.drag([40, 180], [160, 260]);
  await board.leave();
  await board.until(elements => elements.length === 4, 'it is in the file');
});

test('what another app wrote meanwhile is there on coming back, and an edit after it keeps both', async t => {
  const board = await openBoard(t, three());
  await board.leave();
  await board.write(sketch(three()).shape('theirs', 'rectangle', [0, 200, 120, 80]).drawing());
  await board.openAgain();
  await expect(board.part('theirs')).toBeAttached();
  await board.tap([60, 40]);
  await board.part('selection-delete').click();
  const all = await board.until(elements => !elements.some(({ id }) => id === 'a'), 'the edit is in the file');
  expect(all.map(({ id }) => id)).toEqual(['b', 'c', 'theirs']);
});

test('something is drawn on a file another app has written since: nothing is lost, and the person keeps mine or puts it in a file of its own', async t => {
  const theirs = sketch(three()).shape('theirs', 'rectangle', [300, 260, 120, 80]).drawing();
  const board = await openBoard(t, three());
  await board.write(theirs);
  await board.tool('rectangle');
  await board.drag([40, 180], [160, 260]);
  await expect(board.part('conflict-mine')).toBeVisible({ timeout: 15_000 });
  // Until they answer, the file is as the other app left it.
  expect(idsOf(await board.until(() => true, ''))).toEqual(['a', 'b', 'c', 'theirs']);
  await board.part('conflict-mine').click();
  await t.app.view.getByRole('alertdialog').getByRole('button', { name: '保留我的版本' }).click();
  expect(idsOf(await board.until(elements => !elements.some(({ id }) => id === 'theirs'), 'the own version is in the file'))).toEqual(['a', 'b', 'c', 'own']);

  await board.write(theirs);
  await board.tool('ellipse');
  await board.drag([40, 300], [160, 380]);
  await expect(board.part('conflict-copy')).toBeVisible({ timeout: 15_000 });
  await expectOnCard(t, 'conflict', ['conflict-mine', 'conflict-theirs', 'conflict-copy']);
  const { dataDir } = await t.app.info();
  t.defer(() => dropFile(t, 'copy-of-mine.excalidraw'));
  await t.app.system.answer('pick.saveFile', { files: [`${dataDir.replace(/[\\/]+$/, '')}/copy-of-mine.excalidraw`] });
  await board.part('conflict-copy').click();
  await expect(board.part('theirs')).toBeAttached();
  const copy = parseDrawing(await t.app.logic.eval(({ lx }) => lx.fs.file('lx://userdata/copy-of-mine.excalidraw').text())).drawing!;
  expect(idsOf(copy.elements.filter(({ isDeleted }) => !isDeleted))).toEqual(['a', 'b', 'c', 'own', 'own']);
  expect(idsOf(await board.until(() => true, ''))).toEqual(['a', 'b', 'c', 'theirs']);
});

test('a board saved by hand says so, saves at the button, and asks when the server has a newer one', async t => {
  await openOwn(t, 'team-plan');
  const { view } = t.app;
  const part = (id: string) => view.testId(`board-${id}`);
  const takeTheirs = async () => {
    await part('conflict-theirs').click();
    await view.getByRole('alertdialog').getByRole('button', { name: '使用另一版本' }).click();
    await expect(view.testId('saved')).toHaveText('已保存');
  };
  // A run that was stopped may have left its own version, which is kept until someone answers.
  if (await part('conflict-copy').count()) await takeTheirs();
  await part('tool-select').click();
  const { x, y, width, height } = await part('w1').boundingBox();
  await view.tap([x + width / 2, y + 6]);
  await part('selection-duplicate').click();
  await expect(view.testId('saved')).toHaveText('未保存');
  await part('save').click();
  await expect(view.testId('saved')).toHaveText('已保存');
  await part('selection-duplicate').click();
  await view.testId('drill-open').click();
  await view.testId('drill-conflict').click();
  await part('save').click();
  await expect(part('conflict-copy')).toBeVisible();
  await takeTheirs();
  await expect(view.getByRole('option', { name: /第三周：发布/ })).toBeAttached();
});

test('the key for saving saves a board that is saved by hand', async t => {
  if (await isTouch(t)) t.skip('needs a hardware keyboard');
  await openOwn(t, 'team-plan');
  const { view } = t.app;
  const part = (id: string) => view.testId(`board-${id}`);
  const { x, y, width } = await part('w1').boundingBox();
  await view.tap([x + width / 2, y + 6]);
  await part('selection-duplicate').click();
  await expect(view.testId('saved')).toHaveText('未保存');
  await part('keys').press('Mod+S');
  await expect(view.testId('saved')).toHaveText('已保存');
  await part('selection-delete').click();
  await part('keys').press('Mod+S');
  await expect(view.testId('saved')).toHaveText('已保存');
});

test('a save that the server refuses loses nothing, says so, and goes through on another try', async t => {
  await openOwn(t, 'team-plan');
  const { view } = t.app;
  const part = (id: string) => view.testId(`board-${id}`);
  const notes = () => view.getByRole('option', { name: /第一周/ });
  const was = await notes().count();
  await view.testId('drill-open').click();
  await view.testId('drill-offline').click();
  await part('tool-select').click();
  const { x, y, width } = await part('w1').boundingBox();
  await view.tap([x + width / 2, y + 6]);
  await part('selection-duplicate').click();
  await part('save').click();
  await expect(part('save-failed')).toBeVisible();
  await expect(view.testId('saved')).toHaveText('没有保存');
  await expect(notes()).toHaveCount(was + 1);
  await part('save-again').click();
  await expect(view.testId('saved')).toHaveText('已保存');
  await expect(part('save-failed')).toHaveCount(0);
  await part('selection-delete').click();
  await part('save').click();
  await expect(view.testId('saved')).toHaveText('已保存');
});

test('a new board is kept on the device and in the list until it is deleted', async t => {
  const { view } = t.app;
  await t.app.nav.reset({ page: 'home' });
  await view.testId('new-board').click();
  await expect(view.testId('board-surface')).toBeVisible();
  await still(t);
  const title = await view.getByRole('heading').first().textContent();
  await view.testId('board-tool-pen').click();
  await view.scrub(view.testId('board-surface'), { from: [80, 200], to: [240, 280] });
  await expect(view.getByRole('option', { name: '笔迹' })).toBeAttached();
  await expect(view.testId('saved')).toHaveText('已保存');
  await view.testId('back').click();
  const card = view.getByRole('button', { name: title! }).first();
  await expect(card).toBeVisible();
  await card.click();
  await expect(view.getByRole('option', { name: '笔迹' })).toBeAttached({ timeout: 10_000 });
  await view.testId('back').click();
  await view.getByRole('button', { name: `重命名 ${title}` }).click();
  const name = `${title}（改）`;
  await view.testId('rename-name').fill(name);
  await view.testId('rename-save').click();
  const renamed = view.getByRole('button', { name }).first();
  await expect(renamed).toBeVisible();
  await renamed.click();
  await expect(view.getByRole('heading').first()).toHaveText(name);
  await view.testId('back').click();
  await t.app.dialogs.answerNextModal({ confirm: true });
  await view.getByRole('button', { name: `删除 ${name}` }).click();
  await expect(renamed).toHaveCount(0);
});

test('a board whose record on the device is gone while it is drawn on keeps all of it', async t => {
  const { view } = t.app;
  await t.app.nav.reset({ page: 'home' });
  await view.testId('new-board').click();
  await expect(view.testId('board-surface')).toBeVisible();
  await still(t);
  const title = await view.getByRole('heading').first().textContent();
  const strokes = view.getByRole('option', { name: '笔迹' });
  const draw = async (y: number) => {
    await view.testId('board-tool-pen').click();
    await view.scrub(view.testId('board-surface'), { from: [80, y], to: [240, y + 60] });
  };
  await draw(200);
  await expect(strokes).toHaveCount(1);
  // The record is written a moment after the stroke is there.
  const takeAway = () => t.app.logic.eval(async ({ lx }, name) => {
    const own = (await lx.storage.get('huaping-showcase:boards')) as unknown as readonly { key: string; title: string }[];
    const key = `board/${own.find(({ title }) => title === name)!.key}`;
    const isThere = Boolean(await lx.storage.get(key));
    if (isThere) await lx.storage.delete(key);
    return isThere;
  }, title!);
  await expect.poll(takeAway, { timeout: 12_000 }).toBe(true);
  await draw(320);
  await view.testId('board-conflict-mine').click();
  await view.getByRole('alertdialog').getByRole('button', { name: '保留我的版本' }).click();
  await expect(view.testId('saved')).toHaveText('已保存');
  await view.testId('back').click();
  await view.getByRole('button', { name: title! }).first().click();
  await expect(strokes).toHaveCount(2);
  await view.testId('back').click();
  await t.app.dialogs.answerNextModal({ confirm: true });
  await view.getByRole('button', { name: `删除 ${title}` }).click();
});

test('a file that is no drawing is not opened, and stays as it is', { expectErrors: [/could not be opened/] }, async t => {
  const { view } = t.app;
  const name = 'e2e-broken.excalidraw';
  t.defer(() => dropFile(t, name));
  const broken = '{"type":"excalidraw","elements":[{"id":"a"';
  await t.app.logic.eval(({ lx }, at, body) => lx.fs.write(`lx://userdata/${at}`, body), name, broken);
  await t.app.nav.reset({ page: 'home' });
  await t.app.system.answer('pick.file.readwrite', { files: [`${(await t.app.info()).dataDir.replace(/[\\/]+$/, '')}/${name}`] });
  await view.testId('open-file').click();
  await expect(view.testId('opening')).toHaveText('无法打开画板');
  await expect(view.testId('board-surface')).toHaveCount(0);
  await view.testId('back').click();
  await expect(view.testId('open-file')).toBeVisible();
  expect(await t.app.logic.eval(({ lx }, at) => lx.fs.file(`lx://userdata/${at}`).text(), name)).toBe(broken);
});

test('a file that is out of reach and picked again goes on with what was not saved in it', async t => {
  const board = await openBoard(t, three());
  await board.tool('rectangle');
  await board.drag([40, 180], [160, 260]);
  await board.until(elements => elements.length === 4, 'it is in the file');
  await t.app.logic.eval(async ({ lx }, name) => { for (const handle of await lx.fs.handles()) if (handle.name === name) await handle.forget(); }, board.name);
  await board.part('selection-duplicate').click();
  const reopen = t.app.view.testId('reopen-file');
  await expect(reopen).toBeVisible({ timeout: 20_000 });
  await t.app.system.answer('pick.file.readwrite', { files: [`${(await t.app.info()).dataDir.replace(/[\\/]+$/, '')}/${board.name}`] });
  await reopen.click();
  await expect(reopen).toHaveCount(0);
  expect(idsOf(await board.until(elements => elements.length === 5, 'the copy is in the file'))).toEqual(['a', 'b', 'c', 'own', 'own']);
  await expect(t.app.view.testId('saved')).toHaveText('已保存');
  // The list has it once, by the handle it has now.
  await board.leave();
  await expect(t.app.view.testId(`recent-${board.name}`)).toHaveCount(1);
  await board.openAgain();
  await expect(board.part('a')).toBeAttached();
});

test('a forgotten handle offers to pick the file again', async t => {
  const board = await openBoard(t, three());
  await board.leave();
  const id = await t.app.logic.eval(async ({ lx }, name) => {
    const handle = (await lx.fs.handles()).find(file => file.name === name)!;
    await handle.forget();
    return handle.id;
  }, board.name);
  await t.app.nav.reset({ page: 'board', params: { board: `file:${id}` } });
  const reopen = t.app.view.testId('reopen-file');
  await expect(reopen).toBeVisible();
  await t.app.system.answer('pick.file.readwrite', { cancel: true });
  await reopen.click();
  await expect(reopen).toBeVisible();
  const path = `${(await t.app.info()).dataDir.replace(/[\\/]+$/, '')}/${board.name}`;
  await t.app.system.answer('pick.file.readwrite', { files: [path] });
  await reopen.click();
  await expect(reopen).toHaveCount(0);
  await expect(board.part('a')).toBeVisible();
  await expect(t.app.view.testId('saved')).toHaveText('已保存');
});

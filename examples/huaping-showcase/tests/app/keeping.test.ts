import { expect, type Fixture, test } from '@lingxia/test';
import { dropFile, expectOnCard, idsOf, openBoard, openOwn, three } from './board';

test.configure({ app: 'huaping-showcase', timeout: 120_000, pageHealth: { blank: false, frameGap: false } });

/** Duplicates a step of the team's plan, which only its button saves, and goes back to the list. */
async function leaveUnsaved(t: Fixture): Promise<number> {
  await openOwn(t, 'team-plan');
  const { view } = t.app;
  const part = (id: string) => view.testId(`board-${id}`);
  const was = await firstWeeks(t).count();
  await part('tool-select').click();
  const { x, y, width } = await part('w1').boundingBox();
  await view.tap([x + width / 2, y + 6]);
  await part('selection-duplicate').click();
  await expect(view.testId('saved')).toHaveText('未保存');
  await view.testId('back').click();
  await expect(view.testId('unsaved-team-plan')).toHaveCount(1);
  return was;
}
const firstWeeks = (t: Fixture) => t.app.view.getByRole('option', { name: /第一周/ });
const save = async (t: Fixture) => {
  await t.app.view.testId('board-save').click();
  await expect(t.app.view.testId('saved')).toHaveText('已保存');
};

test('an unsaved board that is left is marked in the list, and is there to be saved', async t => {
  const was = await leaveUnsaved(t);
  await openOwn(t, 'team-plan');
  await expect(firstWeeks(t)).toHaveCount(was + 1);
  await save(t);
});

/** Starts the app anew, which only a run with `--profile empty` can. */
async function restart(t: Fixture): Promise<void> {
  const isDone = await t.app.profile.checkpoint().then(() => true, (error: { code?: string }) => {
    if (error.code === 'E_PROFILE_NOT_ISOLATED') return false;
    throw error;
  });
  if (!isDone) t.skip('needs `--profile empty`');
}

test('what was just drawn, and words still being typed, are there after a restart of the app', async t => {
  await restart(t);
  const board = await openBoard(t, three());
  await board.tool('rectangle');
  await board.drag([40, 180], [160, 260]);
  await board.doubleTap([60, 40]);
  await board.words.type('没写完');
  await restart(t);
  const all = await board.until(elements => elements.length === 5, 'the shape and the words are in the file');
  expect(all.some(element => element.type === 'text' && element.originalText === '没写完')).toBe(true);
  await board.openAgain();
  await expect(board.part('a')).toBeAttached();
});

test('after a restart of the app the draft of an unsaved board is there to be kept and saved', async t => {
  await restart(t);
  const was = await leaveUnsaved(t);
  await restart(t);
  await openOwn(t, 'team-plan');
  await expect(firstWeeks(t)).toHaveCount(was + 1);
  await t.app.view.testId('board-restored-keep').click();
  await expect(t.app.view.testId('board-restored')).toHaveCount(0);
  await save(t);
});

test('a file that is deleted meanwhile is said to be gone, and what is on the board is saved elsewhere', async t => {
  const board = await openBoard(t, three());
  await board.tool('rectangle');
  await board.drag([40, 180], [160, 260]);
  await board.until(elements => elements.length === 4, 'it is in the file');
  await board.remove();
  await board.part('selection-duplicate').click();
  await expect(board.part('file-missing')).toBeVisible({ timeout: 20_000 });
  await expectOnCard(t, 'file-missing', ['save-copy', 'look-again']);
  const { dataDir } = await t.app.info();
  await t.app.system.answer('pick.saveFile', { files: [`${dataDir.replace(/[\\/]+$/, '')}/rescued.excalidraw`] });
  t.defer(() => dropFile(t, 'rescued.excalidraw'));
  await board.part('save-copy').click();
  await expect.poll(() => t.app.logic.eval(({ lx }) => lx.fs.exists('lx://userdata/rescued.excalidraw')), { timeout: 15_000 }).toBe(true);
  expect(idsOf(await board.read('lx://userdata/rescued.excalidraw'))).toEqual(['a', 'b', 'c', 'own', 'own']);
});

test('the board is saved as a picture, which is a PNG with something in it', async t => {
  const board = await openBoard(t, three());
  const { dataDir } = await t.app.info();
  await t.app.system.answer('pick.saveFile', { files: [`${dataDir.replace(/[\\/]+$/, '')}/board.png`] });
  t.defer(() => dropFile(t, 'board.png'));
  await board.boardMenu([60, 230], 'savePicture');
  await expect(board.part('export-preview')).toBeVisible();
  await t.app.view.getByRole('radio', { name: 'PNG' }).click();
  await board.part('export-save').click();
  const head = () => t.app.logic.eval(async ({ lx }) => {
    if (!(await lx.fs.exists('lx://userdata/board.png'))) return [];
    const bytes = new Uint8Array(await lx.fs.file('lx://userdata/board.png').bytes());
    const wide = new DataView(bytes.buffer, bytes.byteOffset);
    return [String.fromCharCode(...bytes.subarray(1, 4)), wide.getUint32(16) > 1000, wide.getUint32(20) > 400, bytes.length > 4000];
  });
  await expect.poll(head, { timeout: 20_000 }).toEqual(['PNG', true, true, true]);
});

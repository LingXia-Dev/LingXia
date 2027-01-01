import { expect, test } from '@lingxia/test';
import { byId, dropFile, isNear, isTouch, openBoard, still, three } from './board';

test.configure({ app: 'huaping-showcase', timeout: 120_000, pageHealth: { blank: false, frameGap: false } });

/** 120 by 60 pixels. */
const PICTURE = 'iVBORw0KGgoAAAANSUhEUgAAAHgAAAA8CAIAAAAiz+n/AAABm0lEQVR42u3YEVNmcRiG8T5OEATBQrAQLARBsHNPEAQLQRBcECwEC0EQBEEQBEEQBMFCcEMQBEEQBAt9iIUz7+zbnPMBdprrA5yZ6/97jjzPwiJZIstkhXwhq+QrWSPf6DrdoJv0O92i23SH/iC7ZI/sE8gB+UkOyS96RI/pCT2lZ/ScXtBLckWuyQ25JXfkN7knpQ/0kT7RZ/pCX+kb/UPeyVRV1+hUVXbIVFUP6VRVLshUVe/pVFXeyFRVV+lUVbbIuGpBaKGFFlpooYUWWuhPBt0lukxX6MePs042yCb5+HF36R7dp9ADOntSjsgxOSGn5IzMntQrek1v6C29o7Mn5YE8kifyTF7I7El9p1NVw/jHVcP4x1XD+MdVw/jHVcP4x1XD+MdV8z/lfNX8T/mvSmihhRZaaKGFFlrozwbtwuJmKLTQQgsttNBCCy2092g3Q6GFFlpooYUWWmihvUe7GQottNBCCy200EIL7T3azVBooYUWWmihhRZaaO/RLixuhkILLbTQQgsttNDeo11Y3AyFFlro/wz6LwDkKMZzScp9AAAAAElFTkSuQmCC';

test('a picture goes in with its bytes, is cropped, and is there again after a restart of the board', async t => {
  const board = await openBoard(t, three());
  const path = `${(await t.app.info()).dataDir.replace(/[\\\\/]+$/, '')}/e2e-picture.png`;
  await t.app.logic.eval(({ lx }, base64) => lx.fs.write('lx://userdata/e2e-picture.png', Uint8Array.from(atob(base64), each => each.charCodeAt(0))), PICTURE);
  t.defer(() => dropFile(t, 'e2e-picture.png'));
  await t.app.system.answer('pick.media', { files: [path] });
  await board.tool('image');
  const all = await board.until(elements => elements.some(({ type }) => type === 'image'), 'the picture is there');
  const { id, fileId } = all.find(({ type }) => type === 'image') as unknown as { id: string; fileId: string };
  const { files } = JSON.parse(await board.file());
  expect(files[fileId].dataURL).toMatch(/^data:image\/png;base64,/);
  // A picture that was just put in is picked; its right edge goes to its middle.
  await board.part('selection-crop').click();
  const placed = byId(all, id);
  await board.drag([placed.x + placed.width, placed.y + placed.height / 2], [placed.x + placed.width / 2, placed.y + placed.height / 2]);
  if (await isTouch(t)) await board.part('done').click();
  else await board.key('Enter');
  const cropped = byId(await board.until(elements => byId(elements, id).width < placed.width * 0.7, 'half of it is left'), id) as unknown as { height: number; crop: { width: number; naturalWidth: number } };
  expect(isNear(cropped.height, placed.height)).toBe(true);
  expect(cropped.crop.width).toBeLessThan(cropped.crop.naturalWidth * 0.7);
  await board.openAgain();
  await expect(board.part(id)).toBeAttached();
  expect((byId(await board.until(() => true, ''), id) as unknown as { fileId: string }).fileId).toBe(fileId);
  await expect(board.part('pictures-missing')).toHaveCount(0);
});

test('a picker that is left puts nothing in, and the hand is back at Select', async t => {
  const board = await openBoard(t, three());
  await t.app.system.answer('pick.media', { cancel: true });
  await board.tool('image');
  await expect(board.part('tool-select')).toHaveAttribute('aria-pressed', 'true');
  await still(t);
  expect(await board.until(() => true, '')).toHaveLength(3);
  await expect(board.part('undo')).toBeDisabled();
});

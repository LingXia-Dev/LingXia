import { expect, test } from '@lingxia/test';
import { isPhone, openFile } from './editor';

test.configure({ app: 'jinshu-showcase', timeout: 90_000, pageHealth: { blank: false, frameGap: false } });

test('a picture is deleted and brought back', async t => {
  const file = '开头\n\n![一张图](public/photos/photo-1.png)\n\n结尾\n';
  const doc = await openFile(t, file);
  const picture = t.app.view.getByRole('button', { name: (await isPhone(t)) ? '图片：一张图' : '一张图' }).first();
  await picture.click();
  await doc.press('删除');
  await doc.is('开头\n\n结尾\n');
  await doc.press('撤销');
  await doc.is(file);
});

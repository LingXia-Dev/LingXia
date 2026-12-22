import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, writeFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { render } from '@lingxia/view/testing/wire';

async function withPage(source, run) {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-drop-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), source);
    await run(join(root, 'page.tsx'));
  } finally { await rm(root, { recursive: true, force: true }); }
}

const page = `import { useLocal } from '@lingxia/view';
export function render() {
  const over = useLocal(false), seen = useLocal('');
  return <view data-testid="zone" aria-label="Attachments" style={{ backgroundColor: over.value ? '#ff0000' : '#00ff00' }}
    onDropOver={event => over.set(event.over)}
    onDrop={event => seen.set(JSON.stringify({ files: event.files, omitted: event.omitted, stamped: event.timeStamp > 0, frozen: Object.isFrozen(event.files[0]) }))}>
    <text data-testid="seen">{seen.value}</text>
  </view>;
}
`;

test('onDrop hears the copied files and onDropOver the drag coming and going', () => withPage(page, async file => {
  const screen = await render(file, { now: 1_000 });
  const zone = () => screen.getByTestId('zone');
  const seen = () => JSON.parse(screen.getByTestId('seen').children[0]?.text ?? screen.getByTestId('seen').text);
  const plain = zone().props.background;
  screen.dragOver(zone());
  assert.notDeepEqual(zone().props.background, plain, 'the drag lights the target');
  screen.dragOver(zone(), false);
  assert.deepEqual(zone().props.background, plain);
  screen.drop(zone(), ['Invoice.pdf', { name: 'photo.png', size: 2048, path: 'lx://temp/abc' }], { omitted: true });
  assert.deepEqual(zone().props.background, plain, 'a drop ends the drag');
  const { files, omitted, stamped, frozen } = seen();
  assert.deepEqual(files[1], { path: 'lx://temp/abc', type: 'image/png', name: 'photo.png', size: 2048 });
  assert.equal(files[0].type, 'application/pdf');
  assert.match(files[0].path, /^lx:\/\/temp\//);
  assert.deepEqual([omitted, stamped, frozen], [['files'], true, true]);
}));

test('onDrop belongs to a view and takes a function; onDropOver needs onDrop', async () => {
  await withPage(`export function render() { return <button aria-label="x" onClick={() => {}} {...{ onDrop: () => {} } as never} />; }`, async file => {
    await assert.rejects(render(file), /onDrop/);
  });
  await withPage(`export function render() { return <view onDrop={'no' as never} />; }`, async file => {
    await assert.rejects(render(file), /VIEW_PROP: onDrop takes a function/);
  });
  await withPage(`export function render() { return <view onDropOver={() => {}} />; }`, async file => {
    await assert.rejects(render(file), /onDropOver needs onDrop/);
  });
});

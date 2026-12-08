import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderExample, renderPage } from '../testing/harness.mjs';

test('Documents: the button is named by the field and its words; the files are a list with their state in words', async () => {
  const screen = await renderExample('FileInput/FileInput', 'Documents');
  const pick = screen.getByTestId('documents');
  assert.deepEqual([pick.tag, pick.props.ariaLabel], ['button', 'Documents: Choose files']);
  const list = screen.getByTestId('documents-files');
  assert.deepEqual([list.props.role, list.props.ariaLabel, list.children.length], ['list', 'Documents', 3]);
  screen.getByText('Too large: 25 MB at most');
  const ring = screen.getByTestId('documents-meter').children.find(node => node.props.role === 'progressbar');
  assert.deepEqual([ring.props.ariaLabel, ring.props.ariaValueNow], ['Uploading Meter reading, November.jpg', 64]);
  assert.equal(screen.getByTestId('documents-scan').props.borderColor, 'danger');
});

test('Documents: the app adds what its picker returns, and a remove button takes a file out', async () => {
  const screen = await renderExample('FileInput/FileInput', 'Documents');
  screen.press(screen.getByTestId('documents'));
  assert.equal(screen.getByTestId('documents-files').children.length, 4);
  const remove = screen.getByTestId('documents-remove-scan');
  assert.equal(remove.props.ariaLabel, 'Remove Passport scan.tiff');
  screen.press(remove);
  assert.equal(screen.queryAll(node => node.testId === 'documents-scan').length, 0);
});

test('Empty: no list, and the error colours the button', async () => {
  const screen = await renderExample('FileInput/FileInput', 'Empty');
  assert.equal(screen.queryAll(node => node.props.role === 'list').length, 0);
  assert.equal(screen.getByTestId('proof').props.borderColor, 'danger');
});

test('Documents: files dropped from the desktop light the button while over it, and the app adds them', async () => {
  const screen = await renderExample('FileInput/FileInput', 'Documents');
  const zone = () => screen.getByTestId('documents').parent;
  const plain = screen.getByTestId('documents').props.background;
  screen.dragOver(zone());
  assert.notDeepEqual(screen.getByTestId('documents').props.background, plain, 'the drag lights the button');
  screen.dragOver(zone(), false);
  assert.deepEqual(screen.getByTestId('documents').props.background, plain);
  screen.drop(zone(), [{ name: 'Tenancy.pdf', size: 4096 }]);
  assert.equal(screen.getByTestId('documents-files').children.length, 4);
  screen.getByText('Tenancy.pdf');
  screen.getByText('4 KB');
});

test('Documents: a long file name can be read whole in a hover hint; a short one has none', async () => {
  const screen = await renderExample('FileInput/FileInput', 'Documents');
  const long = screen.getByText('Meter reading, November.jpg');
  assert.equal(typeof long.props.interestFor, 'string');
  assert.equal(long.props.ariaLabel, 'Meter reading, November.jpg');
  assert.equal(screen.getByText('Passport scan.tiff').props.interestFor, undefined);
});

test('Documents: once a removed file is gone, focus goes to the next file\'s remove button, else the previous one\'s, else the picker', async () => {
  const screen = await renderExample('FileInput/FileInput', 'Documents');
  const requests = id => screen.getByTestId(id).props.focusRequest ?? 0;
  let height = 400;
  // The field's layout after the file went is when focus moves.
  const focuses = (id, act) => { const before = requests(id); act(); screen.layout(screen.getByTestId('documents').parent, { width: 320, height: height -= 50 }); return requests(id) > before; };
  assert.ok(focuses('documents-remove-scan', () => screen.press(screen.getByTestId('documents-remove-meter'))), 'the next file');
  assert.ok(focuses('documents-remove-lease', () => screen.press(screen.getByTestId('documents-remove-scan'))), 'the last file: the previous one');
  assert.ok(focuses('documents', () => screen.press(screen.getByTestId('documents-remove-lease'))), 'no file left: the picker');
});

test('a removal the app declines leaves focus where it is', async () => {
  const screen = await renderPage(`
    import { FileInput } from '@liulidesign/core/FileInput';
    export function render() {
      return <page><FileInput label="Files" files={[{ id: 'a', name: 'a.pdf' }, { id: 'b', name: 'b.pdf' }]} onPick={() => {}} onRemove={() => {}} data-testid="files" /></page>;
    }
  `);
  const requests = () => ['files-remove-b', 'files'].map(id => screen.getByTestId(id).props.focusRequest ?? 0);
  const before = requests();
  screen.press(screen.getByTestId('files-remove-a'));
  screen.layout(screen.getByTestId('files').parent, { width: 320, height: 200 });
  assert.deepEqual(requests(), before);
});

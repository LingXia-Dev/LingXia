import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, writeFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { render } from '@lingxia/view/testing/wire';

async function withPage(source, run) {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-paste-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), source);
    await run(join(root, 'page.tsx'));
  } finally { await rm(root, { recursive: true, force: true }); }
}

const page = `import { useEditor, useLocal } from '@lingxia/view';
export function render() {
  const doc = useLocal('ab'), line = useLocal(''), seen = useLocal(''), editor = useEditor();
  return <view>
    <textarea data-testid="doc" bind={doc} ref={editor} aria-label="Doc" onPaste={event => {
      seen.set(JSON.stringify({ text: event.text, html: event.html ?? null, files: event.files.length, omitted: event.omitted, selection: event.selection, plain: event.plain, stamped: event.timeStamp > 0 }));
      if (event.html) { event.preventDefault(); editor.replaceRange(event.selection.start, event.selection.end, '<' + event.text + '>'); }
    }} />
    <input data-testid="line" bind={line} aria-label="Line" onPaste={event => { if (event.files.length) seen.set(JSON.stringify(event.files)); }} />
    <text data-testid="seen">{seen.value}</text>
  </view>;
}
`;

test('onPaste hears the flavors, and preventDefault keeps the default insert out', () => withPage(page, async file => {
  const screen = await render(file, { now: 1_000 });
  const doc = () => screen.getByTestId('doc');
  const seen = () => JSON.parse(screen.getByTestId('seen').children[0]?.text ?? screen.getByTestId('seen').text);
  assert.deepEqual(screen.paste(doc(), { text: '3*4', html: '<b>3*4</b>', selection: { start: 1, end: 1 } }), { prevented: true });
  assert.equal(doc().props.inputValue, 'a<3*4>b', 'the handler inserted its own result, the default did not');
  assert.deepEqual(seen(), { text: '3*4', html: '<b>3*4</b>', files: 0, omitted: [], selection: { start: 1, end: 1 }, plain: false, stamped: true });
  assert.deepEqual(screen.paste(doc(), { text: 'x\r\ny', html: '<i>x</i>', plain: true }), { prevented: false });
  assert.equal(doc().props.inputValue, 'a<3*4>bx\ny', 'a plain paste carries no html, so the default inserts it');
  assert.equal(seen().html, null);
}));

test('a single-line editor takes pasted line breaks as spaces', () => withPage(page, async file => {
  const screen = await render(file);
  const line = () => screen.getByTestId('line');
  assert.deepEqual(screen.paste(line(), { text: 'one\ntwo' }), { prevented: false });
  assert.equal(line().props.inputValue, 'one two');
}));

test('a paste without text leaves what is selected, heard or not', () => withPage(`import { useLocal } from '@lingxia/view';
export function render() {
  const text = useLocal('ab'), seen = useLocal('');
  return <view>
    <textarea data-testid="heard" bind={text} aria-label="Heard" onPaste={event => seen.set(event.html ?? '')} />
    <input data-testid="unheard" bind={text} aria-label="Unheard" />
    <text data-testid="seen">{seen.value}</text>
  </view>;
}`, async file => {
  const screen = await render(file);
  for (const id of ['heard', 'unheard']) {
    assert.deepEqual(screen.paste(screen.getByTestId(id), { text: '', html: '<img>', selection: { start: 0, end: 2 } }), { prevented: false });
    assert.equal(screen.getByTestId(id).props.inputValue, 'ab', id);
  }
  assert.equal(screen.getByTestId('seen').text, '<img>');
}));

test('onPaste takes a function', () => withPage(`export function render() { return <input aria-label="x" value="" onPaste={'no' as never} />; }`, async file => {
  await assert.rejects(render(file), /VIEW_INPUT: onPaste takes a function/);
}));

test('a pasted picture reaches onPaste as files; a plain paste carries none', () => withPage(page, async file => {
  const screen = await render(file);
  const line = () => screen.getByTestId('line');
  const seen = () => JSON.parse(screen.getByTestId('seen').children[0]?.text ?? screen.getByTestId('seen').text);
  screen.paste(line(), { text: '', files: [{ name: 'Screenshot.png', size: 5, path: 'lx://temp/shot' }] });
  assert.deepEqual(seen(), [{ path: 'lx://temp/shot', type: 'image/png', name: 'Screenshot.png', size: 5 }]);
  assert.equal(line().props.inputValue, '', 'no text, nothing inserted');
  screen.paste(screen.getByTestId('doc'), { text: 'x', files: ['a.png'], plain: true });
  assert.equal(seen().files, 0);
}));

test('an onPaste that returns a boolean fails: it returns nothing and takes the paste with preventDefault', () => withPage(`import { useLocal } from '@lingxia/view';
export function render() { const v = useLocal(''); return <input data-testid="f" aria-label="x" bind={v} onPaste={() => true as never} />; }`, async file => {
  const screen = await render(file);
  assert.throws(() => screen.paste(screen.getByTestId('f'), { text: 'x' }), /VIEW_HANDLER: onPaste of <input data-testid="f"> returned true; it returns nothing: call event\.preventDefault\(\) to take the paste/);
}));

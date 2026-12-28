import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample, renderPage } from '../testing/harness.mjs';

test('Inline: a press puts the text on the clipboard; the button is renamed Copied and a status says so', async () => {
  const screen = await renderExample('CopyButton/CopyButton', 'Inline');
  assert.equal(screen.getByTestId('code').props.ariaLabel, 'Copy');
  screen.press(screen.getByTestId('code'));
  await screen.settle();
  assert.deepEqual(screen.clipboard, [{ text: 'LX-7F2C-91QA' }]);
  assert.equal(screen.getByTestId('code').props.ariaLabel, 'Copied');
  const status = screen.getByTestId('code-status');
  assert.deepEqual([status.props.role, textOf(status), status.props.anchorArea], ['status', 'Copied', 'top']);
  screen.host.__lingxiaCloseAfter(status.props.elementId);
  screen.rerender();
  assert.equal(screen.queryAll(node => node.testId === 'code-status').length, 0, 'the host closes the bubble after a moment');
  assert.equal(screen.getByTestId('code').props.ariaLabel, 'Copy', 'and the button is Copy again');
});

test('InviteLink: a labeled button keeps its words, and copies the link', async () => {
  const screen = await renderExample('CopyButton/CopyButton', 'InviteLink');
  screen.press(screen.getByTestId('invite'));
  await screen.settle();
  assert.deepEqual(screen.clipboard, [{ text: 'https://notes.example.com/s/q3-plan' }]);
  assert.equal(textOf(screen.getByTestId('invite')), 'Copy link');
});

test('text as a function is built at the press; onCopy hears the copy after it is done', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { CopyButton } from '@liulidesign/core/CopyButton';
    function Page() {
      const rows = useLocal(1);
      const heard = useLocal('');
      return <view>
        <CopyButton text={() => 'rows: ' + rows.value} onCopy={text => heard.set(text)} data-testid="csv" />
        <button data-testid="add" onClick={() => rows.set(rows.value + 1)}>Add</button>
        <text data-testid="heard">{heard.value}</text>
      </view>;
    }
    export function render() { return <page><Page /></page>; }
  `);
  screen.press(screen.getByTestId('add'));
  screen.press(screen.getByTestId('csv'));
  await screen.settle();
  assert.deepEqual(screen.clipboard, [{ text: 'rows: 2' }]);
  assert.equal(textOf(screen.getByTestId('heard')), 'rows: 2');
});

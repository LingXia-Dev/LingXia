import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample } from '../testing/harness.mjs';

test('ExpandableSheet: renders inline <webview> with corner expand button and shares webSession into the 70% sheet', async () => {
  const screen = await renderExample('WebView/WebView', 'ExpandableSheet');
  const inline = screen.getByTestId('sheet-web');
  assert.equal(inline.tag, 'webview');
  assert.equal(inline.props.ariaLabel, 'Delivery area map');
  const session = inline.props.webSession;
  assert.match(session, /^name:/);

  const expand = screen.getByTestId('sheet-web-expand');
  assert.equal(expand.props.ariaLabel, 'Expand map');
  screen.press(expand);

  const sheet = screen.getByTestId('sheet-web-sheet');
  assert.equal(sheet.props.role, 'dialog');
  const expanded = screen.getByTestId('sheet-web-expanded');
  assert.equal(expanded.tag, 'webview');
  assert.equal(expanded.props.webSession, session);

  screen.press(screen.getByTestId('sheet-web-close'));
  assert.equal(screen.queryAll(node => node.testId === 'sheet-web-sheet').length, 0);
});

test('a document that failed says why in the frame that shows it, and tries again', async () => {
  const screen = await renderExample('WebView/WebView', 'ExpandableSheet');
  const inline = screen.getByTestId('sheet-web');
  const errors = () => screen.queryAll(node => node.testId === 'sheet-web-error').length;
  assert.equal(errors(), 0);
  const fail = error => screen.webview(screen.getByTestId('sheet-web'), [{
    type: 'state', src: inline.props.webSrc, status: 'failed', loading: false, host: '', canGoBack: false,
    url: '', title: '', error,
  }]);
  const retries = () => screen.queryAll(node => node.testId === 'sheet-web-retry').length;
  fail({ code: 'E_NOT_SUPPORTED', reason: 'sourceIsDownload' });
  assert.match(textOf(screen.getByTestId('sheet-web-error')), /no page/);
  assert.equal(retries(), 0, 'the same address answers the same');
  for (const error of [
    { code: 'E_NOT_SUPPORTED', reason: 'sourceOpensApp' },
    { code: 'E_INVALID_STATE', reason: 'webviewCrashed' },
  ]) {
    fail(error);
    assert.equal(retries(), 1, error.reason);
  }
  fail({ code: 'E_NETWORK' });
  assert.equal(screen.getByTestId('sheet-web-error').props.role, 'alert');
  assert.match(textOf(screen.getByTestId('sheet-web-error')), /connect/);

  screen.press(screen.getByTestId('sheet-web-expand'));
  const sheet = screen.getByTestId('sheet-web-sheet');
  assert.equal(errors(), 1, 'the sheet shows it, not the frame behind');
  assert.ok(textOf(sheet).includes('Try again'));
});

test('FullScreenWithActions: controlled full-screen expansion renders footer actions and closes on confirm', async () => {
  const screen = await renderExample('WebView/WebView', 'FullScreenWithActions');
  const inline = screen.getByTestId('full-web');
  assert.match(inline.props.webSession, /^name:lx-/);

  screen.press(screen.getByTestId('full-web-expand'));
  assert.ok(screen.getByTestId('full-web-sheet'));
  const expanded = screen.getByTestId('full-web-expanded');
  assert.equal(expanded.props.webSession, inline.props.webSession, 'the sheet shows the same live document');

  screen.press(screen.getByTestId('confirm'));
  assert.equal(screen.queryAll(node => node.testId === 'full-web-sheet').length, 0);
});

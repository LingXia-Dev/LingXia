import { expect, test } from '@lingxia/test';

test('feedback.state() distinguishes modal toast from focused alert', {
  id: 'AUTO-FEEDBACK-STATE-001',
  covers: ['lx.ui.toast', 'lx.ui.alert'],
}, async (t) => {
  const idle = await t.app.feedback.state();
  expect(idle.blocksInput).toBe(false);
  expect(idle.focused).toBe(false);
  expect(idle.dialog).toBe(null);

  await t.app.logic.eval(({ lx }) => {
    lx.ui.toast('Saving...', { modal: true, duration: 5000 });
  });
  const toastState = await t.app.feedback.state();
  expect(toastState.blocksInput).toBe(true);
  expect(toastState.focused).toBe(false);
  expect(toastState.toast?.modal).toBe(true);
  expect(toastState.toast?.title).toBe('Saving...');

  const alertPromise = t.app.logic.eval(({ lx }) =>
    lx.ui.alert({ title: 'Notice', message: 'Modal dialog test' }),
  );
  await t.app.feedback.view.testId('lx-modal').waitFor({ state: 'visible' });
  const dialogState = await t.app.feedback.state();
  expect(dialogState.blocksInput).toBe(true);
  expect(dialogState.focused).toBe(true);
  expect(dialogState.dialog?.kind).toBe('alert');
  expect(dialogState.dialog?.title).toBe('Notice');

  await t.app.feedback.view.testId('lx-modal-confirm').click();
  await alertPromise;

  const afterDialog = await t.app.feedback.state();
  expect(afterDialog.dialog).toBe(null);
  expect(afterDialog.focused).toBe(false);
});

test('system.answer() and system.requests() cover external system dialogs without OS UI', {
  id: 'AUTO-SYSTEM-ANSWER-001',
  covers: ['lx.pick.file', 'lx.pick.media', 'lx.pick.code', 'lx.share', 'lx.openExternal'],
}, async (t) => {
  await t.app.system.answer('pick.file', { cancel: true });
  const fileCancel = await t.app.logic.eval(({ lx }) => lx.pick.file({ multiple: false }));
  expect(fileCancel).toEqual({ status: 'canceled' });

  await t.app.system.answer('pick.media', { cancel: true });
  const mediaCancel = await t.app.logic.eval(({ lx }) =>
    lx.pick.media({ limit: 2, types: ['image'] }),
  );
  expect(mediaCancel).toEqual({ status: 'canceled' });

  await t.app.system.answer('pick.code', { text: 'https://lingxia.dev/qr-test' });
  const codeOk = await t.app.logic.eval(({ lx }) => lx.pick.code());
  expect(codeOk).toEqual({
    status: 'ok',
    value: 'https://lingxia.dev/qr-test',
    format: 'qr_code',
  });

  await t.app.system.answer('share', {});
  const shareOk = await t.app.logic.eval(({ lx }) =>
    lx.share({ text: 'Automated share payload' }),
  );
  expect(shareOk).toEqual({ outcome: 'completed' });

  await t.app.system.answer('openExternal', {});
  await t.app.logic.eval(({ lx }) => lx.openExternal('https://example.com/auto-test'));

  const requests = await t.app.system.requests();
  expect(requests.map((r) => r.kind)).toEqual([
    'pick.file',
    'pick.media',
    'pick.code',
    'share',
    'openExternal',
  ]);
  expect(requests[4].request).toEqual({ url: 'https://example.com/auto-test' });
});

test('view.metrics() reads GPU page presentation metrics', {
  id: 'AUTO-VIEW-METRICS-001',
}, async (t) => {
  const m = await t.app.view.metrics();
  expect(typeof m.frames).toBe('number');
  expect(m.frames).toBeGreaterThanOrEqual(0);
});

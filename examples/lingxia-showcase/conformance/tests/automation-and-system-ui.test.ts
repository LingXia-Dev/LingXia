import { expect, test } from '@lingxia/test';

test('feedback.state() distinguishes modal toast from focused alert', {
  id: 'AUTO-FEEDBACK-STATE-001',
  covers: ['lx.ui.toast', 'lx.ui.alert'],
}, async (t) => {
  const idle = await t.app.feedback.state();
  expect(idle.blocksInput).toBe(false);
  expect(idle.focused).toBe(false);
  expect(idle.dialog).toBe(null);

  // The handle outlives this eval, so the test takes its toast down before the next one.
  await t.app.logic.eval(({ lx }) => {
    (globalThis as any).feedbackStateToast = lx.ui.toast('Saving...', { modal: true, durationMs: 5000 });
  });
  // The toast shows after the call returns.
  const toastState = await t.waitFor(() => t.app.feedback.state(), { until: state => state.toast !== null });
  expect(toastState.blocksInput).toBe(true);
  expect(toastState.focused).toBe(false);
  expect(toastState.toast?.modal).toBe(true);
  expect(toastState.toast?.title).toBe('Saving...');

  const alertPromise = t.app.logic.eval(({ lx }) =>
    lx.ui.alert('Notice', { message: 'Modal dialog test' }),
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

  await t.app.logic.eval(() => (globalThis as any).feedbackStateToast.dismiss());
  await t.waitFor(() => t.app.feedback.state(), { until: state => !state.blocksInput });
});

test('system.answer() and system.requests() cover external system dialogs without OS UI', {
  id: 'AUTO-SYSTEM-ANSWER-001',
  covers: [
    'lx.pick.file',
    'lx.openFile',
    'lx.pick.media',
    'lx.pick.capture',
    'lx.pick.code',
    'lx.share',
    'lx.openExternal',
  ],
}, async (t) => {
  // 1. pick.file cancel
  await t.app.system.answer('pick.file', { cancel: true });
  const fileCancel = await t.app.logic.eval(({ lx }) => lx.pick.file());
  expect(fileCancel).toEqual({ status: 'canceled' });

  // 2. openFile with a real file in userdata
  await t.app.logic.eval(({ lx }) => lx.fs.write('auto-open.txt', 'open-file-test'));
  await t.app.system.answer('openFile', {});
  await t.app.logic.eval(({ lx }) => lx.openFile('lx://userdata/auto-open.txt'));

  // 3. pick.media cancel
  await t.app.system.answer('pick.media', { cancel: true });
  const mediaCancel = await t.app.logic.eval(({ lx }) =>
    lx.pick.media({ limit: 2, kinds: ['image'] }),
  );
  expect(mediaCancel).toEqual({ status: 'canceled' });

  // 4. pick.capture cancel (when camera capability is supported)
  const hasCamera = await t.app.logic.eval(({ lx }) => lx.supports('pick.camera'));
  if (hasCamera) {
    await t.app.system.answer('pick.capture', { cancel: true });
    const captureCancel = await t.app.logic.eval(({ lx }) =>
      lx.pick.capture({ kind: 'image' }),
    );
    expect(captureCancel).toEqual({ status: 'canceled' });
  } else {
    const refusal = await t.app.logic.eval(({ lx }) =>
      lx.pick.capture({ kind: 'image' }).then(() => 'resolved', error => error.code),
    );
    expect(refusal).toBe('E_NOT_SUPPORTED');
  }

  // 5. pick.code ok
  await t.app.system.answer('pick.code', { text: 'https://lingxia.dev/qr-test' });
  const codeOk = await t.app.logic.eval(({ lx }) => lx.pick.code());
  expect(codeOk).toEqual({
    status: 'ok',
    value: 'https://lingxia.dev/qr-test',
    format: 'qr_code',
  });

  // 6. share ok
  await t.app.system.answer('share', {});
  const shareOk = await t.app.logic.eval(({ lx }) =>
    lx.share({ text: 'Automated share payload' }),
  );
  expect(shareOk).toEqual({ outcome: 'completed' });

  // 7. openExternal ok
  await t.app.system.answer('openExternal', {});
  await t.app.logic.eval(({ lx }) => lx.openExternal('https://example.com/auto-test'));

  const requests = await t.app.system.requests();
  const expectedKinds = hasCamera
    ? ['pick.file', 'openFile', 'pick.media', 'pick.capture', 'pick.code', 'share', 'openExternal']
    : ['pick.file', 'openFile', 'pick.media', 'pick.code', 'share', 'openExternal'];
  expect(requests.map((r) => r.kind)).toEqual(expectedKinds);
  expect(requests[requests.length - 1].request).toEqual({ url: 'https://example.com/auto-test' });
});

test('view.metrics() reads GPU page presentation metrics', {
  id: 'AUTO-VIEW-METRICS-001',
}, async (t) => {
  const m = await t.app.view.metrics();
  expect(typeof m.frames).toBe('number');
  expect(m.frames).toBeGreaterThanOrEqual(0);
});

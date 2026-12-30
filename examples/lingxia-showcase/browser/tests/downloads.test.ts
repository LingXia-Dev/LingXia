import assert from 'node:assert/strict';
import { test } from 'node:test';
import { defaultEnv, render } from '@lingxia/view/testing';

test('finishing a download turns only its file name into a link that opens the right task', async () => {
  const calls: Array<[string, unknown]> = [];
  const actions = Object.fromEntries(
    ['pause', 'resume', 'retry', 'cancel', 'remove', 'open', 'reveal', 'clearCompleted', 'openSettings', 'reload']
      .map(name => [name, async (input: unknown) => { calls.push([name, input]); }]),
  );
  const file = {
    taskId: 'a', url: 'https://example.com/a.pdf', fileName: 'a.pdf', at: '2026-01-02T10:00',
    downloadedBytes: 12, totalBytes: 24, speed: 0, status: 'downloading',
  };
  const data = {
    downloads: [file, { ...file, taskId: 'b', fileName: 'b.pdf', url: 'https://example.com/b.pdf' }],
    loading: false, loadFailed: false, now: '2026-01-02T10:15', today: '2026-01-02T00:00', yesterday: '2026-01-01T00:00',
  };
  const screen = await render('pages/downloads/index.tsx', { data, env: defaultEnv(), actions });
  assert.equal(screen.queryByTestId('download-open-a'), null);
  screen.rerender({ data: { ...data, downloads: [{ ...file, downloadedBytes: 24, status: 'completed' }, data.downloads[1]] } });
  assert.equal(screen.queryByTestId('download-open-b'), null);
  const link = screen.getByRole('link', { name: 'a.pdf' });
  assert.equal(link.testId, 'download-open-a');
  screen.click(link);
  await screen.settle();
  assert.deepEqual(calls, [['open', { taskId: 'a' }]]);
});

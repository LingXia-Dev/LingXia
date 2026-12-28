import { test } from 'node:test';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';
import { render } from '@lingxia/view/testing';

const root = fileURLToPath(new URL('../../../crates/lingxia/inspector', import.meta.url));

test('level clicks combine, Alt isolates, and All levels preserves search and source', async () => {
  const asked = [];
  const screen = await render(`${root}/pages/inspector/index.tsx`, {
    data: {
      tab: 'console',
      logFilter: { source: 'logic', query: 'auth', levels: ['error'], regex: false, collapseDups: true },
      console: {
        total: 30, matched: 6, filtered: 4, errorCount: 8, warnCount: 10,
        levelCounts: { error: 6, warn: 2 }, rows: [],
      },
    },
    actions: { setLogFilter: (params) => { asked.push(params); return { ok: true }; } },
  }, { root, messages: null });
  const button = (name) => screen.getByRole('button', { name });
  assert.ok(screen.getByText('6/30 logs · 4 rows'));
  screen.click(button('Warn'));
  screen.click(button('Error'), { source: 'mouse', altKey: true });
  screen.click(button('All levels'));
  await screen.settle();
  assert.deepEqual(asked, [{ toggleLevel: 'warn' }, { levels: ['error'] }, { levels: [] }]);
});

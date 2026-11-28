import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, writeFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { render as renderPage, textOf } from '@lingxia/view/testing';

const page = `import { dateParts, useView } from '@lingxia/view';
export function render() {
  const { env } = useView();
  const at = dateParts(Date.UTC(2026, 10, 23, 12), { timeZone: env.timeZone });
  return <view><text data-testid="zone">{env.timeZone}</text><text data-testid="wall">{at.hour + ':' + at.dayOfWeek}</text></view>;
}
`;

test('a page computes wall times in env.timeZone with dateParts from @lingxia/view', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-time-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), page);
    const utc = await renderPage(join(root, 'page.tsx'));
    assert.equal(textOf(utc.getByTestId('zone')), 'UTC', 'the test default');
    assert.equal(textOf(utc.getByTestId('wall')), '12:1', 'Monday noon');
    const tokyo = await renderPage(join(root, 'page.tsx'), { env: { timeZone: 'Asia/Tokyo' } });
    assert.equal(textOf(tokyo.getByTestId('wall')), '21:1');
  } finally { await rm(root, { recursive: true, force: true }); }
});

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, writeFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { render, textOf } from '@lingxia/view/testing/wire';

test('a numeric key is the same key as its string: a row keeps its state when the list reorders', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-keys-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), `import { useLocal } from '@lingxia/view';
function Row({ id }: { id: number }) { const n = useLocal(0); return <button data-testid={'row-' + id} onClick={() => n.set(n.value + 1)}>{id + ':' + n.value}</button>; }
export function render() {
  const flipped = useLocal(false);
  return <view><button data-testid="flip" onClick={() => flipped.set(true)}>Flip</button>{(flipped.value ? [2, 1] : [1, 2]).map(id => <Row key={id} id={id} />)}</view>;
}`);
    const screen = await render(join(root, 'page.tsx'));
    screen.press(screen.getByTestId('row-1'));
    screen.press(screen.getByTestId('flip'));
    assert.deepEqual([textOf(screen.getByTestId('row-1')), textOf(screen.getByTestId('row-2'))], ['1:1', '2:0']);
  } finally { await rm(root, { recursive: true, force: true }); }
});

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, writeFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { render, textOf } from '@lingxia/view/testing/wire';

test('a step goes to onAdjust and a pointer to onPointer, each with a timeStamp; onAdjust with aria-valuenow takes focus', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-adjust-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), `import { useLocal } from '@lingxia/view';
export function render() {
  const at = useLocal(5), seen = useLocal('');
  return <view>
    <view data-testid="dial" aria-label="Volume" aria-valuenow={at.value} className="focus-visible:ring-2"
      onPointer={event => seen.set(event.phase + ':' + typeof event.timeStamp)}
      onAdjust={event => { at.set(at.value + (event.direction === 'increment' ? 1 : -1)); seen.set(event.direction + ':' + typeof event.timeStamp); }} />
    <text data-testid="seen">{seen.value + '/' + at.value}</text>
  </view>;
}`);
    const screen = await render(join(root, 'page.tsx'));
    const dial = () => screen.getByTestId('dial');
    assert.ok(dial().props.stateStyles?.focusVisible, 'a keyboard stop paints focus-visible');
    screen.adjust(dial(), 'increment');
    assert.equal(textOf(screen.getByTestId('seen')), 'increment:number/6');
    screen.pointer(dial(), { phase: 'down', x: 1, y: 1, width: 10, height: 10 });
    assert.equal(textOf(screen.getByTestId('seen')), 'down:number/6', 'a pointer does not step');
  } finally { await rm(root, { recursive: true, force: true }); }
});

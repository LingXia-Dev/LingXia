import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createLxMock, mount } from '@lingxia/logic/testing';
import page from '../../pages/__PAGE__/index.ts';

test('__PAGE__: a sent message shows at once and the reply follows', async () => {
  const mounted = await mount(page, { lx: createLxMock() });
  try {
    const before = mounted.data.messages.length;
    mounted.actions.send({ text: '  See you there  ' });
    assert.equal(mounted.data.messages.length, before + 1);
    assert.equal(mounted.data.messages.at(-1).text, 'See you there');
    assert.equal(mounted.data.typing, true);
    await mounted.advance(1000);
    assert.equal(mounted.data.typing, false);
    assert.equal(mounted.data.messages.length, before + 2);
    assert.equal(mounted.data.messages.at(-1).mine, false);
    assert.throws(() => mounted.actions.send({ text: '   ' }), error => error.code === 'E_INVALID_ARGUMENT');
  } finally {
    await mounted.unmount();
  }
});

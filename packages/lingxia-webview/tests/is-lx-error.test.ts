import { test } from 'node:test';
import assert from 'node:assert/strict';
import { isLxError } from '../dist/bridge/invocation.js';
import { isLxError as logicIsLxError } from '@lingxia/logic/error';

test("the bridge's isLxError answers as Logic's does", () => {
  const inputs: unknown[] = [
    null, undefined, 'E_ABORT', 7, {}, new Error('x'),
    { code: 'E_NOT_FOUND', message: 'm' }, { code: 'OUT_OF_STOCK', message: 'm' }, { code: 'BRIDGE_NOT_READY', message: 'm' },
    { code: 'HTTP2', message: 'm' }, { code: 'E_ABORT' }, { code: 1000, message: 'm' }, { code: 'e_abort', message: 'm' },
    { code: 'E_', message: 'm' }, { code: 'OUT__OF', message: 'm' }, { code: 'ENOENT_', message: 'm' },
    Object.assign(new Error('gone'), { code: 'ENOENT' }),
  ];
  for (const input of inputs) {
    for (const code of [undefined, 'E_NOT_FOUND', 'OUT_OF_STOCK'] as const) {
      assert.equal(isLxError(input, code as never), logicIsLxError(input, code as never), `${JSON.stringify(input)} ${code}`);
    }
  }
});

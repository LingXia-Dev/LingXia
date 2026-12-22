import { test } from 'node:test';
import assert from 'node:assert/strict';
import { userAgent } from '../src/host.js';

test('the View user agent names the runtime and never Android', () => {
  assert.equal(userAgent({ version: '0.32.0', platform: 'Android', uaPlatform: 'Linux' }), 'LingXia/0.32.0 (Linux)');
  assert.equal(userAgent({ version: '0.32.0', platform: 'iOS', uaPlatform: 'iOS' }), 'LingXia/0.32.0 (iOS)');
  // An older host that sends no uaPlatform still never says Android.
  assert.doesNotMatch(userAgent({ version: '1', platform: 'Android' }), /android/i);
  for (const platform of ['Android', 'HarmonyOS', 'iOS', 'macOS', 'Windows']) assert.doesNotMatch(userAgent({ version: '1', platform }), /android/i);
  assert.equal(userAgent(undefined), 'LingXia/0 (unknown)');
});

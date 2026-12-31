import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createMeter } from './meter.ts';

test('words measured before a bundled font has come are measured again with it', () => {
  let [isLoaded, count] = [false, 0];
  const canvas = { font: '', measureText(text) { count++; return { width: text.length * (isLoaded && this.font.includes('Hand') ? 80 : 50) }; } };
  const { meter, renew } = createMeter({ hand: 'Hand, sans-serif', sans: 'sans-serif', code: 'monospace' }, () => canvas);
  assert.equal(meter('four', 20, 'hand'), 40);
  renew();
  const before = count;
  assert.equal(meter('four', 20, 'hand'), 40);
  assert.equal(count, before, 'nothing changed, nothing is shaped again');
  isLoaded = true;
  renew();
  assert.equal(meter('four', 20, 'hand'), 64);
  assert.equal(meter('four', 20, 'sans'), 40);
});

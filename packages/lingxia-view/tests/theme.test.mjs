import { test } from 'node:test';
import assert from 'node:assert/strict';
import { describe, h } from '../src/internal.js';
import { roleUnder } from '../src/theme.js';

test('lines inside a lifted surface take its pair, and the page\'s surfaces on an overlay are the overlay; other roles keep theirs', () => {
  assert.equal(roleUnder('line', 'surface-raised'), 'line-on-raised');
  assert.equal(roleUnder('line-strong', 'surface-overlay'), 'line-strong-on-overlay');
  assert.equal(roleUnder('line', 'surface'), 'line');
  assert.equal(roleUnder('surface', 'surface-overlay'), 'surface-overlay');
  assert.equal(roleUnder('surface-raised', 'surface-overlay'), 'surface-overlay');
  assert.equal(roleUnder('surface', 'surface-raised'), 'surface');
  assert.equal(roleUnder('surface-sunken', 'surface-overlay'), 'surface-sunken');
  assert.equal(roleUnder('accent', 'surface-overlay'), 'accent');
});

test('a page cannot name an internal role', () => {
  for (const role of ['line-on-raised', 'line-strong-on-overlay/50'])
    assert.throws(() => describe(() => h('view', { style: { borderColor: role, borderWidth: 1 } }), {}), /VIEW_COLOR/);
  describe(() => h('view', { style: { borderColor: 'line', borderWidth: 1 } }), {});
});

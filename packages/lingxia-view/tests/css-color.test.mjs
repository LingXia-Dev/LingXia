import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { parseColor, wireColor } from '../src/style/css-color.js';

const { cases } = JSON.parse(readFileSync(new URL('../../../contracts/view/colors.json', import.meta.url), 'utf8'));

// Hex inside a function form's result may differ by 1 per channel; everything else is exact.
function sameWire(actual, expected, loose) {
  if (actual === expected) return true;
  if (!loose || typeof actual !== 'string') return false;
  const hexes = text => text.match(/#[0-9a-f]{6,8}/g) ?? [];
  const shape = text => text.replace(/#[0-9a-f]{6,8}/g, '#');
  if (shape(actual) !== shape(expected)) return false;
  const [a, b] = [hexes(actual), hexes(expected)];
  return a.every((hex, i) => hex.length === b[i].length && hex.slice(1).match(/../g).every((pair, j) => Math.abs(parseInt(pair, 16) - parseInt(b[i].slice(1 + 2 * j, 3 + 2 * j), 16)) <= 1));
}

test('every conformance case parses to its wire form or is refused with its kind', () => {
  const failures = [];
  for (const entry of cases) {
    const parsed = parseColor(entry.in);
    if (entry.refuse) {
      if (parsed.kind !== entry.refuse || !parsed.message?.startsWith('VIEW_COLOR: ')) failures.push(`${JSON.stringify(entry.in)}: expected ${entry.refuse}, got ${wireColor(parsed) ?? parsed.kind}`);
    } else if (!sameWire(wireColor(parsed), entry.wire, entry.in.includes('('))) {
      failures.push(`${JSON.stringify(entry.in)}: expected ${entry.wire}, got ${wireColor(parsed) ?? parsed.message}`);
    }
  }
  assert.deepEqual(failures, []);
  assert.ok(cases.length > 400);
});

test('results keep the structure native resolves at paint', () => {
  assert.deepEqual(parseColor('rgb(255 0 0 / 50%)'), { kind: 'rgba', rgba: [255, 0, 0, 128] });
  assert.deepEqual(parseColor('Accent/12'), { kind: 'role', role: 'accent', alpha: 12 });
  assert.deepEqual(parseColor('app.trend-up'), { kind: 'app', app: 'trend-up', alpha: 100 });
  assert.deepEqual(parseColor('currentcolor'), { kind: 'current' });
  assert.deepEqual(parseColor('light-dark(surface, #000)'), { kind: 'light-dark', light: { kind: 'role', role: 'surface', alpha: 100 }, dark: { kind: 'rgba', rgba: [0, 0, 0, 255] } });
  assert.deepEqual(parseColor('color-mix(in oklch longer hue, accent 30%, surface)'), {
    kind: 'mix', space: 'oklch', hue: 'longer',
    a: { color: { kind: 'role', role: 'accent', alpha: 100 }, percent: 30 },
    b: { color: { kind: 'role', role: 'surface', alpha: 100 }, percent: 70 },
  });
  assert.equal(wireColor(parseColor('redd')), undefined);
});

test('a refusal names the nearest valid value when one is close', () => {
  assert.match(parseColor('accnt').message, /did you mean 'accent'/);
  assert.match(parseColor('text-mutd/40').message, /did you mean 'text-muted'/);
  assert.match(parseColor('rgb(from red r g b)').message, /not supported/);
  assert.doesNotMatch(parseColor('zzzzzzzz').message, /did you mean/);
});

test('results are cached and frozen', () => {
  const first = parseColor('color-mix(in srgb, accent, red)');
  assert.equal(parseColor('color-mix(in srgb, accent, red)'), first);
  assert.ok(Object.isFrozen(first) && Object.isFrozen(first.a.color));
  for (let i = 0; i < 2000; i++) parseColor(`rgb(${i} 0 0)`);
  assert.notEqual(parseColor('color-mix(in srgb, accent, red)'), first);
  assert.equal(parseColor(42).kind, 'invalid');
});

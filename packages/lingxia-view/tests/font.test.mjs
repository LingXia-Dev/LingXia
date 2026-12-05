import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { parseFont, parseFontLonghand, serializeFont, resolveWeight, resolveSize } from '../src/style/font.js';

const { cases } = JSON.parse(readFileSync(new URL('../../../contracts/view/fonts.json', import.meta.url), 'utf8'));
// The `canvas` column: a 10px parent, 16px root, 400 parent weight, line height dropped.
const CANVAS = { lineHeight: false, emPx: 10, remPx: 16, parentWeight: 400 };

test('every conformance case parses to its canonical form or is refused with its kind', () => {
  const failures = [];
  for (const entry of cases) {
    const parsed = entry.longhand ? parseFontLonghand(entry.longhand, entry.in) : parseFont(entry.in);
    const name = `${entry.longhand ?? 'font'} ${JSON.stringify(entry.in)}`;
    if (entry.refuse) {
      if (parsed.kind !== entry.refuse || !parsed.message?.startsWith('VIEW_FONT: ')) failures.push(`${name}: expected ${entry.refuse}, got ${parsed.kind}`);
    } else if (entry.longhand) {
      if (parsed.kind !== 'value') failures.push(`${name}: ${parsed.message}`);
      else assert.deepEqual(JSON.parse(JSON.stringify(parsed.value)), entry.value, name);
    } else if (parsed.kind !== 'font') {
      failures.push(`${name}: ${parsed.message}`);
    } else {
      if (serializeFont(parsed) !== entry.font) failures.push(`${name}: expected ${entry.font}, got ${serializeFont(parsed)}`);
      if (serializeFont(parsed, CANVAS) !== (entry.canvas ?? entry.font)) failures.push(`${name}: canvas ${entry.canvas ?? entry.font}, got ${serializeFont(parsed, CANVAS)}`);
      // The canonical form is a fixed point.
      if (serializeFont(parseFont(entry.font)) !== entry.font) failures.push(`${name}: ${entry.font} does not round-trip`);
    }
  }
  assert.deepEqual(failures, []);
  assert.ok(cases.length > 150);
});

test('the shorthand keeps relative units for the element to resolve', () => {
  const font = parseFont('italic 600 1.5em/120% "Inter", sans-serif');
  assert.deepEqual({ ...font, families: [...font.families] }, {
    kind: 'font', style: 'italic', variantCaps: 'normal', weight: 600, stretch: 100,
    size: { value: 1.5, unit: 'em' }, lineHeight: { value: 120, unit: '%' },
    families: [{ name: 'Inter', generic: false, quoted: true }, { name: 'sans-serif', generic: true }],
  });
  assert.equal(parseFont('italic 600 1.5em/120% "Inter", sans-serif'), font, 'cached');
  assert.equal(resolveSize(font.size, 14), 21);
  assert.equal(resolveSize(parseFont('large serif').size, 14, 20), 24);
});

test('bolder and lighter follow the CSS table against the parent weight', () => {
  assert.deepEqual([100, 300, 400, 600, 900, 950].map(parent => resolveWeight('bolder', parent)), [400, 400, 700, 900, 900, 950]);
  assert.deepEqual([50, 300, 600, 800].map(parent => resolveWeight('lighter', parent)), [50, 100, 400, 700]);
  assert.equal(resolveWeight(500, 900), 500);
});

test('the same font written three ways gives the same result', () => {
  const shorthand = parseFont('600 15px/1.4 Inter, sans-serif');
  assert.equal(parseFontLonghand('fontWeight', 600).value, shorthand.weight);
  assert.deepEqual(parseFontLonghand('fontSize', '15px').value, shorthand.size);
  assert.deepEqual(parseFontLonghand('lineHeight', 1.4).value, shorthand.lineHeight);
  assert.deepEqual(parseFontLonghand('fontFamily', 'Inter, sans-serif').value, [...shorthand.families]);
  assert.equal(parseFont(12).kind, 'invalid');
  assert.equal(parseFontLonghand('fontColor', 'red').kind, 'invalid');
});

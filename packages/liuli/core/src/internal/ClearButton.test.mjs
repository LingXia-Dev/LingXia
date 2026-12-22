import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderPage } from '../testing/harness.mjs';

// Clearing hides the clear button, so each field takes focus back rather than letting it fall to the page.
const cases = [
  ['TextInput', `useLocal('Ada')`, `<TextInput label="Name" bind={value} hasClear data-testid="f" />`, {}],
  ['SearchField', `useLocal('tea')`, `<SearchField label="Search" bind={value} data-testid="f" />`, {}],
  ['Select', `useLocal<string | null>('us')`, `<Select label="Country" bind={value} hasClear data-testid="f" items={[{ value: 'us', label: 'United States' }]} />`, {}],
  ['Combobox', `useLocal<string | null>('us')`, `<Combobox label="Country" bind={value} hasClear data-testid="f" items={[{ value: 'us', label: 'United States' }]} />`, { env: { pointer: 'fine' } }],
  ['Combobox', `useLocal<string | null>('us')`, `<Combobox label="Country" bind={value} hasClear data-testid="f" items={[{ value: 'us', label: 'United States' }]} />`, { env: { pointer: 'coarse' } }],
  ['DateInput', `useLocal<string | null>('2026-03-14')`, `<DateInput label="Due" bind={value} hasClear data-testid="f" />`, {}],
  ['TimeInput', `useLocal<string | null>('09:30')`, `<TimeInput label="Starts" bind={value} hasClear data-testid="f" />`, {}],
  ['DateInput', `useLocal<string | null>('2026-03-14T09:30')`, `<DateInput hasTime label="Starts" bind={value} hasClear data-testid="f" />`, {}, 'DateInput with a time'],
  ['DateRangeInput', `useLocal<{ start: string | null; end: string | null }>({ start: '2026-03-14', end: '2026-03-20' })`, `<DateRangeInput label="Stay" bind={value} hasClear format={day => day} today="2026-03-14" data-testid="f" />`, { env: { pointer: 'coarse' } }],
];

for (const [part, cell, element, options, title = part] of cases) {
  test(`${title}${options.env ? ` (${options.env.pointer} pointer)` : ''}: clearing focuses the field`, async () => {
    const screen = await renderPage(`
      import { useLocal } from '@lingxia/view';
      import { ${part} } from '@liulidesign/core/${part}';
      export function render() {
        const value = ${cell};
        return <page>${element}</page>;
      }
    `, options);
    // With a time, DateInput's parts are `f-date` and `f-time`; the clear button sits in the time part.
    const fields = () => screen.queryAll(node => ['f', 'f-date', 'f-time'].includes(node.testId) && node.tag !== 'text');
    const before = fields().map(node => node.props.focusRequest ?? 0);
    screen.press(screen.queryAll(node => node.testId === 'f-clear')[0]);
    assert.deepEqual(screen.queryAll(node => node.testId === 'f-clear'), [], 'the clear button is gone');
    const after = fields().map(node => node.props.focusRequest ?? 0);
    assert.ok(after.some((request, i) => request > (before[i] ?? 0)), `a focus request reaches the field (${JSON.stringify({ before, after })})`);
  });
}

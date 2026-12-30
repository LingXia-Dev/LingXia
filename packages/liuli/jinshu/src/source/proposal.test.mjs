import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createDocument, documentToMarkdown, paragraph, plainText, table } from '../schema/internal.ts';
import { conflictOf, suggestionsOf } from '../testing/source.mjs';
import { wait } from '../testing/clock.mjs';
import { createJinshuSources } from './index.ts';

for (const format of ['json', 'markdown']) test(format + ' a proposal follows the price through a restart and taking theirs', async () => {
  const grid = table(['Name', 'Qty', 'Cost'], [['Tea', '10', '10']]);
  const doc = createDocument({ blocks: [grid, paragraph('Season')] });
  const start = format === 'json' ? JSON.stringify(doc) : documentToMarkdown(doc).text;
  const move = id => ({ op: 'table-column', id, action: 'move', index: 2, toIndex: 1 });
  for (const restart of ['before', 'after', 'never']) for (const price of [true, false]) {
    const disk = new Map();
    let file = { version: '1', text: start };
    const open = () => createJinshuSources(() => ({
      format, load: async () => file,
      storage: { get: async key => structuredClone(disk.get(key)), set: async (key, value) => void disk.set(key, structuredClone(value)), delete: async key => void disk.delete(key) },
    })).open('k');
    let source = await open();
    const [{ id, rows }, note] = source.getState().doc.blocks;
    const cell = (column, replace) => ({ op: 'edit', id, field: { cell: [rows[1].id, column] }, find: '10', replace });
    const a = source.agent({ id: 'a' });
    a.read();
    const { suggestionId } = a.apply([...(price ? [move(id)] : []), cell(1, '20')]);
    assert.ok(suggestionId);
    source.apply([{ op: 'edit', id: note.id, find: 'Season', replace: 'Summer' }]);
    await wait(700);
    const other = await createJinshuSources(() => ({ format, load: async () => file, save: async ({ text }) => (file = { text, version: '2' }, { status: 'saved', version: '2' }) })).open('k');
    assert.equal(other.apply([price ? cell(2, '153') : move(id)]).status, 'applied');
    assert.equal((await other.save()).status, 'saved');
    if (restart === 'before') source = await open();
    else await source.refresh();
    assert.equal((await source.answerConflict(conflictOf(source).id, 'theirs')).status, 'settled');
    await wait(700);
    if (restart === 'after') source = await open();
    if (price) assert.equal(suggestionsOf(source)[0].status, 'outdated', restart);
    const result = source.answerSuggestion(suggestionId, 'accept');
    if (price) assert.equal(result.status, 'refused');
    const [head, values] = source.getState().doc.blocks[0].rows.map(row => row.cells.map(c => plainText(c.runs)));
    assert.equal(values[head.indexOf('Cost')], price ? '153' : '10', restart);
  }
});

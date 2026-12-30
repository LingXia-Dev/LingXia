import { test } from 'node:test';
import assert from 'node:assert/strict';
import { applyOwn } from './ops.ts';
import { applyOps, callout, createDocument, list, listItem, paragraph } from './internal.ts';

for (const nested of [false, true]) test('a second split keeps the first continuation' + (nested ? ' inside a callout' : ''), () => {
  for (const format of ['json', 'markdown']) {
    const outer = list('ordered', [listItem('A', { id: 'a' }), listItem('B')], { id: 'outer' });
    const tasks = list('task', [listItem('Check', { checked: true, id: 'tick' })], { id: 'tasks' });
    const first = createDocument({ blocks: [nested ? callout('info', [outer]) : outer, paragraph('End')] });
    const rows = d => nested ? d.blocks[0].blocks : d.blocks;
    const put = { op: 'insert', at: { after: 'a' }, blocks: [tasks] };
    const once = applyOps(first, [put], { format }).doc;
    const rest = rows(once)[2];
    const cut = applyOps(once, [{ op: 'delete', id: 'tasks' }, { op: 'insert', at: { after: 'a' }, blocks: [paragraph('N')] }], { format }).doc;
    const twice = applyOps(cut, [put], { format });
    assert.equal(twice.status, 'applied', JSON.stringify(twice.problems));
    assert.deepEqual(applyOwn(cut, [put], { format }).doc, twice.doc);
    const [, task, next, last] = rows(twice.doc);
    assert.deepEqual(task, tasks);
    assert.equal(next.start, 2);
    assert.notEqual(next.id, rest.id);
    assert.deepEqual(last, rest);
  }
});

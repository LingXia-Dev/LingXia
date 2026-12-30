import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import { codeBlock, createDocument, createRegistry, defineBlock, defineInline, exportAiSchema, heading, image, paragraph, markupToBlocks, plainText, list, listItem, quote, table } from './schema/index.ts';
import { opsOf } from './schema/suggestions.ts';
import { createJinshuSources, createJinshuTools, formatProblemWords } from './source/index.ts';
import { agentCall, toolsOver } from './testing/agent.mjs';
import { agentAs, applyBatch, createJinshuSource, fakeChannel, saveRequestOf, serveOn, settleConflict, suggestionsOf } from './testing/source.mjs';

const lesson = () =>
  createDocument({
    title: 'Week 3',
    blocks: [heading(1, 'Week 3', { id: 'h' }), paragraph('First paragraph.', { id: 'p1' }), paragraph('Second paragraph.', { id: 'p2' }), paragraph('Third.', { id: 'p3' })],
  });

const wait = ms => new Promise(resolve => setTimeout(resolve, ms));
describe('Agent tools: effects per call', () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), agentSave: 'confirm', save: async () => ({ status: 'saved', version: 'v2' }) });
  const t = toolsOver({ w3: source });

  it('names the five tools with a summary, a description and a schema each', () => {
    assert.deepEqual(t.tools.map(x => x.name), ['jinshu_list', 'jinshu_read', 'jinshu_edit', 'jinshu_undo', 'jinshu_save']);
    for (const tool of t.tools) {
      assert.match(tool.name, /^[a-z][a-z0-9_]{0,63}$/);
      assert.ok(tool.summary && tool.description && tool.inputSchema.type === 'object');
    }
  });

  it('list and read are reads', async () => {
    assert.equal((await t.assess('jinshu_list', {})).effect, 'read');
    assert.deepEqual(await t.assess('jinshu_read', { key: 'w3' }), { effect: 'read', summary: 'Read “Week 3”' });
  });

  it('an edit suggests unless told otherwise, which is a read; a direct edit and an undo are writes, summarized in the caller language', async () => {
    const ops = [{ op: 'delete', id: 'p3' }];
    for (const mode of [{}, { mode: 'suggest' }]) assert.equal((await t.assess('jinshu_edit', { key: 'w3', ...mode, ops })).effect, 'read');
    const direct = await t.assess('jinshu_edit', { key: 'w3', ops, mode: 'direct' });
    assert.equal(direct.effect, 'write');
    assert.equal(direct.summary, '“Week 3”: 1 change');
    const zh = await t.assess('jinshu_edit', { key: 'w3', ops, mode: 'direct' }, agentCall({ language: 'zh-CN' }));
    assert.equal(zh.summary, '《Week 3》：1 处修改');
    assert.equal((await t.assess('jinshu_undo', { key: 'w3' })).effect, 'write');
  });

  it('asks nobody to allow a direct edit whose markup cannot be read, and does ask where only the document can tell', async () => {
    const direct = op => ({ key: 'w3', mode: 'direct', ops: [{ op: 'delete', id: 'p3' }, op] });
    const at = { after: 'p1' };
    for (const op of [{ op: 'insert', at, markup: '<li>Item</li>' }, { op: 'replace', id: 'p1', markup: '<p>Cut' }, { op: 'rewrite', markup: '<table><p>No</p></table>' }]) {
      assert.equal((await t.assess('jinshu_edit', direct(op))).effect, 'read', op.markup);
      const result = await t.call('jinshu_edit', direct(op));
      assert.equal(result.status, 'error', op.markup);
      assert.equal(source.getState().history.length, 0);
    }
    for (const op of [{ op: 'insert', at, markup: '<p>Fine</p>' }, { op: 'insert', at, markup: '<x-poll/>' }, { op: 'insert', at: { after: 'gone' }, markup: '<p>Fine</p>' }]) {
      assert.equal((await t.assess('jinshu_edit', direct(op))).effect, 'write', JSON.stringify(op));
    }
  });

  it('words its summaries from the lxapp catalogue first, as a page does', async () => {
    const asked = [];
    globalThis.__lingxiaAppText = (key, language, args) => {
      asked.push([key, language]);
      return key === '@jinshu.agent.edit' && language === 'fr' ? `« ${JSON.parse(args).title} » : ${JSON.parse(args).count} modification` : undefined;
    };
    try {
      const ops = [{ op: 'delete', id: 'p3' }];
      assert.equal((await t.assess('jinshu_edit', { key: 'w3', ops, mode: 'direct' }, agentCall({ language: 'fr' }))).summary, '« Week 3 » : 1 modification');
      // Not in the catalogue: the package's own words.
      assert.equal((await t.assess('jinshu_undo', { key: 'w3' }, agentCall({ language: 'fr' }))).summary, '“Week 3”: undo a change');
      assert.deepEqual(asked.map(([key]) => key), ['@jinshu.agent.edit', '@jinshu.agent.undo']);
    } finally {
      delete globalThis.__lingxiaAppText;
    }
  });

  it('save follows agentSave', async () => {
    const effectFor = async agentSave => {
      const s = createJinshuSource({ key: 'k', defaultDoc: lesson(), agentSave, save: async () => ({ status: 'saved', version: 'v2' }) });
      return (await toolsOver({ k: s }).assess('jinshu_save', { key: 'k' })).effect;
    };
    assert.equal(await effectFor('allow'), 'write');
    assert.equal(await effectFor('confirm'), 'read');
    assert.equal(await effectFor('deny'), 'read');
    const denied = createJinshuSource({ key: 'k', defaultDoc: lesson(), agentSave: 'deny' });
    assert.equal((await toolsOver({ k: denied }).call('jinshu_save', { key: 'k' })).status, 'error');
  });
});

describe('Agent tools: results', () => {
  it('a suggestion and a save request are pending-review with the page', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), agentSave: 'confirm', save: async () => ({ status: 'saved', version: 'v2' }) });
    const t = toolsOver({ w3: source });
    const sug = await t.edit({ key: 'w3', mode: 'suggest', ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Opening' }] });
    assert.equal(sug.status, 'pending-review');
    assert.equal(sug.page, 'pages/doc?key=w3');
    assert.ok(sug.data.suggestionId);
    assert.match(sug.summary, /Week 3/);
    source.answerSuggestion(sug.data.suggestionId, 'reject');
    const save = await t.call('jinshu_save', { key: 'w3', summary: 'Tidy up' });
    assert.equal(save.status, 'pending-review');
    assert.equal(save.page, 'pages/doc?key=w3');
  });

  it('a direct edit that takes away more than 30% of a document, all the words of one of fewer than three blocks, or writes it anew, is held as a suggestion, said why', async () => {
    const lines = count => createDocument({ blocks: Array.from({ length: count }, (_, i) => paragraph(`Line ${i}.`, { id: `p${i}` })) });
    const gone = count => Array.from({ length: count }, (_, i) => ({ op: 'delete', id: `p${i}` }));
    const anew = [{ op: 'rewrite', markup: '<p>All new.</p>' }];
    const held = createDocument({ blocks: [paragraph('Plan', { id: 'a' }), quote(['Pay the taxes', 'Raise the salary', 'Close the account', 'Repay the loan'].map((text, i) => paragraph(text, { id: `h${i}` })), { id: 'h' }), paragraph('Last', { id: 'b' })] });
    const intoQuote = (...texts) => [{ op: 'replace', id: 'h', blocks: [quote(texts.map(text => paragraph(text)))] }];
    const shopping = createDocument({ blocks: [paragraph('Buy', { id: 'a' }), list('bullet', ['milk', 'bread', 'eggs', 'salt'].map(text => listItem(text)), { id: 'l' }), paragraph('Last', { id: 'b' })] });
    const inQuote = createDocument({ blocks: [paragraph('Plan', { id: 'a' }), quote([paragraph('One'), paragraph('Two')], { id: 'q' }), paragraph('More', { id: 'b' }), paragraph('Last', { id: 'c' })] });
    const months = createDocument({ blocks: ['jan', 'feb', 'mar', 'apr', 'may', 'jun'].map(month => paragraph(`Pay rent ${month}`, { id: month })) });
    const intoOne = [...months.blocks.map(({ id }) => ({ op: 'delete', id })), { op: 'insert', at: { end: 'doc' }, blocks: [paragraph('Pay rent')] }];
    for (const [blocks, ops, isHeld] of [[months, intoOne, true], [inQuote, [{ op: 'delete', id: 'q' }], true], [inQuote, [{ op: 'delete', id: 'a' }], false],
      [held, intoQuote('Pay the taxes'), true], [held, intoQuote('Pay the taxes', 'Raise the salary now', 'Close the old account', 'Repay the loan'), false], [shopping, [{ op: 'replace', id: 'l', blocks: [list('bullet', [listItem('milk')])] }], true],
      [1, gone(1), true], [1, [{ op: 'edit', id: 'p0', find: 'Line 0.', replace: '' }], true], [1, [{ op: 'replace', id: 'p0', blocks: [paragraph('All new.')] }], false], [2, gone(2), true],
      [2, gone(1), false], [3, gone(1), true], [10, gone(3), false], [10, gone(4), true], [1, anew, false], [2, anew, true]]) {
      const source = createJinshuSource({ key: 'w3', defaultDoc: typeof blocks === 'number' ? lines(blocks) : blocks });
      const res = await toolsOver({ w3: source }).edit({ key: 'w3', ops, mode: 'direct' });
      const what = `${ops.length} ${ops[0].op} of ${source.getState().doc.blocks.length}`;
      assert.deepEqual([res.status, res.data.downgraded], isHeld ? ['pending-review', 'large'] : ['ok', undefined], what);
      assert.deepEqual(suggestionsOf(source).map(s => s.downgraded), isHeld ? ['large'] : [], what);
    }
  });

  it('takes the origin from the call, never the arguments', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const args = { key: 'w3', mode: 'direct', ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }] };
    const as = agentCall({ agent: 'Kimi', conversation: 'c9' });
    const forged = await toolsOver({ w3: source }).call('jinshu_edit', { ...args, origin: { kind: 'person', id: 'forged', label: 'Admin' } }, as);
    assert.equal(forged.code, 'INVALID');
    assert.equal(source.getState().history.length, 0);
    const res = await toolsOver({ w3: source }).edit(args, as);
    assert.equal(res.status, 'ok');
    const entry = source.getState().history.at(-1);
    assert.deepEqual(entry.origin, { kind: 'agent', id: 'helper/c9', label: 'Kimi', conversation: 'c9', via: 'Helper' });
  });

  it('undo reaches only the calling conversation', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const t = toolsOver({ w3: source });
    await t.edit({ key: 'w3', ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }], mode: 'direct' });
    const other = await t.call('jinshu_undo', { key: 'w3' }, agentCall({ conversation: 'other' }));
    assert.equal(other.status, 'error');
    const own = await t.call('jinshu_undo', { key: 'w3' });
    assert.equal(own.status, 'ok');
    assert.equal(plainText(source.getState().doc.blocks[2].runs), 'Second paragraph.');
  });

  it('list takes a query, caps rows at 20 and flags on-screen, save status and waiting', async () => {
    const sources = {};
    for (let i = 0; i < 25; i++) sources[`d${i}`] = createJinshuSource({ key: `d${i}`, defaultDoc: createDocument({ title: `Doc ${i}`, blocks: [paragraph('x', { id: 'p' })] }) });
    const t = toolsOver(sources);
    const all = await t.call('jinshu_list', {});
    assert.equal(all.data.documents.length, 20);
    assert.equal(all.data.more, true);
    serveOn(sources.d7, undefined, fakeChannel());
    applyBatch(sources.d7, { batchId: 'b', origin: { kind: 'person', id: 'me' }, base: sources.d7.getState().revision, ops: [{ op: 'edit', id: 'p', find: 'x', replace: 'y' }] });
    applyBatch(sources.d7, { batchId: 'c', origin: { kind: 'agent', id: 'a' }, base: sources.d7.getState().revision, mode: 'suggest', ops: [{ op: 'edit', id: 'p', find: 'y', replace: 'z' }] });
    const one = await t.call('jinshu_list', { query: 'Doc 7' });
    assert.deepEqual(one.data.documents, [{ key: 'd7', title: 'Doc 7', onScreen: true, saveStatus: 'dirty', waitingCount: 1, page: 'pages/doc?key=d7' }]);
  });
});

describe('Agent tools: jinshu_read waitMs', () => {
  /** The waits asked for; none ends by itself. */
  const heldWaits = t => {
    const waits = [];
    t.mock.method(AbortSignal, 'timeout', ms => {
      const controller = new AbortController();
      waits.push({ ms, end: () => controller.abort() });
      return controller.signal;
    });
    return waits;
  };
  /** Whether `promise` is settled once everything ready to run has run. */
  const isDone = async promise => {
    let done = false;
    void promise.then(() => { done = true; });
    await new Promise(resolve => setImmediate(resolve));
    return done;
  };

  it('returns at once when something changed after since', async t => {
    heldWaits(t);
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const since = source.getState().revision;
    applyBatch(source, { batchId: 'b', origin: { kind: 'person', id: 'me' }, base: since, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Top' }] });
    const reading = toolsOver({ w3: source }).call('jinshu_read', { key: 'w3', since, waitMs: 20_000 });
    assert.equal(await isDone(reading), true);
    assert.equal((await reading).data.revision, since + 1);
  });

  it('resolves on a review outcome while waiting, with the outcome', async t => {
    heldWaits(t);
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const tools = toolsOver({ w3: source });
    const sug = await tools.edit({ key: 'w3', mode: 'suggest', ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Opening' }] });
    const reading = tools.call('jinshu_read', { key: 'w3', since: source.getState().revision, waitMs: 20_000 });
    assert.equal(await isDone(reading), false, 'nothing happened yet');
    source.answerSuggestion(sug.data.suggestionId, 'accept');
    assert.equal(await isDone(reading), true);
    const { data } = await reading;
    assert.deepEqual(data.reviews.map(r => [r.kind, r.outcome]), [['suggestion', 'accepted']]);
    assert.deepEqual(data.suggestionIds, []);
  });

  it('gives up after waitMs, and the caller can abort sooner', async t => {
    const waits = heldWaits(t);
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const tools = toolsOver({ w3: source });
    const since = source.getState().revision;
    const reading = tools.call('jinshu_read', { key: 'w3', since, waitMs: 60 });
    assert.equal(await isDone(reading), false);
    assert.deepEqual(waits.map(({ ms }) => ms), [60]);
    waits[0].end();
    assert.equal(await isDone(reading), true);
    assert.deepEqual((await reading).data.reviews, []);
    const controller = new AbortController();
    const aborted = tools.call('jinshu_read', { key: 'w3', since, waitMs: 25_000 }, agentCall({ signal: controller.signal }));
    controller.abort();
    assert.equal(await isDone(aborted), true);
    assert.equal((await aborted).code, 'ABORTED');
  });

  it('caps waitMs at 25 s in its schema', () => {
    const read = toolsOver({}).tools.find(x => x.name === 'jinshu_read');
    assert.equal(read.inputSchema.properties.waitMs.maximum, 25_000);
  });

  it('an agent that asked to save hears what came of it, whoever saved, once a save ended', async () => {
    const [ok, fails] = [async () => ({ status: 'saved', version: 'v2' }), async () => ({ status: 'failed', error: 'E42', notice: 'Disk full' })];
    const answer = how => source => source.answerSaveRequest(saveRequestOf(source).id, how);
    const cases = {
      'yes, and stored': [ok, answer('save'), 'saved', { status: 'settled' }],
      'yes, and the store did not take it': [fails, answer('save'), 'failed', { status: 'failed', error: 'E42', notice: 'Disk full' }],
      no: [ok, answer('decline'), 'declined', { status: 'settled' }],
      'saved by the person': [ok, source => source.save(), 'saved', { status: 'saved', version: 'v2' }],
      'nothing yet: the save of the person failed': [fails, source => source.save(), undefined, { status: 'failed', error: 'E42', notice: 'Disk full' }],
      'the changes given up': [ok, source => source.refresh({ discardEdits: true }), 'declined', { status: 'reloaded' }],
    };
    for (const [what, [save, act, outcome, answered]] of Object.entries(cases)) {
      const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), save, load: async () => ({ doc: lesson(), version: 'v9' }) });
      const [asks, other] = ['one', 'two'].map(id => agentAs(source, { kind: 'agent', id }));
      asks.apply([{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }], { base: source.getState().revision, mode: 'direct' });
      assert.deepEqual(await asks.requestSave('Mine'), { status: 'waiting' });
      const { id } = saveRequestOf(source);
      const busy = await other.requestSave('Theirs');
      assert.deepEqual([busy.status, busy.reason], ['refused', 'busy'], what);
      await asks.requestSave('Mine, longer');
      assert.deepEqual([saveRequestOf(source).id, saveRequestOf(source).summary], [id, 'Mine, longer'], what);
      const since = source.getState().revision;
      let isWoken = false;
      void asks.waitForChange(since, new AbortController().signal).then(() => (isWoken = true));
      assert.deepEqual(await act(source), answered, what);
      await Promise.resolve();
      const { reviews, saveRequest } = asks.read({ since });
      assert.deepEqual([reviews.filter(r => r.kind === 'save-request').map(r => [r.origin.id, r.outcome]), saveRequest, isWoken], [outcome ? [['one', outcome]] : [], !outcome, Boolean(outcome)], what);
    }
  });

  it('a save under way when an agent asks is no answer to it: the edits made since are not in it', async () => {
    const [gate, begun, written] = [Promise.withResolvers(), Promise.withResolvers(), []];
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), save: async ({ doc }) => (begun.resolve(), await gate.promise, written.push(doc), { status: 'saved', version: `v${written.length + 1}` }) });
    const agent = agentAs(source, { kind: 'agent', id: 'one' });
    const edit = (id, find) => agent.apply([{ op: 'edit', id, find, replace: 'Next' }], { base: source.getState().revision, mode: 'direct' });
    edit('p1', 'First');
    const saving = source.save();
    await begun.promise;
    edit('p2', 'Second');
    await agent.requestSave('Both');
    const { id } = saveRequestOf(source);
    gate.resolve();
    await saving;
    assert.equal(saveRequestOf(source)?.id, id, 'still waiting');
    await source.save();
    assert.deepEqual([saveRequestOf(source), agent.read({ since: 0 }).reviews.filter(r => r.kind === 'save-request').length], [undefined, 1]);
  });

  it('wakes a waiting read when the person takes back a direct change, and reports it with the batch', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const t = toolsOver({ w3: source });
    const edit = await t.edit({ key: 'w3', ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }], mode: 'direct' });
    const since = source.getState().revision;
    const pending = t.call('jinshu_read', { key: 'w3', since, waitMs: 20_000 });
    await Promise.resolve();
    source.undo(edit.data.batchId);
    const res = await pending;
    assert.deepEqual(res.data.reviews.map(r => [r.kind, r.batchId, r.blockIds]), [['undone', edit.data.batchId, ['p2']]]);
    source.redo();
    const after = await t.call('jinshu_read', { key: 'w3', since: res.data.revision });
    assert.deepEqual(after.data.reviews.map(r => r.kind), ['redone']);
  });

  it('reports a save conflict waiting, then how the person settled it; theirs drops the agent\'s unsaved edit', async () => {
    const theirs = createDocument({ title: 'Week 3', blocks: [paragraph('Stored text.', { id: 'p1' })] });
    for (const resolution of ['theirs', 'mine', 'copy']) {
      let calls = 0;
      const source = createJinshuSource({
        key: 'w3',
        defaultDoc: lesson(),
        agentSave: 'allow',
        saveAs: async () => ({ status: 'saved' }),
        save: async () => (++calls === 1 ? { status: 'conflict', remoteDoc: theirs, remoteVersion: 'v9' } : { status: 'saved', version: 'v10' }),
      });
      const t = toolsOver({ w3: source });
      await t.edit({ key: 'w3', ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }], mode: 'direct' });
      await t.call('jinshu_save', { key: 'w3' });
      const waiting = await t.call('jinshu_read', { key: 'w3', since: source.getState().revision });
      assert.equal(waiting.data.conflict, true, resolution);
      const pending = t.call('jinshu_read', { key: 'w3', since: waiting.data.revision, waitMs: 20_000 });
      await Promise.resolve();
      await settleConflict(source, resolution);
      const res = await pending;
      assert.deepEqual(res.data.reviews.map(r => [r.kind, r.answer]), [['conflict', resolution]]);
      assert.equal(res.data.conflict, false);
      assert.equal(source.getState().doc.blocks.some(b => b.id === 'p2'), resolution === 'mine');
    }
  });

  it('an agent that takes back its suggestion is told so, and nobody is said to have turned it down', () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const [mine, other] = ['one', 'two'].map(id => agentAs(source, { kind: 'agent', id }));
    const asked = mine.apply([{ op: 'edit', id: 'p1', find: 'First', replace: 'New' }], { base: source.getState().revision });
    const since = source.getState().revision;
    assert.equal(other.undo(asked.suggestionId).status, 'refused');
    const { status, suggestionId } = mine.undo();
    assert.deepEqual([status, suggestionId, suggestionsOf(source), source.getState().canUndo], ['withdrawn', asked.suggestionId, [], false]);
    assert.deepEqual([mine.read({ since }).reviews, source.getState().revision > since], [[], true]);
  });

  it('does not report an agent undoing its own change', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const t = toolsOver({ w3: source });
    await t.edit({ key: 'w3', ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }], mode: 'direct' });
    const since = source.getState().revision;
    await t.call('jinshu_undo', { key: 'w3' });
    assert.deepEqual((await t.call('jinshu_read', { key: 'w3', since })).data.reviews, []);
  });
});

describe('Shared sources', () => {
  it('opens one source per key, shared by a page and the tools', async () => {
    let loads = 0;
    const sources = createJinshuSources(key =>
      key === 'w3' ? { load: async () => (loads++, { doc: lesson(), version: 'v1' }) } : null,
    );
    const page = await sources.open('w3');
    const tools = createJinshuTools({ documents: sources, list: () => [] });
    const run = (name, args) => tools.find(x => x.name === name).run({ key: 'w3', ...args }, agentCall());
    await run('jinshu_read');
    const res = await run('jinshu_edit', { mode: 'direct', ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Agent' }] });
    assert.equal(res.status, 'ok');
    assert.equal(await sources.open('w3'), page);
    assert.equal(loads, 1);
    assert.equal(plainText(page.getState().doc.blocks[1].runs), 'Agent paragraph.');
    assert.equal(await sources.open('nope'), null);
    assert.equal(sources.peek('nope'), undefined);
  });

  it('a page leaving keeps the source and its draft; the next page sees what changed while away', async () => {
    const sources = createJinshuSources(key => (key === 'w3' ? { load: async () => ({ doc: lesson(), version: 'v1' }) } : null));
    const data = {};
    let updates = 0;
    const unload = new AbortController();
    const visible = { watch: () => () => {} };
    const page = { update: recipe => (updates += 1, recipe(data)), signal: unload.signal, visible };
    const source = await sources.bind(page, (d, doc) => void (d.doc = doc)).show('w3');
    assert.equal(data.doc.status, 'ready');
    assert.equal(data.doc.saveStatus, 'saved');
    const first = fakeChannel();
    sources.serve({ doc: 'w3', role: 'editor' }, first);
    await wait(0);
    assert.equal(source.getState().viewers, 1);
    await first.close();
    unload.abort();
    const seen = updates;
    assert.equal(source.getState().viewers, 0);
    const res = await toolsOver({ w3: source }).edit({ key: 'w3', ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Later' }], mode: 'direct' });
    assert.equal(res.status, 'ok');
    const next = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, next);
    const away = next.sent.find(m => m.t === 'agent-batches');
    assert.equal(away.batches[0].away, true);
    assert.deepEqual(away.batches[0].blockIds, ['p2']);
    assert.equal(plainText(source.getState().doc.blocks[2].runs), 'Later paragraph.');
    assert.equal(updates, seen, 'an unloaded page hears nothing');
  });

  it('the person stops an agent: its next edit is refused until it reads again', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const t = toolsOver({ w3: source });
    const ch = fakeChannel();
    serveOn(source, undefined, ch);
    await t.edit({ key: 'w3', ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }], mode: 'direct' });
    const writing = source.getState().activities[0];
    assert.equal(writing.kind, 'writing');
    ch.emit({ t: 'stop-agent', originId: writing.origin.id });
    const refused = await t.call('jinshu_edit', { key: 'w3', ops: [{ op: 'delete', id: 'p3' }], mode: 'direct' });
    assert.equal(refused.code, 'STOPPED');
    const read = await t.call('jinshu_read', { key: 'w3' });
    assert.equal(read.data.stopped, true);
    const again = await t.edit({ key: 'w3', ops: [{ op: 'delete', id: 'p3' }], mode: 'direct' });
    assert.equal(again.status, 'ok');
  });

  it('stopping an agent ends its own stream, with what it wrote kept to review, and tells it as any other stop; another one goes on', () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const [writer, other] = ['writer', 'other'].map(id => agentAs(source, { kind: 'agent', id }));
    writer.read();
    const stream = writer.stream({ at: { end: 'doc' }, mode: 'direct' });
    stream.push('<p>One.</p>');
    other.activity('reading', ['p1']);
    source.stopAgent('other');
    const { revision } = source.getState();
    assert.deepEqual([stream.push('<p>Two.</p>').problems, suggestionsOf(source)], [[], []]);
    source.stopAgent('writer');
    const [kept] = suggestionsOf(source);
    assert.deepEqual(opsOf(kept)[0].blocks.map(b => plainText(b.runs)), ['One.', 'Two.']);
    assert.deepEqual(source.getState().activities, []);
    const codes = answer => answer.problems.map(p => p.code);
    assert.deepEqual([codes(stream.push('<p>Three.</p>')), codes(stream.finish()), stream.finish().suggestionId], [['STOPPED'], ['STOPPED'], kept.id]);
    const again = () => writer.stream({ at: { end: 'doc' } });
    assert.deepEqual([codes(again().push('<p>Three.</p>')), codes(writer.apply([{ op: 'delete', id: 'p3' }], { base: source.getState().revision }))], [['STOPPED'], ['STOPPED']]);
    const { stopped, reviews, suggestionIds } = writer.read({ since: revision });
    assert.deepEqual([stopped, reviews.map(r => [r.kind, r.origin.id]), suggestionIds], [true, [['stop', 'writer']], [kept.id]]);
    assert.deepEqual(codes(again().push('<p>Three.</p>')), []);
  });

  describe('an id an agent writes for a new block', () => {
    const open = () => createJinshuSource({ key: 'w3', largeAgentEdits: 'direct', defaultDoc: createDocument({ blocks: [paragraph('First.', { id: 'p1' }), paragraph('Second.', { id: 'p2' })] }) });
    const textsIn = blocks => blocks.flatMap(b => [...(b.runs ? [plainText(b.runs)] : []), ...(b.items ?? b.columns ?? []).flatMap(i => [...(i.runs ? [plainText(i.runs)] : []), ...textsIn(i.blocks ?? [])]), ...(b.rows ?? []).flatMap(r => r.cells.map(c => plainText(c.runs))), ...textsIn(b.blocks ?? [])]);
    const idsIn = blocks => blocks.flatMap(b => [b.id, ...(b.items ?? b.columns ?? b.rows ?? []).flatMap(i => [i.id, ...idsIn(i.blocks ?? [])]), ...idsIn(b.blocks ?? [])]);
    const writers = {
      stream: (agent, markup, mode) => {
        agent.read();
        const stream = agent.stream({ at: { end: 'doc' }, mode });
        for (let i = 0; i < markup.length; i += 7) stream.push(markup.slice(i, i + 7));
        return stream.finish();
      },
      markup: (agent, markup, mode) => agent.apply([{ op: 'insert', at: { end: 'doc' }, markup }], { base: agent.read().revision, mode }),
      blocks: (agent, markup, mode) => agent.apply([{ op: 'insert', at: { end: 'doc' }, blocks: markupToBlocks(markup).blocks }], { base: agent.read().revision, mode }),
    };

    for (const [how, write] of Object.entries(writers)) {
      it(`costs no text and names nothing else when it is taken, repeated or not one (${how})`, () => {
        for (const [markup, unusable, kept] of [
          ['<p id="p1">A</p>', ['p1'], []],
          ['<p id="n">A</p><p id="n">B</p>', ['n'], ['n']],
          ['<p id="My Para!">A</p><h2 id="">B</h2>', ['My Para!'], []],
          ['<list id="l"><li id="x">A</li><li id="x">B</li></list>', ['x'], ['l', 'x']],
          ['<columns id="c"><col id="x"><p>A</p></col><col id="x"><p id="p2">B</p></col></columns>', ['x', 'p2'], ['c', 'x']],
          ['<table id="t"><tr id="r"><td>A</td></tr><tr id="r"><td>B</td></tr></table>', ['r'], ['t', 'r']],
          ['<p id="waits">A</p>', ['waits'], []],
        ]) for (const mode of ['direct', 'suggest']) {
          const source = open();
          agentAs(source, { kind: 'agent', id: 'other' }).apply([{ op: 'insert', at: { start: 'doc' }, markup: '<p id="waits">Waiting.</p>' }], { base: source.getState().revision, mode: 'suggest' });
          const { problems } = write(agentAs(source, { kind: 'agent', id: 'a' }), markup, mode);
          const what = `${markup} ${mode}`;
          assert.deepEqual(problems.map(p => [p.severity, unusable.every(id => p.message.includes(`"${id}" is now "`))]), [['warning', true]], what);
          assert.ok(source.answerAllSuggestions('accept').problems.every(p => p.severity !== 'error'), what);
          const { blocks } = source.getState().doc;
          assert.deepEqual(textsIn(blocks).sort(), ['First.', 'Second.', 'Waiting.', 'A', ...(markup.includes('B') ? ['B'] : [])].sort(), what);
          const ids = idsIn(blocks);
          assert.deepEqual([new Set(ids).size, kept.filter(id => !ids.includes(id))], [ids.length, []], what);
          assert.equal(plainText(blocks.find(b => b.id === 'p1').runs), 'First.', what);
        }
      });

      it(`a link in the same writing goes where it was meant (${how})`, () => {
        for (const id of ['plan', 'Overview', 'sec.1']) for (const isFirst of [true, false]) {
          const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [heading(2, 'Old plan', { id: 'plan' })] }) });
          const link = `<p>See <a href="#${id}">the plan</a> and <a href="#No such">more</a>.</p>`;
          const { problems } = write(agentAs(source, { kind: 'agent', id: 'a' }), isFirst ? `${link}<h2 id="${id}">Plan</h2>` : `<h2 id="${id}">Plan</h2>${link}`, 'direct');
          const [one, two] = source.getState().doc.blocks.slice(1);
          assert.deepEqual((isFirst ? one : two).runs.filter(r => r.link), [{ text: 'the plan', link: `#${(isFirst ? two : one).id}` }], id);
          assert.equal(how === 'blocks' || problems.some(p => p.message.includes('"#No such"')), true, id);
        }
      });
    }

    it('a link in one op of a batch goes to the block another op wrote, whatever the op', () => {
      const PLAN = [{ op: 'insert', at: { end: 'doc' }, markup: '<h2 id="t">Plan</h2>' }, { op: 'insert', at: { end: 'doc' }, markup: '<h2 id="Overview">Plan</h2>' }];
      for (const [i, id] of ['t', 'Overview'].entries()) for (const [what, op] of [
        ['insert', { op: 'insert', at: { start: 'doc' }, markup: `<p><a href="#${id}">See</a></p>` }],
        ['blocks', { op: 'insert', at: { start: 'doc' }, blocks: [paragraph([{ text: 'See', link: `#${id}` }])] }],
        ['replace', { op: 'replace', id: 'p', markup: `<p><a href="#${id}">See</a></p>` }],
        ['edit', { op: 'edit', id: 'p', find: 'First', replace: `<a href="#${id}">See</a>` }],
        ['row', { op: 'table-row', id: 'table', action: 'insert', cells: [{ runs: [{ text: 'See', link: `#${id}` }] }] }],
      ]) for (const ops of [[op, PLAN[i]], [PLAN[i], op]]) for (const mode of ['direct', 'suggest']) {
        const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [paragraph('First.', { id: 'p' }), paragraph('Taken.', { id: 't' }), table(['A'], [['1']], { id: 'table' })] }) });
        agentAs(source, { kind: 'agent', id: 'a' }).apply(ops, { base: source.getState().revision, mode });
        if (mode === 'suggest') source.answerAllSuggestions('accept');
        const { blocks } = source.getState().doc;
        const plan = blocks.find(b => b.type === 'heading');
        assert.deepEqual(JSON.stringify(blocks).match(/"link":"[^"]*"/g), [`"link":"#${plan?.id}"`], `${what} ${id} ${mode}`);
        // Doing it again goes to the same block.
        source.undo();
        source.redo();
        assert.deepEqual(source.getState().doc.blocks, blocks, `${what} ${id} ${mode}`);
      }
    });

    it('that it could not have reaches no other block, in the same batch or later, until it reads again', () => {
      const source = open();
      const agent = agentAs(source, { kind: 'agent', id: 'a' });
      const apply = ops => agent.apply(ops, { base: source.getState().revision, mode: 'direct' }).problems.map(p => [p.severity, p.code]);
      const insert = { op: 'insert', at: { end: 'doc' }, markup: '<p id="p1">New.</p>' };
      const remove = { op: 'delete', id: 'p1' };
      assert.deepEqual(apply([insert, remove]), [['error', 'AMBIGUOUS_MATCH']]);
      assert.deepEqual(source.getState().doc.blocks.map(b => b.id), ['p1', 'p2']);
      assert.deepEqual(apply([insert]), [['warning', 'INVALID']]);
      assert.deepEqual([apply([remove]), apply([{ op: 'insert', at: { after: 'p1' }, markup: '<p>x</p>' }])], [[['error', 'AMBIGUOUS_MATCH']], [['error', 'AMBIGUOUS_MATCH']]]);
      agent.read();
      assert.deepEqual(apply([remove]), []);
      assert.deepEqual(source.getState().doc.blocks.map(b => plainText(b.runs)), ['Second.', 'New.']);
      // In one batch a block may still take the place, and the id, of one that goes.
      assert.deepEqual([apply([{ op: 'delete', id: 'p2' }, { op: 'insert', at: { start: 'doc' }, markup: '<p id="p2">Second again.</p>' }]), source.getState().doc.blocks[0].id], [[], 'p2']);
    });
  });

  it('in a document from a template an agent fills the slots, which reading names, and nothing else; the person may change all of it', async () => {
    const doc = createDocument({
      title: 'Report',
      blocks: [
        heading(1, 'Report', { id: 'h' }), paragraph('Goal?', { id: 'goal' }), quote([paragraph('Findings?', { id: 'q1' })], { id: 'found' }), image('app://none.png', { id: 'shot', alt: '' }),
        { type: 'list', id: 'steps', style: 'ordered', items: [{ id: 's1', runs: [{ text: 'First' }] }] },
        { type: 'details', id: 'more', summary: [{ text: 'Title?' }], blocks: [paragraph('Fixed.', { id: 'm1' })] },
        { type: 'columns', id: 'cols', columns: [{ id: 'c1', blocks: [paragraph('Left', { id: 'l' })] }, { id: 'c2', blocks: [paragraph('Right', { id: 'r' })] }] },
        { type: 'table', id: 'tab', rows: [{ id: 'r1', cells: [{ runs: [{ text: 'A' }] }] }] },
        paragraph('Signed', { id: 'end' }),
      ],
    });
    const slots = {
      goal: { blockId: 'goal', kind: 'inline', description: 'The goal in one line' },
      found: { blockId: 'found', kind: 'blocks', description: 'What was found', maxBlocks: 2 },
      shot: { blockId: 'shot', kind: 'attributes', description: 'A picture of it' },
      steps: { blockId: 'steps', kind: 'blocks', description: 'The steps', maxBlocks: 2 },
      more: { blockId: 'more', kind: 'inline', description: 'The title of the fold' },
      left: { blockId: 'c1', kind: 'blocks', description: 'The left side', maxBlocks: 1 },
      rows: { blockId: 'tab', kind: 'blocks', description: 'The numbers', maxBlocks: 1 },
    };
    const item = '<list><li>Next</li></list>';
    const line = [paragraph('New.', { id: 'n' })];
    for (const [ops, names] of [
      [[{ op: 'edit', id: 'goal', find: 'Goal?', replace: 'To <b>ship</b>.' }]],
      [[{ op: 'replace', id: 'goal', markup: '<p>To ship.</p>' }]],
      [[{ op: 'insert', at: { end: 'found' }, blocks: line }, { op: 'edit', id: 'q1', find: 'Findings?', replace: 'Two.' }]],
      [[{ op: 'delete', id: 'q1' }, { op: 'insert', at: { start: 'found' }, blocks: line }]],
      [[{ op: 'update', id: 'shot', attributes: { src: 'app://a.png', alt: 'A plot' } }]],
      [[{ op: 'edit', id: 'h', find: 'Report', replace: 'Mine' }], '"h"'],
      [[{ op: 'edit', id: 'goal', find: 'Goal?', replace: 'Ship.' }, { op: 'delete', id: 'end' }], '"doc"'],
      [[{ op: 'set-meta', title: 'Mine' }], '"doc"'],
      [[{ op: 'insert', at: { end: 'doc' }, blocks: line }], '"doc"'],
      [[{ op: 'insert', at: { after: 'goal' }, blocks: line }], '"doc"'],
      [[{ op: 'set-type', id: 'goal', type: 'heading', level: 2 }], '"goal"'],
      [[{ op: 'move', id: 'goal', to: { start: 'doc' } }], '"doc"'],
      [[{ op: 'insert', at: { end: 'found' }, blocks: [...line, paragraph('More.', { id: 'n2' })] }], '"found" holds 2 blocks at most'],
      [[{ op: 'insert', at: { end: 'steps' }, markup: item }]],
      [[{ op: 'insert', at: { start: 'steps' }, markup: item }, { op: 'insert', at: { end: 'steps' }, blocks: line }], '"steps" holds 2 items at most'],
      [[{ op: 'update', id: 'more', attributes: { summary: [{ text: 'Why' }] } }]],
      [[{ op: 'edit', id: 'm1', find: 'Fixed.', replace: 'Mine.' }], '"m1"'],
      [[{ op: 'insert', at: { end: 'c1' }, blocks: line }], '"c1" holds 1 blocks at most'],
      [[{ op: 'insert', at: { end: 'c2' }, blocks: line }], '"c2"'],
      [[{ op: 'table-row', id: 'tab', action: 'insert', cells: [{ runs: [{ text: 'B' }] }] }], '"tab" holds 1 rows at most'],
    ]) {
      const source = createJinshuSource({ key: 'w3', template: { id: 't', doc, slots } });
      const { revision } = source.getState();
      const apply = origin => applyBatch(source, { batchId: origin.kind, origin, base: source.getState().revision, ops, mode: 'direct' }).problems.map(p => p.message);
      const [said, ...more] = apply({ kind: 'agent', id: 'a' });
      const what = JSON.stringify(ops);
      assert.deepEqual(more, [], what);
      assert.equal(source.getState().revision, names ? revision : revision + 1, what);
      if (!names) continue;
      assert.ok(said.includes(names), said);
      assert.deepEqual(apply({ kind: 'person', id: 'me' }), [], what);
    }

    const template = { id: 't', doc, slots };
    const source = createJinshuSource({ key: 'w3', template });
    applyBatch(source, { batchId: 'gone', origin: { kind: 'person', id: 'me' }, base: source.getState().revision, ops: [{ op: 'delete', id: 'shot' }] });
    const { data } = await toolsOver({ w3: source }).call('jinshu_read', { key: 'w3', outline: true });
    assert.deepEqual(data.slots.map(({ name, blockId }) => `${name}:${blockId}`), ['goal:goal', 'found:found', 'steps:steps', 'more:more', 'left:c1', 'rows:tab']);
    assert.deepEqual(data.slots[1], { name: 'found', ...slots.found });

    for (const [slot, says] of [
      [{ blockId: 'gaol', kind: 'inline' }, /slot "s" names the block "gaol".*"goal"/],
      [{ blockId: 'found', kind: 'inline' }, /of type quote, which takes 'blocks'/],
      [{ blockId: 'more', kind: 'text' }, /of type details, which takes 'inline' .*'blocks' .*or 'attributes'/],
      [{ blockId: 'goal', kind: 'inline', maxBlocks: 2 }, /`maxBlocks`/],
      [{ blockId: 'goal', kind: 'inline', description: '' }, /`description`/],
    ]) assert.throws(() => createJinshuSource({ key: 'w3', template: { ...template, slots: { s: { description: 'x', ...slot } } } }), says);
    assert.throws(() => createJinshuSource({ key: 'w3', format: 'markdown', template }), /`template` needs/);
  });

  it('the slots of a template hold in the documents made from it, and an agent may edit every other one freely', async () => {
    const template = { id: 'report', doc: createDocument({ blocks: [heading(1, 'Report', { id: 'h' }), paragraph('Goal?', { id: 'goal' })] }), slots: { goal: { blockId: 'goal', kind: 'inline', description: 'The goal' } } };
    let stored = null;
    const source = createJinshuSource({ key: 'w3', template, save: async ({ doc }) => ((stored = doc), { status: 'saved', version: 'v1' }) });
    applyBatch(source, { batchId: 'b', origin: { kind: 'person', id: 'me' }, base: source.getState().revision, ops: [{ op: 'edit', id: 'goal', find: 'Goal?', replace: 'To ship.' }] });
    await source.save();
    for (const [what, doc, isBound] of [
      ['made from it, saved and opened again', stored, true],
      ['not made from it', lesson(), false],
      ['made from an earlier one', { ...stored, template: 'old-report' }, false],
    ]) {
      const t = toolsOver({ w3: createJinshuSource({ key: 'w3', template, defaultDoc: doc }) });
      const { data } = await t.call('jinshu_read', { key: 'w3' });
      assert.equal(data.slots?.length, isBound ? 1 : undefined, what);
      const res = await t.call('jinshu_edit', { key: 'w3', mode: 'direct', ops: [{ op: 'update', id: 'h', attributes: { level: 2 } }] });
      assert.equal(res.status, isBound ? 'error' : 'ok', `${what}: ${res.message}`);
    }
  });
});

describe('what an agent insert touched', () => {
  it('names the added blocks, not the anchor, so the mark and an undo point at the new text', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const tools = toolsOver({ w3: source });
    const edit = await tools.edit({ key: 'w3', ops: [{ op: 'insert', at: { after: 'p1' }, markup: '<p>Added.</p>' }], mode: 'direct' });
    const added = source.getState().doc.blocks[2].id;
    const since = source.getState().revision;
    source.undo(edit.data.batchId);
    const read = await tools.call('jinshu_read', { key: 'w3', since, outline: true });
    const undone = read.data.reviews.find(r => r.kind === 'undone');
    assert.deepEqual(undone.blockIds, [added]);
  });
});

describe('what an agent insert touched, nested', () => {
  it('counts a new callout as one change, not one per paragraph inside it', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const tools = toolsOver({ w3: source });
    const edit = await tools.edit({ key: 'w3', ops: [{ op: 'insert', at: { after: 'p1' }, markup: '<callout tone="info"><p>One.</p><p>Two.</p></callout>' }], mode: 'direct' });
    const callout = source.getState().doc.blocks[2].id;
    const since = source.getState().revision;
    source.undo(edit.data.batchId);
    const read = await tools.call('jinshu_read', { key: 'w3', since, outline: true });
    assert.deepEqual(read.data.reviews.find(r => r.kind === 'undone').blockIds, [callout]);
  });
});

describe('jinshu_undo is scoped to the calling agent', () => {
  const other = agentCall({ conversation: 'conv-2' });

  it("refuses a batchId of the person's edit or another agent's", async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const t = toolsOver({ w3: source });
    applyBatch(source, { batchId: 'h1', origin: { kind: 'person', id: 'local' }, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Mine' }] });
    const theirs = await t.edit({ key: 'w3', ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Theirs' }], mode: 'direct' }, other);
    for (const batchId of ['h1', theirs.data.batchId]) {
      const res = await t.call('jinshu_undo', { key: 'w3', id: batchId });
      assert.equal(res.error?.code ?? res.code, 'NOT_FOUND', JSON.stringify(res));
    }
    const blocks = source.getState().doc.blocks;
    assert.equal(plainText(blocks[1].runs), 'Mine paragraph.');
    assert.equal(plainText(blocks[2].runs), 'Theirs paragraph.');
  });

  it("still lets the person take back an agent's batch by id", async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const t = toolsOver({ w3: source });
    const edit = await t.edit({ key: 'w3', ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }], mode: 'direct' });
    assert.deepEqual(source.undo(edit.data.batchId).problems, []);
    assert.equal(plainText(source.getState().doc.blocks[2].runs), 'Second paragraph.');
  });

  it('tells an agent from an external origin that shares its id', () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const agent = { kind: 'agent', id: 'shared' };
    const external = { kind: 'app', id: 'shared' };
    applyBatch(source, { batchId: 'e1', origin: external, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Outside' }] });
    assert.equal(agentAs(source, agent).undo('e1').problems[0]?.code, 'NOT_FOUND');
    assert.equal(plainText(source.getState().doc.blocks[1].runs), 'Outside paragraph.');
  });

  it('keeps an earlier undone batch undone when a later one is undone', () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const person = { kind: 'person', id: 'local' };
    applyBatch(source, { batchId: 'h1', origin: person, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Mine' }] });
    applyBatch(source, { batchId: 'a1', origin: { kind: 'agent', id: 'helper/conv-1' }, base: source.getState().revision, ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }] });
    source.undo('h1');
    source.undo('a1');
    assert.deepEqual(source.getState().doc.blocks.map(b => plainText(b.runs)), ['Week 3', 'First paragraph.', 'Second paragraph.', 'Third.']);
  });

  it('redoes only what the same actor undid', () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const person = { kind: 'person', id: 'local' };
    const agent = { kind: 'agent', id: 'helper/conv-1' };
    applyBatch(source, { batchId: 'h1', origin: person, base: source.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Mine' }] });
    applyBatch(source, { batchId: 'a1', origin: agent, base: source.getState().revision, ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }] });
    const ch = fakeChannel();
    serveOn(source, { doc: 'w3', role: 'editor' }, ch);
    source.undo('h1');
    agentAs(source, agent).undo('a1');
    assert.equal(ch.sent.findLast(m => m.t === 'history').canRedo, true);
    assert.deepEqual(source.redo().problems, []);
    assert.equal(plainText(source.getState().doc.blocks[1].runs), 'Mine paragraph.');
    assert.equal(plainText(source.getState().doc.blocks[2].runs), 'Second paragraph.');
    assert.equal(ch.sent.findLast(m => m.t === 'history').canRedo, false, 'what the agent took back is not the person’s to redo');
    assert.deepEqual(source.redo().problems, [], 'nothing left to redo is not an error');
    assert.equal(plainText(source.getState().doc.blocks[2].runs), 'Second paragraph.');
  });

  it('an agent whose change the person wrote over is told to read again, not of a way to give that up', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const agent = source.agent({ id: 'a' });
    const { batchId } = agent.apply([{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }], { base: source.getState().revision, mode: 'direct' });
    source.apply([{ op: 'edit', id: 'p2', find: 'Next', replace: 'Mine' }], { by: 'person' });
    const [own, persons] = [agent.undo(), source.undo(batchId)].map(({ status, problems: [{ message }] }) => [status, message]);
    assert.deepEqual([own[0], /Read again/.test(own[1]), /includeLaterEdits/.test(own[1])], ['refused', true, false]);
    assert.deepEqual([persons[0], /includeLaterEdits/.test(persons[1])], ['refused', true]);
  });

  it('keeps a redo that fails to apply, so it can be tried again', () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const agent = { kind: 'agent', id: 'helper/conv-2' };
    applyBatch(source, { batchId: 'h1', origin: { kind: 'person', id: 'local' }, base: source.getState().revision, ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }] });
    source.undo();
    applyBatch(source, { batchId: 'b1', origin: agent, base: source.getState().revision, ops: [{ op: 'delete', id: 'p2' }] });
    assert.ok(source.redo().problems.some(p => p.severity === 'error'));
    agentAs(source, agent).undo('b1');
    assert.deepEqual(source.redo().problems, []);
    assert.equal(plainText(source.getState().doc.blocks[2].runs), 'Next paragraph.');
  });
});

describe('Agent tools: what is not as the schema says is refused with what to send', () => {
  const GOOD = {
    jinshu_list: { query: 'Week' },
    jinshu_read: { key: 'w3', since: 5, waitMs: 0, outline: false, range: { from: 'h', to: 'p1' }, search: 'First' },
    jinshu_edit: { key: 'w3', note: 'Clearer', mode: 'direct', ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Opening' }] },
    jinshu_undo: { key: 'w3', id: 'b1' },
    jinshu_save: { key: 'w3', summary: 'Done' },
  };
  const VALUES = [null, 'five', '5', 5, 1.5, -1, true, [], ['x'], {}, { x: 1 }];
  const kindOf = v => (Array.isArray(v) ? 'array' : v === null ? 'null' : typeof v);
  const open = () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), save: async () => ({ status: 'saved', version: 'v2' }) });
    return { source, t: toolsOver({ w3: source }) };
  };

  it('a wrong type in any argument of any tool, or a name none has, changes nothing', async () => {
    for (const [name, args] of Object.entries(GOOD)) {
      for (const key of [...Object.keys(args), 'extra']) {
        for (const value of VALUES) {
          if (kindOf(value) === kindOf(args[key]) && key !== 'range' && !(typeof value === 'number' && (value < 0 || value % 1)) && !(key === 'ops' && value.length === 0) && key !== 'mode') continue;
          if (key === 'range' && kindOf(value) === 'object' && !('x' in value)) continue;
          const { source, t } = open();
          const said = `${name} ${key}: ${JSON.stringify(value)}`;
          const result = await t.call(name, { ...args, [key]: value });
          assert.equal(result.status, 'error', said);
          assert.equal(result.code, 'INVALID', said);
          assert.ok(result.message.startsWith(`${name}`) && result.message.includes(`"${key}"`), `${said} -> ${result.message}`);
          assert.equal((await t.assess(name, { ...args, [key]: value })).effect, 'read', `${said}: nobody is asked to allow what is refused`);
          assert.equal(source.getState().history.length, 0, said);
        }
      }
    }
  });

  it('`ops` as JSON text, as one op, empty or left out says to send a list', async () => {
    const { t } = open();
    const [op] = GOOD.jinshu_edit.ops;
    for (const ops of [JSON.stringify([op]), op, [], undefined]) {
      const { ops: _, ...rest } = GOOD.jinshu_edit;
      const result = await t.call('jinshu_edit', ops === undefined ? rest : { ...rest, ops });
      assert.equal(result.status, 'error');
      assert.match(result.message, /"ops".*\[\{ "op": "edit"/, JSON.stringify(ops));
    }
    assert.match((await t.call('jinshu_edit', { ...GOOD.jinshu_edit, ops: '[]', mode: 'direct' })).message, /not JSON text/);
  });

  it('a slip inside an op is named by its place', async () => {
    for (const [op, words] of [
      ['x', /ops\[1\].*an object/], [null, /ops\[1\]/], [{ id: 'p1' }, /ops\[1\]\.op/], [{ op: 'edit', id: 'p1', find: 'a', replace: 'b', all: 'yes' }, /ops\[1\]\.all.*boolean/],
      [{ op: 'delete', id: 'p1', force: true }, /ops\[1\].*"force"/], [{ op: 'insert', at: 'p1', markup: '<p>x</p>' }, /ops\[1\]\.at/], [{ op: 'retitle', title: 'x' }, /"retitle", is no operation; there are insert, .*set-meta/],
    ]) {
      const { t, source } = open();
      const result = await t.call('jinshu_edit', { ...GOOD.jinshu_edit, ops: [GOOD.jinshu_edit.ops[0], op], mode: 'direct' });
      assert.equal(result.status, 'error', JSON.stringify(op));
      assert.match(result.message, words);
      assert.equal(source.getState().history.length, 0);
    }
  });

  it('a long document is read, outlined and searched part by part, each block once and whole, from the id the part before gives', async () => {
    const N = 900;
    const words = i => `Paragraph ${i}, ${i % 3 ? 'plain' : 'needle'} words that make it long enough to matter to a reader of it.`;
    const plain = Array.from({ length: N }, (_, i) => paragraph(words(i), { id: `p${i}` }));
    const headed = plain.flatMap((block, i) => [heading(2, `Part ${i} ${'of the plan '.repeat(4)}`, { id: `h${i}` }), block]);
    const ids = plain.map(block => block.id);
    for (const [what, blocks, args, expected] of [
      ['all of it', plain, {}, ids],
      ['a range', plain, { range: { to: 'p700' } }, ids.slice(0, 701)],
      ['what was found, with its neighbors', plain, { search: 'NEEDLE' }, ids.slice(0, -1)],
      ['the outline of one without headings', plain, { outline: true }, ids],
      ['the headings', headed, { outline: true }, ids.map((_, i) => `h${i}`)],
      ['what changed', plain, { since: true }, ids.filter((_, i) => i % 2 === 0)],
    ]) {
      const source = createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks }) });
      const t = toolsOver({ w3: source });
      const since = source.getState().revision;
      if (args.since) applyBatch(source, { batchId: 'm', origin: { kind: 'person', id: 'me' }, base: since, ops: ids.filter((_, i) => i % 2 === 0).map(id => ({ op: 'edit', id, find: 'Paragraph', replace: 'Passage' })) });
      const [seen, parts] = [[], []];
      for (let range = args.range; parts.length < 20;) {
        const { data } = await t.call('jinshu_read', { key: 'w3', ...args, ...(args.since ? { since } : {}), ...(range ? { range } : {}) });
        parts.push(data);
        assert.ok(data.markup.length < 33_000, `${what}: ${data.markup.length}`);
        seen.push(...[...data.markup.matchAll(/^(?:- \[|<|\s+- \[)\w+ id="(\w+)"/gm)].map(([, id]) => id));
        if (!data.next) break;
        assert.ok(data.markup.includes(`from: "${data.next}"`), 'the text says how to go on');
        range = { ...args.range, from: data.next };
      }
      assert.ok(parts.length > 1, what);
      // A neighbor may stand at the end of one part and at the start of the next.
      assert.deepEqual(args.search ? [...new Set(seen)] : seen, expected, what);
    }
  });

  it('names a new block whose id was taken, whether the edit waits or not', async () => {
    for (const mode of ['suggest', 'direct']) {
      const { t, source } = open();
      const { data } = await t.edit({ key: 'w3', mode, ops: [{ op: 'insert', at: { end: 'doc' }, markup: '<p id="p1">New.</p>' }] });
      assert.match(data.problems.map(p => p.message).join(), /"p1" is now "/, mode);
    }
  });

  it('a block longer than a part is read whole, and an id inside a block stands for that block', async () => {
    const long = { id: 'l', type: 'list', style: 'bullet', items: Array.from({ length: 800 }, (_, i) => ({ id: `i${i}`, runs: [{ text: `Item ${i} with some words in it to make the list long.` }] })) };
    const t = toolsOver({ w3: createJinshuSource({ key: 'w3', defaultDoc: createDocument({ blocks: [paragraph('Before.', { id: 'a' }), long, paragraph('After.', { id: 'z' })] }) }) });
    const { data } = await t.call('jinshu_read', { key: 'w3', range: { from: 'i700' } });
    assert.deepEqual([data.markup.includes('Item 0 '), data.markup.includes('Item 799 '), data.markup.includes('Before.'), data.next], [true, true, false, 'z']);
  });

  it('a read since a revision the document never had gives all of it, at once; a range that is not there is an error', async () => {
    const { t, source } = open();
    const { revision } = source.getState();
    for (const other of [revision - 1, revision + 1]) {
      assert.match((await t.call('jinshu_read', { key: 'w3', since: other, waitMs: 20_000 })).data.markup, /First paragraph[^]*Second paragraph/);
    }
    assert.equal((await t.call('jinshu_read', { key: 'w3', range: { from: 'gone' } })).code, 'NOT_FOUND');
    assert.equal((await t.call('jinshu_read', { key: 'w3', range: { from: 'p2', to: 'p1' } })).code, 'INVALID');
    for (const [name, args] of Object.entries(GOOD)) {
      const { t } = open();
      if (name !== 'jinshu_undo') assert.notEqual((await (name === 'jinshu_edit' ? t.edit(args) : t.call(name, args))).status, 'error', name);
    }
  });
});

describe('An agent that names no revision changes only what it has read', () => {
  const PERSON = { kind: 'person', id: 'editor' };
  const long = 'Words that fill the page. '.repeat(900);
  const open = (blocks = [heading(1, 'Plan', { id: 'h' }), paragraph('First.', { id: 'p1' }), paragraph('Second.', { id: 'p2' }), list('bullet', [listItem('Milk', { id: 'i1' }), listItem('Eggs', { id: 'i2' })], { id: 'l' })]) => {
    const source = createJinshuSource({ key: 'w3', largeAgentEdits: 'direct', defaultDoc: createDocument({ title: 'Plan', blocks }) });
    const agent = source.agent({ id: 'helper' });
    return {
      source, agent,
      other: source.agent({ id: 'other' }),
      person: (...ops) => applyBatch(source, { batchId: `p${source.getState().revision}`, origin: PERSON, base: source.getState().revision, ops }),
      edit: (id, replace = 'New') => agent.apply([{ op: 'replace', id, markup: `<p>${replace}</p>` }], { mode: 'direct' }),
      rewrite: () => agent.apply([{ op: 'rewrite', markup: '<p>All new.</p>' }], { mode: 'direct' }),
    };
  };
  const [ok, unread, changed] = [[undefined, /^$/], ['changed-since', /was not read yet\. Read it before you change it\./], ['changed-since', /was changed since you read it\. Read it again and retry\./]];
  const words = id => ({ op: 'edit', id, find: '.', replace: ', mine.' });

  it('and is told to read first, or again', () => {
    for (const [what, act, [reason, says]] of [
      ['a block, with nothing read', ({ edit }) => edit('p1'), unread],
      ['all of it, with nothing read', ({ rewrite }) => rewrite(), unread],
      ['the title, with nothing read', ({ agent }) => agent.apply([{ op: 'set-meta', title: 'Mine' }]), unread],
      ['new blocks at the end, with nothing read', ({ agent }) => agent.apply([{ op: 'insert', at: { end: 'doc' }, markup: '<p>New</p>' }]), ok],
      ['a stream at the end, with nothing read', ({ agent }) => { const stream = agent.stream({ at: { end: 'doc' } }); stream.push('<p>New</p>'); return stream.finish(); }, ok],
      ['new blocks under an unread heading, with a part read', ({ agent }) => (agent.read({ range: { from: 'p1', to: 'p1' } }), agent.apply([{ op: 'insert', at: { end: 'doc' }, markup: '<p>New</p>' }])), unread],
      ['new blocks above any heading', ({ agent }) => agent.apply([{ op: 'insert', at: { start: 'doc' }, markup: '<p>New</p>' }]), ok],
      ['and what it put there itself', ({ agent, edit }) => (agent.read(), agent.apply([{ op: 'insert', at: { end: 'doc' }, markup: '<p id="n">New</p>' }], { mode: 'direct' }), edit('n')), ok],
      ['a block one op makes and the next changes', ({ agent }) => (agent.read(), agent.apply([{ op: 'insert', at: { end: 'doc' }, markup: '<p id="n">New.</p>' }, words('n')])), ok],
      ['a revision named without a reading', ({ agent, source }) => agent.apply([words('p1')], { base: source.getState().revision }), ok],
      ['a block of the outline that is no heading', ({ agent, edit }) => (agent.read({ outline: true }), edit('p1')), unread],
      ['a heading of the outline', ({ agent, edit }) => (agent.read({ outline: true }), edit('h')), ok],
      ['a block of the range it read', ({ agent, edit }) => (agent.read({ range: { from: 'p1', to: 'p1' } }), edit('p1')), ok],
      ['a block, after a range from one that is gone', ({ agent, edit }) => (assert.deepEqual(agent.read({ range: { from: 'gone', to: 'p1' } }).missingIds, ['gone']), edit('p1')), unread],
      ['a block beside that range', ({ agent, edit }) => (agent.read({ range: { from: 'p1', to: 'p1' } }), edit('p2')), unread],
      ['an item of a list it read', ({ agent }) => (agent.read({ range: { from: 'l' } }), agent.apply([{ op: 'edit', id: 'i1', find: 'Milk', replace: 'Oat milk' }])), ok],
      ['a block another agent read', ({ other, edit }) => (other.read(), edit('p1')), unread],
      ['a block the person changed since', ({ agent, person, edit }) => (agent.read(), person(words('p1')), edit('p1')), changed],
      ['a block the person did not change', ({ agent, person, edit }) => (agent.read(), person(words('p1')), edit('p2')), ok],
      ['the title the person changed since', ({ agent, person }) => (agent.read(), person({ op: 'set-meta', title: 'Theirs' }), agent.apply([{ op: 'set-meta', title: 'Mine' }])), changed],
      ['its own words', ({ agent, edit }) => (agent.read(), edit('p1'), edit('p1', 'Newer')), ok],
      ['its own words the person changed', ({ agent, person, edit }) => (agent.read(), edit('p1'), person({ op: 'edit', id: 'p1', find: 'New', replace: 'Theirs' }), edit('p1', 'Newer')), changed],
      ['its own words, for a revision before them', ({ agent, edit }) => { const { revision } = agent.read(); edit('p1'); return agent.apply([{ op: 'replace', id: 'p1', markup: '<p>x</p>' }], { base: revision }); }, ['changed-since', /was modified at revision/]],
      ['all of it, after a part', ({ agent, rewrite }) => (agent.read({ range: { from: 'p1' } }), rewrite()), unread],
      ['all of it', ({ agent, rewrite }) => (agent.read(), rewrite()), ok],
      ['all of it, after its own edit', ({ agent, edit, rewrite }) => (agent.read(), edit('p1'), rewrite()), ok],
      ['all of it, changed since', ({ agent, person, rewrite }) => (agent.read(), person(words('p1')), rewrite()), changed],
      ['all of it, with the changes read', ({ agent, person, rewrite }) => { const { revision } = agent.read(); person(words('p1')); agent.read({ since: revision }); return rewrite(); }, ok],
      ['all of it, with only its changes read', ({ agent, person, source, rewrite }) => { const { revision } = source.getState(); person(words('p1')); agent.read({ since: revision }); return rewrite(); }, unread],
      ['under a heading the person changed', ({ agent, person }) => (agent.read(), person({ op: 'edit', id: 'h', find: 'Plan', replace: 'Rejected' }), agent.apply([{ op: 'insert', at: { after: 'p1' }, markup: '<p>New</p>' }])), changed],
    ]) {
      const { reason: got, problems } = act(open());
      assert.equal(got, reason, what);
      assert.match(problems.map(({ message }) => message).join(), says, what);
    }
    const empty = open([]);
    assert.equal(empty.agent.apply([{ op: 'set-meta', title: 'Mine' }]).status, 'refused', 'a title that is there counts');
    assert.equal(createJinshuSource({ key: 'w3', defaultDoc: createDocument({}) }).agent({ id: 'a' }).apply([{ op: 'rewrite', markup: '<p>New.</p>' }], { mode: 'direct' }).status, 'applied', 'an empty document holds nothing to read');
  });

  it('what did not fit counts once `next` was followed, with nothing changed on the way', () => {
    const blocks = ['a', 'b', 'c'].map(id => paragraph(long, { id }));
    const { agent, edit } = open(blocks);
    const { next } = agent.read();
    assert.equal(next, 'b');
    assert.deepEqual([edit('b').reason, edit('a').status], ['changed-since', 'applied']);
    for (const isDisturbed of [false, true]) {
      const { agent, person, rewrite } = open(blocks);
      let from;
      for (let part = 0; part < 3; part++) {
        assert.equal(rewrite().reason, 'changed-since', `part ${part}`);
        from = agent.read(from && { range: { from } }).next;
        if (isDisturbed && part === 1) person({ op: 'text', target: { blockId: 'a' }, from: 0, to: 0, insert: [{ text: 'Theirs ' }] });
      }
      assert.deepEqual([from, rewrite().status], [undefined, isDisturbed ? 'refused' : 'applied']);
    }
  });

  it('a reading of what changed names the blocks that went', () => {
    const { agent, person } = open();
    const { revision } = agent.read();
    person({ op: 'delete', id: 'p2' });
    const { markup, revision: next } = agent.read({ since: revision });
    assert.match(markup, /Deleted since: p2 /);
    assert.doesNotMatch(agent.read({ since: next }).markup, /Deleted/);
  });

  it('so it is for the tools, by conversation; a call that ended or that the app failed says so and changes nothing', async () => {
    const { source, person } = open();
    const t = toolsOver({ w3: source });
    const call = { key: 'w3', mode: 'direct', ops: [{ op: 'replace', id: 'p1', markup: '<p>New</p>' }] };
    await t.call('jinshu_read', { key: 'w3' }, agentCall({ conversation: 'another' }));
    const early = await t.call('jinshu_edit', call);
    assert.deepEqual([early.code, /Read it before/.test(early.message)], ['CHANGED_SINCE', true]);
    await t.call('jinshu_read', { key: 'w3' });
    person(words('p1'));
    assert.equal((await t.call('jinshu_edit', call)).code, 'CHANGED_SINCE');
    await t.call('jinshu_read', { key: 'w3' });
    const before = source.getState().doc;
    const ended = new AbortController();
    const [late, failing] = [toolsOver({}, { documents: { open: () => new Promise(resolve => (ended.arrive = () => resolve(source))), peek: () => source } }), toolsOver({}, { documents: { open: async () => { throw new Error('secret path'); }, peek: () => undefined } })];
    const pending = late.call('jinshu_edit', { ...call, ops: [{ op: 'insert', at: { end: 'doc' }, markup: '<p>Late</p>' }] }, agentCall({ signal: ended.signal }));
    ended.abort();
    assert.equal((await pending).code, 'ABORTED');
    ended.arrive();
    await wait(0);
    const { code, message } = await failing.call('jinshu_read', { key: 'w3' });
    assert.deepEqual([code, /secret/.test(message)], ['UNAVAILABLE', false]);
    assert.equal(source.getState().doc, before);
    const { status } = await t.call('jinshu_edit', { ...call, mode: 'suggest', note: ' Shorter,\n as asked ' });
    assert.deepEqual([status, suggestionsOf(source)[0].note], ['pending-review', 'Shorter, as asked']);
  });
});

describe('An agent waits for the answer to its suggestion', () => {
  const PERSON = { kind: 'person', id: 'editor' };
  const open = (options = {}) => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), ...options });
    const agent = source.agent({ id: 'helper' });
    agent.read();
    const suggest = () => agent.apply([{ op: 'edit', id: 'p1', find: 'First', replace: 'Next' }, { op: 'delete', id: 'p2' }]).suggestionId;
    return { source, agent, suggest, id: suggest() };
  };
  /** `at` answers only that one of the changes that wait. */
  const all = (source, id, answer, at) => source.answerSuggestion(id, answer, ...(at === undefined ? [] : [{ only: [suggestionsOf(source)[0].changes[at].id] }]));

  it('and hears how all of it ended, however it was answered', async () => {
    for (const [what, act, outcome, unacceptedIds] of [
      ['accepted', ({ source, id }) => all(source, id, 'accept'), 'accepted'],
      ['rejected', ({ source, id }) => all(source, id, 'reject'), 'rejected'],
      ['one accepted, then one rejected', ({ source, id }) => (all(source, id, 'accept', 0), all(source, id, 'reject')), 'accepted-in-part', ['p2']],
      ['one rejected, then one accepted', ({ source, id }) => (all(source, id, 'reject', 0), all(source, id, 'accept')), 'accepted-in-part', ['p1']],
      ['withdrawn', ({ agent, id }) => agent.undo(id), 'withdrawn'],
      ['withdrawn after a part was accepted', ({ source, agent, id }) => (all(source, id, 'accept', 0), agent.undo(id)), 'accepted-in-part', ['p2']],
    ]) for (const isBefore of [true, false]) {
      const it = open();
      let answer = isBefore ? undefined : it.agent.waitForReview(it.id);
      act(it);
      answer ??= it.agent.waitForReview(it.id);
      const { revision, ...rest } = await answer;
      assert.deepEqual(rest, { outcome, ...(unacceptedIds ? { unacceptedIds } : {}) }, `${what}, asked ${isBefore ? 'after' : 'before'}`);
      assert.ok(revision <= it.source.getState().revision && revision > 0, what);
    }
  });

  it('goes on waiting while a part waits, or once an answer is taken back', async () => {
    const { source, agent, id } = open();
    let decision;
    void agent.waitForReview(id).then(found => (decision = found));
    all(source, id, 'accept', 0);
    await wait(0);
    assert.equal(decision, undefined);
    // Undone, each part waits by itself.
    source.undo();
    source.answerAllSuggestions('accept');
    await wait(0);
    assert.equal(decision.outcome, 'accepted');
    source.undo();
    const ended = new AbortController();
    const again = agent.waitForReview(id, ended.signal);
    ended.abort();
    assert.equal((await again).outcome, 'canceled');
    source.answerAllSuggestions('reject');
    assert.equal((await agent.waitForReview(id)).outcome, 'rejected', 'what counts is the last answer');
  });

  it('hears that its block went, that its own newer words took the place, and that the document was removed', async () => {
    const { source, agent } = open();
    const range = words => agent.apply([{ op: 'edit', id: 'p3', find: 'Third', replace: words }]).suggestionId;
    const [older, newer] = [range('Last'), range('Final')];
    assert.equal((await agent.waitForReview(older)).outcome, 'withdrawn');
    const answer = agent.waitForReview(newer);
    applyBatch(source, { batchId: 'd', origin: PERSON, base: source.getState().revision, ops: [{ op: 'delete', id: 'p3' }] });
    assert.equal((await answer).outcome, 'outdated');
    const documents = createJinshuSources(() => ({ load: async () => ({ doc: lesson(), version: 'v1' }), remove: async () => {} }));
    const helper = (await documents.open('w3')).agent({ id: 'helper' });
    helper.read();
    const waiting = helper.waitForReview(helper.apply([{ op: 'delete', id: 'p1' }]).suggestionId);
    await documents.remove('w3');
    assert.equal((await waiting).outcome, 'canceled');
  });

  it('waits for one of an earlier run as well', async () => {
    const store = new Map();
    const storage = { get: async key => structuredClone(store.get(key)), set: async (key, value) => void store.set(key, structuredClone(value)), delete: async key => void store.delete(key) };
    const run = () => createJinshuSources(() => ({ storage, load: async () => ({ doc: lesson(), version: 'v1' }) })).open('w3');
    const first = (await run()).agent({ id: 'helper' });
    first.read();
    const { suggestionId } = first.apply([{ op: 'delete', id: 'p1' }]);
    await wait(5);
    const source = await run();
    const answer = source.agent({ id: 'helper' }).waitForReview(suggestionId);
    source.answerAllSuggestions('accept');
    assert.equal((await answer).outcome, 'accepted');
    await assert.rejects(source.agent({ id: 'other' }).waitForReview(suggestionId), /nobody here knows/);
  });
});

describe('markup for the format of each document', () => {
  const registry = createRegistry({
    blocks: [defineBlock({ type: 'x-class-quiz', version: 1, content: 'none', attributesSchema: {}, aiDescription: 'Quiz', fallbackText: () => 'Quiz' })],
    inlines: [defineInline({ inline: 'x-class-date', version: 1, attributesSchema: {}, aiDescription: 'Due date', fallbackText: () => 'Due' })],
  });
  const json = exportAiSchema({ registry }).markupGuide;
  const markdown = exportAiSchema({ registry, format: 'markdown' }).markupGuide;

  it('keeps custom types and rich formatting out of the Markdown guide', () => {
    const { operationsSchema } = exportAiSchema({ registry });
    assert.doesNotMatch(JSON.stringify([json, operationsSchema]), /fallbackText/);
    assert.match(json, /<x-class-quiz>/);
    assert.match(json, /<x-class-date>/);
    assert.match(json, /<u>/);
    assert.match(markdown, /Markdown/);
    assert.match(markdown, /<b>/);
    assert.match(markdown, /<table /);
    assert.doesNotMatch(markdown, /<u>|<video|<mark|<title|<caption|<x-|width|defaultOpen|durationMs/);
  });

  it('tells the model the guide once, and with a Markdown document only what such a file holds', async () => {
    const { call, tools } = toolsOver({
      md: createJinshuSource({ key: 'md', format: 'markdown', defaultText: '# Day' }),
      json: createJinshuSource({ key: 'json', registry, defaultDoc: lesson() }),
    }, { registry });
    assert.ok(tools.find(t => t.name === 'jinshu_read').description.includes(json));
    const { formatNote } = (await call('jinshu_read', { key: 'md' })).data;
    const header = formatNote.match(/<table[^>]*>/)[0];
    const example = header + '<tr><th>Price</th></tr><tr><td>5</td></tr></table>';
    const { blocks } = markupToBlocks(example);
    assert.equal(blocks[0].headerRow, true);
    const tagsIn = text => new Set([...text.matchAll(/<(?!x-|table-)([a-z]+[1-6]?)/g)].map(([, tag]) => tag));
    assert.deepEqual([...tagsIn(markdown)].filter(tag => !['li', 'tr', 'th', 'td'].includes(tag) && !tagsIn(formatNote).has(tag)), []);
    assert.deepEqual([...tagsIn(formatNote)].filter(tag => tag !== 'h4' && !tagsIn(markdown).has(tag)), []);
    assert.equal((await call('jinshu_read', { key: 'json' })).data.formatNote, undefined);
  });

  for (const [what, chunks] of [
    ['unsupported mark after a valid block', ['<p>One</p>\n<p><', 'u>Two &amp; three</u></p>']],
    ['plain text', ['no ', 'tags']],
    ['unsupported block', ['<video src="https://example.com/a.mp4"/>']],
  ]) it(`returns the exact answer on refusal at finish for ${what}`, () => {
    const source = createJinshuSource({ key: 'md', format: 'markdown', defaultText: '# Day' });
    const agent = source.agent({ id: 'a', label: 'Author' });
    agent.read();
    const before = source.getState().doc;
    const stream = agent.stream({ at: { end: 'doc' } });
    for (const chunk of chunks) stream.push(chunk);
    const result = stream.finish();
    assert.equal(result.status, 'refused');
    assert.equal(result.text, chunks.join(''));
    assert.equal(source.getState().doc, before);
    assert.deepEqual(suggestionsOf(source), []);
  });
});

describe('what an interrupted answer leaves out', () => {
  const send = (format, text, how) => {
    const source = createJinshuSource({ key: 'd', format, defaultDoc: createDocument() });
    const stream = source.agent({ id: 'a' }).stream({ at: { end: 'doc' }, mode: 'direct' });
    for (const char of text) stream.push(char);
    if (how === 'stop') source.stopAgent('a');
    const result = how === 'abort' ? stream.abort() : stream.finish();
    assert.equal(result.text, text);
    return { ...result, kept: suggestionsOf(source).flatMap(opsOf).flatMap(op => op.blocks.map(b => plainText(b.runs))) };
  };

  for (const format of ['json', 'markdown']) {
    it(format + ' reports each dropped block and offers the rest for review', () => {
      const bad = format === 'markdown' ? '<p><u>No</u></p>' : '<list></list>';
      for (const how of ['abort', 'stop', 'finish']) for (const mixed of [true, false]) {
        const input = mixed ? '<p>One</p>' + bad + bad + '<p>Two</p>' : bad + bad;
        const result = send(format, input + (how === 'finish' ? '<' : ''), how);
        assert.deepEqual([result.status, result.kept], mixed ? ['suggested', ['One', 'Two']] : ['refused', []], how);
        const errors = result.problems.filter(p => p.severity === 'error' && !['PARSE', 'STOPPED'].includes(p.code));
        assert.equal(new Set(errors.map(p => p.id)).size, 2, JSON.stringify(result.problems));
        if (format === 'markdown') assert.deepEqual(formatProblemWords(errors, 'en'), ['Underline']);
      }
    });

    it(format + ' distinguishes a blank response from a complete edit', () => {
      for (const how of ['abort', 'stop', 'finish']) for (const blank of ['', ' \n\t']) {
        const result = send(format, blank, how);
        assert.equal(result.status, 'unchanged');
        assert.deepEqual(result.problems.map(p => p.code), how === 'stop' ? ['STOPPED'] : []);
      }
      assert.equal(send(format, '<p>Done.</p>', 'finish').status, 'applied');
    });
  }
});


describe('what each call saw', () => {
  const column = (index, toIndex) => ({ op: 'table-column', id: 'g', index, ...(toIndex === undefined ? { action: 'delete' } : { action: 'move', toIndex }) });
  const cell = (row, col, replace) => ({ op: 'edit', id: 'g', field: { cell: [row.id, col] }, find: '10', replace });
  const values = grid => grid.rows.map(row => row.cells.map(c => plainText(c.runs)));
  const insert = index => ({ op: 'table-column', id: 'g', action: 'insert', index, header: [{ text: 'New' }] });
  const calls = async (format, blocks, first, second, order, mode = 'direct') => {
    const source = createJinshuSource({ key: 'k', format, defaultDoc: createDocument({ blocks }), largeAgentEdits: 'direct' });
    const { call } = toolsOver({ k: source });
    await call('jinshu_read', { key: 'k' });
    const edit = (op, mode) => call('jinshu_edit', { key: 'k', mode, ops: [op] });
    const a = edit(first, 'direct');
    if (order !== 'together') await a;
    if (order === 'reread') await call('jinshu_read', { key: 'k', range: { from: second.id, to: second.id } });
    const results = await Promise.all([a, edit(second, mode)]);
    return { blocks: source.getState().doc.blocks, results: results.map(r => r.code ?? r.status), message: results[1].message };
  };
  const together = (format, blocks, first, second) => calls(format, blocks, first, second, 'together');

  for (const format of ['json', 'markdown']) {
    it(format + ' overlapping tools follow the original places, even among equal values', async () => {
      const grid = table(['Name', 'Old', 'Temp', 'Final'], [['Tea', '10', '10', '10'], ['Milk', '10', '10', '10']], { id: 'g' });
      const row = i => ({ op: 'table-row', id: 'g', rowId: grid.rows[i].id, action: 'delete' });
      const erase = id => ({ op: 'delete', id });
      const pair = await together(format, [grid], column(1), column(2));
      assert.deepEqual(pair.results, ['ok', 'ok']);
      assert.deepEqual(values(pair.blocks[0]), [['Name', 'Final'], ['Tea', '10'], ['Milk', '10']]);
      const rows = await together(format, [grid], row(1), row(2));
      assert.deepEqual(rows.results, ['ok', 'ok']);
      assert.equal(rows.blocks[0].rows.length, 1);
      for (const [block, first, second] of [
        [grid, column(1), column(1)], [grid, column(1), cell(grid.rows[1], 1, '20')], [grid, row(1), row(1)],
        [list('bullet', ['a', 'b'].map(id => listItem('same', { id }))), erase('a'), { op: 'insert', at: { after: 'a' }, markup: '<p>New</p>' }],
        [paragraph('same', { id: 'a' }), erase('a'), erase('a')],
      ]) {
        const { results } = await together(format, [block, paragraph('Last')], first, second);
        assert.deepEqual(results, ['ok', 'CHANGED_SINCE'], JSON.stringify(second));
      }
    });

    it(format + ' a second call must reread a column whose number changed', async () => {
      const grid = table(['Name', 'Old', 'Temp', 'Final'], [['Tea', '10', '10', '10']], { id: 'g' });
      for (const [first, second, after, both] of [
        [column(1), column(2), ['Name', 'Temp', 'Final'], ['Name', 'Final']],
        [column(1), column(2, 0), ['Name', 'Temp', 'Final'], ['Temp', 'Name', 'Final']],
        [column(1), column(0, 2), ['Name', 'Temp', 'Final'], ['Temp', 'Name', 'Final']],
        [column(1), insert(2), ['Name', 'Temp', 'Final'], ['Name', 'New', 'Temp', 'Final']],
        [insert(1), column(2), ['Name', 'New', 'Old', 'Temp', 'Final'], ['Name', 'New', 'Old', 'Final']],
        [column(1, 3), cell(grid.rows[1], 2, '20'), ['Name', 'Temp', 'Final', 'Old']],
      ]) {
        const overlap = await together(format, [grid], first, second);
        assert.deepEqual(overlap.results, ['ok', 'ok']);
        assert.deepEqual(values(overlap.blocks[0])[0], both ?? after);
        if (!both) assert.deepEqual(values(overlap.blocks[0])[1], ['Tea', '20', '10', '10']);
        const suggestion = await calls(format, [grid], first, second, 'together', 'suggest');
        assert.deepEqual(suggestion.results, ['ok', 'pending-review']);
        assert.deepEqual(values(suggestion.blocks[0])[0], after);
        for (const mode of ['direct', 'suggest']) {
          const serial = await calls(format, [grid], first, second, 'in turn', mode);
          assert.deepEqual(serial.results, ['ok', 'CHANGED_SINCE'], JSON.stringify(second));
          assert.match(serial.message, /columns.*g.*moved.*last edit.*read.*again/i);
          assert.deepEqual(values(serial.blocks[0]), [after, after.map(name => name === 'Name' ? 'Tea' : name === 'New' ? '' : '10')]);
        }
      }
      const fresh = await calls(format, [grid], column(1), column(1), 'reread');
      assert.deepEqual(fresh.results, ['ok', 'ok']);
      assert.deepEqual(values(fresh.blocks[0])[0], ['Name', 'Final']);
      for (const first of [insert(4), column(3), column(2, 3), cell(grid.rows[1], 2, '20')]) {
        const result = await calls(format, [grid], first, column(1), 'in turn');
        assert.deepEqual(result.results, ['ok', 'ok']);
        assert.ok(!values(result.blocks[0])[0].includes('Old'));
      }
    });

    it(format + ' only seeing or writing the whole table resets its numbers', () => {
      const grid = table(['Name', 'Old', 'Temp', 'Final'], [['Tea', '10', '10', '10']], { id: 'g' });
      const direct = { mode: 'direct' };
      for (const op of [{ op: 'replace', id: 'g', blocks: [grid] }, { op: 'rewrite', blocks: [grid] }]) {
        const source = createJinshuSource({ key: 'k', format, defaultDoc: createDocument({ blocks: [grid, paragraph('End', { id: 'p' })] }), largeAgentEdits: 'direct' });
        const agent = source.agent({ id: 'a' });
        const { revision: base } = agent.read();
        assert.equal(agent.apply([column(1)], direct).status, 'applied');
        agent.read({ range: { from: 'p' } });
        agent.read({ outline: true });
        for (const mode of ['direct', 'suggest']) {
          const result = agent.apply([cell(grid.rows[1], 2, '20')], { mode });
          assert.equal(result.reason, 'changed-since');
          assert.equal(result.problems[0].id, 'g');
        }
        assert.deepEqual(suggestionsOf(source), []);
        assert.equal(agent.apply([column(2)], { ...direct, base }).status, 'applied');
        assert.deepEqual(values(source.getState().doc.blocks[0])[0], ['Name', 'Final']);
        assert.equal(agent.apply([op], direct).status, 'applied');
        assert.equal(agent.apply([column(1), column(1)], direct).status, 'applied');
        assert.deepEqual(values(source.getState().doc.blocks[0])[0], ['Name', 'Final']);

        const writer = source.agent({ id: 'b' });
        assert.equal(writer.apply([op], { ...direct, base: source.getState().revision }).status, 'applied');
        assert.equal(writer.apply([column(2)], direct).status, 'applied');
        assert.deepEqual(values(source.getState().doc.blocks[0])[0], ['Name', 'Old', 'Final']);
      }
    });

    it(format + ' equal columns keep their identities through a move and undo', () => {
      const grid = table(['Name', 'Cost', 'Cost'], [['Tea', '10', '10']], { id: 'g' });
      const source = createJinshuSource({ key: 'k', format, defaultDoc: createDocument({ blocks: [grid] }) });
      const agent = source.agent({ id: 'a' });
      const direct = { mode: 'direct' };
      const target = { blockId: 'g', field: { cell: [grid.rows[1].id, 1] } };
      const edit = { op: 'text', target, from: 0, to: 2, insert: [{ text: '20' }] };
      agent.read();
      assert.equal(agent.apply([column(1, 2)], direct).status, 'applied');
      for (const op of [edit, { op: 'mark', target, from: 0, to: 2, add: { bold: true } },
        { op: 'table-row', id: 'g', action: 'insert', cells: [{ runs: [] }, { runs: [{ text: '20' }] }] }]) {
        assert.equal(agent.apply([op], direct).reason, 'changed-since', op.op);
      }
      assert.equal(agent.undo().status, 'applied');
      assert.equal(agent.apply([edit], direct).status, 'applied');
      assert.deepEqual(values(source.getState().doc.blocks[0])[1], ['Tea', '20', '10']);
    });

    it(format + ' a longer word can move a later text offset', () => {
      const source = createJinshuSource({ key: 'k', format, defaultDoc: createDocument({ blocks: [paragraph('a b c', { id: 'p' })] }) });
      const agent = source.agent({ id: 'a' });
      const target = { blockId: 'p' };
      agent.read();
      assert.equal(agent.apply([{ op: 'edit', id: 'p', find: 'b', replace: 'bee' }], { mode: 'direct' }).status, 'applied');
      for (const op of [{ op: 'text', target, from: 4, to: 5, insert: [] }, { op: 'mark', target, from: 4, to: 5, add: { bold: true } }, { op: 'split', id: 'p', at: 4, newId: 'q' }]) {
        assert.equal(agent.apply([op], { mode: 'direct' }).reason, 'changed-since', op.op);
      }
      assert.equal(agent.apply([{ op: 'text', target, from: 0, to: 1, insert: [{ text: 'A' }] }], { mode: 'direct' }).status, 'applied');
      assert.equal(plainText(source.getState().doc.blocks[0].runs), 'A bee c');
    });

    it(format + ' an inserted line cannot redirect a numbered edit to a repeated line', async () => {
      const code = codeBlock('start\nsame\nsame', { id: 'c' });
      const first = { op: 'edit', id: 'c', find: 'start', replace: 'start\nmore' };
      const second = { op: 'edit', id: 'c', find: 'same', replace: 'last', lineRange: [3, 3] };
      for (const order of ['in turn', 'together']) {
        const result = await calls(format, [code], first, second, order);
        assert.deepEqual(result.results, ['ok', 'CHANGED_SINCE']);
        assert.equal(result.blocks[0].code, 'start\nmore\nsame\nsame');
      }
      const sameLines = await calls(format, [code], { ...first, replace: 'begin' }, second, 'in turn');
      assert.equal(sameLines.blocks[0].code, 'begin\nsame\nlast');
      const fresh = await calls(format, [code], first, second, 'reread');
      assert.equal(fresh.blocks[0].code, 'start\nmore\nlast\nsame');
    });

    it(format + ' edits and proposals follow a named column through random moves', async () => {
      const { byChance } = await import('./testing/chance.mjs');
      await byChance('columns', '1,2,3,4,5,6,7,8', async ({ pick, draw, steps }) => {
        const names = ['Name', 'Cost', 'Qty', 'Tax'];
        const grid = table(names, [names.map(() => '10')], { id: 'g' });
        const row = grid.rows[1];
        const index = draw(names.length);
        const to = pick(names.map((_, i) => i).filter(i => i !== index));
        const which = pick([index, to]);
        const move = column(index, to);
        const order = [...names];
        order.splice(to, 0, ...order.splice(index, 1));
        const at = order.indexOf(names[which]);
        const changed = pick([which, (which + 1) % names.length]);
        const timing = pick(['together', 'in turn']);
        steps.push(JSON.stringify({ move, which, at, timing }));
        const direct = await calls(format, [grid], move, cell(row, which, '20'), timing);
        const refused = timing === 'in turn' && at !== which;
        assert.deepEqual(direct.results, ['ok', refused ? 'CHANGED_SINCE' : 'ok']);
        assert.deepEqual(values(direct.blocks[0]), [order, order.map((_, i) => !refused && i === at ? '20' : '10')]);
        const source = createJinshuSource({ key: 'k', format, defaultDoc: createDocument({ blocks: [grid, paragraph('Spring', { id: 'p' })] }) });
        const agent = source.agent({ id: 'a' });
        agent.read();
        const { suggestionId } = agent.apply([move, cell(row, at, '20'), { op: 'edit', id: 'p', find: 'Spring', replace: 'Fall' }]);
        assert.equal(source.apply([cell(row, changed, '153')], { by: 'person' }).status, 'applied');
        const [suggestion] = suggestionsOf(source);
        const only = [suggestion.changes.find(c => c.ops[0].id === 'g').id];
        assert.equal(suggestion.status === 'outdated', changed === which);
        const result = source.answerSuggestion(suggestionId, 'accept', { only });
        assert.equal(result.status === 'refused', changed === which);
        const [header, amounts] = values(source.getState().doc.blocks[0]);
        assert.equal(amounts[header.indexOf(names[changed])], '153');
        if (changed !== which) assert.equal(amounts[at], '20');
      });
    });

    it(format + ' a proposed deletion protects the column that moved into its place', () => {
      for (const changed of [1, 2]) {
        const grid = table(['Name', 'Qty', 'Cost'], [['Tea', '10', '10']], { id: 'g' });
        const source = createJinshuSource({ key: 'k', format, defaultDoc: createDocument({ blocks: [grid] }) });
        const agent = source.agent({ id: 'a' });
        agent.read();
        const { suggestionId } = agent.apply([column(2, 1), column(1)]);
        assert.ok(suggestionId);
        assert.equal(source.apply([cell(grid.rows[1], changed, '153')]).status, 'applied');
        assert.equal(source.answerSuggestion(suggestionId, 'accept').status, changed === 2 ? 'refused' : 'applied');
        assert.ok(values(source.getState().doc.blocks[0])[1].includes('153'));
      }
    });

    it(format + ' appends and streams remember the section that disappeared', () => {
      for (const outline of [true, false]) for (const stream of [true, false]) for (const change of [{ op: 'delete', id: 'h' }, { op: 'set-type', id: 'h', type: 'paragraph' }]) {
        const source = createJinshuSource({ key: 'k', format, defaultDoc: createDocument({ blocks: [heading(1, 'Public'), heading(1, 'Private', { id: 'h' }), paragraph('Notes')] }) });
        const agent = source.agent({ id: 'a' });
        agent.read({ outline });
        assert.equal(source.apply([change]).status, 'applied');
        const at = { end: 'doc' };
        const handle = stream && agent.stream({ at, mode: 'direct' });
        if (handle) handle.push('<p>Salary</p>');
        const result = handle ? handle.finish() : agent.apply([{ op: 'insert', at, markup: '<p>Salary</p>' }], { mode: 'direct' });
        assert.equal(result.problems[0]?.code, 'CHANGED_SINCE', JSON.stringify({ outline, stream, change }));
        assert.equal(plainText(source.getState().doc.blocks.at(-1).runs), 'Notes');
      }
    });
  }

  it('an old title, caption, attribute or cell cannot be cleared over a newer one', () => {
    const grid = table(['Cost'], [['10']], { id: 'g' });
    const doc = createDocument({ title: 'Draft', blocks: [image('https://example.org/a', { id: 'i', caption: 'Plan', alt: 'First' }), grid] });
    const title = title => ({ op: 'set-meta', title });
    const update = attributes => ({ op: 'update', id: 'i', attributes });
    for (const [clear, change] of [
      [title(null), title('Final')], [title(''), title('Draft 2')],
      [update({ caption: null }), update({ caption: [{ text: 'Revised' }] })],
      [update({ alt: '' }), update({ alt: 'Second' })],
      [cell(grid.rows[1], 0, ''), cell(grid.rows[1], 0, '153')],
    ]) {
      const source = createJinshuSource({ key: 'k', defaultDoc: doc });
      const agent = source.agent({ id: 'a' });
      const { revision: base } = agent.read();
      const proposal = agent.apply([clear]);
      assert.equal(proposal.status, 'suggested', JSON.stringify(proposal));
      assert.equal(source.apply([change]).status, 'applied');
      const newer = source.getState().doc;
      for (const mode of ['direct', 'suggest']) assert.equal(agent.apply([clear], { base, mode }).reason, 'changed-since', JSON.stringify(clear));
      assert.equal(suggestionsOf(source)[0].status, 'outdated');
      assert.equal(source.answerSuggestion(proposal.suggestionId, 'accept').status, 'refused');
      assert.deepEqual(source.getState().doc, newer);
    }
  });

  it('Stop blocks undo, withdrawal and saving until a new read', async () => {
    const source = createJinshuSource({ key: 'k', defaultDoc: lesson(), save: async () => ({ status: 'saved', version: '2' }) });
    const { call } = toolsOver({ k: source });
    const run = (name, args) => call('jinshu_' + name, { key: 'k', ...args });
    await run('read');
    const insert = markup => [{ op: 'insert', at: { end: 'doc' }, markup }];
    const written = await run('edit', { mode: 'direct', ops: insert('<p>Budget approved</p>') });
    const asked = await run('edit', { ops: insert('<p>Next</p>') });
    source.stopAgent('helper/conv-1');
    const before = source.getState();
    for (const id of [written.data.batchId, asked.data.suggestionId, undefined]) assert.equal((await run('undo', { id })).code, 'STOPPED');
    assert.equal((await run('save')).code, 'STOPPED');
    assert.deepEqual(source.getState().waiting, before.waiting);
    assert.equal(source.getState().revision, before.revision);
    assert.equal((await run('read')).data.stopped, true);
    assert.equal((await run('undo', { id: asked.data.suggestionId })).data.withdrawn, asked.data.suggestionId);
    assert.equal((await run('save')).status, 'pending-review');
  });
});

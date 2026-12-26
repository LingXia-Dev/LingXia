import { after, before, describe, it } from 'node:test';
import assert from 'node:assert/strict';

import { createDocument, paragraph, heading, plainText } from './schema/index.ts';
import { createJinshuSource, createJinshuSources, createJinshuTools } from './source/index.ts';
import { agentCall, toolsOver } from './testing/agent.mjs';

const lesson = () =>
  createDocument({
    title: 'Week 3',
    blocks: [heading(1, 'Week 3', { id: 'h' }), paragraph('First paragraph.', { id: 'p1' }), paragraph('Second paragraph.', { id: 'p2' }), paragraph('Third.', { id: 'p3' })],
  });

const wait = ms => new Promise(resolve => setTimeout(resolve, ms));
function fakeChannel() {
  const sent = [];
  const handlers = { data: new Set() };
  let settle;
  const closed = new Promise(resolve => { settle = resolve; });
  return {
    closed,
    sent,
    send: msg => sent.push(msg),
    onData(fn) {
      handlers.data.add(fn);
      return () => handlers.data.delete(fn);
    },
    emit: msg => [...handlers.data].forEach(fn => fn(msg)),
    close: () => (settle({}), closed),
  };
}

describe('Agent tools: effects per call', () => {
  const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), agentSave: 'confirm' });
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
    assert.equal((await t.assess('jinshu_read', { doc: 'w3' })).effect, 'read');
  });

  it('a suggest edit is a read; a direct edit and an undo are writes, summarized in the caller language', async () => {
    const ops = [{ op: 'delete', id: 'p3' }];
    assert.equal((await t.assess('jinshu_edit', { doc: 'w3', base: 1, mode: 'suggest', ops })).effect, 'read');
    const direct = await t.assess('jinshu_edit', { doc: 'w3', base: 1, ops });
    assert.equal(direct.effect, 'write');
    assert.equal(direct.summary, '“Week 3”: 1 change');
    const zh = await t.assess('jinshu_edit', { doc: 'w3', base: 1, ops }, agentCall({ language: 'zh-CN' }));
    assert.equal(zh.summary, '《Week 3》：1 处修改');
    assert.equal((await t.assess('jinshu_undo', { doc: 'w3' })).effect, 'write');
  });

  it('words its summaries from the lxapp catalogue first, as a page does', async () => {
    const asked = [];
    globalThis.__lingxiaAppText = (key, language, args) => {
      asked.push([key, language]);
      return key === '@jinshu.agent.edit' && language === 'fr' ? `« ${JSON.parse(args).title} » : ${JSON.parse(args).count} modification` : undefined;
    };
    try {
      const ops = [{ op: 'delete', id: 'p3' }];
      assert.equal((await t.assess('jinshu_edit', { doc: 'w3', base: 1, ops }, agentCall({ language: 'fr' }))).summary, '« Week 3 » : 1 modification');
      // Not in the catalogue: the package's own words.
      assert.equal((await t.assess('jinshu_undo', { doc: 'w3' }, agentCall({ language: 'fr' }))).summary, '“Week 3”: undo a change');
      assert.deepEqual(asked.map(([key]) => key), ['@jinshu.agent.edit', '@jinshu.agent.undo']);
    } finally {
      delete globalThis.__lingxiaAppText;
    }
  });

  it('save follows agentSave', async () => {
    const effectFor = async agentSave => {
      const s = createJinshuSource({ key: 'k', defaultDoc: lesson(), agentSave });
      return (await toolsOver({ k: s }).assess('jinshu_save', { doc: 'k' })).effect;
    };
    assert.equal(await effectFor('allow'), 'write');
    assert.equal(await effectFor('confirm'), 'read');
    assert.equal(await effectFor('deny'), 'read');
    const denied = createJinshuSource({ key: 'k', defaultDoc: lesson(), agentSave: 'deny' });
    assert.equal((await toolsOver({ k: denied }).call('jinshu_save', { doc: 'k' })).status, 'error');
  });
});

describe('Agent tools: results', () => {
  it('a suggestion and a save request are pending-review with the page', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), agentSave: 'confirm' });
    const t = toolsOver({ w3: source });
    const sug = await t.call('jinshu_edit', { doc: 'w3', base: 1, mode: 'suggest', ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Opening' }] });
    assert.equal(sug.status, 'pending-review');
    assert.equal(sug.page, 'pages/doc?key=w3');
    assert.ok(sug.data.suggestionId);
    assert.match(sug.summary, /Week 3/);
    source.review('reject', sug.data.suggestionId);
    const save = await t.call('jinshu_save', { doc: 'w3', summary: 'Tidy up' });
    assert.equal(save.status, 'pending-review');
    assert.equal(save.page, 'pages/doc?key=w3');
  });

  it('a large direct edit is held as a suggestion, said why', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const res = await toolsOver({ w3: source }).call('jinshu_edit', {
      doc: 'w3',
      base: 1,
      ops: [{ op: 'delete', id: 'p1' }, { op: 'delete', id: 'p2' }],
    });
    assert.equal(res.status, 'pending-review');
    assert.equal(res.data.downgraded, 'large');
    assert.equal(source.getState().suggestions[0].downgraded, 'large');
  });

  it('takes the origin from the call, never the arguments', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const res = await toolsOver({ w3: source }).call('jinshu_edit', {
      doc: 'w3',
      base: 1,
      origin: { kind: 'human', id: 'forged', label: 'Admin' },
      ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }],
    }, agentCall({ agent: 'Kimi', conversation: 'c9' }));
    assert.equal(res.status, 'ok');
    const entry = source.getState().history.at(-1);
    assert.deepEqual(entry.origin, { kind: 'agent', id: 'helper/c9', label: 'Kimi', conversation: 'c9', via: 'Helper' });
  });

  it('undo reaches only the calling conversation', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const t = toolsOver({ w3: source });
    await t.call('jinshu_edit', { doc: 'w3', base: 1, ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }] });
    const other = await t.call('jinshu_undo', { doc: 'w3' }, agentCall({ conversation: 'other' }));
    assert.equal(other.status, 'error');
    const own = await t.call('jinshu_undo', { doc: 'w3' });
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
    sources.d7.serve(undefined, fakeChannel());
    sources.d7.apply({ batchId: 'b', origin: { kind: 'human', id: 'me' }, base: 1, ops: [{ op: 'edit', id: 'p', find: 'x', replace: 'y' }] });
    sources.d7.apply({ batchId: 'c', origin: { kind: 'agent', id: 'a' }, base: 2, mode: 'suggest', ops: [{ op: 'edit', id: 'p', find: 'y', replace: 'z' }] });
    const one = await t.call('jinshu_list', { query: 'Doc 7' });
    assert.deepEqual(one.data.documents, [{ key: 'd7', title: 'Doc 7', onScreen: true, saveStatus: 'dirty', waiting: 1, page: 'pages/doc?key=d7' }]);
  });
});

describe('Agent tools: jinshu_read waitMs', () => {
  // The timer of an `AbortSignal.timeout` does not keep Node running, so a wait nothing else ends would end the file.
  let running;
  before(() => { running = setInterval(() => {}, 1000); });
  after(() => clearInterval(running));

  it('returns at once when something changed after since', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    source.apply({ batchId: 'b', origin: { kind: 'human', id: 'me' }, base: 1, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Top' }] });
    const started = performance.now();
    const res = await toolsOver({ w3: source }).call('jinshu_read', { doc: 'w3', since: 1, waitMs: 20_000 });
    assert.ok(performance.now() - started < 1000);
    assert.equal(res.data.revision, 2);
  });

  it('resolves on a review outcome while waiting, with the outcome', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const t = toolsOver({ w3: source });
    const sug = await t.call('jinshu_edit', { doc: 'w3', base: 1, mode: 'suggest', ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Opening' }] });
    const since = source.getState().revision;
    const pending = t.call('jinshu_read', { doc: 'w3', since, waitMs: 20_000 });
    const started = performance.now();
    await Promise.resolve();
    source.review('accept', sug.data.suggestionId);
    const res = await pending;
    assert.ok(performance.now() - started < 1000);
    assert.deepEqual(res.data.reviews.map(r => [r.kind, r.accepted]), [['suggestion', true]]);
    assert.deepEqual(res.data.pending, []);
  });

  it('gives up after waitMs, and the caller can abort sooner', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const t = toolsOver({ w3: source });
    const started = performance.now();
    const res = await t.call('jinshu_read', { doc: 'w3', since: 1, waitMs: 60 });
    assert.ok(performance.now() - started >= 50);
    assert.deepEqual(res.data.reviews, []);
    const controller = new AbortController();
    const aborted = t.call('jinshu_read', { doc: 'w3', since: 1, waitMs: 25_000 }, agentCall({ signal: controller.signal }));
    controller.abort();
    assert.equal((await aborted).status, 'ok');
  });

  it('caps waitMs at 25 s in its schema', () => {
    const read = toolsOver({}).tools.find(x => x.name === 'jinshu_read');
    assert.equal(read.inputSchema.properties.waitMs.maximum, 25_000);
  });

  it('reports a save decision and a stop as reviews', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson(), agentSave: 'confirm' });
    const t = toolsOver({ w3: source });
    await t.call('jinshu_save', { doc: 'w3' });
    const since = source.getState().revision;
    source.answerSaveRequest(false);
    const res = await t.call('jinshu_read', { doc: 'w3', since });
    assert.deepEqual(res.data.reviews.map(r => [r.kind, r.accepted]), [['save', false]]);
    assert.equal(source.getState().saveStatus, 'saved');
  });

  it('wakes a waiting read when the person takes back a direct change, and reports it with the batch', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const t = toolsOver({ w3: source });
    const edit = await t.call('jinshu_edit', { doc: 'w3', base: 1, ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }] });
    const since = source.getState().revision;
    const pending = t.call('jinshu_read', { doc: 'w3', since, waitMs: 20_000 });
    await Promise.resolve();
    source.undo({ batchId: edit.data.batchId });
    const res = await pending;
    assert.deepEqual(res.data.reviews.map(r => [r.kind, r.batchId, r.blockIds]), [['undone', edit.data.batchId, ['p2']]]);
    source.redo();
    const after = await t.call('jinshu_read', { doc: 'w3', since: res.data.revision });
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
        saveAs: async () => ({ saved: true }),
        save: async () => (++calls === 1 ? { status: 'conflict', remoteDoc: theirs, remoteVersion: 'v9' } : { status: 'saved', version: 'v10' }),
      });
      const t = toolsOver({ w3: source });
      await t.call('jinshu_edit', { doc: 'w3', base: 1, ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }] });
      await t.call('jinshu_save', { doc: 'w3' });
      const waiting = await t.call('jinshu_read', { doc: 'w3', since: source.getState().revision });
      assert.equal(waiting.data.conflictWaiting, true, resolution);
      const pending = t.call('jinshu_read', { doc: 'w3', since: waiting.data.revision, waitMs: 20_000 });
      await Promise.resolve();
      await source.resolveConflict(resolution);
      const res = await pending;
      assert.deepEqual(res.data.reviews.map(r => [r.kind, r.resolution]), [['conflict', resolution]]);
      assert.equal(res.data.conflictWaiting, false);
      assert.equal(source.getState().doc.blocks.some(b => b.id === 'p2'), resolution === 'mine');
    }
  });

  it('does not report an agent undoing its own change', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const t = toolsOver({ w3: source });
    await t.call('jinshu_edit', { doc: 'w3', base: 1, ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }] });
    const since = source.getState().revision;
    await t.call('jinshu_undo', { doc: 'w3' });
    assert.deepEqual((await t.call('jinshu_read', { doc: 'w3', since })).data.reviews, []);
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
    const edit = tools.find(x => x.name === 'jinshu_edit');
    const res = await edit.run({ doc: 'w3', base: page.getState().revision, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Agent' }] }, agentCall());
    assert.equal(res.status, 'ok');
    assert.equal(await sources.open('w3'), page);
    assert.equal(loads, 1);
    assert.equal(plainText(page.getState().doc.blocks[1].runs), 'Agent paragraph.');
    assert.equal(await sources.open('nope'), null);
    assert.equal(sources.peek('nope'), undefined);
  });

  it('a page leaving keeps the source and its draft; the next page sees what changed while away', async () => {
    const sources = createJinshuSources(key => (key === 'w3' ? { defaultDoc: lesson() } : null));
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
    const res = await toolsOver({ w3: source }).call('jinshu_edit', { doc: 'w3', base: 1, ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Later' }] });
    assert.equal(res.status, 'ok');
    const next = fakeChannel();
    source.serve({ doc: 'w3', role: 'editor' }, next);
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
    source.serve(undefined, ch);
    await t.call('jinshu_edit', { doc: 'w3', base: 1, ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }] });
    const writing = source.getState().activities[0];
    assert.equal(writing.kind, 'writing');
    ch.emit({ t: 'stop-agent', originId: writing.origin.id });
    const refused = await t.call('jinshu_edit', { doc: 'w3', base: source.getState().revision, ops: [{ op: 'delete', id: 'p3' }] });
    assert.equal(refused.code, 'STOPPED');
    const read = await t.call('jinshu_read', { doc: 'w3' });
    assert.equal(read.data.stopped, true);
    const again = await t.call('jinshu_edit', { doc: 'w3', base: source.getState().revision, ops: [{ op: 'delete', id: 'p3' }] });
    assert.equal(again.status, 'ok');
  });
});

describe('what an agent insert touched', () => {
  it('names the added blocks, not the anchor, so the mark and an undo point at the new text', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const tools = toolsOver({ w3: source });
    const edit = await tools.call('jinshu_edit', { doc: 'w3', base: 1, ops: [{ op: 'insert', at: { after: 'p1' }, markup: '<p>Added.</p>' }] });
    const added = source.getState().doc.blocks[2].id;
    const since = source.getState().revision;
    source.undo({ batchId: edit.data.batchId });
    const read = await tools.call('jinshu_read', { doc: 'w3', since, outline: true });
    const undone = read.data.reviews.find(r => r.kind === 'undone');
    assert.deepEqual(undone.blockIds, [added]);
  });
});

describe('what an agent insert touched, nested', () => {
  it('counts a new callout as one change, not one per paragraph inside it', async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const tools = toolsOver({ w3: source });
    const edit = await tools.call('jinshu_edit', { doc: 'w3', base: 1, ops: [{ op: 'insert', at: { after: 'p1' }, markup: '<callout tone="info"><p>One.</p><p>Two.</p></callout>' }] });
    const callout = source.getState().doc.blocks[2].id;
    const since = source.getState().revision;
    source.undo({ batchId: edit.data.batchId });
    const read = await tools.call('jinshu_read', { doc: 'w3', since, outline: true });
    assert.deepEqual(read.data.reviews.find(r => r.kind === 'undone').blockIds, [callout]);
  });
});

describe('jinshu_undo is scoped to the calling agent', () => {
  const other = agentCall({ conversation: 'conv-2' });

  it("refuses a batchId of the person's edit or another agent's", async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const t = toolsOver({ w3: source });
    const mine = source.apply({ batchId: 'h1', origin: { kind: 'human', id: 'local' }, base: 1, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Mine' }] });
    const theirs = await t.call('jinshu_edit', { doc: 'w3', base: mine.revision, ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Theirs' }] }, other);
    for (const batchId of ['h1', theirs.data.batchId]) {
      const res = await t.call('jinshu_undo', { doc: 'w3', batchId });
      assert.equal(res.error?.code ?? res.code, 'NOT_FOUND', JSON.stringify(res));
    }
    const blocks = source.getState().doc.blocks;
    assert.equal(plainText(blocks[1].runs), 'Mine paragraph.');
    assert.equal(plainText(blocks[2].runs), 'Theirs paragraph.');
  });

  it("still lets the person take back an agent's batch by id", async () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const t = toolsOver({ w3: source });
    const edit = await t.call('jinshu_edit', { doc: 'w3', base: 1, ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }] });
    assert.deepEqual(source.undo({ batchId: edit.data.batchId }).problems, []);
    assert.equal(plainText(source.getState().doc.blocks[2].runs), 'Second paragraph.');
  });

  it('tells an agent from an external origin that shares its id', () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const agent = { kind: 'agent', id: 'shared' };
    const external = { kind: 'external', id: 'shared' };
    source.apply({ batchId: 'e1', origin: external, base: 1, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Outside' }] });
    assert.equal(source.agent(agent).undo('e1').problems[0]?.code, 'NOT_FOUND');
    assert.equal(plainText(source.getState().doc.blocks[1].runs), 'Outside paragraph.');
  });

  it('keeps an earlier undone batch undone when a later one is undone', () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const human = { kind: 'human', id: 'local' };
    source.apply({ batchId: 'h1', origin: human, base: 1, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Mine' }] });
    source.apply({ batchId: 'a1', origin: { kind: 'agent', id: 'helper/conv-1' }, base: source.getState().revision, ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }] });
    source.undo({ batchId: 'h1' });
    source.undo({ batchId: 'a1' });
    assert.deepEqual(source.getState().doc.blocks.map(b => plainText(b.runs)), ['Week 3', 'First paragraph.', 'Second paragraph.', 'Third.']);
  });

  it('redoes only what the same actor undid', () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const human = { kind: 'human', id: 'local' };
    const agent = { kind: 'agent', id: 'helper/conv-1' };
    source.apply({ batchId: 'h1', origin: human, base: 1, ops: [{ op: 'edit', id: 'p1', find: 'First', replace: 'Mine' }] });
    source.apply({ batchId: 'a1', origin: agent, base: source.getState().revision, ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }] });
    source.undo({ batchId: 'h1' });
    source.agent(agent).undo('a1');
    assert.deepEqual(source.redo().problems, []);
    assert.equal(plainText(source.getState().doc.blocks[1].runs), 'Mine paragraph.');
    assert.equal(plainText(source.getState().doc.blocks[2].runs), 'Second paragraph.');
    assert.equal(source.getState().canRedo, false);
    assert.deepEqual(source.redo().problems, [], 'nothing left to redo is not an error');
    assert.equal(plainText(source.getState().doc.blocks[2].runs), 'Second paragraph.');
  });

  it('keeps a redo that fails to apply, so it can be tried again', () => {
    const source = createJinshuSource({ key: 'w3', defaultDoc: lesson() });
    const agent = { kind: 'agent', id: 'helper/conv-2' };
    source.apply({ batchId: 'h1', origin: { kind: 'human', id: 'local' }, base: 1, ops: [{ op: 'edit', id: 'p2', find: 'Second', replace: 'Next' }] });
    source.undo();
    source.apply({ batchId: 'b1', origin: agent, base: source.getState().revision, ops: [{ op: 'delete', id: 'p2' }] });
    assert.ok(source.redo().problems.some(p => p.severity === 'error'));
    source.agent(agent).undo('b1');
    assert.deepEqual(source.redo().problems, []);
    assert.equal(plainText(source.getState().doc.blocks[2].runs), 'Next paragraph.');
  });
});

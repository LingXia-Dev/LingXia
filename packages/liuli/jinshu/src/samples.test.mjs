import { registerHooks } from 'node:module';
import { afterEach, describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { createLxMock, mount, setLx } from '@lingxia/logic/testing';
import { samples } from '../scripts/samples.mjs';
import { fakeChannel, serveOn } from './testing/source.mjs';
import { paragraph, plainText } from './schema/index.ts';
import { wait } from './testing/clock.mjs';

// The programs of README.md and docs/, run as an app would hold them, against a server, a device and a person made up here.

const device = new Map();
const server = new Map();
let isOffline = false;
let picks = [];
const uploads = [];
const lx = createLxMock({
  storage: { get: async key => structuredClone(device.get(key)), set: async (key, value) => void device.set(key, structuredClone(value)), delete: async key => void device.delete(key) },
  pick: { file: async () => picks.shift() ?? { status: 'canceled' }, media: async () => picks.shift() ?? { status: 'canceled' } },
  fs: { handle: async id => { if (!texts.has(id)) throw new Error('gone'); return fileOf(id); } },
  network: { upload: (_, { fileName }) => { uploads.push(fileName); return { async *[Symbol.asyncIterator]() { yield { loaded: 1, fraction: 0.5 }; }, result: Promise.resolve({ json: async () => ({ src: `https://cdn.example/${fileName}` }) }) }; } },
});
setLx(lx);
const texts = new Map([['file-1', { text: '# Plan\n\nIt were late.\n', version: '1' }]]);
const fileOf = id => ({
  id,
  name: 'Plan.md',
  stat: async () => ({ version: texts.get(id).version, writable: true }),
  readText: async () => ({ ...texts.get(id), writable: true }),
  write: async (text, { baseVersion }) => { if (texts.get(id).version !== baseVersion) return { outcome: 'conflict', version: texts.get(id).version }; texts.set(id, { text, version: `${Number(texts.get(id).version) + 1}` }); return { outcome: 'saved', version: texts.get(id).version }; },
});
globalThis.fetch = async (url, { method = 'GET', body, headers = {} } = {}) => {
  if (isOffline) throw new Error('offline');
  const stored = server.get(url);
  if (method === 'GET') return stored ? new Response(stored.text, { headers: { etag: stored.version } }) : new Response('', { status: 404 });
  if ((stored?.version ?? '') !== (headers['if-match'] ?? '')) return new Response('', { status: 412 });
  server.set(url, { text: body, version: `"${server.size}-${Date.now()}-${body.length}"` });
  return new Response('', { headers: { etag: server.get(url).version } });
};

const byPath = new Map(samples.map(sample => [`sample:///${sample.path}`, sample.code]));
registerHooks({
  resolve(specifier, context, next) {
    const own = /^@liulidesign\/jinshu\/(schema|source)$/.exec(specifier);
    if (own) return { url: new URL(`./${own[1]}/index.ts`, import.meta.url).href, shortCircuit: true };
    if (specifier.startsWith('sample:')) return { url: specifier, shortCircuit: true };
    if (context.parentURL?.startsWith('sample:') && specifier.startsWith('.')) return { url: `${new URL(specifier, context.parentURL).href}.ts`, shortCircuit: true };
    return next(specifier, context.parentURL?.startsWith('sample:') ? { ...context, parentURL: import.meta.url } : context);
  },
  load(url, context, next) {
    if (byPath.has(url)) return { format: 'module-typescript', source: byPath.get(url), shortCircuit: true };
    return next(url, context);
  },
});
const program = path => import(`sample:///${path}`);

const words = source => source.getState().doc.blocks.map(block => plainText(block.runs));
/** Writes a paragraph as the person does, and has the source for more. */
const written = async (sources, key, text = 'It were late.') => {
  const source = await sources.open(key);
  assert.equal(source.apply([{ op: 'insert', at: { end: 'doc' }, blocks: [paragraph(text, { id: 'intro' })] }], { by: 'person' }).status, 'applied');
  return source;
};
const fixed = async () => [{ op: 'edit', id: 'intro', find: 'were', replace: 'was' }];
/** What a program answers after the person did `act`. */
const after = async (answer, act) => {
  await wait(1);
  act();
  return answer;
};

describe('README.md', () => {
  afterEach(() => void (isOffline = false));

  it('a saved document: a date goes in and out again without what was written meanwhile, and all of it is on the server', async () => {
    const [{ documents }, { addDate }] = [await program('logic/documents.ts'), await program('logic/today.ts')];
    const source = await written(documents, 'day');
    const { batchId } = await addDate('day');
    assert.ok(words(source).includes(new Date().toDateString()));
    source.apply([{ op: 'edit', id: 'intro', find: 'were', replace: 'was' }], { by: 'person' });
    source.undo(batchId);
    assert.ok(words(source).includes('It was late.') && !words(source).includes(new Date().toDateString()));
    await wait(5_000);
    assert.match(server.get('https://api.example.com/documents/day').text, /It was late/);
  });

  it('a title bar: the page has the document’s state, and the app closes unless something would be lost', async t => {
    const [{ documents }, { mayClose }, { default: plan }] = [await program('logic/documents.ts'), await program('logic/closing.ts'), await program('pages/plan/index.ts')];
    const page = await mount(plan, { params: { key: 'bar' }, lx });
    t.after(() => page[Symbol.asyncDispose]());
    await wait(1);
    await written(documents, 'bar');
    assert.deepEqual([page.data.doc.key, page.data.doc.status, page.data.doc.saveStatus], ['bar', 'ready', 'dirty']);
    const asked = [];
    const ask = async question => (asked.push(question), false);
    assert.deepEqual([await mayClose(ask), asked, page.data.doc.saveStatus], [true, [], 'saved']);
    const channel = fakeChannel();
    void page.actions.syncDoc({ doc: 'bar', role: 'editor' }, channel);
    await wait(1);
    assert.ok(channel.sent.some(({ t }) => t === 'snapshot'));
  });

  it('an agent: it hears what the person decided, whole or in part', async () => {
    const [{ documents }, { propose }] = [await program('logic/documents.ts'), await program('logic/ada.ts')];
    const source = await written(documents, 'ada');
    assert.equal(await after(propose('ada', fixed, 'Grammar'), () => source.answerAllSuggestions('accept')), 'The person took it.');
    assert.equal(await propose('ada', async () => [{ op: 'update', id: 'gone', attributes: {} }], '').then(said => /^Not done: /.test(said)), true);
    assert.equal(await after(propose('ada', async () => [{ op: 'delete', id: 'intro' }], ''), () => source.answerAllSuggestions('reject')), 'Nothing came of it: rejected.');
  });
});

describe('docs/', () => {
  it('stores: the app’s own list, a file and its unsaved draft, and a conflict the app asks about itself', async t => {
    const [{ notes, addNote, listNotes, deleteNote }, files, { documents }, { default: shared }] = [await program('logic/notes.ts'), await program('logic/files.ts'), await program('logic/documents.ts'), await program('pages/shared/index.ts')];
    const note = await addNote('Shopping');
    await (await written(notes, note.key)).save();
    assert.ok(device.has(`note/${note.key}`));
    assert.deepEqual([await listNotes(), await deleteNote(note.key), await listNotes(), device.has(`note/${note.key}`)], [[note], true, [], false]);

    assert.equal(await files.pickDocument(), null);
    picks = [{ status: 'ok', file: fileOf('file-1') }];
    const source = await files.fileDocuments.open(await files.pickDocument());
    const [, { id }] = source.getState().doc.blocks;
    source.apply([{ op: 'edit', id, find: 'were', replace: 'was' }], { by: 'person' });
    await source.save();
    assert.equal(texts.get('file-1').text, '# Plan\n\nIt was late.\n');
    assert.deepEqual([await files.findDocument('file-1'), await files.findDocument('file-2')], [true, false]);

    const page = await mount(shared, { params: { key: 'both' }, lx });
    t.after(() => page[Symbol.asyncDispose]());
    await wait(1);
    const both = await written(documents, 'both');
    await both.save();
    const url = 'https://api.example.com/documents/both';
    server.set(url, { text: server.get(url).text.replace('were', 'is'), version: '"other"' });
    both.apply([{ op: 'edit', id: 'intro', find: 'were', replace: 'was' }], { by: 'person' });
    assert.equal((await both.save()).status, 'conflict');
    const { asked } = page.data;
    assert.deepEqual([asked.key, asked.canCopy, await page.actions.settle({ ...asked, choice: 'theirs' }), page.data.asked], ['both', false, null, null]);
    assert.equal(words(both).at(-1), 'It is late.');
  });

  it('pictures: one the person picks is uploaded, and its block shows where it went', async () => {
    const { albums } = await program('logic/albums.ts');
    const source = await written(albums, 'summer');
    const channel = fakeChannel();
    serveOn(source, { doc: 'summer', role: 'editor' }, channel);
    picks = [{ status: 'ok', files: [{ path: 'lx://temp/lake.png', name: 'lake.png', size: 9, type: 'image/png' }] }];
    channel.emit({ t: 'media', action: 'pick', kind: 'image', at: { end: 'doc' } });
    await wait(50);
    assert.deepEqual([uploads, source.getState().doc.blocks.at(-1).src], [['lake.png'], 'https://cdn.example/lake.png']);
  });

  it('agents: tools, an edit tried again, a section as it is written, a template and a rule', async () => {
    const [{ documents }, { runTool }, { fix }, { writeSection }, { reports }, { contracts }] = await Promise.all(['documents', 'tools', 'fix', 'write', 'reports', 'contracts'].map(name => program(`logic/${name}.ts`)));
    const source = await written(documents, 'plan');
    const call = { caller: { appId: 'app', name: 'App' }, conversation: 'c1', agent: 'Ada', language: 'en', signal: new AbortController().signal };
    const edit = mode => ({ key: 'plan', mode, ops: [{ op: 'edit', id: 'intro', find: 'late', replace: 'dark' }] });
    assert.match(await runTool('jinshu_edit', edit('suggest'), call, assert.fail), /^CHANGED_SINCE/, 'nothing was read');
    assert.match(await runTool('jinshu_read', { key: 'plan' }, call, assert.fail), /It were late/);
    assert.match(await runTool('jinshu_edit', edit('suggest'), call, assert.fail), /waits for the person on pages\/plan\?key=plan/);
    assert.equal(await runTool('jinshu_edit', edit('direct'), call, async () => false), 'The person said no.');

    let tries = 0;
    const think = async () => {
      if (tries++ === 0) source.apply([{ op: 'edit', id: 'intro', find: 'It', replace: 'They' }], { by: 'person' });
      return fixed();
    };
    assert.deepEqual([(await fix(source.agent({ id: 'fixer' }), think)).status, tries, words(source).at(-1)], ['applied', 2, 'They was late.']);

    const pieces = async function* () { yield '<p>One.</p><p>Tw'; yield 'o.</p>'; };
    assert.equal(await writeSection('plan', 'Go on', pieces), 'It waits for the person.');

    const cut = async function* () { yield '<p>One.</p><p>Tw'; throw new Error('offline'); };
    assert.ok((await writeSection('plan', 'Go on', cut)).includes('<p>One.</p><p>Tw'));

    const report = await reports.open('w1');
    const agent = report.agent({ id: 'ada' });
    assert.deepEqual(agent.read().slots.map(({ name }) => name), ['summary', 'risks']);
    const say = (id, find) => agent.apply([{ op: 'edit', id, find, replace: 'Calm' }]);
    assert.deepEqual([say('summary', 'The week in one sentence').status, say(report.getState().doc.blocks[0].id, 'Weekly').reason], ['suggested', 'not-allowed']);

    const contract = await written(contracts, 'k1');
    const lawyer = contract.agent({ id: 'ada' });
    contract.apply([{ op: 'insert', at: { end: 'doc' }, blocks: [paragraph('One hundred.', { id: 'price' })] }], { by: 'person' });
    lawyer.read();
    assert.deepEqual([lawyer.apply([{ op: 'delete', id: 'intro' }]).reason, contract.apply([{ op: 'delete', id: 'intro' }]).status], ['not-allowed', 'applied']);
    assert.deepEqual(contract.apply([{ op: 'edit', id: 'price', find: 'One', replace: 'Two' }], { by: 'person' }).problems.map(({ notice }) => notice), ['The price can no longer be changed.']);
  });

  it('blocks: a question whose attributes are not as its schema says is not written', async () => {
    const { quizzes } = await program('logic/quizzes.ts');
    const { due } = await program('parts/quiz.ts');
    const { inlineAtom } = await import('./schema/index.ts');
    assert.ok(inlineAtom(due, { date: '2026-07-04' }).fallback.includes('2026-07-04'));
    const source = await quizzes.open('week-1');
    const ask = attributes => source.apply([{ op: 'insert', at: { end: 'doc' }, blocks: [{ type: 'x-school-quiz', attributes }] }]).status;
    assert.deepEqual([ask({ question: 'Which?', options: ['A', 'B'], answerIndex: 0 }), ask({ question: 'Which?', options: 'A' })], ['applied', 'refused']);
  });

  it('reading and text: how much was played, and a word changed in Markdown', async () => {
    const [{ playedOf }, { modern }] = [await program('logic/lessons.ts'), await program('logic/convert.ts')];
    device.set('progress/l1', { blocks: {}, media: { v: { src: 'a.mp4', played: [[0, 5_000]], positionMs: 5_000, durationMs: 10_000 } } });
    assert.deepEqual([await playedOf('l1', 'v'), await playedOf('l2', 'v')], [0.5, 0]);
    assert.equal(modern('# Post\n\nAn e-mail, and *another* e-mail.\n'), '# Post\n\nAn email, and *another* email.\n');
  });
});

// The sample of docs/tests.md is a test itself.
await program('tests/review.test.ts');

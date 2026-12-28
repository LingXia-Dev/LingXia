import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderPage } from '../testing/harness.mjs';
import { agentAs, answerAside, applyBatch, conflictOf, createJinshuSource, fakeChannel, restoredOf, saveRequestOf, serveOn } from '../testing/source.mjs';
import { createJinshuSources } from '../source/index.ts';
import { createDocument, image, paragraph, plainText } from '../schema/index.ts';

const desk = { sizeClass: 'regular', pointer: 'fine', viewport: { width: 1280, height: 900 } };
const phone = { sizeClass: 'compact', pointer: 'coarse', viewport: { width: 390, height: 844 } };
const WAITS = 'Waiting for your answer';
const later = () => new Promise(resolve => setTimeout(resolve, 5));

async function mount(source, attributes, env = desk) {
  const screen = await renderPage(
    linked => `import { useView } from '@lingxia/view';
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
export function render() {
  const { actions } = useView();
  return <page>{actions?.syncDoc ? <JinshuEditor channel={actions.syncDoc} docKey="w3" confirmLeave={false} ${attributes} /> : <view />}</page>;
}
`,
    { env, channels: { syncDoc: (params, channel) => serveOn(source, params, channel) } },
  );
  await screen.settle();
  return {
    settle: () => screen.settle(),
    says: text => screen.queryAll(n => n.text === text || n.props.text === text || n.props.ariaLabel === text).length > 0,
  };
}

const doc = () => createDocument({ blocks: [paragraph('First words.', { id: 'p1' }), paragraph('More.', { id: 'p2' })] });
const saves = async () => ({ status: 'saved', version: 'v2' });
const kept = () => {
  const held = new Map();
  return { find: async is => [...held].find(([, value]) => is(value)), get: async key => structuredClone(held.get(key)), set: async (key, value) => void held.set(key, structuredClone(value)), delete: async key => void held.delete(key) };
};
const write = (source, insert) => applyBatch(source, { batchId: insert, origin: { kind: 'person', id: 'me' }, base: source.getState().revision, ops: [{ op: 'text', target: { blockId: source.getState().doc.blocks[0].id }, from: 0, to: 0, insert: [{ text: insert }] }] });
const itemOf = (source, kind) => source.getState().waiting.find(item => item.kind === kind);
const agent = source => agentAs(source, { kind: 'agent', id: 'codex', label: 'Codex' });

/** By kind: a source where it waits, what the editor asks then, and the app's own answer. */
const KINDS = {
  conflict: {
    async make() {
      let isNewer = true;
      const source = createJinshuSource({ key: 'w3', defaultDoc: doc(), save: async () => (isNewer ? ((isNewer = false), { status: 'conflict', remoteDoc: createDocument({ blocks: [paragraph('Theirs.', { id: 'p1' })] }), remoteVersion: 'v9' }) : saves()) });
      write(source, 'Mine. ');
      await source.save();
      return source;
    },
    asks: 'Overwrite with mine',
    answer: source => source.answerConflict(conflictOf(source).id, 'mine'),
  },
  'would-drop': {
    async make() {
      const storage = kept();
      const link = '[Link](https://e.org "credit")';
      const open = () => createJinshuSources(() => ({ format: 'markdown', storage, load: async () => ({ text: `Mine.\n\n${link}\n`, version: 'v1' }), save: saves })).open('w3');
      write(await open(), 'A. ');
      await later();
      const [key, draft] = await storage.find(value => value.content?.file);
      // As from a fault in the writing: each part of the file is said to stand where the other does.
      const { file } = draft.content;
      const [a, b] = file.segments;
      await storage.set(key, { ...draft, content: { ...draft.content, file: { ...file, segments: [{ ...a, ids: b.ids }, { ...b, ids: a.ids }] } } });
      const source = await open();
      await source.save();
      return source;
    },
    asks: 'Keep lines, cancel save',
    answer: source => source.answerWouldDrop(itemOf(source, 'would-drop').id, 'drop'),
  },
  'displaced-words': {
    async make() {
      const source = createJinshuSource({ key: 'w3', defaultDoc: doc(), save: saves });
      const page = fakeChannel();
      serveOn(source, { doc: 'w3', role: 'editor' }, page);
      page.emit({ t: 'typing', typed: { base: source.getState().revision, ops: [{ op: 'text', target: { blockId: 'p1' }, from: 0, to: 0, insert: [{ text: 'Mine. ' }] }] } });
      write(source, 'Theirs. ');
      await later();
      await page.close();
      await later();
      return source;
    },
    asks: 'Insert below',
    answer: source => answerAside(source, 'insert'),
    then: source => assert.match(plainText(source.getState().doc.blocks[1].runs), /^Mine\./),
  },
  'aside-draft': {
    async make() {
      const storage = kept();
      const open = allowedSrcSchemes => createJinshuSources(() => ({ storage, load: async () => ({ doc: doc(), version: 'v1' }), save: saves, allowedSrcSchemes })).open('w3');
      const first = await open(['https', 'app']);
      applyBatch(first, { batchId: 'i', origin: { kind: 'person', id: 'me' }, base: first.getState().revision, ops: [{ op: 'insert', at: { end: 'doc' }, blocks: [image('app://a.png', { id: 'img' })] }] });
      await later();
      return open(['https']);
    },
    asks: 'Discard…',
    answer: source => answerAside(source, 'discard'),
  },
  'restored-draft': {
    async make() {
      const storage = kept();
      const open = () => createJinshuSources(() => ({ storage, load: async () => ({ doc: doc(), version: 'v1' }), save: saves })).open('w3');
      write(await open(), 'Mine. ');
      await later();
      return open();
    },
    asks: 'Keep my changes',
    answer: source => source.answerRestoredDraft(restoredOf(source).id, 'keep'),
  },
  'failed-upload': {
    async make() {
      const source = createJinshuSource({ key: 'w3', defaultDoc: doc(), save: saves, media: { pick: async () => ({ file: { path: '/tmp/a.png', type: 'image/png', name: 'a.png', size: 9 } }), upload: async () => { throw new Error('offline'); } } });
      const page = fakeChannel();
      serveOn(source, { doc: 'w3', role: 'editor' }, page);
      page.emit({ t: 'media', action: 'pick', kind: 'image', at: { after: 'p1' } });
      await later();
      return source;
    },
    asks: 'Retry',
    answer: source => source.answerFailedUpload(itemOf(source, 'failed-upload').id, 'leave-out'),
    then: source => assert.deepEqual(source.getState().doc.blocks.map(({ type }) => type), ['paragraph', 'paragraph']),
  },
  'save-request': {
    async make() {
      const source = createJinshuSource({ key: 'w3', defaultDoc: doc(), agentSave: 'confirm', save: saves });
      write(source, 'Mine. ');
      void agent(source).requestSave('Tidy the intro');
      await later();
      return source;
    },
    asks: 'Codex asks to save',
    answer: source => source.answerSaveRequest(saveRequestOf(source).id, 'save'),
    then: source => assert.equal(source.getState().saveStatus, 'saved'),
  },
  suggestion: {
    async make() {
      const source = createJinshuSource({ key: 'w3', defaultDoc: doc(), save: saves });
      agent(source).read();
      agent(source).apply([{ op: 'edit', id: 'p1', find: 'First', replace: 'Opening' }], { mode: 'suggest', base: source.getState().revision });
      return source;
    },
    asks: 'Accept',
    answer: source => source.answerSuggestion(itemOf(source, 'suggestion').suggestion.id, 'accept'),
    then: source => assert.equal(plainText(source.getState().doc.blocks[0].runs), 'Opening words.'),
  },
};

for (const [kind, { make, asks, answer, then }] of Object.entries(KINDS)) {
  test(`appAsks: ${kind} is asked by the page alone, still marked beside the save state, and answered from Logic the editor goes on`, async () => {
    const all = await mount(await make(), '');
    assert.deepEqual([all.says(asks), all.says(WAITS)], [true, false], 'the editor asks unless told otherwise');
    const small = await mount(await make(), `appAsks={['${kind}']}`, phone);
    assert.deepEqual([small.says(asks), small.says(WAITS)], [false, true], 'on a phone');
    const source = await make();
    const { says, settle } = await mount(source, `appAsks={['${kind}']}`);
    assert.deepEqual([says(asks), says(WAITS)], [false, true]);
    // The page is asked for what is typed before anything is written, and answers as it settles.
    const done = async doing => { await settle(); const answered = await doing; await later(); await settle(); return answered; };
    await done(answer(source));
    assert.deepEqual([itemOf(source, kind), says(WAITS)], [undefined, false], 'answered');
    then?.(source);
    write(source, 'On. ');
    assert.deepEqual([(await done(source.save())).status, source.getState().saveStatus, says('Saved')], ['saved', 'saved', true]);
  });
}

test('appAsks: what it does not name is asked as before', async () => {
  const source = await KINDS['save-request'].make();
  agent(source).read();
  agent(source).apply([{ op: 'delete', id: 'p2' }], { mode: 'suggest', base: source.getState().revision });
  const { says } = await mount(source, "appAsks={['suggestion']}");
  assert.deepEqual([says('Codex asks to save'), says('Accept'), says(WAITS)], [true, false, true]);
});

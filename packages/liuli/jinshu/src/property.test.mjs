// Property tests: random concurrent person + agent op sequences against createJinshuSource, seeded so a
// failure names the seed and step that reproduce it.
import { describe, it } from 'node:test';
import assert from 'node:assert/strict';

import { applyOps, checkDocument, createDocument, details, heading, list, listBlocks, listItem, paragraph, plainText, table, tableRow } from './schema/internal.ts';
import { opsBetween } from './internal/opsBetween.ts';
import { stepOps } from './JinshuEditor/pageHistory.ts';
import { agentAs, applyBatch, createJinshuSource, fakeChannel, serveOn, suggestionsOf } from './testing/source.mjs';

const SEEDS = Number(process.env.JINSHU_PROPERTY_SEEDS ?? 60);
const STEPS = Number(process.env.JINSHU_PROPERTY_STEPS ?? 120);
const ID_RE = /^[a-z0-9_-]{1,32}$/;

function mulberry32(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** Runs `fn` with Math.random and Date.now under the test's control, so ids and coalescing replay exactly. */
function controlled(seed, fn) {
  const random = Math.random;
  const now = Date.now;
  const rand = mulberry32(seed ^ 0x9e3779b9);
  let clock = 1_700_000_000_000;
  Math.random = rand;
  Date.now = () => clock;
  try {
    return fn({ tick: ms => (clock += ms) });
  } finally {
    Math.random = random;
    Date.now = now;
  }
}

const PERSON = { kind: 'person', id: 'editor' };
const AGENTS = [
  { kind: 'agent', id: 'agent-a', label: 'A' },
  { kind: 'agent', id: 'agent-b', label: 'B' },
];
const TOKEN_RE = /[HA]\d+x/g;
const textOf = block => plainText(block.runs ?? []);
const tokensIn = doc => new Set(listBlocks(doc).flatMap(b => textOf(b).match(TOKEN_RE) ?? []));
const idsIn = doc => {
  const ids = [];
  for (const b of listBlocks(doc)) {
    ids.push(b.id);
    if (b.type === 'list') for (const item of b.items) ids.push(item.id);
  }
  return ids;
};
const errorsIn = problems => problems.filter(p => p.severity === 'error');
const clone = value => JSON.parse(JSON.stringify(value));
const escapeXml = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

/** Offsets in a paragraph where a word starts or ends, so tokens are never cut. */
function wordEdges(text) {
  const edges = [0, text.length];
  for (let i = 0; i < text.length; i++) if (text[i] === ' ') edges.push(i);
  return [...new Set(edges)];
}

function runSequence(seed) {
  return controlled(seed, ({ tick }) => {
    const rand = mulberry32(seed);
    const pick = list => list[Math.floor(rand() * list.length)];
    const chance = p => rand() < p;

    const initial = createDocument({
      title: 'Property',
      blocks: [heading(1, 'Start', { id: 'h0' }), ...['alpha', 'beta', 'gamma', 'delta'].map((w, i) => paragraph(`${w} one two`, { id: `p${i}` }))],
    });
    const source = createJinshuSource({ key: `prop-${seed}`, defaultDoc: initial });
    const editor = fakeChannel();
    serveOn(source, { doc: source.key, role: 'editor' }, editor);

    let counter = 0;
    let freshIds = 0;
    const fresh = prefix => `${prefix}${seed.toString(36)}-${freshIds++}`;
    const everSeen = new Set(idsIn(initial));
    // When each person token last appeared, so an agent removing one it never saw is caught.
    const tokenSeenAt = new Map();
    const agents = AGENTS.map(origin => ({ origin, base: source.getState().revision, doc: clone(initial), batches: [] }));
    let focused = null; // what the editor has reported
    let pendingFocus = null; // what the person is editing, reported `delay` steps late
    let humanTokens = new Set();
    const log = [];

    // Read through `subscribe` during a step; each step ends with a real getState() to check it.
    let latest = source.getState();
    source.subscribe(s => (latest = s));
    const state = () => latest;
    const suggestions = () => state().waiting.flatMap(item => (item.kind === 'suggestion' ? [item.suggestion] : []));
    const doc = () => state().doc;
    const paragraphs = () => doc().blocks.filter(b => b.type === 'paragraph');
    const fail = (step, message) => assert.fail(`seed ${seed} step ${step}: ${message}\n${log.slice(-8).join('\n')}`);

    function person(ops) {
      const batchId = `hb-${counter++}`;
      editor.emit({ t: 'ops', batch: { batchId, origin: PERSON, base: state().revision, ops } });
      const reply = editor.sent.findLast(m => (m.t === 'ack' || m.t === 'reject') && m.batchId === batchId);
      editor.sent.length = 0;
      return reply;
    }

    for (let step = 0; step < STEPS; step++) {
      tick(chance(0.15) ? 100 : 1_000); // now and then within 500 ms: coalesced person typing
      const before = clone(doc());
      const beforeTokens = tokensIn(before);
      const beforeRev = state().revision;
      if (pendingFocus && --pendingFocus.delay <= 0) {
        editor.emit({ t: 'focus', blockIds: [pendingFocus.id] });
        focused = pendingFocus.id;
        pendingFocus = null;
      }

      const roll = rand();
      let action = '';
      if (roll < 0.3) {
        // The person types a token into the block they are editing (focus may not have reached the source yet).
        const target = paragraphs().find(b => b.id === (pendingFocus?.id ?? focused)) ?? pick(paragraphs());
        if (!target) continue;
        if (target.id !== focused && !pendingFocus) {
          if (chance(0.5)) pendingFocus = { id: target.id, delay: 1 + Math.floor(rand() * 3) };
          else {
            editor.emit({ t: 'focus', blockIds: [target.id] });
            focused = target.id;
          }
        }
        const token = `H${counter++}x`;
        const at = pick(wordEdges(textOf(target)));
        action = `person types ${token} in ${target.id}@${at}`;
        const reply = person([{ op: 'text', target: { blockId: target.id }, from: at, to: at, insert: [{ text: ` ${token} ` }] }]);
        if (reply?.t !== 'ack') fail(step, `${action} refused: ${JSON.stringify(reply?.problems)}`);
        if (!tokensIn(doc()).has(token)) fail(step, `${action}: the token is not in the document`);
        humanTokens.add(token);
      } else if (roll < 0.36) {
        const target = pick(paragraphs());
        if (!target) continue;
        const newId = fresh('s');
        const at = pick(wordEdges(textOf(target)));
        action = `person splits ${target.id}@${at} -> ${newId}`;
        const reply = person([{ op: 'split', id: target.id, at, newId }]);
        if (reply?.t !== 'ack') fail(step, `${action} refused: ${JSON.stringify(reply?.problems)}`);
        const blocks = doc().blocks;
        const i = blocks.findIndex(b => b.id === target.id);
        if (i < 0 || blocks[i + 1]?.id !== newId) fail(step, `${action}: the first half keeps the id, the second takes ${newId}`);
        everSeen.add(newId);
      } else if (roll < 0.41) {
        const blocks = doc().blocks;
        const i = blocks.findIndex((b, k) => k > 0 && b.type === 'paragraph' && blocks[k - 1].type === 'paragraph');
        if (i < 0) continue;
        const [prev, curr] = [blocks[i - 1], blocks[i]];
        action = `person merges ${curr.id} into ${prev.id}`;
        const reply = person([{ op: 'merge', id: curr.id }]);
        if (reply?.t !== 'ack') fail(step, `${action} refused: ${JSON.stringify(reply?.problems)}`);
        if (!doc().blocks.some(b => b.id === prev.id) || doc().blocks.some(b => b.id === curr.id)) fail(step, `${action}: the earlier block keeps its id`);
        if (focused === curr.id) focused = null;
      } else if (roll < 0.46) {
        const anchor = pick(doc().blocks);
        const id = fresh('n');
        action = `person inserts ${id} after ${anchor.id}`;
        const reply = person([{ op: 'insert', at: { after: anchor.id }, blocks: [{ id, type: 'paragraph', runs: [{ text: 'new words' }] }] }]);
        if (reply?.t !== 'ack') fail(step, `${action} refused: ${JSON.stringify(reply?.problems)}`);
        everSeen.add(id);
      } else if (roll < 0.49) {
        const target = paragraphs().find(b => b.id !== focused);
        if (!target || doc().blocks.length < 3) continue;
        action = `person deletes ${target.id}`;
        const reply = person([{ op: 'delete', id: target.id }]);
        if (reply?.t !== 'ack') fail(step, `${action} refused: ${JSON.stringify(reply?.problems)}`);
      } else if (roll < 0.56) {
        // Undo, then redo, is the identity; a plain undo is left in place half the time.
        const open = suggestions().map(s => s.id);
        const res = source.undo();
        action = `person undo (${res.problems[0]?.code ?? 'ok'})`;
        if (res.status === 'applied') {
          const undone = clone(doc());
          if (chance(0.5)) {
            const redo = source.redo();
            action += `, redo (${redo.problems[0]?.code ?? 'ok'})`;
            if (errorsIn(redo.problems).length) fail(step, `${action}: redo right after undo refused ${JSON.stringify(redo.problems)}`);
            assert.deepEqual(doc(), before, `seed ${seed} step ${step}: undo then redo is not the identity\n${log.slice(-8).join('\n')}`);
          } else {
            // Undoing a rejection changes no text: the suggestion is open again.
            assert.notDeepEqual([undone, suggestions().map(s => s.id)], [before, open], `seed ${seed} step ${step}: an undo changed nothing`);
          }
        }
      } else if (roll < 0.58) {
        // Any step can be undone, whatever was written over it; redo brings all of it back.
        const entry = pick(state().history.filter(h => !h.undone));
        if (!entry) continue;
        const res = source.undo(entry.batchId, { includeLaterEdits: true });
        action = `person undoes ${entry.batchId} anyway (${res.problems[0]?.code ?? 'ok'})`;
        if (errorsIn(res.problems).length) fail(step, `${action}: ${JSON.stringify(res.problems)}`);
        if (chance(0.7)) {
          const redo = source.redo();
          if (errorsIn(redo.problems).length) fail(step, `${action}: redo refused ${JSON.stringify(redo.problems)}`);
          assert.deepEqual(doc(), before, `seed ${seed} step ${step}: ${action}, then redo is not the identity\n${log.slice(-8).join('\n')}`);
        }
      } else if (roll < 0.6) {
        const res = source.redo();
        action = `person redo (${res.problems[0]?.code ?? 'ok'})`;
      } else if (roll < 0.66) {
        const sug = pick(suggestions());
        if (!sug) continue;
        const accept = chance(0.6);
        const res = accept ? source.answerSuggestion(sug.id, 'accept') : source.answerSuggestion(sug.id, 'reject');
        action = `person ${accept ? 'accepts' : 'rejects'} ${sug.kind} suggestion ${sug.id} (${res.problems[0]?.code ?? 'ok'})`;
        if (!accept && errorsIn(res.problems).length) fail(step, `${action}: a reject never fails`);
      } else if (roll < 0.68) {
        editor.emit({ t: 'focus', blockIds: [] });
        focused = null;
        pendingFocus = null;
        action = 'person blurs';
      } else {
        // An agent reads, or edits from what it last read.
        const agent = pick(agents);
        if (chance(0.25)) {
          agent.base = state().revision;
          agent.doc = clone(doc());
          action = `${agent.origin.id} reads @${agent.base}`;
        } else if (chance(0.12) && agent.batches.length) {
          const batchId = agent.batches.pop();
          const res = agentAs(source, agent.origin).undo(batchId);
          action = `${agent.origin.id} undoes ${batchId} (${res.problems[0]?.code ?? 'ok'})`;
          if (res.status === 'applied') {
            const after = tokensIn(doc());
            for (const t of beforeTokens) if (humanTokens.has(t) && !after.has(t)) fail(step, `${action} removed the person's ${t}`);
          }
        } else {
          if (chance(0.35)) {
            agent.base = state().revision;
            agent.doc = clone(doc());
          }
          const seenBlocks = agent.doc.blocks.filter(b => b.type === 'paragraph');
          // Often the block the person is in, so focus turns edits into suggestions.
          const target = (chance(0.4) && seenBlocks.find(b => b.id === (pendingFocus?.id ?? focused))) || pick(seenBlocks);
          if (!target) continue;
          const token = `A${counter++}x`;
          const kind = pick(['edit', 'edit', 'replace', 'insert', 'delete']);
          const words = textOf(target).split(' ').filter(w => w && textOf(target).split(w).length === 2);
          let ops;
          if (kind === 'edit' && words.length) ops = [{ op: 'edit', id: target.id, find: pick(words), replace: token }];
          else if (kind === 'replace' || kind === 'edit') ops = [{ op: 'replace', id: target.id, markup: `<p id="${target.id}">${escapeXml(`${textOf(target)} ${token}`)}</p>` }];
          else if (kind === 'insert') ops = [{ op: 'insert', at: { after: target.id }, markup: `<p>${token} added</p>` }];
          else ops = [{ op: 'delete', id: target.id }];
          const batchId = `ab-${counter++}`;
          const focusAtApply = focused;
          const res = applyBatch(source, { batchId, origin: agent.origin, base: agent.base, ops });
          action = `${agent.origin.id} ${ops[0].op} ${target.id} @${agent.base} -> ${errorsIn(res.problems)[0]?.code ?? (res.suggestionId ? 'suggestion' : 'direct')}`;
          const current = doc().blocks.find(b => b.id === target.id);
          const changedSince = JSON.stringify(before.blocks.find(b => b.id === target.id)) !== JSON.stringify(target);
          const errs = errorsIn(res.problems);
          if (changedSince && errs.length === 0) fail(step, `${action}: the block changed since the agent read it, yet the op went through`);
          if (errs.length === 0 && !res.suggestionId) {
            if (focusAtApply && focusAtApply === target.id) fail(step, `${action}: the block the person is editing was rewritten under them`);
            agent.batches.push(batchId);
            if (kind === 'insert') {
              const minted = idsIn(doc()).filter(id => !idsIn(before).includes(id));
              for (const id of minted) if (everSeen.has(id)) fail(step, `${action}: minted id ${id} was already used`);
            }
          }
          if (errs.length === 0 && focusAtApply === target.id && !res.suggestionId && current) fail(step, `${action}: an edit to the focused block must become a suggestion`);
          // The agent never takes out a person token it had not read.
          const after = tokensIn(doc());
          for (const t of beforeTokens) {
            if (humanTokens.has(t) && !after.has(t) && (tokenSeenAt.get(t) ?? 0) > agent.base) fail(step, `${action} removed the person's ${t}, written after the agent read`);
          }
        }
      }
      log.push(`${step}: ${action}`);

      // Every step: the draft validates, ids are well-formed and unique, new ids are new.
      const real = source.getState();
      if (real.doc !== latest.doc || real.revision !== latest.revision) fail(step, `${action}: the document changed without notifying subscribers`);
      const now = real.doc;
      const problems = errorsIn(checkDocument(now));
      if (problems.length) fail(step, `${action}: the draft does not validate: ${JSON.stringify(problems)}`);
      const ids = idsIn(now);
      if (new Set(ids).size !== ids.length) fail(step, `${action}: duplicate ids`);
      for (const id of ids) if (!ID_RE.test(id)) fail(step, `${action}: bad id ${id}`);
      if (real.revision === beforeRev && JSON.stringify(now) !== JSON.stringify(before)) fail(step, `${action}: the document changed without a new revision`);
      for (const id of ids) everSeen.add(id);
      const nowTokens = tokensIn(now);
      for (const t of nowTokens) if (!beforeTokens.has(t)) tokenSeenAt.set(t, real.revision);
    }
    return log.length;
  });
}

describe('property: concurrent person and agent edits', () => {
  it(`${SEEDS} seeded sequences of ${STEPS} steps keep every invariant`, () => {
    for (let seed = 1; seed <= SEEDS; seed++) runSequence(seed);
  });
});

// Each was first found by the sequences above; kept as plain cases so they stay covered whatever the seeds hit.
describe('property: found cases', () => {
  const AGENT = AGENTS[0];
  const three = () => createDocument({ blocks: [paragraph('zero', { id: 'p0' }), paragraph('one', { id: 'p1' }), paragraph('two', { id: 'p2' })] });
  const person = (source, ops) => applyBatch(source, { batchId: `h${Math.random()}`, origin: PERSON, base: source.getState().revision, ops });

  it('a merge counts as a change to the block it folds into', () => {
    const source = createJinshuSource({ key: 'merge-stale', defaultDoc: three() });
    const read = source.getState().revision;
    assert.deepEqual(errorsIn(person(source, [{ op: 'merge', id: 'p2' }]).problems), []);
    const res = applyBatch(source, { batchId: 'a1', origin: AGENT, base: read, ops: [{ op: 'replace', id: 'p1', markup: '<p id="p1">rewritten</p>' }] });
    assert.equal(res.problems[0]?.code, 'CHANGED_SINCE');
    assert.equal(plainText(source.getState().doc.blocks[1].runs), 'onetwo');
  });

  it('undo then redo puts an insert back where it was, after a later insert at the same place', () => {
    const source = createJinshuSource({ key: 'redo-order', defaultDoc: three() });
    person(source, [{ op: 'insert', at: { after: 'p0' }, blocks: [{ id: 'mine', type: 'paragraph', runs: [{ text: 'mine' }] }] }]);
    applyBatch(source, { batchId: 'a1', origin: AGENT, base: source.getState().revision, ops: [{ op: 'insert', at: { after: 'p0' }, markup: '<p id="theirs">theirs</p>' }] });
    const before = source.getState().doc;
    assert.deepEqual(errorsIn(source.undo().problems), []);
    assert.deepEqual(errorsIn(source.redo().problems), []);
    assert.deepEqual(source.getState().doc, before);
  });

  it("undoing an agent's delete does not fold a later merge into the restored block", () => {
    const doc = createDocument({ blocks: [...three().blocks, paragraph('three', { id: 'p3' })] }); // a delete under the large-edit guard
    const source = createJinshuSource({ key: 'merge-replay', defaultDoc: doc });
    applyBatch(source, { batchId: 'del', origin: AGENT, base: source.getState().revision, ops: [{ op: 'delete', id: 'p1' }] });
    person(source, [{ op: 'merge', id: 'p2' }]);
    assert.deepEqual(errorsIn(agentAs(source, AGENT).undo('del').problems), []);
    assert.deepEqual(source.getState().doc.blocks.map(block => plainText(block.runs)), ['zerotwo', 'one', 'three']);
  });
});

describe('property: undo of a document the page holds', () => {
  const edited = (doc, rand, seed) => {
    const blocks = [...doc.blocks];
    for (let n = 0; n < 3; n++) {
      const at = Math.floor(rand() * blocks.length);
      const kind = rand();
      if (kind < 0.3) blocks.splice(at, 0, paragraph(`new ${n}`, { id: `n${seed}_${n}` }));
      else if (kind < 0.5 && blocks.length > 1) blocks.splice(at, 1);
      else if (kind < 0.75) blocks.splice(Math.floor(rand() * blocks.length), 0, ...blocks.splice(at, 1));
      else blocks[at] = paragraph(`changed ${n}`, { id: blocks[at].id });
    }
    return { ...doc, title: rand() < 0.3 ? `Title ${seed}` : doc.title, blocks };
  };
  const applied = (doc, ops) => {
    const res = applyOps(doc, ops);
    assert.deepEqual(res.problems.filter(p => p.severity === 'error'), []);
    return res.doc;
  };
  const start = createDocument({ title: 'Doc', blocks: [heading(1, 'Plan', { id: 'h' }), ...Array.from({ length: 7 }, (_, i) => paragraph(`p ${i}`, { id: `p${i}` }))] });

  it('any edit is taken back and made again exactly', () => {
    for (let seed = 1; seed <= 300; seed++) {
      const after = edited(start, mulberry32(seed), seed);
      const forth = opsBetween(start, after);
      if (forth.length === 0) continue;
      const made = applied(start, forth);
      assert.deepEqual([made.title, made.blocks], [after.title, after.blocks], `seed ${seed}`);
      const back = applied(made, stepOps(made, made, start));
      assert.deepEqual([back.title, back.blocks], [start.title, start.blocks], `seed ${seed}`);
    }
  });

  it('keeps what the page changed elsewhere, and gives up where the page changed the same block', () => {
    const typed = { ...start, blocks: start.blocks.map(b => (b.id === 'p2' ? paragraph('typed', { id: 'p2' }) : b)) };
    const elsewhere = { ...typed, blocks: typed.blocks.map(b => (b.id === 'p5' ? paragraph('from the page', { id: 'p5' }) : b)) };
    const back = applied(elsewhere, stepOps(elsewhere, typed, start));
    assert.deepEqual([2, 5].map(i => plainText(back.blocks.find(b => b.id === `p${i}`).runs)), ['p 2', 'from the page']);
    const same = { ...typed, blocks: typed.blocks.map(b => (b.id === 'p2' ? paragraph('page wins', { id: 'p2' }) : b)) };
    assert.equal(stepOps(same, typed, start), null);
  });
});

describe('property: a suggestion answered in parts', () => {
  const start = () =>
    createDocument({
      title: 'Doc',
      blocks: [
        heading(1, 'Plan', { id: 'h' }),
        ...['a', 'b', 'c'].map(id => paragraph(`${id} one two three`, { id })),
        list('bullet', ['i', 'j', 'k'].map(id => listItem(`${id} one two`, { id })), { id: 'l' }),
        details('More', [paragraph('d one two', { id: 'd' }), paragraph('e one two', { id: 'e' })], { id: 'de' }),
        table(tableRow(['A', 'B', 'C'], { id: 'r0' }), [tableRow(['1', '2', '3'], { id: 'r1' }), tableRow(['4', '5', '6'], { id: 'r2' })], { id: 't' }),
      ],
    });

  /** Some ops that fit `doc` one after the other, of every kind, often on what the ones before made or changed. */
  function someOps(doc, rand, count) {
    const pick = items => items[Math.floor(rand() * items.length)];
    const ops = [];
    let named = 0;
    let now = doc;
    for (let tries = 0; ops.length < count && tries < 60; tries++) {
      const ids = [...idsIn(now), 'de', 't'].filter(id => idsIn(now).includes(id));
      const id = pick(ids);
      const near = pick([{ after: pick(ids) }, { before: pick(ids) }, { end: 'doc' }, { start: 'doc' }, { end: 'de' }, { start: 'de' }]);
      const rows = now.blocks.find(block => block.id === 't')?.rows ?? [];
      const fresh = `n${named++}`;
      const op = pick([
        () => ({ op: 'text', target: { blockId: id }, from: 0, to: pick([0, 1, 3]), insert: [{ text: `${fresh} ` }] }),
        () => ({ op: 'edit', id, find: 'two', replace: fresh }),
        () => ({ op: 'delete', id }),
        () => ({ op: 'move', id, to: near }),
        () => ({ op: 'insert', at: near, blocks: [paragraph(`${fresh} one two`, { id: fresh })] }),
        () => ({ op: 'replace', id, blocks: [pick([paragraph, (words, options) => heading(2, words, options)])(`${fresh} two`, { id: pick([id, fresh]) })] }),
        () => ({ op: 'split', id, at: 2, newId: fresh }),
        () => ({ op: 'merge', id }),
        () => ({ op: 'set-type', id, type: pick(['heading', 'quote', 'paragraph', 'list']), level: 2, style: 'bullet', childId: fresh }),
        () => ({ op: 'mark', target: { blockId: id }, from: 0, to: 2, add: { bold: true } }),
        () => ({ op: 'table-column', id: 't', action: 'delete', index: pick([0, 1, 2]) }),
        () => ({ op: 'table-column', id: 't', action: 'insert', index: pick([0, 1, 2]), header: [{ text: fresh }] }),
        () => ({ op: 'table-row', id: 't', action: 'delete', rowId: pick(rows)?.id }),
        () => ({ op: 'table-row', id: 't', action: 'insert', rowId: fresh, after: pick(rows)?.id }),
        () => ({ op: 'set-meta', title: fresh }),
        () => ({ op: 'update', id: 'de', attributes: { defaultOpen: rand() < 0.5 } }),
      ])();
      const made = applyOps(now, [...ops.slice(ops.length), op]);
      if (made.status !== 'applied') continue;
      ops.push(...made.ops);
      now = made.doc;
    }
    return ops;
  }
  const said = ({ title, blocks }) => ({ title, blocks });

  it('in any order it comes to what the accepted changes alone come to, and undo takes all of it back', () => {
    const seen = new Map();
    for (let seed = Number(process.env.JINSHU_PARTS_FROM ?? 1), end = seed + Number(process.env.JINSHU_PARTS_SEEDS ?? 400); seed < end; seed++) {
      controlled(seed, () => {
        const rand = mulberry32(seed);
        const doc = start();
        const ops = someOps(doc, rand, 2 + Math.floor(rand() * 5));
        const asked = given => {
          const source = createJinshuSource({ key: `parts-${seed}`, defaultDoc: clone(doc), largeAgentEdits: 'direct' });
          const { suggestionId, problems } = applyBatch(source, { batchId: 'asked', origin: AGENTS[0], base: source.getState().revision, ops: given, mode: 'suggest' });
          assert.ok(suggestionId, `seed ${seed}: ${JSON.stringify(problems)}`);
          return { source, id: suggestionId };
        };
        const { source, id } = asked(ops);
        const { changes } = suggestionsOf(source)[0];
        seen.set(changes.length, (seen.get(changes.length) ?? 0) + 1);
        const accepted = new Set(changes.filter(() => rand() < 0.6).map(change => change.id));
        const order = [...changes].sort(() => rand() - 0.5).map(change => change.id);
        const told = [];
        while (order.length > 0) {
          const answer = accepted.has(order[0]) ? 'accept' : 'reject';
          const only = order.splice(0, 1);
          while (rand() < 0.3 && order.length > 0 && accepted.has(order[0]) === (answer === 'accept')) only.push(order.shift());
          const { status, problems } = source.answerSuggestion(id, answer, { only });
          told.push([answer, only, status]);
          assert.notEqual(status, 'refused', `seed ${seed}: ${JSON.stringify([told, problems, changes], null, 1)}`);
        }
        const alone = changes.filter(change => accepted.has(change.id)).flatMap(change => change.ops);
        let expected = said(doc);
        if (alone.length > 0) {
          const other = asked(alone);
          assert.equal(other.source.answerSuggestion(other.id, 'accept').status, 'applied');
          expected = said(other.source.getState().doc);
        }
        assert.deepEqual(clone(said(source.getState().doc)), clone(expected), `seed ${seed}: ${JSON.stringify([told, changes], null, 1)}`);
        while (source.undo().status === 'applied');
        assert.deepEqual(clone(said(source.getState().doc)), clone(said(doc)), `seed ${seed}: undone`);
        const again = suggestionsOf(source).map(({ status, reason, madeFor, changes: parts }) => ({ status, reason, madeFor, parts }));
        source.answerAllSuggestions('accept');
        assert.deepEqual(clone(said(source.getState().doc)), clone(said(applyOps(doc, ops).doc)), `seed ${seed}: all of it, after an undo: ${JSON.stringify([told, changes, again], null, 1)}`);
      });
    }
    assert.ok([...seen].reduce((sum, [parts, times]) => sum + (parts > 2 ? times : 0), 0) > 20, `Too few had three changes or more: ${JSON.stringify([...seen])}`);
  });
});

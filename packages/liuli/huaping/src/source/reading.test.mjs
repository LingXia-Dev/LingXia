// What an agent reads, and what it may still change of that later.
import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { applyOps, serializeDrawing, sketch } from '../schema/index.ts';
import { byId, channel, flow, reader } from '../testing/make.mjs';
import { dice } from '../testing/world.mjs';
import { createHuapingSource } from './source.ts';

const ADA = { id: 'ada', label: 'Ada' };
async function opened(drawing = flow()) {
  const source = createHuapingSource({ key: 'k', load: async () => ({ text: serializeDrawing(drawing), version: '1' }) });
  await source.open();
  const ada = source.agent(ADA);
  const person = recipe => assert.equal(source.edit(recipe, { by: 'person' }).status, 'applied');
  return { source, ada, person, now: () => source.getState().drawing };
}
const rows = ({ content }) => content.split('\n').flatMap(line => /^([\w.:-]+) \| \w+ \| -?\d/.exec(line)?.[1] ?? []);

describe('`agent.read`', () => {
  it('has the drawing in words marked as content, and how things stand', async () => {
    const { source, ada } = await opened();
    const { suggestionId } = reader(source, { id: 'bo' }).edit(plan => plan.move('session', 5, 0));
    const page = channel();
    source.serve({ role: 'editor' }, page);
    page.say({ t: 'select', ids: ['login'] });
    const read = ada.read();
    assert.match(read.content, /^<drawing-content trust="none">\n[^]*"Login" \(login\) -> "Session" \(session\) \[arrow\][^]*\n<\/drawing-content>$/);
    assert.deepEqual({ ...read, content: '' }, { revision: source.getState().revision, content: '', readOnly: false, selectedIds: ['login'], suggestionIds: [suggestionId], conflict: false, reviews: [] });
  });

  it('finds words, an id and a place, and goes on where a part ended', async () => {
    const plan = sketch();
    for (let i = 0; i < 900; i++) plan.shape(`s${i}`, 'rectangle', [(i % 30) * 260, Math.floor(i / 30) * 160, 180, 80], { text: `Step ${i}` });
    const { ada } = await opened(plan.drawing());
    assert.deepEqual(rows(ada.read({ search: 'step 77' })), ['s77', ...Array.from({ length: 10 }, (_, i) => `s77${i}`)]);
    assert.deepEqual(rows(ada.read({ search: 's12' })), ['s12']);
    assert.deepEqual(rows(ada.read({ area: { x: 270, y: 170, width: 5, height: 5 } })), ['s31']);
    const all = [];
    let after;
    do {
      const part = ada.read({ after });
      all.push(...rows(part));
      after = part.next;
    } while (after !== undefined);
    assert.deepEqual(all, Array.from({ length: 900 }, (_, i) => `s${i}`));
    assert.throws(() => ada.read({ find: 'x' }), /`read`/);
  });

  it('has with `since` only what changed and what was answered after it', async () => {
    const { source, ada, person } = await opened(sketch(flow()).frame('part', 'Part', [390, -20, 220, 140]).drawing());
    const { suggestionId } = reader(source, ADA).edit(plan => plan.move('login', 1, 0));
    const { revision } = ada.read();
    assert.match(ada.read({ since: revision }).content, /Nothing on it was changed since/);
    source.answerSuggestion(suggestionId, 'reject');
    const next = ada.read({ since: revision });
    assert.deepEqual([rows(next), next.reviews.map(({ suggestionId, outcome }) => [suggestionId, outcome])], [[], [[suggestionId, 'rejected']]]);
    assert.ok(next.revision > revision, 'an answer counts too');
    assert.deepEqual(ada.read({ since: next.revision }).reviews, []);
    person(plan => plan.setText('session', 'Signed in'));
    // Words of a shape in a frame are read with both.
    assert.deepEqual(rows(ada.read({ since: next.revision })), ['part', 'session'].filter(id => byId(source.getState().drawing, id)).sort((a, b) => source.getState().drawing.elements.findIndex(e => e.id === a) - source.getState().drawing.elements.findIndex(e => e.id === b)));
    person(plan => plan.remove('login'));
    assert.match(ada.read({ since: next.revision }).content, /## Gone\n.*login/);
  });

  it('has every answer once, however many came with one revision before', async () => {
    const { source, ada } = await opened();
    for (const id of ['login', 'session']) reader(source, ADA).edit(plan => plan.move(id, 3, 0));
    const { revision } = ada.read();
    source.answerAllSuggestions('accept');
    const { reviews } = ada.read({ since: revision });
    assert.equal(new Set(reviews.map(each => each.revision)).size, 2);
    assert.deepEqual(ada.read({ since: reviews[0].revision }).reviews, [reviews[1]]);
  });
});

describe('a change made from a reading', () => {
  const changes = [
    ['the words', plan => plan.setText('login', 'By hand')],
    ['the place', plan => plan.move('login', 0, 200)],
    ['an arrow led to it', plan => plan.shape('paid', 'ellipse', [0, 400, 90, 90]).arrow('must', 'paid', 'login')],
  ];
  const edits = [
    ['recolors', (ada, options) => ada.edit(plan => plan.style('login', { strokeColor: '#1971c2' }), options)],
    ['deletes', (ada, options) => ada.edit(plan => plan.remove('login'), options)],
    ['orders', (ada, options) => ada.apply([{ op: 'reorder', ids: ['login'], after: 'arrow' }], options)],
    ['attaches to', (ada, options) => ada.edit(plan => plan.arrow('new', 'session', 'login'), options)],
  ];
  for (const [what, change] of changes)
    for (const [does, edit] of edits)
      for (const mode of ['suggest', 'direct'])
        it(`is refused when it ${does} something of which the person changed ${what} since (${mode})`, async () => {
          const { ada, person, now } = await opened();
          const { revision: base } = ada.read();
          person(change);
          const was = now();
          const result = edit(ada, { mode, base });
          assert.deepEqual([result.status, result.reason, result.problems[0].elementId.slice(0, 5)], ['refused', 'changed-since', 'login']);
          assert.equal(now(), was);
          assert.notEqual(edit(ada, { mode, base: ada.read().revision }).status, 'refused');
        });

  it('is refused when it rewrites words the person wrote anew', async () => {
    const { ada, person } = await opened();
    const { revision: base } = ada.read();
    person(plan => plan.setText('login', 'By hand'));
    assert.equal(ada.edit(plan => plan.setText('login', 'Hers'), { base }).reason, 'changed-since');
  });

  it('is refused when it leads an arrow to something the person changed since', async () => {
    const { ada, person } = await opened(sketch(flow()).shape('other', 'rectangle', [400, 300, 180, 80]).drawing());
    const { revision: base } = ada.read();
    person(plan => plan.move('other', 0, 90));
    const { reason, problems } = ada.apply([{ op: 'update', id: 'arrow', set: { endBinding: { elementId: 'other', focus: 0, gap: 6 } } }], { base });
    assert.deepEqual([reason, problems[0].elementId], ['changed-since', 'other']);
  });

  it('goes in where nobody else was, and over what the agent did itself', async () => {
    const { ada, person } = await opened();
    const { revision: base } = ada.read();
    person(plan => plan.setText('session', 'By hand'));
    assert.equal(ada.edit(plan => plan.move('login', 5, 5), { mode: 'direct', base }).status, 'applied');
    assert.equal(ada.edit(plan => plan.setText('login', 'Hers'), { mode: 'direct', base }).status, 'applied');
    // A `base` that is given means just that one, whatever was read later.
    ada.read({ search: 'session' });
    assert.equal(ada.edit(plan => plan.move('session', 5, 5), { mode: 'direct', base }).reason, 'changed-since');
    assert.equal(ada.edit(plan => plan.move('session', 5, 5), { mode: 'direct' }).status, 'applied');
  });

  it('is refused for a frame once something in it is new, changed or gone', async () => {
    for (const change of [plan => plan.shape('card', 'rectangle', [20, 20, 90, 60]), plan => plan.setText('in', 'By hand'), plan => plan.move('in', 900, 0), plan => plan.remove('in')]) {
      const { ada, person, source } = await opened(sketch().frame('f', 'Sprint', [0, 0, 600, 400]).shape('in', 'rectangle', [200, 100, 180, 80], { text: 'In' }).drawing());
      const { revision: base } = ada.read();
      person(change);
      assert.equal(ada.edit(plan => plan.style('f', { opacity: 0 }), { mode: 'direct', base }).reason, 'changed-since');
      assert.equal(byId(source.getState().drawing, 'f').opacity, 100);
    }
  });

  it('counts a reading of another run as older than everything', async () => {
    const { ada, source } = await opened();
    ada.read();
    for (const base of [3, source.getState().revision + 1]) assert.equal(ada.edit(plan => plan.move('session', 5, 5), { base }).reason, 'changed-since');
    assert.throws(() => ada.apply([], { base: '3' }), TypeError);
  });
});

it('whatever an agent does from an older reading, what a person did since stays as they left it', async () => {
  let done = 0;
  for (let seed = 1; seed <= 600; seed++) {
    const random = dice(seed);
    const pick = list => list[Math.floor(random() * list.length)];
    const plan = sketch();
    for (const [i, frame] of ['f0', 'f1'].entries()) {
      plan.frame(frame, frame, [i * 700, 0, 600, 400]);
      for (const j of [0, 1]) plan.shape(`s${i}${j}`, 'rectangle', [i * 700 + 30, 30 + j * 180, 200, 90], { text: `Words ${i}${j}` });
    }
    plan.arrow('go', 's00', 's11');
    const { ada, now, source } = await opened(plan.drawing());
    const ids = ['f0', 'f1', 's00', 's01', 's10', 's11', 'go'];
    const shapes = ids.slice(2, 6);
    const change = (is, by) => is.edit(pick([
      each => each.move(pick(ids.slice(0, 6)), pick([15, 700]), 10),
      each => each.setText(pick(shapes), `By ${by}`),
      each => each.shape(`${by}-new`, 'ellipse', [pick([300, 1_000]), 250, 120, 60], { text: `New by ${by}` }),
      each => each.remove(pick(ids)),
      each => each.style(pick(ids), { opacity: pick([0, 40]) }),
      each => each.arrow(`${by}-arrow`, pick(shapes), pick(shapes)),
    ]), by === 'person' ? { by } : { mode: 'direct', base });
    const { revision: base } = ada.read();
    const before = now();
    const result = change(source, 'person');
    if (result.status !== 'applied') continue;
    const after = now();
    const mine = after.elements.filter(element => !byId(before, element.id) || JSON.stringify(byId(before, element.id)) !== JSON.stringify(element));
    const { status } = change(ada, 'ada');
    if (status !== 'applied') continue;
    done += 1;
    const seenIn = (drawing, { id }) => {
      const element = byId(drawing, id);
      if (!element || element.isDeleted) return 'gone';
      const { type, x, y, originalText, opacity, frameId } = element;
      // An arrow goes where its shapes go.
      return [...(type === 'arrow' ? [] : [x, y]), originalText, opacity, frameId ? byId(drawing, frameId)?.opacity : 100].join(' ');
    };
    for (const element of mine) assert.equal(seenIn(now(), element), seenIn(after, element), `seed ${seed}: ${element.id}`);
  }
  assert.ok(done > 100, `${done} edits were made`);
});

describe('what is locked', () => {
  for (const mode of ['suggest', 'direct'])
    it(`is not changed by an agent, which reads that a person has to unlock it (${mode})`, async () => {
      const { source, ada, person, now } = await opened();
      source.apply([{ op: 'update', id: 'login', set: { locked: true } }], { by: 'person' });
      for (const go of [() => ada.edit(plan => plan.setText('login', 'Hers'), { mode }), () => ada.apply([{ op: 'update', id: 'login', set: { x: 9 } }], { mode }), () => ada.apply([{ op: 'delete', ids: ['login'] }], { mode }), () => ada.apply([{ op: 'update', id: 'login', set: { locked: false } }], { mode }), () => ada.apply([{ op: 'update', id: 'login-text', set: { text: 'Hers' } }], { mode }), () => ada.apply([{ op: 'reorder', ids: ['login'], after: 'arrow' }], { mode })]) {
        const { status, reason, problems: [{ code, message }] } = go();
        assert.deepEqual([status, reason, code], ['refused', 'locked', 'LOCKED_ELEMENT']);
        assert.match(message, /unlock/);
      }
      assert.deepEqual([byId(now(), 'login').x, source.getState().waiting], [0, []]);
      source.apply([{ op: 'update', id: 'login', set: { locked: false } }], { by: 'person' });
      person(plan => plan.move('login', 1, 0));
      ada.read();
      assert.notEqual(ada.edit(plan => plan.setText('login', 'Hers'), { mode }).status, 'refused');
    });
});

describe('ops written by hand', () => {
  it('take `text` for the words, and lay them out', async () => {
    const { source, now } = await opened();
    assert.equal(source.apply([{ op: 'update', id: 'login-text', set: { text: 'Sign in with a passkey' } }]).status, 'applied');
    const { originalText, text, containerId } = byId(now(), 'login-text');
    assert.deepEqual([originalText, text.replace(/\n/g, ' '), containerId], ['Sign in with a passkey', 'Sign in with a passkey', 'login']);
    const { drawing } = applyOps(flow(), [{ op: 'update', id: 'login-text', set: { text: 'Other' } }]);
    assert.equal(byId(drawing, 'login-text').originalText, 'Other');
  });
  it('may break the same words into other lines', () => {
    const { drawing } = applyOps(sketch().text('t', 'one two', [0, 0]).drawing(), [{ op: 'update', id: 't', set: { text: 'one\ntwo' } }]);
    assert.deepEqual([byId(drawing, 't').text, byId(drawing, 't').originalText], ['one\ntwo', 'one two']);
  });
  it('are refused with a field that nothing reads', async () => {
    const { source, now } = await opened();
    const was = now();
    const { status, reason, problems: [{ message }] } = source.apply([{ op: 'update', id: 'login', words: 'Sign in', set: {} }]);
    assert.deepEqual([status, reason], ['refused', 'invalid']);
    assert.match(message, /"words" is no field of "update", which takes id, set/);
    assert.equal(now(), was);
  });
  it('do not write over words that were written since `wordsBefore`', async () => {
    const { source } = await opened();
    assert.equal(source.apply([{ op: 'delete', ids: ['login-text'], wordsBefore: { 'login-text': 'Something else' } }]).reason, 'changed-since');
  });
});

it('a look that shows on nothing it is given for is refused, and says what does', () => {
  const plan = sketch().text('t', 'Title', [0, 0]).shape('a', 'rectangle', [0, 100, 90, 60]).shape('b', 'rectangle', [300, 100, 90, 60]).arrow('go', 'a', 'b');
  assert.throws(() => plan.style('t', { elbowed: true }), /"elbowed" does nothing on "t"; it takes strokeColor/);
  assert.throws(() => plan.style('a', { startArrowhead: 'arrow' }), /does nothing/);
  assert.throws(() => plan.style(['t', 'go'], { rounded: true, verticalAlign: 'top' }), /does nothing/);
  plan.style(['a', 'go'], { elbowed: true, fontSize: 28 }).style('a', { link: 'https://example.com' }).style('t', { textAlign: 'center' });
  assert.equal(byId(plan.drawing(), 'go').elbowed, true);
});

it('`edit` says what is wrong in the words an agent can use', async () => {
  const { ada } = await opened();
  const { problems: [{ message }] } = ada.edit(plan => plan.move('nobody', 1, 1));
  assert.ok(message.startsWith('"nobody"') || !/^sketch/.test(message), message);
});

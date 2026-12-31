// People, one of them looking at an old state, and agents change one drawing at random. What nobody took off stays, and can be seen.
import { it } from 'node:test';
import assert from 'node:assert/strict';
import { addOps, copied, deleteOps, flipOps, groupOps, lockOps, moveOps, orderOps, reshapeOps, resizeOps, styleOps, textOps, turnOps } from '../edit/edit.ts';
import { boundsOf, overlaps } from '../geometry/box.ts';
import { roughMeter } from '../geometry/text.ts';
import { newImage } from '../edit/create.ts';
import { applyOps, parseDrawing, serializeDrawing, sketch, textOf } from '../schema/index.ts';
import { isSameValue, writtenIn } from '../schema/ops.ts';
import { channel, reader, shape, suggestionsOf } from '../testing/make.mjs';
import { harmOf } from './net.ts';
import { createHuapingSource } from './source.ts';

const SESSIONS = Number(process.env.SESSIONS ?? 300);
const FIRST = Number(process.env.FIRST ?? 1);
const STEPS = 40;
const KINDS = ['rectangle', 'diamond', 'ellipse'];

/** The same numbers for the same seed. */
function randomFrom(seed) {
  let a = seed * 0x9e3779b1;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const alive = ({ elements }) => elements.filter(({ isDeleted }) => !isDeleted);
const idsIn = drawing => new Set(alive(drawing).map(({ id }) => id));
const wordsIn = drawing => new Set(alive(drawing).flatMap(element => writtenIn(element).split(/\s+/).filter(Boolean)));
const without = (all, others) => [...all].filter(each => !others.has(each));
/** Links, pictures, notes and what arrows hold on to. */
const tiesIn = ({ elements, files }) => new Set(elements.filter(({ isDeleted }) => !isDeleted).flatMap(({ id, link, fileId, customData, startBinding, endBinding }) => [
  ...(link ? [link] : []), ...(files[fileId] ? [`${id} shows ${fileId}`] : []), ...(customData?.by ? [customData.by] : []),
  ...(startBinding ? [`${id} from ${startBinding.elementId}`] : []), ...(endBinding ? [`${id} to ${endBinding.elementId}`] : []),
]));
/** What one state has that the other has not. */
const lostFrom = (before, after) => [idsIn, wordsIn, tiesIn].flatMap(all => without(all(before), all(after)));
/** Whether it is there, if under another name since its own is taken. */
const isBack = (each, drawing) => [idsIn, wordsIn, tiesIn].some(all => all(drawing).has(each)) || [...idsIn(drawing), ...tiesIn(drawing)].some(there => there.replace(/-\d+\b/g, '') === each.replace(/-\d+\b/g, ''));

/** What only a person or an agent changes, as nothing else follows from it. */
const OWN = ['type', 'strokeColor', 'backgroundColor', 'groupIds', 'originalText', 'name', 'link', 'customData'];
function changedIn(before, after) {
  const was = new Map(alive(before).map(element => [element.id, element]));
  return alive(after).flatMap(element => (was.has(element.id) ? OWN.filter(key => !isSameValue(was.get(element.id)[key] ?? null, element[key] ?? null)).map(key => `${element.id}.${key}`) : []));
}

/** What cannot be seen, or does not hold together. */
function faultsOf(drawing) {
  const faults = [];
  const all = alive(drawing);
  const find = new Map(all.map(element => [element.id, element]));
  const labels = new Set();
  const summary = textOf(drawing);
  for (const element of all) {
    const { id, frameId } = element;
    const container = element.type === 'text' && element.containerId ? find.get(element.containerId) : null;
    if (frameId && !find.has(frameId)) faults.push(`${id} is in a frame that is gone`);
    else if (frameId && element.type !== 'arrow' && container?.type !== 'arrow' && !overlaps(boundsOf(find.get(frameId)), boundsOf(element))) faults.push(`${id} is hidden by its frame`);
    if (element.type === 'text') {
      if (element.text.replace(/\s/g, '') !== element.originalText.replace(/\s/g, '')) faults.push(`${id} shows "${element.text}" for "${element.originalText}"`);
      if (element.containerId && !container) faults.push(`${id} is on a shape that is gone`);
      if (container && labels.has(container.id)) faults.push(`${id} is a second label`);
      if (container) labels.add(container.id);
      if (container && container.backgroundColor !== 'transparent' && all.indexOf(element) < all.indexOf(container)) faults.push(`${id} is painted over by its shape`);
    }
    if (writtenIn(element).trim() && !summary.includes(writtenIn(element).replace(/\s+/g, ' ').trim())) faults.push(`${id} is not read out`);
    if (element.type === 'arrow') for (const end of [element.startBinding, element.endBinding]) if (end && !find.has(end.elementId)) faults.push(`${id} holds on to what is gone`);
    for (const bound of element.boundElements ?? []) if (!find.has(bound.id)) faults.push(`${id} lists what is gone`);
  }
  const words = all.flatMap(element => writtenIn(element).split(/\s+/).filter(Boolean));
  if (new Set(words).size < words.length) faults.push(`it says ${words.filter((word, i) => words.indexOf(word) < i).join()} twice`);
  const again = parseDrawing(serializeDrawing(drawing));
  if (again.problems.some(({ code }) => code !== 'BAD_FIELD') || again.drawing.elements.length !== drawing.elements.length) faults.push('it reads otherwise than it was written');
  return faults;
}

/** What changed of the elements somebody locked since `seen`, but for going where their shape, frame or group goes. */
function unlockedIn(before, after, seen) {
  const was = new Map(seen.elements.map(element => [element.id, element]));
  return alive(before).filter(({ id, locked }) => locked && !was.get(id)?.locked).flatMap(element => {
    const now = after.elements.find(({ id }) => id === element.id);
    if (!now) return [element.id];
    const isAlone = !element.frameId && !element.containerId && !element.groupIds.length && element.type !== 'arrow';
    return [...OWN, 'strokeWidth', ...(isAlone ? ['x', 'y', 'width', 'height', 'angle'] : [])].filter(key => !isSameValue(element[key] ?? null, now[key] ?? null)).map(key => `${element.id}.${key}`);
  });
}

/** Without what the drawing keeps itself, and with none where a field is empty. A label is in the frame its shape is in. */
const bare = drawing => alive(drawing).map(({ version, versionNonce, updated, index, boundElements, ...rest }) => (rest.containerId ? { ...rest, frameId: null } : rest)).map(rest => Object.fromEntries(Object.entries(rest).filter(([, value]) => value !== null)));

const HURT = [null, undefined, 7, -60, 0, 1e12, 'x', '', true, [], {}, [[0, 0]], [[10, 5], [60, 25]], { elementId: 'nobody', focus: 0.1, gap: 4 }, 'nobody'];
/** A file as other apps leave it: with deleted elements, a label that was taken off, boxes drawn to the left, and fields that are missing or make no sense. */
function wornFile(random) {
  const pick = from => from[Math.floor(random() * from.length)];
  const plan = sketch().shape('w1', 'rectangle', [40, 700, 140, 70], { text: 'worn1' }).shape('w2', 'ellipse', [260, 700, 140, 70]).shape('w3', 'diamond', [500, 700, 140, 70], { text: 'worn3', backgroundColor: '#ffec99' }).arrow('wa', 'w1', 'w2', { text: 'worn4' }).text('wt', 'worn5', [40, 860]).frame('wf', 'worn6', { around: ['w3'] });
  const file = JSON.parse(serializeDrawing(plan.drawing()));
  const { elements } = file;
  const lost = { ...elements.find(({ type }) => type === 'text'), id: 'was-label', containerId: pick(['w1', 'w2', 'w3']), text: 'Gone', originalText: 'Gone', isDeleted: true };
  elements.splice(Math.floor(random() * elements.length), 0, lost, { ...elements[0], id: 'was-shape', boundElements: [{ type: 'text', id: 'was-label' }], isDeleted: true });
  elements.push({ id: 'bare', type: 'arrow', points: [[10, 5], [60, 25]] }, { id: 'left', type: 'line', x: 600, y: 50, width: -60, height: 30 }, { id: 'flipped', type: 'rectangle', x: 700, y: 50, width: -40 });
  for (let i = Math.floor(random() * 5); i > 0; i--) {
    const element = pick(elements);
    const key = pick(Object.keys(element).filter(each => !['id', 'type', 'originalText', 'text', 'name'].includes(each)));
    if (random() < 0.3) delete element[key];
    else element[key] = pick(HURT);
  }
  return file;
}

/** `isAlone`: one person, on a file from another app. Whatever they do is done, and every save goes through. */
async function session(seed, isAlone = false) {
  const random = randomFrom(seed);
  const under = n => Math.floor(random() * n);
  const pick = from => from[under(from.length)];
  const some = from => from.filter(() => random() < 0.4);
  let count = 0;
  const word = by => `${by}${(count += 1)}`;
  const old = JSON.parse(serializeDrawing(sketch().shape('old', 'diamond', [40, 400, 140, 70], { text: word('first') }).shape('older', 'rectangle', [300, 400, 140, 70]).arrow('holds', 'old', 'older').drawing()));
  // Nothing here changes the color of a line, so the file keeps what no color can be.
  Object.assign(old.elements[0], { strokeColor: 7, link: 'https://first.example' });
  if (isAlone) old.elements.push(...wornFile(random).elements);
  let stored = JSON.stringify(old);
  const source = createHuapingSource({ key: `board-${seed}`, load: async () => ({ text: stored, version: '1' }), save: async ({ text }) => {
    stored = text;
    return { status: 'saved', version: '1' };
  } });
  await source.open();
  const page = channel();
  source.serve({ role: 'editor' }, page);
  const agents = ['ada', 'bo'].map(id => reader(source, { id: `app/${id}`, label: id }));
  const now = () => source.getState().drawing;
  source.edit(plan => plan.shape('one', 'rectangle', [40, 60, 140, 70], { text: word('first'), backgroundColor: '#a5d8ff' }).shape('two', 'ellipse', [260, 60, 140, 70]).arrow('joins', 'one', 'two', { text: word('first') }).frame('area', word('first'), { around: ['one', 'two'] }), { by: 'person' });

  let copy = page.sent.find(({ t }) => t === 'drawing').drawing;
  let read = 0;
  /** States the slower person may still have before them. */
  let shown = [{ drawing: now(), revision: source.getState().revision }];
  /** By batch, what came and went with it. */
  const batches = new Map();
  for (const { t, id } of page.sent) if (t === 'batch') batches.set(id, { came: lostFrom(now(), copy), lost: [], changed: [] });
  const waiting = new Map();
  /** By batch, what went and what came when it was taken back. */
  const taken = new Map();

  /** One change as anybody may make it, to the drawing they see. */
  function change(drawing, by) {
    const everything = alive(drawing);
    const all = everything.filter(({ locked }) => !locked);
    // Few at a time, so that what they do meets.
    const shapes = all.filter(({ type }) => KINDS.includes(type)).slice(-3);
    const frames = all.filter(({ type }) => type === 'frame');
    const things = all.filter(({ type, containerId }) => type !== 'text' || !containerId);
    const [any, one] = [pick(things), pick(shapes)];
    if (!one) return [addOps(drawing, [shape(word('s'), pick(KINDS), under(400), under(300), 140, 70)], roughMeter), 'draw'];
    const box = boundsOf(one);
    const several = [one.id, ...some(things).map(({ id }) => id)];
    const makers = {
      draw: () => addOps(drawing, [shape(word('s'), pick(KINDS), under(600), under(400), 140, 70)], roughMeter),
      write: () => textOps(drawing, pick([one, ...all.filter(({ type }) => type === 'arrow')]).id, Array.from({ length: 1 + under(5) }, () => word(by)).join(' '), roughMeter),
      rewrite: () => all.filter(({ type }) => type === 'text').slice(-1).flatMap(({ id, containerId }) => textOps(drawing, containerId ?? id, `${word(by)} ${word(by)} ${word(by)}`, roughMeter)),
      move: () => moveOps(drawing, [any.id], under(900) - 450, under(600) - 300),
      moveSome: () => moveOps(drawing, several, under(900) - 450, under(600) - 300),
      resize: () => resizeOps(drawing, [one.id], box, { ...box, width: 60 + under(200), height: 40 + under(100) }, roughMeter),
      turn: () => turnOps(drawing, several, under(6), [box.x, box.y], roughMeter),
      flip: () => flipOps(drawing, several, pick(['x', 'y']), roughMeter),
      become: () => reshapeOps(drawing, [one.id], pick(KINDS), roughMeter),
      color: () => styleOps(drawing, [any.id], { backgroundColor: pick(['#ffc9c9', '#b2f2bb', '#a5d8ff']) }, roughMeter),
      lock: () => lockOps(drawing, [pick(everything.filter(({ type }) => KINDS.includes(type)).slice(-4)).id], random() < 0.6),
      group: () => groupOps(drawing, several),
      order: () => orderOps(drawing, [any.id], pick(['front', 'back', 'forward', 'backward'])),
      remove: () => deleteOps(drawing, random() < 0.5 ? [any.id] : several),
      replace: () => {
        const ids = some(things).map(({ id }) => id).filter(each => each !== one.id);
        // Also as an app writes it, which does not say what words go.
        const gone = !ids.length || random() < 0.5 ? deleteOps(drawing, ids) : [{ op: 'delete', ids }];
        return [...gone, ...textOps(applyOps(drawing, gone).drawing, one.id, word(by), roughMeter)];
      },
      frame: () => sketch(drawing).frame(word('f'), random() < 0.4 ? '' : word(by), { around: some(shapes).map(({ id }) => id).concat(one.id) }).ops(),
      name: () => frames.slice(0, 1).map(({ id, version, name }) => ({ op: 'update', id, set: { name: word(by) }, version, wordsBefore: name })),
      sizeFrame: () => frames.slice(-1).flatMap(({ id, ...frame }) => resizeOps(drawing, [id], boundsOf(frame), { ...boundsOf(frame), width: pick([160, 700]) }, roughMeter)),
      // As an app writes it, with nothing that follows from it.
      put: () => [{ op: 'update', id: pick([one, ...frames]).id, set: { x: under(900) - 450 } }],
      link: () => [{ op: 'update', id: any.id, set: { link: `https://${word(by)}.example` } }],
      picture: () => {
        const id = word('p');
        const file = { id, mimeType: 'image/png', dataURL: `data:image/png;base64,${id}`, created: 1 };
        return [{ op: 'add-files', files: { [id]: file } }, ...addOps(drawing, [{ ...newImage(id, { x: under(600), y: under(400), width: 60, height: 60 }), id: `is${id}` }], roughMeter)];
      },
      connect: () => (shapes.length > 1 ? sketch(drawing).arrow(word('a'), shapes[0].id, one.id === shapes[0].id ? shapes[1].id : one.id).ops() : []),
      reconnect: () => all.filter(({ type }) => type === 'arrow').slice(-1).map(({ id }) => ({ op: 'update', id, set: { [pick(['startBinding', 'endBinding'])]: { elementId: one.id, mode: 'orbit', fixedPoint: [0.5001, 0.5001] } } })),
      note: () => [{ op: 'update', id: any.id, set: { customData: { by: word(by) } } }],
    };
    const kind = pick(Object.keys(makers));
    return [makers[kind](), kind];
  }

  const done = [];
  for (let step = 0; step < STEPS; step++) {
    const before = now();
    const was = page.sent.length;
    /** What the change may take off, or null when that follows from what is taken back. */
    let may = [];
    let wrote = [];
    const act = pick(isAlone ? ['page', 'page', 'page', 'app', 'undo', 'undo', 'redo', 'thereAndBack'] : ['page', 'page', 'page', 'late', 'late', 'agent', 'agent', 'app', 'suggest', 'suggest', 'accept', 'accept', 'part', 'undo', 'undo', 'redo', 'agentUndo', 'undoBatch', 'thereAndBack']);
    let kind = '';
    let isRefused = false;
    /** The problems of an undo or redo. */
    let told = [];
    let known = before;
    const make = (drawing, by) => {
      const [ops, name] = change(drawing, by);
      kind = name;
      const applied = applyOps(drawing, ops);
      const next = applied.problems.length ? drawing : applied.drawing;
      may = lostFrom(drawing, next);
      wrote = without(wordsIn(next), wordsIn(drawing));
      return ops;
    };
    if (act === 'page' || act === 'late' || act === 'thereAndBack') {
      const seen = act === 'late' ? pick(shown) : { drawing: before, revision: source.getState().revision };
      const ops = make(seen.drawing, 'human');
      known = seen.drawing;
      page.say({ t: 'ops', id: `b${step}`, step: `s${step}`, at: step, ops, seen: seen.revision, page: act === 'late' ? 'slow' : 'quick' });
    } else if (act === 'agent') pick(agents).apply(make(before, 'agent'), { mode: 'direct' });
    else if (act === 'app') source.apply(make(before, 'app'), isAlone ? { by: 'person' } : undefined);
    else if (act === 'suggest') {
      const { suggestionId } = pick(agents).apply(make(before, 'idea'));
      if (suggestionId) waiting.set(suggestionId, { may, seen: before });
      wrote = [];
    } else if (act === 'accept' || act === 'part') {
      const suggestion = pick(suggestionsOf(source));
      if (suggestion) {
        // Labels and arrows go with the shape they are on.
        ({ may, seen: known } = waiting.get(suggestion.id));
        source.answerSuggestion(suggestion.id, 'accept', ...(act === 'part' ? [{ only: some(alive(before)).map(({ id }) => id).concat('one') }] : []));
      }
    } else if (act === 'undo') isRefused = (told = source.undo().problems).length > 0;
    else if (act === 'redo') {
      const { canRedo } = source.getState();
      const { problems, missed } = source.redo();
      isRefused = (told = problems).length > 0;
      assert.ok(!missed, 'a redo is whole or none');
      if (isRefused) assert.ok(canRedo && source.getState().canRedo, 'what was not brought back can still be');
    }
    else if (act === 'agentUndo') pick(agents).undo();
    else {
      const landed = page.sent.filter(({ t, origin }) => t === 'batch' && origin.kind === 'agent');
      if (landed.length) source.undo(pick(landed).id);
    }
    done.push(`${step} ${act} ${kind}`);
    const where = () => `seed ${seed}, ${done.slice(-6).join('; ')}`;
    const after = now();
    const news = page.sent.slice(was);
    const isTold = news.some(({ t, problems }) => t === 'problem' || problems?.length);

    for (const { id, takesBack, t } of news) {
      if (t !== 'batch') continue;
      if (takesBack) {
        const back = takesBack.map(each => batches.get(each));
        may = back.flatMap(each => (act === 'redo' ? each.lost : each.came));
        // What the undo brought may go again: it was not there before it.
        if (act === 'redo') may.push(...takesBack.flatMap(each => taken.get(each)?.came ?? []));
        if (act === 'redo') assert.deepEqual(takesBack.flatMap(each => taken.get(each)?.went ?? []).filter(each => !isBack(each, after)), [], `brought back without all of it: ${where()}`);
        else for (const each of takesBack) taken.set(each, { went: lostFrom(before, after), came: lostFrom(after, before) });
        const allowed = new Set(back.flatMap(({ changed }) => changed));
        assert.deepEqual(changedIn(before, after).filter(each => !allowed.has(each) && !after.elements.some(element => each.startsWith(`${element.id}.`) && !before.elements.find(({ id }) => id === element.id))), [], `taking back changed what the step had not: ${where()}`);
        if (act === 'agentUndo') assert.ok(!back.some(each => each.isAccepted), `an agent took back what a person accepted: ${where()}`);
      }
      const { came = [], lost = [], changed = [] } = batches.get(id) ?? {};
      batches.set(id, { came: [...came, ...lostFrom(after, before)], lost: [...lost, ...lostFrom(before, after)], changed: [...changed, ...changedIn(before, after)], isAccepted: act === 'accept' || act === 'part' });
    }
    assert.deepEqual(lostFrom(before, after).filter(each => !may.includes(each)), [], `gone though nobody took it off: ${where()}`);
    if (!isTold && ['page', 'late', 'app'].includes(act)) assert.deepEqual(without(new Set(wrote), wordsIn(after)), [], `written and not there: ${where()}`);
    if (isAlone) assert.ok(!isTold && !isRefused, `refused, with nobody else there: ${where()} ${JSON.stringify([told, news.filter(({ t, problems }) => t === 'problem' || problems)])}`);
    else assert.deepEqual(faultsOf(after), [], where());
    assert.deepEqual(unlockedIn(before, after, known), [], `changed though it was locked: ${where()}`);
    if (isRefused) assert.equal(after, before, `refused, and yet something changed: ${where()}`);

    for (; read < page.sent.length; read++) {
      const message = page.sent[read];
      if (message.t === 'drawing') copy = message.drawing;
      else if (message.t === 'batch') copy = applyOps(copy, message.ops, { at: message.at, lenient: message.lenient }).drawing;
    }
    assert.deepEqual(copy.elements, structuredClone(after.elements), `the page shows something else: ${where()}`);

    if (act === 'thereAndBack' && after !== before && !isTold) {
      source.undo();
      assert.deepEqual(bare(now()), bare(before), `not as it was: ${where()}`);
      source.redo();
      assert.deepEqual(bare(now()), bare(after), `not brought back: ${where()}`);
      // Both are seen by the page as well, with the next change.
    }
    // Who drew something has seen it.
    if (act === 'late') shown = [];
    shown.push({ drawing: now(), revision: source.getState().revision });
    if (shown.length > 6) shown.shift();
    if (random() < 0.2 && !source.getState().readOnly) {
      assert.deepEqual(await source.save(), { status: 'saved', version: '1' }, where());
      const [kept] = JSON.parse(stored).elements.filter(({ id }) => id === 'old');
      if (kept) assert.equal(kept.strokeColor, 7, `the file lost what nobody changed: ${where()}`);
    }
  }
  await source.close();
}

async function sessions(count, isAlone) {
  const { random } = Math;
  try {
    for (let seed = FIRST; seed < FIRST + count; seed++) {
      Math.random = randomFrom(-seed);
      await session(seed, isAlone);
    }
  } finally {
    Math.random = random;
  }
}

it('nothing that nobody took off is gone or hidden, whoever changes what, takes it back or brings it again', () => sessions(SESSIONS, false));

it('with one person alone nothing is refused, and every save of a file from another app goes through', () => sessions(SESSIONS, true));

const AGENT = { kind: 'agent', id: 'app/ada', label: 'Ada' };
async function opened(plan) {
  const source = createHuapingSource({ key: 'k', load: async () => ({ drawing: plan(sketch()).drawing(), version: '1' }) });
  await source.open();
  const page = channel();
  source.serve({ role: 'editor' }, page);
  let count = 0;
  return {
    source, page,
    now: () => source.getState().drawing,
    of: id => source.getState().drawing.elements.find(element => element.id === id),
    texts: () => alive(source.getState().drawing).filter(({ type }) => type === 'text').map(({ originalText, containerId }) => [originalText, containerId]).sort(),
    seen: () => source.getState().revision,
    byPerson: (ops, seen) => page.say({ t: 'ops', id: `b${(count += 1)}`, step: `s${count}`, at: count, ops, ...(seen ? { seen, page: 'p' } : {}) }),
    byAgent: ops => reader(source, AGENT).apply(ops, { mode: 'direct' }),
    suggest: ops => reader(source, AGENT).apply(ops).suggestionId,
  };
}
const login = plan => plan.shape('login', 'rectangle', [0, 0, 180, 80], { text: 'Sign in here' });
const write = (drawing, id, text) => textOps(drawing, id, text, roughMeter);

it('two who write on one shape at once both stay to be read', async () => {
  const board = await opened(login);
  const seen = board.now();
  board.byAgent(write(seen, 'login', 'Theirs'));
  board.byPerson(write(seen, 'login', 'Mine'));
  assert.deepEqual(board.texts(), [['Mine', 'login'], ['Theirs', null]]);
  assert.deepEqual(faultsOf(board.now()), []);
});

it('a shape that gets two labels at once shows one and has the other beside it', async () => {
  const board = await opened(plan => plan.shape('login', 'rectangle', [0, 0, 180, 80]));
  const id = board.suggest(write(board.now(), 'login', 'Theirs'));
  board.byPerson(write(board.now(), 'login', 'Mine'));
  board.source.answerSuggestion(id, 'accept');
  assert.deepEqual(board.texts().map(([text]) => text), ['Mine', 'Theirs']);
  assert.deepEqual(faultsOf(board.now()), []);
});

it('a size suggested before the words changed shows the new words, inside the shape', async () => {
  const board = await opened(login);
  const id = board.suggest(resizeOps(board.now(), ['login'], { x: 0, y: 0, width: 180, height: 80 }, { x: 0, y: 0, width: 65, height: 80 }, roughMeter));
  board.byPerson(write(board.now(), 'login', 'Checkout'));
  board.source.answerSuggestion(id, 'accept');
  const [label] = board.now().elements.filter(({ type }) => type === 'text');
  assert.deepEqual([board.of('login').width, label.text.replace(/\n/g, ''), label.originalText], [65, 'Checkout', 'Checkout']);
  assert.ok(label.width < 65, `${label.width} wide`);
});

it('deleting words that somebody has just rewritten leaves the new ones', async () => {
  const board = await opened(login);
  const seen = board.now();
  board.byAgent(write(seen, 'login', 'Theirs'));
  board.byPerson(deleteOps(seen, ['login']));
  assert.equal(board.of('login'), undefined);
  assert.deepEqual(board.texts(), [['Theirs', null]]);
});

it('a frame that goes back leaves what was moved since where it can be seen', async () => {
  const board = await opened(plan => plan.shape('card', 'rectangle', [40, 40, 140, 70], { text: 'Task' }).frame('sprint', 'Sprint', { around: ['card'] }));
  board.byPerson(moveOps(board.now(), ['sprint'], 800, 0));
  board.byAgent(moveOps(board.now(), ['card'], 20, 0));
  board.source.undo();
  assert.deepEqual([board.of('card').x, board.of('card').frameId], [860, null]);
  assert.deepEqual(faultsOf(board.now()), []);
});

it('a step back that would tear an arrow off its shapes is let go, and the steps before can still be taken back', async () => {
  const board = await opened(plan => plan.shape('a', 'rectangle', [0, 0, 90, 60]).shape('b', 'rectangle', [40_000, 0, 90, 60]).arrow('link', 'a', 'b'));
  board.byPerson([{ op: 'update', id: 'b', set: { link: 'https://a.example' } }]);
  board.byPerson(moveOps(board.now(), ['a'], 30_000, 0));
  board.byAgent(moveOps(board.now(), ['b'], 50_000, 0));
  assert.deepEqual(board.source.undo().problems.map(({ code }) => code), ['OTHERS_WORK']);
  assert.deepEqual([board.of('a').x, board.of('link').startBinding.elementId, board.of('link').endBinding.elementId], [30_000, 'a', 'b']);
  assert.equal(board.source.getState().canUndo, true);
  assert.deepEqual(board.source.undo().problems, []);
  assert.equal(board.of('b').link, null);
  assert.equal(board.source.getState().canUndo, true, 'it waits for what is in its way to go');
  board.byAgent(moveOps(board.now(), ['b'], -50_000, 0));
  assert.deepEqual(board.source.undo().problems, []);
  assert.equal(board.of('a').x, 0);
});

it('a refused step back is the next one again once something changed', async () => {
  const board = await opened(plan => plan.shape('a', 'rectangle', [0, 0, 90, 60]).shape('b', 'rectangle', [40_000, 0, 90, 60]).arrow('link', 'a', 'b'));
  board.byPerson([{ op: 'update', id: 'b', set: { link: 'https://a.example' } }]);
  board.byPerson(moveOps(board.now(), ['a'], 30_000, 0));
  board.byAgent(moveOps(board.now(), ['b'], 50_000, 0));
  assert.equal(board.source.undo().problems.length, 1);
  board.byAgent(moveOps(board.now(), ['b'], -50_000, 0));
  assert.deepEqual(board.source.undo().problems, []);
  assert.deepEqual([board.of('a').x, board.of('b').link], [0, 'https://a.example']);
});

/** A plan whose drawing has some elements otherwise, as another app wrote them. */
const worn = (plan, more) => ({ drawing: () => { const made = plan.drawing(); return { ...made, elements: made.elements.map(element => ({ ...element, ...more(element) })) }; } });

it('a step back is not refused for what its frame cut off before it', async () => {
  const board = await opened(plan => worn(plan.shape('in', 'rectangle', [40, 40, 100, 60]).shape('edge', 'rectangle', [60, 200, 100, 60]).shape('far', 'rectangle', [900, 40, 100, 60]).frame('sprint', 'Sprint', { around: ['in', 'edge'] }), ({ id, y }) => (id === 'sprint' ? { height: 210 - y } : {})));
  const { height } = board.of('sprint');
  board.byPerson([{ op: 'update', id: 'sprint', set: { height: height + 200 } }]);
  board.byAgent([{ op: 'update', id: 'far', set: { strokeColor: '#e03131' } }]);
  assert.deepEqual(board.source.undo().problems, []);
  assert.deepEqual([board.of('sprint').height, board.of('edge').frameId], [height, 'sprint']);
});

it('a step nothing came after goes back to exactly what was there, also where another app left the words otherwise', async () => {
  const board = await opened(plan => worn(plan.text('note', 'Round', [0, 0]), () => ({ text: 'Remember', width: 218, height: 270 })));
  const before = bare(board.now());
  board.byPerson(deleteOps(board.now(), ['note']));
  board.source.undo();
  assert.deepEqual(bare(board.now()), before);
});

it('of three that come to say the same, a suggestion takes off none that was named since', async () => {
  const board = await opened(plan => ['f1', 'f2', 'f3'].reduce((all, id, i) => all.frame(id, '', [i * 250, 0, 200, 120]), plan));
  const id = board.suggest([{ op: 'delete', ids: ['f1', 'f2'] }, { op: 'update', id: 'f3', set: { name: 'Done' } }]);
  board.source.edit(plan => plan.setText('f1', 'Done').setText('f2', 'Done'), { by: 'person' });
  assert.equal(board.source.answerSuggestion(id, 'accept').missed.code, 'OTHERS_WORK');
  assert.deepEqual(['f1', 'f2', 'f3'].map(each => board.of(each)?.name), ['Done', 'Done', 'Done']);
});

it('a frame made smaller does not cut off the words on a line in it', async () => {
  const board = await opened(plan => worn(plan.text('words', 'Secret', [105, 70]).frame('f', 'F', [0, 0, 300, 200]), ({ id }) => (id === 'words' ? { frameId: 'f' } : {})));
  const line = { id: 'line', type: 'line', x: 10, y: 80, width: 120, height: 0, points: [[0, 0], [120, 0]], frameId: 'f' };
  board.byPerson(addOps(board.now(), [line], roughMeter));
  board.byPerson([{ op: 'update', id: 'words', set: { containerId: 'line', labelPosition: 0.9 } }]);
  const id = board.suggest([{ op: 'update', id: 'f', set: { width: 90 } }]);
  assert.deepEqual(board.source.answerSuggestion(id, 'accept').problems.map(({ code }) => code), ['OTHERS_WORK']);
  assert.equal(board.of('f').width, 300);
});

it('a frame may be made smaller than an arrow in it, which it does not cut off', async () => {
  const board = await opened(plan => worn(plan.arrow('leads', [10, 80], [250, 80], { text: 'Out' }).frame('f', 'F', [0, 0, 300, 200]), ({ id }) => (id === 'f' ? {} : { frameId: 'f' })));
  const id = board.suggest([{ op: 'update', id: 'f', set: { width: 90 } }]);
  assert.deepEqual(board.source.answerSuggestion(id, 'accept').problems, []);
  assert.equal(board.of('f').width, 90);
});

for (const [what, before, after, rights, harms] of [
  ['one that went on elsewhere stands for one that is gone, not for two', { a: 'Done', b: 'Done' }, { c: 'Done' }, {}, ['gone b']],
  ['what went on is what may not go', { a: 'Done', b: 'Done' }, { c: 'Done' }, { mayGo: id => id === 'a' }, []],
  ['what may go can go on elsewhere', { a: 'Done', b: 'Done' }, { b: 'Done', c: 'Done' }, { mayGo: id => id === 'a' }, []],
  ['a second one that nobody asked for is one too many', { a: 'Done' }, { a: 'Done', c: 'Done' }, {}, ['twice c']],
  ['a second one that was asked for is not', { a: 'Done' }, { a: 'Done', c: 'Done' }, { brings: new Map([['c', { words: 'Done' }]]) }, []],
  ['nor where it came beside what was written there since', { a: 'Done', b: 'New' }, { a: 'Done', b: 'New', c: 'Done' }, { brings: new Map([['b', { words: 'Done' }]]) }, []],
  ['what was asked for and is there does not stand for what went on', { a: 'Done', b: 'Done' }, { b: 'Done', c: 'Done' }, { brings: new Map([['b', { words: 'Done' }]]) }, []],
  ['words that go back are gone from where they went', { a: 'Done' }, { a: 'Done', b: 'Done' }, { brings: new Map([['b', { words: 'Done' }]]), takes: new Map([['a', 'Done']]) }, ['twice a']],
])
  it(`of those that say the same: ${what}`, () => {
    const drawn = words => Object.entries(words).reduce((plan, [id, each]) => plan.text(id, each, [id.charCodeAt(0) * 100, 0]), sketch()).drawing();
    const found = harmOf(drawn(before), drawn(after), { mayGo: () => false, hidden: new Set(), brings: new Map(), ...rights });
    assert.deepEqual(found.filter(({ name }) => name === 'words').map(({ what, id }) => `${what} ${id}`), harms);
  });

it('words that went from one shape to another go back, though an agent changed them there and a third shape says the same', async () => {
  const board = await opened(plan => plan.shape('from', 'rectangle', [0, 0, 180, 80], { text: 'Pay' }).shape('to', 'rectangle', [300, 0, 180, 80]).shape('third', 'rectangle', [600, 0, 180, 80], { text: 'Pay' }));
  board.byPerson([...write(board.now(), 'from', ''), ...write(board.now(), 'to', 'Pay')]);
  board.byAgent(write(board.now(), 'to', 'Paid'));
  assert.deepEqual(board.source.undo().problems, []);
  assert.deepEqual(board.texts().map(([text]) => text), ['Paid', 'Pay', 'Pay']);
  assert.deepEqual(board.texts().filter(([, on]) => on === 'from'), [['Pay', 'from']]);
});

it('a suggested size is taken on words in decomposed letters, as they come from a paste', async () => {
  const words = 'Re\u0301sume\u0301 a\u0300 lire ici';
  const board = await opened(plan => plan.shape('login', 'rectangle', [0, 0, 220, 80], { text: words }));
  const id = board.suggest(resizeOps(board.now(), ['login'], { x: 0, y: 0, width: 220, height: 80 }, { x: 0, y: 0, width: 100, height: 80 }, text => text.normalize('NFC').length * 9));
  const label = board.now().elements.find(({ type }) => type === 'text');
  board.byPerson([{ op: 'update', id: label.id, set: { text: label.text.normalize('NFC') } }]);
  assert.deepEqual(board.source.answerSuggestion(id, 'accept').problems, []);
  assert.equal(board.of('login').width, 100);
});

it('what was brought to the front goes back under what was over it, also when what was under it is gone', async () => {
  const board = await opened(plan => ['floor', 'low', 'high'].reduce((all, id) => all.shape(id, 'rectangle', [0, 0, 90, 90]), plan));
  board.byPerson(orderOps(board.now(), ['low'], 'front'));
  board.byAgent(deleteOps(board.now(), ['floor']));
  board.source.undo();
  assert.deepEqual(board.now().elements.map(({ id }) => id), ['low', 'high']);
});

it('a deleted shape comes back beside another that has its id by now', async () => {
  const board = await opened(login);
  board.byPerson(deleteOps(board.now(), ['login']));
  board.source.edit(plan => plan.shape('login', 'ellipse', [600, 400, 90, 90]));
  board.source.undo();
  assert.deepEqual([board.of('login').type, board.of('login-2').type], ['ellipse', 'rectangle']);
  assert.deepEqual(board.texts(), [['Sign in here', 'login-2']]);
});

it('a late change of shape does not bring back one that was deleted, and says so', async () => {
  const board = await opened(login);
  const seen = board.now();
  board.byAgent(deleteOps(seen, ['login']));
  board.byPerson(reshapeOps(seen, ['login'], 'diamond', roughMeter));
  assert.equal(board.of('login'), undefined);
  assert.ok(board.page.sent.some(({ t, refused }) => t === 'problem' || refused));
});

it('an agent takes back its own change but leaves the words a person put there, and the person can bring all back', async () => {
  const board = await opened(login);
  board.byAgent(addOps(board.now(), [shape('step', 'rectangle', 0, 300, 180, 80)], roughMeter));
  board.byPerson(write(board.now(), 'step', 'Mine'));
  const { batchId, problems } = board.source.agent(AGENT).undo();
  assert.deepEqual(problems, []);
  assert.equal(board.of('step'), undefined);
  assert.ok(board.texts().some(([text]) => text === 'Mine'));
  assert.equal(board.source.agent(AGENT).undo().status, 'unchanged', 'not its own taking back');
  assert.deepEqual(board.source.undo(batchId).problems, []);
  assert.equal(board.of('step').type, 'rectangle');
});

const box = (id, x = 0) => shape(id, 'rectangle', x, 300, 90, 60);
const linked = id => ({ op: 'update', id, set: { link: 'https://ada.example' } });
const told = page => page.sent.flatMap(({ t, problem, problems }) => (t === 'problem' ? [problem] : problems ?? [])).map(({ code, by }) => [code, by]);

it('an undo leaves what somebody else linked since, takes back the rest, and says whose link that is', async () => {
  const board = await opened(login);
  board.byPerson([{ op: 'add', elements: [box('mine'), box('other', 200)] }]);
  board.byAgent([linked('mine')]);
  const { problems, missed } = board.source.undo();
  assert.deepEqual([problems, missed.code, missed.by], [[], 'OTHERS_WORK', 'Ada']);
  assert.deepEqual([board.of('mine').link, board.of('other')], ['https://ada.example', undefined]);
});

it('a late delete spares a shape that somebody linked or attached an arrow to since', async () => {
  const board = await opened(plan => plan.shape('a', 'rectangle', [0, 0, 90, 60]).shape('b', 'rectangle', [300, 0, 90, 60]).shape('c', 'rectangle', [600, 0, 90, 60]));
  const [before, seen] = [board.now(), board.seen()];
  board.byAgent([linked('a')]);
  board.byAgent(sketch(board.now()).arrow('joins', 'b', 'c').ops());
  board.byPerson(deleteOps(before, ['a', 'b']), seen);
  assert.deepEqual([board.of('a').link, board.of('joins').startBinding.elementId, board.of('b').type], ['https://ada.example', 'b', 'rectangle']);
  assert.deepEqual(told(board.page), [['OTHERS_WORK', 'Ada']]);
});

it('a page may delete what it has seen, and what it drew itself before it heard back', async () => {
  const board = await opened(login);
  board.byAgent([linked('login')]);
  const seen = board.seen();
  board.byAgent([{ op: 'background', color: '#fffce8' }]);
  board.byPerson([{ op: 'add', elements: [{ ...box('new'), link: 'https://me.example' }] }], seen);
  board.byPerson(deleteOps(board.now(), ['new', 'login']), seen);
  assert.deepEqual([board.of('new'), board.of('login'), told(board.page)], [undefined, undefined, []]);
});

it('accepting a suggestion to delete leaves what got a link since it was made', async () => {
  const board = await opened(plan => plan.shape('a', 'rectangle', [0, 0, 90, 60]).shape('b', 'rectangle', [300, 0, 90, 60]));
  const id = board.suggest(deleteOps(board.now(), ['a', 'b']));
  board.byPerson([linked('a')]);
  const { missed } = board.source.answerSuggestion(id, 'accept');
  assert.deepEqual([missed.code, missed.by, board.of('a').link, board.of('b')], ['OTHERS_WORK', undefined, 'https://ada.example', undefined]);
});

it('a redo that would bring back only some of its step brings back none, and can be asked for again', async () => {
  const board = await opened(plan => plan.shape('a', 'rectangle', [0, 0, 90, 60]).shape('b', 'rectangle', [300, 0, 90, 60]));
  board.byPerson(['a', 'b'].map(id => ({ op: 'update', id, set: { link: `https://${id}.example` } })));
  board.source.undo();
  const { batchId } = board.byAgent([linked('a')]);
  assert.deepEqual(board.source.redo().problems.map(({ code, by }) => [code, by]), [['OTHERS_WORK', 'Ada']]);
  assert.deepEqual([board.of('a').link, board.of('b').link, board.source.getState().canRedo], ['https://ada.example', null, true]);
  board.source.agent(AGENT).undo(batchId);
  assert.deepEqual(board.source.redo().problems, []);
  assert.deepEqual([board.of('a').link, board.of('b').link], ['https://a.example', 'https://b.example']);
});

it('a redo that finds what it is to delete changed is refused', async () => {
  const board = await opened(login);
  board.byPerson(deleteOps(board.now(), ['login']));
  board.source.undo();
  board.byAgent(write(board.now(), 'login', 'Theirs'));
  assert.deepEqual(board.source.redo().problems.map(({ code }) => code), ['OTHERS_WORK']);
  assert.deepEqual(board.texts(), [['Theirs', 'login']]);
});

it('words stay above the shape they are on, whatever goes to the front around them', async () => {
  const board = await opened(plan => plan.shape('note', 'stickynote', [0, 0, 180, 180]).shape('cover', 'rectangle', [20, 20, 180, 180]));
  const id = board.suggest(orderOps(board.now(), ['note'], 'front'));
  board.byPerson(write(board.now(), 'note', 'Mine'));
  assert.deepEqual(board.source.answerSuggestion(id, 'accept').problems, []);
  assert.deepEqual(board.now().elements.map(element => writtenIn(element) || element.id), ['cover', 'note', 'Mine']);
  board.source.undo();
  assert.deepEqual(board.now().elements.map(element => writtenIn(element) || element.id), ['note', 'Mine', 'cover']);
});

it('new words an app wrote field by field leave those that were typed since', async () => {
  const board = await opened(login);
  const label = board.now().elements.find(({ type }) => type === 'text').id;
  const id = board.suggest([{ op: 'update', id: label, set: { originalText: 'Theirs' } }]);
  board.byPerson(write(board.now(), 'login', 'Mine'));
  board.source.answerSuggestion(id, 'accept');
  assert.deepEqual(board.texts(), [['Mine', null], ['Theirs', 'login']]);
});

it('what is left out of a suggestion that deletes keeps its arrows and what is in it', async () => {
  const board = await opened(plan => plan.shape('a', 'rectangle', [0, 0, 90, 60]).shape('b', 'rectangle', [300, 0, 90, 60]).arrow('joins', 'a', 'b').frame('area', 'Area', { around: ['a', 'b'] }));
  const id = board.suggest([...deleteOps(board.now(), ['a', 'area']), ...['joins', 'b'].map(each => ({ op: 'update', id: each, set: { strokeColor: '#e03131' } }))]);
  board.source.answerSuggestion(id, 'accept', { only: ['joins', 'b'] });
  assert.deepEqual([board.of('joins').startBinding?.elementId, board.of('joins').strokeColor, board.of('b').frameId], ['a', '#e03131', 'area']);
});

it('words that came off a shape and were rewritten do not go back on it with an undo', async () => {
  const board = await opened(plan => plan.shape('box', 'rectangle', [0, 0, 160, 70]));
  const id = board.suggest(write(board.now(), 'box', 'Theirs'));
  board.byPerson(write(board.now(), 'box', 'Mine'));
  board.source.answerSuggestion(id, 'accept');
  const { id: loose } = board.now().elements.find(({ type, containerId }) => type === 'text' && !containerId);
  board.byAgent([...write(board.now(), loose, 'A heading'), ...write(board.now(), 'box', ''), { op: 'update', id: 'box', set: { x: 600, y: 500 } }]);
  const { x } = board.of(loose);
  assert.equal(board.source.undo().missed, undefined);
  assert.deepEqual([board.of(loose).containerId, board.of(loose).x], [null, x]);
});

it('what a person locked since stays: a suggestion waits, a late page gets its words beside it, an agent takes nothing back', async () => {
  const board = await opened(plan => plan.shape('login', 'rectangle', [0, 0, 180, 80], { text: 'Sign in' }).shape('other', 'rectangle', [400, 0, 90, 60]));
  board.byAgent(styleOps(board.now(), ['login'], { strokeColor: '#e03131' }, roughMeter));
  const id = board.suggest([...moveOps(board.now(), ['login'], 50, 0), ...moveOps(board.now(), ['other'], 50, 0)]);
  const [before, seen] = [board.now(), board.seen()];
  board.byPerson(lockOps(board.now(), ['login'], true));
  const locked = board.of('login');
  assert.deepEqual(board.source.answerSuggestion(id, 'accept').problems.map(({ code }) => code), ['LOCKED_ELEMENT']);
  assert.equal(suggestionsOf(board.source).length, 1);
  board.byPerson([...write(before, 'login', 'Mine'), ...moveOps(before, ['other'], 0, 50)], seen);
  assert.deepEqual([board.texts(), board.of('other').y, told(board.page)], [[['Mine', null], ['Sign in', 'login']], 50, [['LOCKED_ELEMENT', undefined]]]);
  board.source.answerSuggestion(id, 'reject');
  assert.deepEqual(board.source.agent(AGENT).undo().problems.map(({ code }) => code), ['LOCKED_ELEMENT']);
  assert.equal(board.of('login'), locked);
});

it('what a person locked since still goes where its frame goes', async () => {
  const board = await opened(plan => plan.shape('card', 'rectangle', [40, 40, 140, 70], { text: 'Task' }).frame('sprint', 'Sprint', { around: ['card'] }));
  const id = board.suggest(moveOps(board.now(), ['sprint'], 800, 0));
  board.byPerson(lockOps(board.now(), ['card'], true));
  assert.deepEqual(board.source.answerSuggestion(id, 'accept').problems, []);
  assert.deepEqual([board.of('card').x, board.of('card').frameId], [840, 'sprint']);
});

it('words taken off a shape by hand and rewritten by somebody else do not go back on it, and whose they are is said', async () => {
  const board = await opened(login);
  const { id } = board.now().elements.find(({ type }) => type === 'text');
  board.byPerson([{ op: 'update', id, set: { containerId: null } }]);
  board.byAgent(write(board.now(), id, 'A heading'));
  const { problems } = board.source.undo();
  assert.deepEqual([board.of(id).containerId, ...problems.map(({ code, by }) => [code, by])], [null, ['OTHERS_WORK', 'Ada']]);
});

for (const [what, id, refused] of [['a frame', 'f', true], ['a shape', 'login', false]])
  it(`to make ${what} fully transparent hides nothing that its author did not see`, async () => {
    const fade = [{ op: 'update', id, set: { opacity: 0 } }];
    const plan = all => login(all.frame('f', 'Sprint', [-50, -50, 600, 400]));
    const alone = await opened(plan);
    assert.equal(alone.source.answerSuggestion(alone.suggest(fade), 'accept').status, 'applied', 'what they saw may go');
    assert.equal(alone.of(id).opacity, 0);
    assert.equal(alone.source.undo().status, 'applied');
    const board = await opened(plan);
    const suggestion = board.suggest(fade);
    board.source.edit(all => all.shape('card', 'ellipse', [300, 40, 120, 60], { text: 'Must see' }), { by: 'person' });
    const seen = board.now();
    const { problems } = board.source.answerSuggestion(suggestion, 'accept');
    assert.deepEqual(problems.map(({ code }) => code), refused ? ['OTHERS_WORK'] : []);
    if (refused) assert.equal(board.now(), seen);
    const late = await opened(plan);
    const before = late.seen();
    late.byAgent(write(late.now(), 'login', 'New words'));
    late.byPerson(fade, before);
    assert.ok(late.of('login-text').originalText === 'New words');
    assert.equal(late.of(id).opacity, refused ? 100 : 0, 'nor when a page is behind');
  });

it('words that come under another id, as theirs is taken, stand in for no others that say the same', async () => {
  const board = await opened(plan => plan.frame('f', '', [0, 0, 200, 120]));
  const done = x => sketch().text('t', 'Done', [x, 40]).drawing().elements;
  const suggestion = board.suggest([{ op: 'delete', ids: ['f'] }, { op: 'add', elements: done(350) }]);
  board.byPerson([{ op: 'add', elements: done(300) }]);
  board.source.edit(plan => plan.setText('f', 'Done'), { by: 'person' });
  const { status, missed } = board.source.answerSuggestion(suggestion, 'accept');
  assert.deepEqual([status, missed?.code, board.of('f')?.name], ['applied', 'OTHERS_WORK', 'Done']);
  assert.equal(alive(board.now()).filter(element => writtenIn(element) === 'Done').length, 3);
});

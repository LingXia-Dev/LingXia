// What a person sees on a page is the truth, and what the source says of it has to hold, however late the page is heard.
import { after, before, it } from 'node:test';
import assert from 'node:assert/strict';
import { setLx } from '@lingxia/logic/testing';
import { applyOps, emptyDrawing, parseDrawing, serializeDrawing, sketch } from '../schema/index.ts';
import { reader, suggestionsOf, waitingOf } from '../testing/make.mjs';
import { at, begin, device, pass, server, settle, takeOverTime, throughWhile } from '../testing/world.mjs';
import { draftKeyOf } from './draft.ts';
import { createHuapingSources } from './index.ts';

takeOverTime();

const KEY = 'board';
const textOf = id => sketch().text(id, id, [100, 100]).drawing().elements[0];
/** A picture is named by what is in it, which here is its name. */
const pictureIn = ({ type, fileId }) => (type === 'image' && fileId ? Buffer.from(fileId, 'hex').toString() : undefined);
const wordsIn = drawing => drawing.elements.filter(({ isDeleted }) => !isDeleted).map(element => element.originalText ?? pictureIn(element)).filter(Boolean);
const { digest } = crypto.subtle;
before(() => { crypto.subtle.digest = async (_, bytes) => bytes; });
after(() => { crypto.subtle.digest = digest; });
const wordsOf = text => (text ? wordsIn(parseDrawing(text).drawing) : []);

/**
 * A board as Logic knows it: a field with words that are open to change, what it drew and has no answer to, and a line
 * on which everything is late or, once it is cut, never comes. What a board leaves the next one sends.
 */
function pageOn(left) {
  const page = { field: null, pending: left.splice(0), isServed: false, isGone: false, hasSaid: false, out: [], in: [], end: null, hears: null, lost: [], saves: new Map(), state: null };
  const say = message => page.out.push(structuredClone(message));
  const sendAll = () => { for (const { id, words } of page.pending) say({ t: 'ops', id, step: id, at: 1, ops: [{ op: 'add', elements: [textOf(words)] }] }); };
  const typing = () => {
    const isOn = page.field !== null;
    if (page.isServed && page.hasSaid !== isOn) say({ t: 'typing', isOn });
    if (page.isServed) page.hasSaid = isOn;
  };
  Object.assign(page, {
    /** What this page shows that it has not heard to be on the drawing. */
    own: () => [...(page.field ? [page.field] : []), ...page.pending.map(({ words }) => words)],
    type(words) { page.field = words; typing(); },
    /** The words go on the drawing. */
    blur() {
      if (!page.field) return;
      const item = { id: `b-${page.field}`, words: page.field };
      page.pending.push(item);
      page.field = null;
      if (page.isServed) say({ t: 'ops', id: item.id, step: item.id, at: 1, ops: [{ op: 'add', elements: [textOf(item.words)] }] });
      typing();
    },
    ask(id, message) { say({ ...message, id }); },
    drop(name) { say({ t: 'pick-image', x: 0, y: 0, most: 100, files: [{ path: name, name, size: 10, type: 'image/png' }] }); },
    hear(message) {
      if (message.t === 'drawing') {
        // Another drawing under the field that somebody types in, long after that was said.
        if (!message.landed && !message.refused && page.isHeard && page.field) page.isReplaced = true;
        if (message.refused) page.pending = page.pending.filter(({ id, words }) => id !== message.refused || !page.lost.push(words));
        if (!message.landed) return;
        page.pending = page.pending.filter(({ id }) => !message.landed.includes(id));
        page.isServed = true;
        sendAll();
        typing();
      } else if (message.t === 'batch') page.pending = page.pending.filter(({ id }) => id !== message.id);
      else if (message.t === 'state') page.state = message.state;
      else if (message.t === 'save-result') page.saves.get(message.id)?.(message.saved);
      else if (message.t === 'take-words') {
        if (!page.cannot) page.blur();
        say({ t: 'words-taken', id: message.id });
      }
    },
    /** Whether Logic knows by now that words are typed here. */
    settle() { page.isHeard = page.isServed && page.field !== null && (page.isHeard || (page.out.length === 0 && page.in.length === 0)); },
    connect(sources) {
      let end;
      const closed = new Promise(resolve => (end = resolve));
      let isOver = false;
      const over = error => { if (!isOver) { isOver = true; end(error ? { error } : {}); if (page.end === cut) Object.assign(page, { end: null, isServed: false, hasSaid: false, out: [], in: [] }); } };
      const cut = () => over();
      page.end = cut;
      sources.serve({ drawing: KEY, role: 'editor' }, {
        closed,
        send(message) { if (isOver) throw new Error('closed'); page.in.push(structuredClone(message)); },
        onData(hears) { page.hears = message => { if (!isOver) hears(message); }; return () => {}; },
        close: over,
      });
    },
    /** Some of what is on its way arrives, in order. */
    arrive(count = Infinity) {
      for (let i = 0; i < count && page.out.length && page.hears; i++) {
        const message = page.out.shift();
        if (message.t === 'pick-image' && page.isServed) page.dropped(message.files[0].name);
        page.hears(message);
      }
      for (let i = 0; i < count && page.in.length; i++) page.hear(page.in.shift());
    },
    /** The board goes away: its words go on the drawing, and what has no answer is left for the next board. */
    leave(isHeard) {
      page.blur();
      if (isHeard) page.arrive();
      page.end?.();
      page.isGone = true;
      left.push(...page.pending.splice(0));
    },
  });
  return page;
}

const isWord = words => /^[wsop]\d/.test(words);

/**
 * A life of a drawing: one or two Logics with their pages, on one device or each on its own, a store that others write
 * to as well. Everything a person sees is either stored or said not to be, and what they took off stays off.
 */
async function life(seed) {
  const random = begin(seed);
  const pick = list => list[Math.floor(random() * list.length)];
  const chance = p => random() < p;
  const store = server();
  const saveMode = pick(['auto', 'manual']);
  const kind = pick(['one', 'one', 'two windows', 'two devices']);
  const story = [saveMode, kind];
  const where = () => `seed ${seed}\n${story.join(', ')}`;
  let failure = null;
  const fault = what => { failure ??= new Error(`${what}: ${where()}`); };
  const copies = [];
  const told = new Set();
  /** Words a person put somewhere, or an agent suggested, and nobody took away. */
  const owed = new Set();
  /** Words the person took off, and those of a stored version they said theirs goes over. */
  const [away, overruled] = [new Set(), new Set()];
  let made = 0;
  let givingUp = 0;
  /** Words that were given up in one window, and may be on in another. */
  const givenUp = new Set();
  let checks = 0;
  /** What was on the device and in the store when the app was told that it may close. */
  const probes = [];

  // How long the system takes over a picture; one that takes too long is given up, which is said.
  setLx({
    media: { imageInfo: () => new Promise(resolve => at(pick([0, 100, 3_000, 12_000, 30_000]), () => resolve({ width: 40, height: 20, type: 'image/png' }))) },
    fs: { file: path => ({ bytes: async () => new TextEncoder().encode(path), base64: async () => btoa(path) }) },
  });
  /** `reading` has the pictures that Logic was given and has not put on the drawing. */
  const makeHome = disk => ({ disk, pages: [], left: [], written: [], reading: new Set(), life: null, source: null, sources: null, isAsked: false, answers: 0, answered: 0 });
  const first = makeHome(device());
  const homes = kind === 'one' ? [first] : [first, makeHome(kind === 'two windows' ? first.disk : device())];
  const start = (home, disk = home.disk, from = store, isAlive = () => true) => {
    const through = call => throughWhile(isAlive, call);
    return createHuapingSources(() => ({
      saveMode, storage: disk.handle(isAlive), load: through(from.load),
      save: through(async request => {
        // Undone, saved so and redone meanwhile, words are only on their way back.
        const off = new Set([...away, ...overruled]);
        return from.save(request, before => {
          if (from !== store) return;
          home.written.push(request.text);
          const now = wordsOf(request.text);
          // Nothing in the store is written over that nobody took off or was asked about.
          for (const words of wordsOf(before)) if (![off, away, overruled, wavering].some(all => all.has(words)) && !now.includes(words)) fault(`"${words}" was stored, and is written over`);
        });
      }),
      saveAs: through(async ({ text }) => { copies.push(text); return { status: 'saved' }; }),
    }));
  };
  const renew = async home => {
    const { disk } = home;
    const isAlive = () => home.life === own;
    const own = (home.life = { isAlive });
    Object.assign(home, { isAsked: false, answers: 0, answered: 0, reading: new Set() });
    home.source = null;
    home.sources = start(home, disk, store, isAlive);
    while (!home.source) {
      home.sources.open(KEY).then(source => { home.source = source; }, () => { store.mode.fails = false; });
      await pass(20_000);
    }
    const { reading } = home;
    home.source.subscribe(({ drawing }) => { for (const words of wordsIn(drawing)) reading.delete(words); });
  };
  const openPage = home => {
    const page = pageOn(home.left);
    home.pages.push(page);
    page.dropped = name => {
      const { reading } = home;
      owed.add(name);
      reading.add(name);
      at(20_000, () => { if (reading.delete(name)) owed.delete(name); });
    };
    page.connect(home.sources);
    return page;
  };
  for (const home of homes) await renew(home);
  for (const home of homes) for (let i = 0; i < 2; i++) openPage(home);

  const connected = home => home.pages.filter(({ end }) => end);
  const drawn = home => wordsIn(home.source.getState().drawing).filter(isWord);
  const waitingWords = source => suggestionsOf(source).flatMap(({ ops }) => ops.flatMap(op => (op.op === 'add' ? op.elements.map(({ originalText }) => originalText) : [])));
  /** All that a person sees there of what is owed. */
  const seen = home => new Set([...drawn(home), ...home.reading, ...connected(home).flatMap(page => page.own())].filter(words => owed.has(words)));
  const letGoOfRefused = () => { for (const { pages } of homes) for (const page of pages) for (const words of page.lost.splice(0)) { told.add(words); owed.delete(words); } };
  /** Where the person last took words off or brought them back: another window knows nothing of that. */
  const hand = new Map();
  /** Taken off and brought back, which an end of the app may have forgotten. */
  const wavering = new Set();
  /** What was stored under each version. */
  const versions = new Map();
  const returned = new Set();
  const isKnownTo = (home, words) => (hand.get(words) ?? home) === home;
  /** How often words were taken off: what is on its way meanwhile may be without them. */
  const offs = new Map();
  const takeOff = (home, words) => { offs.set(words, (offs.get(words) ?? 0) + 1); owed.delete(words); away.add(words); hand.set(words, home); };
  const putBack = (home, words) => {
    away.delete(words);
    returned.add(words);
    owed.add(words);
    hand.set(words, home);
    // Elsewhere they may still be off: taken off there too, or in the draft it opened with.
    if (homes.some(each => each !== home && each.source && !drawn(each).includes(words))) wavering.add(words);
  };
  const isUnread = source => waitingOf(source, 'unread-draft').length > 0;
  /** Runs something that takes words off the drawing or puts them back, at the person's word. */
  let turned = 0;
  const turning = (home, run) => {
    turned += 1;
    const { source } = home;
    const was = wordsIn(source.getState().drawing).filter(isWord);
    const result = run();
    const is = wordsIn(source.getState().drawing).filter(isWord);
    for (const words of was) if (!is.includes(words)) takeOff(home, words);
    for (const words of is) if (!was.includes(words)) putBack(home, words);
    return result;
  };

  /** What a home promised holds in the source that opens after it. */
  const holds = (home, before, again, text, how) => {
    const { unsaved, heard, waiting, there } = before;
    if (unsaved === 'in-memory' || before.isUnread || isUnread(again)) return;
    const stored = wordsOf(text);
    const now = wordsIn(again.getState().drawing);
    const waits = waitingWords(again);
    // What the person discarded in another window goes from the device as soon as that has got to it.
    const isDiscarded = words => givenUp.has(words) && homes.some(each => each !== home && each.disk === home.disk);
    for (const words of heard) if (owed.has(words) && !isDiscarded(words) && isKnownTo(home, words) && !now.includes(words) && !stored.includes(words) && !copies.some(copy => wordsOf(copy).includes(words))) fault(`"${words}" is called ${unsaved}, and is gone ${how}`);
    for (const words of waiting) if (owed.has(words) && isKnownTo(home, words) && ![...waits, ...now, ...stored].includes(words)) fault(`the suggestion "${words}" is called ${unsaved}, and is gone ${how}`);
    const others = homes.filter(each => each !== home && each.disk === home.disk && each.source).flatMap(({ source }) => [...wordsIn(source.getState().drawing), ...waitingWords(source)]);
    // The draft may be another window's by now, which has its own.
    if (homes.some(each => each !== home && each.disk === home.disk && each.source && (isUnread(each.source) || each.source.getState().unsaved === 'in-memory'))) return;
    for (const words of away) if (isKnownTo(home, words) && !there.includes(words) && !stored.includes(words) && !others.includes(words) && [...now, ...waits].includes(words)) fault(`"${words}" was taken off, which is called ${unsaved}, and is back ${how}`);
  };
  const promised = home => {
    const { source } = home;
    const { unsaved, drawing } = source.getState();
    const heard = [...drawn(home), ...home.reading, ...connected(home).filter(({ out, isServed }) => isServed && !out.length).flatMap(page => page.own())].filter(words => owed.has(words));
    const waiting = waitingWords(source);
    return { unsaved, heard, waiting, there: [...wordsIn(drawing), ...waiting], isUnread: isUnread(source) };
  };

  /** What was on a drawing that is being given up, until that is answered. */
  const letting = new Set();

  const look = async () => {
    versions.set(store.file.version, store.file.text);
    letGoOfRefused();
    for (const { words, found, stored, text, version, isOther } of probes.splice(0)) {
      const left = words.filter(each => !stored.some(all => all.includes(each)));
      if (!left.length || isOther) continue;
      let again;
      const name = `check${checks++}`;
      start(null, device(new Map([...found].map(([key, value]) => [key.replaceAll(KEY, name), value]))), server(text, version)).open(name).then(opened => { again = opened; });
      while (!again) await pass(100);
      const now = [...wordsIn(again.getState().drawing), ...waitingWords(again)];
      if (!isUnread(again)) for (const each of left) if (owed.has(each) && !now.includes(each)) fault(`"${each}" was called safe as the app closed, and is gone`);
      void again.close();
    }
    for (const home of homes) {
      const { source, disk, written } = home;
      for (const page of connected(home)) {
        if (page.isReplaced && !givingUp) fault('the board was replaced under an open field');
        page.isReplaced = false;
        page.settle();
      }
      const { saveStatus } = source.getState();
      const before = promised(home);
      if (home.sources.unsaved !== before.unsaved) fault(`${before.unsaved} is called ${home.sources.unsaved} for all of them`);
      const isAsked = waitingOf(source, 'conflict').length > 0;
      if (home.isAsked && !isAsked && !home.answers) fault('the question about another version went away, and nobody answered it');
      Object.assign(home, { isAsked, answers: home.answers - home.answered, answered: 0 });
      const isStored = words => [store.file.text, ...written, ...copies].some(text => wordsOf(text).includes(words));
      // What another window was told to save over is gone there before that one has said so.
      if (saveStatus === 'saved' || before.unsaved === 'none') for (const words of before.heard) if (isKnownTo(home, words) && !isStored(words) && !overruled.has(words) && ![...letting].some(had => had.has(words))) fault(`"${words}" is called ${saveStatus}, ${before.unsaved}`);
      if (before.unsaved === 'none' && (before.waiting.length || before.isUnread)) fault('something waits, and is called none');
      if (before.unsaved !== 'in-memory' && !before.isUnread && chance(0.3)) {
        const { text, version } = store.file;
        let again;
        // Under another name, since another run waits for nothing that this one began.
        const name = `check${checks++}`;
        const found = new Map([...disk.found(() => chance(0.5))].map(([key, value]) => [key.replaceAll(KEY, name), value]));
        start(home, device(found), server(text, version)).open(name).then(opened => { again = opened; });
        while (!again) await pass(100);
        holds(home, before, again, text, 'in a restart now');
        void again.close();
      }
    }
  };

  /** What says that it is done has all that anybody saw when it was asked. */
  const asked = (home, what, call, isCopy = false) => {
    const { written, life, reading } = home;
    const all = seen(home);
    const from = [copies.length, written.length];
    const offsThen = new Map(offs);
    const cut = new Set();
    // What is waited for no longer; a page may hear of that late.
    const slow = new Set();
    at(10_000, () => { for (const words of reading) slow.add(words); });
    const watched = connected(home).map(page => [page, page.end, page.own()]);
    story.push(what);
    void call().then(answer => {
      // Nobody hears what an app that is gone would have said.
      if (home.life !== life) return;
      if (answer !== true && answer.status !== 'saved' && answer.status !== 'settled') return;
      // Of a page that was cut off nobody could know: they come with the next board.
      for (const [page, end, own] of watched) if (page.end !== end) for (const words of own) cut.add(words);
      // What a save was asked for may have gone into a copy, by an answer given meanwhile.
      const texts = [...copies.slice(from[0]), ...(isCopy ? [] : [...written.slice(from[1]), store.file.text])].map(wordsOf);
      // A picture that takes long goes in later.
      for (const words of all) if (owed.has(words) && !givenUp.has(words) && offs.get(words) === offsThen.get(words) && isKnownTo(home, words) && !cut.has(words) && !reading.has(words) && !slow.has(words) && !texts.some(each => each.includes(words))) fault(`"${words}" is not in what ${what} is said to have done`);
    });
  };

  const isAsStored = words => String(words.toSorted()) === String(wordsOf(store.file.text).toSorted());
  /** The person gives up what is on the drawing for the stored version. */
  const giveUp = (home, call) => {
    const { source } = home;
    const had = new Set(drawn(home));
    const stop = source.subscribe(({ drawing }) => { for (const words of wordsIn(drawing)) had.add(words); });
    givingUp += 1;
    letting.add(had);
    const turnedThen = turned;
    home.answers += 1;
    void call().then(({ status }) => {
      stop();
      letting.delete(had);
      const left = wordsIn(source.getState().drawing);
      const isDone = status === 'settled' || status === 'reloaded';
      const gone = [...had].filter(words => owed.has(words) && !left.includes(words));
      // Undo brings all of it back, unless somebody types on the other version, or something was done since, which is the last step then. What a copy took is not of this step.
      const isBack = isDone && home.source === source && gone.length > 0 && turned === turnedThen && isAsStored(left) && chance(0.5) && source.undo().status === 'applied';
      if (isBack) for (const words of gone) if (!copies.some(copy => wordsOf(copy).includes(words)) && !wordsIn(source.getState().drawing).includes(words)) fault(`"${words}" does not come back with undo`);
      // What another window still shows is not given up there.
      if (isDone && !isBack) for (const words of gone) {
        givenUp.add(words);
        if (!homes.some(each => each !== home && each.source && each.source.getState().saveStatus !== 'saved' && drawn(each).includes(words))) owed.delete(words);
      }
      // Of the version that was taken, the other window may have taken something off since: that it did so was checked when it saved.
      if (isDone && !isBack) for (const words of left) if (!wordsOf(store.file.text).includes(words)) owed.delete(words);
      at(6_000, () => { givingUp -= 1; });
      if (home.source === source) home.answered += 1;
    });
  };

  /** Undo and redo lead to a stored version too, from which others may have taken something off since. */
  const atVersion = home => {
    home.isAsked = false;
    const { saveStatus, baseVersion } = home.source.getState();
    if (saveStatus === 'saved') for (const words of wordsOf(versions.get(baseVersion) ?? '')) if (!wordsOf(store.file.text).includes(words)) owed.delete(words);
  };

  const steps = {
    drop(home) { const page = pick(connected(home).filter(({ isServed }) => isServed)); if (page) page.drop(`p${made++}`); },
    type(home) { const page = pick(connected(home)); if (!page) return; if (page.field) owed.delete(page.field); const words = `w${made++}`; owed.add(words); page.type(words); },
    clear(home) { const page = pick(connected(home).filter(({ field }) => field)); if (!page) return; owed.delete(page.field); page.type(null); },
    blur(home) { pick(home.pages.filter(({ isGone }) => !isGone))?.blur(); },
    save(home) { asked(home, 'save', () => home.source.save()); },
    copy(home) { asked(home, 'copy', () => home.source.saveAs(), true); },
    pageSave(home) {
      const page = pick(connected(home).filter(({ isServed }) => isServed));
      if (page) asked(home, 'a page’s save', () => { page.blur(); const id = `s${made++}`; const done = new Promise(resolve => page.saves.set(id, resolve)); page.ask(id, { t: 'save' }); return done; });
    },
    leave({ pages }) { const page = pick(pages.filter(({ isGone }) => !isGone)); if (page) page.leave(chance(0.6)); },
    open(home) { if (connected(home).length < 3) openPage(home); },
    cut(home) { pick(connected(home))?.end(); },
    reconnect(home) { pick(home.pages.filter(({ end, isGone }) => !end && !isGone))?.connect(home.sources); },
    stubborn(home) { const page = pick(connected(home)); if (page) page.cannot = !page.cannot; },
    /** Takes something off, be it their own or not. */
    erase(home) {
      const on = home.source.getState().drawing.elements.filter(({ isDeleted, originalText }) => !isDeleted && isWord(originalText));
      if (on.length) turning(home, () => home.source.edit(plan => plan.remove(pick(on).id), { by: 'person' }));
    },
    // Back where another version was taken, or where there was none, there is another question or none.
    undo(home) { turning(home, () => home.source.undo()); atVersion(home); },
    redo(home) { turning(home, () => home.source.redo()); atVersion(home); },
    suggest({ source }) {
      const words = `s${made++}`;
      if (reader(source, { id: 'ada' }).apply([{ op: 'add', elements: [textOf(words)] }]).status === 'suggested') owed.add(words);
    },
    review(home) {
      const { source } = home;
      const was = waitingWords(source);
      turning(home, () => source.answerSuggestion(suggestionsOf(source)[0]?.id ?? 'none', pick(['accept', 'reject', 'reject'])));
      const is = [...waitingWords(source), ...wordsIn(source.getState().drawing)];
      for (const words of was) if (!is.includes(words)) takeOff(home, words);
      for (const words of waitingWords(source)) if (!was.includes(words)) putBack(home, words);
    },
    refresh({ source }) { void source.refresh(); },
    force(home) { giveUp(home, () => home.source.refresh({ discardEdits: true })); },
    keep({ source }) { const [item] = waitingOf(source, 'restored-draft'); if (item) void source.answerRestoredDraft(item.id, 'keep'); },
    discard(home) { const [item] = waitingOf(home.source, 'restored-draft'); if (item) giveUp(home, () => home.source.answerRestoredDraft(item.id, 'discard')); },
    /** Somebody else puts a word of their own in what is stored. */
    others() { const { drawing } = store.file.text ? parseDrawing(store.file.text) : { drawing: emptyDrawing() }; Object.assign(store.file, { text: serializeDrawing(applyOps(drawing, [{ op: 'add', elements: [textOf(`o${made++}`)] }]).drawing), version: String(Number(store.file.version) + 1) }); },
    /** Somebody else saves, and this one hears of it. */
    news(home) { steps.others(); steps.refresh(home); },
    /** Opened again, and what was unsaved is given up at once. */
    async anew(home) { await steps.crash(home); steps[pick(['discard', 'force'])](home); },
    async answer(home) {
      const { source } = home;
      const [item] = waitingOf(source, 'conflict');
      if (!item) return;
      const how = pick(['mine', 'copy', 'theirs', 'theirs']);
      if (how === 'theirs') return giveUp(home, () => source.answerConflict(item.id, how));
      // Who keeps their own gives up what only the stored version has.
      const own = seen(home);
      const over = how === 'mine' ? wordsIn(item.remoteDrawing).filter(words => !own.has(words) && !drawn(home).includes(words) && !overruled.has(words)) : [];
      for (const words of over) overruled.add(words);
      home.answers += 1;
      asked(home, how, async () => {
        const asked = source.getState().baseVersion;
        const answer = await source.answerConflict(item.id, how);
        if (home.source !== source) return answer;
        home.answered += 1;
        if (answer.status === 'settled') for (const words of over) owed.delete(words);
        else {
          // Nothing was given up. What the store took though it did not say so is what the person asked for.
          for (const words of over) if (wordsOf(store.file.text).includes(words)) overruled.delete(words); else owed.delete(words);
          const { baseVersion } = source.getState();
          // An earlier save that nobody heard of has settled it when the store has just what is drawn.
          if (answer.status !== 'none-waiting' && (!waitingOf(source, 'conflict').length || baseVersion !== asked) && !isAsStored(wordsIn(source.getState().drawing))) fault(`an answer that ${answer.status} changed what waits, or ${asked} to ${baseVersion}`);
        }
        return answer;
      }, how === 'copy');
    },
    /** The app closes: what it is told of what is safe holds, however silent pages, device and store are. */
    saveAll(home) {
      const { source, sources, life, disk } = home;
      const all = seen(home);
      const [offsThen, from] = [new Map(offs), Date.now()];
      const watched = connected(home).map(page => [page, page.end, page.own()]);
      // The app waits four seconds for what a page has.
      let isLate = false;
      at(4_000, () => { isLate = connected(home).some(page => page.out.length || page.in.length); });
      void sources.saveAll().then(result => {
        if (home.life !== life) return;
        if (Date.now() - from > 26_000) fault(`the app waited ${Date.now() - from} ms for what is safe`);
        const silent = connected(home).filter(page => page.cannot || !page.isServed || page.out.length || page.in.length || !watched.some(([each, end]) => each === page && end === page.end));
        if (result.status === 'would-lose') {
          if (sources.unsaved !== 'in-memory' && !silent.length && !isLate) fault('the app may not close, and nobody knows why');
          return;
        }
        if (sources.unsaved === 'in-memory') fault('the app may close, and something is only in memory');
        // Of a page that was cut off nobody could know: its words come with the next board.
        const cut = new Set(watched.flatMap(([page, end, own]) => (page.end !== end ? own : [])));
        const words = [...all].filter(each => owed.has(each) && !cut.has(each) && !givenUp.has(each) && offs.get(each) === offsThen.get(each) && isKnownTo(home, each) && !home.reading.has(each));
        probes.push({ words, found: disk.found(() => false), stored: [store.file.text, ...home.written, ...copies].map(wordsOf), text: store.file.text, version: store.file.version, isOther: isUnread(source) });
      });
    },
    bringBack({ source }) { const [item] = waitingOf(source, 'unread-draft'); if (item) void source.answerUnreadDraft(item.id, 'bring-back'); },
    async crash(home) {
      const before = promised(home);
      const window = home.life.isAlive;
      const lost = [...drawn(home), ...home.reading, ...before.waiting].filter(words => owed.has(words));
      home.life = null;
      home.disk.restart(window, () => chance(0.5));
      for (const page of connected(home)) page.end();
      home.written = [];
      if (before.unsaved === 'in-memory') for (const words of returned) wavering.add(words);
      const { text } = store.file;
      await renew(home);
      // A save of before may have come in while it opened.
      holds(home, before, home.source, [text, store.file.text].find(each => each !== store.file.text) ?? store.file.text, 'after a restart');
      const all = [...copies, store.file.text].flatMap(wordsOf);
      // One that has nothing unsaved only shows an older version, and brings nothing back.
      const elsewhere = homes.flatMap(each => [...(each === home || each.source.getState().saveStatus !== 'saved' ? wordsIn(each.source.getState().drawing) : []), ...waitingWords(each.source), ...each.pages.flatMap(page => page.own()), ...each.left.map(({ words }) => words)]);
      // A picture alone, whose draft was not written any more, is not kept.
      const kept = JSON.stringify(home.disk.map.get(draftKeyOf(KEY)) ?? null);
      // Discarded in the other window, a draft goes as soon as the device lets go of it, unless this one shows it again.
      for (const words of lost) if (givenUp.has(words) && !elsewhere.includes(words)) owed.delete(words);
      // Brought back a moment before, words are still off in the draft, though the store has them.
      if (before.unsaved === 'in-memory') for (const words of lost) if (returned.has(words) && (isUnread(home.source) || !elsewhere.includes(words))) owed.delete(words);
      if (before.unsaved === 'in-memory') for (const words of lost) if (!all.includes(words) && !elsewhere.includes(words) && (givenUp.has(words) || ![words, Buffer.from(words).toString('hex')].some(each => kept.includes(`"${each}"`)))) owed.delete(words);
    },
    /** The app lets go of the drawing, and opens it again. */
    async close(home) {
      const { source } = home;
      let before = promised(home);
      let answer;
      void source.close().then(result => { answer = result; });
      while (!answer) {
        for (const page of connected(home)) page.arrive();
        before = promised(home);
        await pass(100);
      }
      if (answer.status !== 'closed') return;
      // What is not stored is on the device by then, whatever was said a moment before.
      const held = { ...before, unsaved: 'on-device' };
      for (const page of connected(home)) page.end();
      home.written = [];
      const { text } = store.file;
      await renew(home);
      holds(home, held, home.source, text, 'after it was closed');
    },
    /** The device is busy just as the drawing is opened anew. */
    async wake(home) {
      const { mode } = home.disk;
      mode.fails = call => call === 'get';
      await steps.crash(home);
      mode.fails = () => false;
      while (connected(home).length < 2) openPage(home);
      for (let i = 0; i < 2; i++) for (const page of connected(home)) page.arrive();
    },
    /** What the device was silent about, it now says. */
    answered({ disk }) { disk.answer(); },
    trouble({ disk }) {
      const what = pick(['device fails', 'device reads fail', 'device is slow', 'device is slow', 'device is odd', 'device is odd', 'store fails', 'store is slow', 'answers get lost', 'fine', 'fine', 'fine']);
      story.push(what);
      disk.mode.fails = what === 'device fails' ? () => chance(0.5) : what === 'device reads fail' ? call => call === 'get' : () => false;
      disk.mode.slow = what === 'device is slow' ? pick([50, 300, 2_000]) : 0;
      disk.mode.odd = what === 'device is odd' ? () => (chance(0.4) ? pick(['lost', 'mute', 'unheard', false]) : undefined) : () => undefined;
      Object.assign(store.mode, { fails: what === 'store fails', slow: what === 'store is slow' ? 700 : 0, forgets: what === 'answers get lost' });
    },
  };
  const names = ['type', 'type', 'type', 'clear', 'clear', 'blur', 'blur', 'blur', 'save', 'save', 'pageSave', 'copy', 'leave', 'open', 'open', 'cut', 'reconnect', 'reconnect', 'stubborn', 'erase', 'erase', 'undo', 'undo', 'redo', 'suggest', 'suggest', 'review', 'review', 'drop', 'drop', 'refresh', 'force', 'keep', 'discard', 'discard', 'others', 'news', 'news', 'anew', 'answer', 'answer', 'answer', 'saveAll', 'saveAll', 'bringBack', 'crash', 'crash', 'wake', 'close', 'answered', 'trouble'];
  for (let i = 0; i < 50; i++) {
    const home = pick(homes);
    const step = pick(names);
    story.push(homes.length > 1 ? `${step}${homes.indexOf(home)}` : step);
    await steps[step](home);
    await settle();
    await look();
    for (const each of homes) for (const page of connected(each)) if (chance(0.7)) page.arrive(pick([1, 2, Infinity]));
    await pass(pick([0, 0, 10, 300, 1_600, 5_000]));
    await look();
    if (failure) throw failure;
  }

  // All is well again: the pages are heard, their words go on, and everything is saved or copied.
  for (const { disk } of homes) {
    Object.assign(disk.mode, { fails: () => false, slow: 0, odd: () => undefined });
    disk.answer();
  }
  Object.assign(store.mode, { fails: false, slow: 0, forgets: false });
  const deliver = async (home, ms) => {
    for (let i = 0; i < 5; i++) {
      for (const page of connected(home)) page.arrive();
      await pass(ms / 5);
    }
  };
  await pass(120_000);
  for (let round = 0; round < 4; round++)
    for (const home of homes) {
      const { source, pages } = home;
      if (home.left.length || !connected(home).length) openPage(home);
      for (const page of pages) {
        page.cannot = false;
        if (!page.end && !page.isGone) page.connect(home.sources);
        page.blur();
      }
      await deliver(home, 20_000);
      const [draft] = waitingOf(source, 'unread-draft');
      if (draft) {
        void source.save();
        await deliver(home, 5_000);
        void source.answerUnreadDraft(draft.id, 'bring-back');
      }
      await deliver(home, 5_000);
      source.answerAllSuggestions('accept');
      const [conflict] = waitingOf(source, 'conflict');
      if (conflict) void source.answerConflict(conflict.id, 'copy');
      await deliver(home, 5_000);
      void source.save();
      await deliver(home, 5_000);
      const [another] = waitingOf(source, 'conflict');
      if (another) void source.answerConflict(another.id, 'copy');
      await deliver(home, 5_000);
    }
  letGoOfRefused();
  if (failure) throw failure;
  for (const home of homes) {
    let result;
    void home.sources.saveAll().then(all => { result = all; });
    await deliver(home, 5_000);
    assert.deepEqual(result, { status: 'safe' }, where());
    const { saveStatus, unsaved } = home.source.getState();
    assert.deepEqual([saveStatus, unsaved], ['saved', 'none'], where());
  }
  const all = new Set([store.file.text, ...copies].flatMap(wordsOf));
  for (const words of owed) assert.ok(all.has(words), `"${words}" is gone: ${where()}`);
  return owed.size;
}

it('what a page shows is stored when that is said, and is never lost on the way', async () => {
  let kept = 0;
  const [from, count] = [Number(process.env.FROM ?? 1), Number(process.env.LIVES ?? 300)];
  for (let seed = from; seed < from + count; seed++) kept += await life(seed);
  assert.ok(kept > count, `${kept} words were at stake`);
});

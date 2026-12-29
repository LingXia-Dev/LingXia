/**
 * Whatever happens while a person types — storage and saves that fail or take their time, someone else's version,
 * a second window, Markdown half typed, pictures on their way, pages and the app cut off at any moment — each word and
 * each address is in the document, in what the device or a file keeps, or in what the person is shown. Seeded, so a
 * failure names the run that shows it again.
 */
import { after, before, describe, it, mock } from 'node:test';
import assert from 'node:assert/strict';

import { registry, oldBadge, tasks, moveTasks, keepsTicks } from '../testing/tasks.mjs';
import { createDocument, heading, image, list, listItem, paragraph, plainText, table, upgradeDocument } from '../schema/internal.ts';
import { wait } from '../testing/clock.mjs';
import { createJinshuSources } from './index.ts';
import { agentAs, answerAside, applyBatch, asideOf, conflictOf, restoredOf, saveRequestOf, serveOn } from '../testing/source.mjs';

const RUNS = Number(process.env.JINSHU_SAVING_RUNS ?? 240);
const FROM = Number(process.env.JINSHU_SAVING_FROM ?? 1);
const STEPS = 60;
const PERSON = { kind: 'person', id: 'local' };

const randomOf = seed => () => {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};

/**
 * One person's document over a run of steps; `log` is what happened. The pages are the truth: each has the words the
 * person sees in its field, its Markdown and its notices, and what it tells of them arrives late, or never.
 */
async function live(seed) {
  const random = randomOf(seed);
  // The ids and revisions of a run are its own as well.
  Math.random = randomOf(~seed);
  const chance = p => random() < p;
  const pick = list => list[Math.floor(random() * list.length)];
  const format = seed % 2 ? 'json' : 'markdown';
  const hasStorage = seed % 5 !== 0;
  const log = [];
  const weather = { reads: 0, writes: 0, saves: 0, isSlow: false, mail: 0, isLocked: false, isGone: false, isDeaf: false, hangs: false };
  const lag = async () => void (weather.isSlow && (await wait(Math.floor(random() * 400))));
  /** What was not as it has to be. */
  const faults = [];
  const fault = (what, ...about) => void faults.push([what, ...about.flat()].join(' '));

  const device = new Map();
  // A write under way as the app dies lands or not; none starts after.
  let run = 0;
  /** Those with no answer yet: what each does, once. */
  let pending = [];
  /** Who waits for a device that does not answer. */
  let unheard = [];
  const answered = () => (weather.isDeaf ? new Promise(resolve => unheard.push(resolve)) : lag());
  const hear = () => unheard.splice(0).forEach(go => go());
  const changing = async (mine, change) => {
    let isDone = false;
    const write = () => {
      if (!isDone) change();
      isDone = true;
    };
    const isFailing = chance(weather.writes);
    if (mine === run && !isFailing) pending.push(write);
    // Never there, or there and not a word of it.
    if (weather.isDeaf && chance(0.5)) await answered();
    else await lag();
    if (mine !== run) return;
    if (isFailing) throw new Error('cannot write');
    write();
    await answered();
    pending = pending.filter(each => each !== write);
  };
  const storageOf = mine => ({
    get: async k => {
      await lag();
      if (chance(weather.reads)) throw new Error('cannot read');
      return structuredClone(device.get(k));
    },
    set: (k, v) => {
      const value = structuredClone(v);
      return changing(mine, () => device.set(k, value));
    },
    delete: k => changing(mine, () => device.delete(k)),
  });

  const textOf = value => JSON.stringify(value) ?? '';
  const wordsIn = value => new Set(textOf(value).match(/\bW\d+X/g));
  const [FIRST, SECOND] = ['[Report][L1X]', '[Report][L2X]'];
  const first = createDocument({ title: 'Plan', blocks: [...['One.', 'Two.', 'Three.'].map((text, i) => paragraph(text, { id: `p${i}` })), heading(2, 'Part 0', { id: 'h' }), paragraph('Under it.', { id: 'q' }), oldBadge(), tasks(), list('ordered', [listItem('Next')])] });
  const details = [
    ['[Gate](https://park.example "West")', 'West', 'link title'],
    ['~~~js path=main.js\nrun()\n~~~', 'main.js', 'fence info'],
    ['| Name |\n| --- |\n| Gate | North |', 'North', 'extra cell'],
    ['<!-- Staff -->', 'Staff', 'comment'],
    ['---\nteam: Sales\n---', 'Sales', 'front matter'],
  ];
  const [extraFile, value, part] = pick(details);
  const stored = { version: 1, isReadOnly: false, ...(format === 'json' ? { doc: first } : { text: `${extraFile}\n\nOne.\n\nTwo.\n\nThree.\n\nSee [map](https://a.example/ "Map") and [list][r].\n\n${FIRST} ${SECOND}\n\n## Part 0\n\nUnder it.\n\n- [x] Done\n- [ ] Later\n\n1. Next\n\n[r]: https://a.example/base "List"\n[L1X]: https://a.example/plan\n[L2X]: https://a.example/plan\n` }) };
  const read = () => ({ version: `v${stored.version}`, ...(stored.isReadOnly ? { readOnly: true } : {}), ...(format === 'json' ? { doc: structuredClone(stored.doc) } : { text: stored.text }) });
  /** Every file ever written, each with what it was written as. */
  const files = [{ as: 'stored', text: textOf(read()) }];
  const filed = () => files.map(({ text }) => text).join('\n');
  const write = ({ doc, text }, as) => {
    if (format === 'json') stored.doc = structuredClone(doc);
    else stored.text = text;
    stored.version += 1;
    files.push({ as, text: format === 'json' ? textOf(doc) : text });
  };

  let documents;
  let source;
  /** An agent that names no revision, and by id what it was last shown of each block. */
  let [reader, seen] = [];
  let pages = [];
  let made = 0;
  /** The person went on with a draft that was restored. */
  let isApproved = true;
  /** The conflicts being answered. */
  const answering = new Set();
  // Words the person typed and did not let go of; in capitals, which no id has. Those that reached Logic are `told`.
  const words = new Set(format === 'markdown' ? [FIRST, SECOND] : []);
  const told = new Set(words);
  /** Those typed where `beforeApply` may have a say. */
  const ruled = new Set();
  /** Another document takes the place of this one: a copy asked for before that has all of this one the same, a save what is there then. */
  const replace = () => {
    for (const each of asked) each.isReplaced = true;
  };
  const letGo = (value, why) => {
    const text = textOf(value);
    for (const word of words) if (text.includes(word)) (words.delete(word), asked.forEach(each => !(each.isReplaced && each.as === 'copy' && told.has(word)) && each.went.add(word)), log.push(`  lets go of ${word}: ${why}`));
  };
  const current = () => textOf([source.getState().doc, source.file()]);
  /** What the person sees on pages as part of the document. */
  const onPages = () => textOf(pages.map(page => [page.field, page.source?.text, [...page.sent.values()]]));
  /** Markdown whose page is gone: the next editor shows it. */
  let adrift = [];
  const shown = () => textOf([current(), onPages(), pages.map(page => [...page.lost.values()]), source.getState().waiting, source.getState().unsaved === 'none' ? [] : adrift]);
  const agreeing = (act, why) => {
    const before = current();
    act();
    const now = current();
    for (const word of words) if (before.includes(word) && !now.includes(word)) letGo(word, why);
  };

  /** Stored words someone else took out of the file. */
  const takenOut = new Set();
  /** The document changed under Markdown that was typed: put together, a link may go by its address, or by another label of it. */
  let isMerged = false;
  const has = (text, word) => text.includes(word) || (isMerged && word.startsWith('[Report]') && /\[Report\][[(]/.test(text));
  /** By block, the file the person last chose for its picture; by file, what came of its upload. */
  const chosen = new Map();
  const uploads = new Map();
  const replacing = new Map();
  const silent = new Set();
  /** How often each is under way: asked for again, the first may still come. */
  const tries = new Map();
  let begun;
  /** Those whose upload the device could not be told of before a restart. */
  const forgotten = new Set();
  const fileIn = src => /F(\d+)X/.exec(src ?? '')?.[0];
  const pictures = () => source.getState().doc.blocks.filter(({ type }) => type === 'image');
  // A file still on its way to a block stays the one chosen for it.
  const asShown = () => {
    given.clear();
    if (source) pictures().forEach(({ id, src }) => uploads.get(chosen.get(id)) !== 'under way' && chosen.set(id, fileIn(src)));
  };
  /** By block, the address the person gave its picture by hand, and what was made before. */
  const given = new Map();
  /** By block, the address its picture had when last looked at: a file that came for it takes its place. */
  const addresses = new Map();
  const settleAddresses = () => {
    // A block that is brought back shows what it did then.
    const here = new Set(pictures().map(({ id }) => id));
    for (const id of chosen.keys()) if (!here.has(id)) chosen.delete(id);
    for (const { id, src } of pictures()) {
      if (fileIn(src) && !fileIn(addresses.get(id))) letGo(addresses.get(id), 'a file chosen after it');
      addresses.set(id, src);
    }
  };
  /** Told that the file chosen for a block is not there: not uploaded, or kept beside what the block shows. */
  const isAsked = id => source.getState().waiting.some(item => (item.kind === 'failed-upload' ? item.id === id : chosen.get(id) !== undefined && textOf(item).includes(`up.example/${chosen.get(id)}.`)));

  const picking = [];
  const inFlight = new Map();
  let loads = 0;
  const reordered = (_, v) => v && typeof v === 'object' && !Array.isArray(v) ? Object.fromEntries(Object.entries(v).reverse()) : v;
  const optionsFor = mine => () => ({
    format, registry,
    ...(hasStorage ? { storage: storageOf(mine) } : {}),
    saveMode: seed % 3 ? 'manual' : 'auto',
    beforeApply: op => (weather.isLocked && op.op === 'text' && op.target.blockId === source?.getState().doc.blocks[0].id ? { accept: false, message: 'Locked' } : { accept: true }),
    load: async () => {
      await lag();
      if (weather.isGone) throw Object.assign(new Error('gone'), { code: 'E_NOT_FOUND' });
      const result = read();
      if (++loads % 2 === 0) {
        if (result.doc) result.doc = JSON.parse(textOf(result.doc), reordered);
        else result.text = result.text.replace(/\r?\n/g, '\r\n');
      }
      return result;
    },
    getVersion: async () => (await lag(), weather.isGone ? { missing: 'not-found' } : { version: `v${stored.version}`, ...(stored.isReadOnly ? { readOnly: true } : {}) }),
    save: async request => {
      if (mine === run && source) {
        const open = conflictOf(source);
        if (source.getState().readOnly) fault('written although it is read-only');
        if (source.getState().missing) fault('written although the file is missing');
        if (open && !answering.has(open.id)) fault('written while a conflict waits');
        if (restoredOf(source) && !isApproved) fault('a restored draft is saved unasked');
        if (weather.isLocked) for (const word of ruled) if (words.has(word) && !source.file().includes(word) && !textOf(source.getState().doc).includes(word) && request.text.includes(word)) fault('written past a rule:', word);
      }
      await lag();
      if (chance(weather.saves) || mine !== run) throw new Error('offline');
      const { version, readOnly: _, ...remote } = read();
      if (weather.isGone) return { status: 'missing' };
      if (request.baseVersion !== version) return { status: 'conflict', remoteVersion: version, ...(remote.doc ? { remoteDoc: remote.doc } : { remoteText: remote.text }) };
      write(request, 'saved');
      return { status: 'saved', version: `v${stored.version}` };
    },
    saveAs: async ({ doc, text }) => {
      await lag();
      if (chance(0.2) || mine !== run) return { status: 'canceled' };
      files.push({ as: 'copy', text: format === 'json' ? textOf(doc) : text });
      return { status: 'saved' };
    },
    media: {
      pick: async () => picking.shift() ?? null,
      upload: async file => {
        if (inFlight.has(file.name)) return inFlight.get(file.name);
        const name = fileIn(file.name);
        uploads.set((begun = name), 'under way');
        tries.set(name, (tries.get(name) ?? 0) + 1);
        if (weather.hangs && chance(0.5)) return new Promise(() => {});
        const ms = pick([10, 700, 30_000]);
        // Asked about meanwhile, as one that hangs is.
        if (ms > 10_000) silent.add(name);
        await wait(ms);
        const isUp = !chance(0.5) && mine === run;
        tries.set(name, tries.get(name) - 1);
        uploads.set(name, tries.get(name) > 0 ? 'under way' : isUp ? 'up' : 'failed');
        if (!isUp) throw new Error('offline');
        return { src: `https://up.example/${name}.png` };
      },
    },
  });

  /** A save or copy that says it is done has every word and picture that was on any page when it was asked for. */
  const asked = new Set();
  const writes = async (as, ask, isDone, setApart = () => '') => {
    const [mine, from] = [run, files.length];
    const cannot = () => as === 'saved' && (weather.isGone ? 'the file is gone' : source.getState().readOnly && 'it is read-only');
    const could = cannot();
    const [seen, ever] = [[current(), onPages()].join('\n'), filed()];
    const own = textOf([current(), pages.map(page => [page.field, [...page.sent.values()]])]);
    // What the pages show as taken out, and Logic has.
    const cleared = [...wordsIn(pages.map(page => page.cleared))].filter(word => own.includes(word) || ever.includes(word));
    const wanted = [...words].filter(word => seen.includes(word) && (own.includes(word) || !ever.includes(word)));
    const shots = [...chosen].filter(([id]) => !isAsked(id) && pictures().some(each => each.id === id));
    const since = Date.now();
    const asking = { as, since, went: new Set() };
    asked.add(asking);
    const result = await ask().finally(() => asked.delete(asking));
    if (mine !== run || !isDone(result)) return;
    settleAddresses();
    if (could && could === cannot()) fault('saved, although', could);
    const [text = textOf(read())] = files.slice(from).filter(file => file.as === as).map(file => file.text).slice(-1);
    // A copy made of it meanwhile, before the person went over to theirs, has them.
    const others = textOf(files.slice(from).filter(file => file.as === 'copy').map(file => file.text));
    // What a page did not send before the document went is on that page still.
    const isLeft = word => asking.isReplaced && textOf([onPages(), source.getState().waiting, pages.map(page => [...page.lost.values()])]).includes(word);
    const left = wanted.filter(word => (words.has(word) || (asking.isReplaced && as === 'copy')) && !asking.went.has(word) && !isLeft(word) && !setApart().includes(word) && !has(text, word) && !others.includes(word) && !(ever.includes(word) && takenOut.has(word)));
    if (left.length > 0) fault(`${as}, it says, without`, left);
    const mixed = as === 'copy' && (text.match(/other\d+/g) ?? []).filter(word => !seen.includes(word) && asking.isReplaced);
    if (mixed.length > 0) fault('the copy has what came after it was asked for:', mixed);
    const back = cleared.filter(word => has(text, word));
    if (back.length > 0) fault(`${as}, it says, with what its page shows as taken out:`, back);
    for (const [id, name] of shots) {
      const block = pictures().find(each => each.id === id);
      if (block && chosen.get(id) === name && uploads.get(name) === 'up' && !silent.has(name) && !forgotten.has(name) && !isAsked(id) && !text.includes(`up.example/${name}`)) fault(`${as}, it says, without the picture`, name);
    }
    const untold = source.getState().draftError?.doing === 'reading' ? [] : pictures().filter(({ id, src }) => src.startsWith('lx://temp/') && !isAsked(id) && uploads.get(chosen.get(id)) !== 'under way' && !forgotten.has(fileIn(src)) && text.includes(src));
    if (untold.length > 0) fault(`${as} with a path of this session, and nobody is told:`, untold.map(({ id, src }) => `${id} ${src}`));
  };

  /** What an agent that asked to save is told, once a file has what it asked for. */
  let request;
  /** What an agent is writing, or has read to write for later, and the heading its place was under then. */
  let [streaming, noted] = [];
  const partOf = id => {
    const { blocks } = source.getState().doc;
    const at = blocks.findIndex(block => block.id === id);
    return plainText(blocks.slice(0, at + 1).findLast(block => block.type === 'heading')?.runs ?? []);
  };
  /** What an agent wrote by itself is where it was meant to be: under the heading as it read it, or as it wrote it since. */
  const landed = (res, mark, { part, asRead }) => {
    if (res.status !== 'applied') return;
    const { blocks } = source.getState().doc;
    const at = blocks.findIndex(block => block.runs && plainText(block.runs) === mark);
    if (at < 0) return;
    const over = blocks.slice(0, at).findLast(block => block.type === 'heading');
    const said = pages.find(({ field }) => field && field.id === over?.id && field.told !== undefined)?.field.told ?? partOf(blocks[at].id);
    if (![part, asRead].includes(said)) fault(`${mark} was for "${part}", and an agent put it under "${said}"`);
  };
  const place = () => {
    const { id } = pick(source.getState().doc.blocks);
    return { id, part: partOf(id), asRead: partOf(id), revision: source.getState().revision };
  };
  const asker = () => agentAs(source, { kind: 'agent', id: 'asker' });

  /** The editor as Logic knows it: one field, the words typed there, and those that came back. */
  function openPage() {
    let settle;
    const page = { field: null, source: null, cleared: new Map(), lost: new Map(), sent: new Map(), aside: undefined, isOpen: true, answers: new Map(), isLeaving: false, isHung: false, revision: 0, mail: [], handlers: new Set() };
    const deliver = msg => {
      for (const word of words) if (textOf(msg).includes(word)) told.add(word);
      if (msg.t === 'typing') page.saysTyping = msg.typed ? 'words' : 'something';
      if (msg.t === 'flushed' && !msg.isHeld) page.saysTyping = undefined;
      if (msg.t === 'ops' && page.saysTyping === 'words') page.saysTyping = undefined;
      [...page.handlers].forEach(on => on(msg));
    };
    const carry = async () => {
      while (page.mail.length > 0) {
        page.isStuck = page.isHung;
        await wait(page.isHung ? 60_000 : Math.floor(random() * weather.mail));
        if (!page.isOpen) return;
        page.mail[0]();
        page.mail.shift();
      }
    };
    /** Sends `msg`, in order; `around` does it as it arrives. */
    const post = (msg, around = go => go()) => {
      const arrive = () => around(() => deliver(msg));
      if (page.mail.length === 0 && weather.mail === 0 && !page.isHung) return arrive();
      page.mail.push(arrive);
      if (page.mail.length === 1) void carry();
    };
    const sayTyped = () => {
      const { field } = page;
      post({ t: 'typing', typed: { base: field.base, ops: field.ops } }, go => {
        field.told = field.text;
        go();
      });
    };
    const lose = id => {
      const text = page.sent.get(id);
      page.lost.set(id, text);
      post({ t: 'lost', id, text: { blocks: [paragraph(text, { id: `l${made++}` })] } });
    };
    Object.assign(page, {
      post,
      commit() {
        const { field } = page;
        if (!field) return;
        const batchId = `b${made++}`;
        page.sent.set(batchId, textOf(field.ops));
        if (page.cleared.has('')) page.cleared.set(batchId, page.cleared.get(''));
        page.cleared.delete('');
        page.field = null;
        isApproved = true;
        post({ t: 'ops', batch: { batchId, origin: PERSON, base: field.base, ops: field.ops, mode: 'direct' } });
        post({ t: 'flushed' });
      },
      type() {
        const { doc } = source.getState();
        // Of its own text on its way Logic knows nothing yet, so it types elsewhere meanwhile.
        const block = pick(doc.blocks.filter(b => b.type === 'paragraph' && ![...page.sent.values()].some(text => text.includes(`"${b.id}"`))));
        if (!page.field && !block) return;
        const word = `W${made++}X`;
        if (!page.field) post({ t: 'focus', blockIds: [block.id] });
        // Beside links only at the start: over the whole field it would take them out.
        const field = page.field ?? { base: page.revision, id: block.id, text: block.runs.some(run => run.link) ? '' : plainText(block.runs) };
        if (field.id === doc.blocks[0].id) ruled.add(word);
        // The whole field over what it said: written where someone else has been, it would take their words.
        field.length ??= field.text.length;
        field.text = `${word} ${field.text}`;
        field.word = word;
        field.ops = [{ op: 'text', target: { blockId: field.id }, from: 0, to: field.length, insert: [{ text: field.text }] }];
        const isFirst = !page.field;
        page.field = field;
        words.add(word);
        isApproved = true;
        log.push(`types ${word} in ${field.id}`);
        if (isFirst && chance(0.2)) {
          post({ t: 'typing' });
          void wait(500).then(() => page.field === field && page.isOpen && sayTyped());
        } else sayTyped();
      },
      /** Types another name for a part, in the field. */
      rename(block, name, op) {
        if (page.field || page.source || page.sent.size > 0) return;
        post({ t: 'focus', blockIds: [block.id] });
        page.field = { base: page.revision, id: block.id, text: name, length: op.to, ops: [op] };
        isApproved = true;
        log.push(`types ${name} in ${block.id}`);
        sayTyped();
      },
      /** Takes all the words out of a line, in the field. */
      clear() {
        const { doc } = source.getState();
        const block = page.sent.size === 0 && pick(doc.blocks.filter(b => b.type === 'paragraph' && b.runs.every(run => !run.link) && plainText(b.runs)));
        if (!block || page.field || page.source) return;
        const text = plainText(block.runs);
        post({ t: 'focus', blockIds: [block.id] });
        page.cleared.set('', text);
        page.field = { base: page.revision, id: block.id, text: '', length: text.length, ops: [{ op: 'text', target: { blockId: block.id }, from: 0, to: text.length, insert: [] }] };
        isApproved = true;
        log.push(`takes all out of ${block.id}: ${text}`);
        letGo(text, 'taken out of its line');
        sayTyped();
      },
      /** Takes the first of two links to one address out of its line, in the field. */
      unlink() {
        const block = page.sent.size === 0 && source.getState().doc.blocks.find(b => b.type === 'paragraph' && plainText(b.runs) === 'Report Report');
        if (!block || page.field || page.source || !source.file().includes(FIRST) || !words.has(FIRST)) return;
        letGo(FIRST, 'taken out');
        post({ t: 'focus', blockIds: [block.id] });
        page.field = { base: page.revision, id: block.id, text: 'Report', word: SECOND, ops: [{ op: 'text', target: { blockId: block.id }, from: 0, to: 7, insert: [] }] };
        isApproved = true;
        log.push(`takes ${FIRST} out`);
        sayTyped();
      },
      openMarkdown() {
        page.commit();
        post({ t: 'source', action: 'open' });
      },
      writeMarkdown(detail = false) {
        const it = page.source;
        const word = `W${made++}X`;
        const swap = (find, by) => {
          const [was] = find.exec(it.text) ?? [];
          if (was === undefined) return false;
          letGo(was, 'written over');
          it.text = it.text.replace(find, by);
          return true;
        };
        const changeDetail = () => format === 'markdown' && swap(new RegExp(value.replace('.', '[.]'), 'u'), word) && part;
        const did = detail ? changeDetail() : pick([
          changeDetail,
          () => swap(/(?<=\n\[r\]: )\S+/, `https://a.example/${word}`) && 'an address',
          () => swap(/(?<=\n\[r\]: \S+ )"[^"]*"/, `"${word}"`) && 'the title of a definition',
          () => swap(/(?<=\[map\]\(\S+ )"[^"]*"/, `"${word}"`) && 'the title of a link',
          () => ((it.text = `${it.text.trimEnd()}\n\n${word}\n`), 'a paragraph'),
          // JSON has no place for it.
          () => format === 'json' && ((it.text = `${it.text.trimEnd()}\n\n[Guide](https://a.example "${word}")\n`), 'the title of a new link'),
        ])();
        if (!did) return;
        words.add(word);
        [it.isTyped, it.edits, it.answer, isApproved] = [true, it.edits + 1, undefined, true];
        log.push(`writes ${word} as Markdown: ${did}`);
        page.tellMarkdown();
      },
      tellMarkdown() {
        const it = page.source;
        const { session, id, text } = it;
        it.onItsWay = (it.onItsWay ?? 0) + 1;
        post({ t: 'source', action: 'write', session, sections: [{ id, text, glue: '' }], order: [id] }, go => {
          it.onItsWay -= 1;
          go();
        });
      },
      apply(includeStopped = false) {
        Object.assign(page.source, { applied: page.source.edits, ask: made++ });
        log.push(`  applies it${includeStopped ? ' anyway' : ''}`);
        if (includeStopped && format === 'json') letGo(page.source.text.match(/(?<=\(\S+ )"[^"]*"/g), 'given up for the rest');
        post({ t: 'source', action: 'apply', ask: page.source.ask, ...(includeStopped ? { includeStopped } : {}) }, go => {
          const was = current();
          if (includeStopped) (given.clear(), agreeing(go, 'the Markdown applied anyway'));
          else go();
          // Text an earlier run left as well: put in by the person, it is an edit of theirs.
          if (current() !== was) isApproved = true;
        });
      },
      leaveMarkdown() {
        if (page.source.isTyped) letGo(page.source.text, 'the Markdown dropped');
        page.source = null;
        post({ t: 'source', action: 'close' });
      },
      dismiss() {
        const [id] = page.lost.keys();
        letGo(page.lost.get(id), 'its notice dismissed');
        page.lost.delete(id);
        post({ t: 'lost', id });
      },
      /** Leaves in order: what is typed goes ahead of it. */
      leave() {
        page.isLeaving = true;
        page.commit();
        // What an earlier run left stays as it is.
        if (page.source?.isTyped && page.source.edits > 0) page.apply();
        post(null, () => page.close());
      },
      close() {
        page.isOpen = false;
        isCutShort ||= page.mail.length > 0;
        pages = pages.filter(other => other !== page);
        // Who asked is gone.
        for (const answer of page.answers.values()) answer(false);
        // What it could not say any more is gone with it, half a second's typing as a rule.
        for (const word of [...words]) if (!told.has(word) && !onPages().includes(word)) letGo(word, 'never told');
        if (page.source?.isTyped) adrift.push(page.source.text);
        settle({});
      },
    });
    const closed = new Promise(resolve => (settle = resolve));
    pages.push(page);
    serveOn(source, { doc: 'd', role: 'editor' }, {
      closed,
      onData: on => (page.handlers.add(on), () => page.handlers.delete(on)),
      send(msg) {
        if (!page.isOpen) return;
        if (msg.t === 'refused' && msg.action === 'pick') {
          page.refused = (page.refused ?? 0) + 1;
          // A failed replacement whose old address changed is reported to the page that chose it.
          const failed = pictures().filter(({ id, src }) => {
            const name = chosen.get(id);
            return replacing.get(name) === page && uploads.get(name) === 'failed' && given.get(id)?.word === src.split('/').pop();
          });
          if (failed.length === 1) chosen.delete(failed[0].id);
        }
        if (msg.t === 'snapshot' || msg.t === 'delta' || msg.t === 'ack') page.revision = Math.max(page.revision, msg.revision);
        if (msg.t === 'ack' || msg.t === 'reject') page.cleared.delete(msg.batchId);
        if (msg.t === 'ack') page.sent.delete(msg.batchId);
        else if (msg.t === 'waiting') page.aside = msg.items.find(({ kind }) => kind === 'displaced-edit' || kind === 'aside-draft');
        else if (msg.t === 'reject') {
          lose(msg.batchId);
          page.sent.delete(msg.batchId);
        } else if (msg.t === 'source' && msg.answer === 'open') {
          const text = msg.sections.map(({ text, glue = '' }) => text + glue).join('');
          // What is typed here is newer.
          if (page.source?.isTyped && (!msg.discarded || page.source.onItsWay > 0)) return;
          page.commit();
          page.source = { ask: undefined, session: msg.session, id: msg.sections[0].id, text, isTyped: msg.unfinished === true, edits: 0, answer: msg.stopped ? 'stopped' : undefined };
          adrift = adrift.filter(each => each !== text);
        } else if (msg.t === 'source' && page.source) {
          if (msg.answer === 'changed' && !page.source.isTyped) Object.assign(page.source, { session: msg.session, id: msg.sections[0].id, text: msg.sections.map(({ text, glue = '' }) => text + glue).join('') });
          else if (msg.answer === 'stopped') page.source.answer = 'stopped';
          else if (msg.answer === 'applied' || msg.answer === 'unchanged') {
            if (msg.ask !== page.source.ask || (page.source.applied ?? 0) !== page.source.edits) return;
            page.source.isTyped = false;
            page.leaveMarkdown();
          }
        } else if (msg.t === 'save-result') page.answers.get(msg.requestId)?.(msg.ok);
        else if (msg.t === 'flush') {
          const answer = () => {
            const isHeld = page.field !== null && chance(0.1);
            // What an earlier run left is known there.
            if (page.source?.isTyped) page.source.edits > 0 && page.tellMarkdown();
            else if (!isHeld) page.commit();
            post({ t: 'flushed', ask: msg.ask, ...(isHeld && page.field ? { isHeld: true } : {}) });
          };
          setImmediate(answer);
        }
      },
    });
    return page;
  }
  const there = (isFit = () => true) => pick(pages.filter(page => !page.isLeaving && isFit(page)));

  let restoredAt;
  /** A page is gone with something it had not told. */
  let isCutShort = false;
  // What went with a restored draft given up; it may not come back by itself.
  const dropped = new Set();
  async function start() {
    run += 1;
    chosen.clear();
    for (const page of pages) page.isOpen = false;
    [pages, adrift, request, isApproved, isCutShort] = [[], [], undefined, false, false];
    answering.clear();
    [streaming, noted] = [undefined, undefined];
    source = undefined;
    documents = createJinshuSources(optionsFor(run));
    source = await documents.open('d');
    [reader, seen] = [source.agent({ id: 'reader' }), new Map()];
    openPage();
    restoredAt = source.getState().revision;
    if (!weather.isSlow && !weather.reads && source.getState().baseVersion === read().version) {
      const count = loads;
      await source.refresh();
      if (loads !== count) fault('read the whole file at the same version');
    }
    if (format === 'markdown' && dropped.size > 0) pages[0].post({ t: 'source', action: 'open' });
    const back = textOf([current(), pages[0].source?.text]);
    for (const word of dropped) if (back.includes(word) && !textOf(read()).includes(word)) fault('back by itself:', word);
    asShown();
  }
  const edit = (page, op, around) => {
    isApproved = true;
    page.post({ t: 'ops', batch: { batchId: `b${made++}`, origin: PERSON, base: page.revision, ops: [op], mode: 'direct' } }, around);
  };
  const isSaved = ({ status }) => status === 'saved';
  const isSettled = ({ status }) => status === 'settled';

  /** A picture is the same once its file is uploaded. */
  const asRead = block => textOf(block.type === 'image' ? { ...block, src: fileIn(block.src) ?? block.src } : block);
  const steps = {
    type: [8, () => there(page => !page.source)?.type()],
    'moves the block being typed in': [1, () => {
      const page = there(each => each.field);
      if (!page) return;
      // Its words are no longer in the block the rule is about.
      for (const word of wordsIn(page.field.text)) ruled.delete(word);
      edit(page, { op: 'move', id: page.field.id, to: { end: 'doc' } });
    }],
    'clears a line': [1, () => there()?.clear()],
    ...(format === 'markdown' ? { 'takes a link out': [1, () => there()?.unlink()] } : {}),
    ...{
      'opens Markdown': [2, () => there(page => !page.source)?.openMarkdown()],
      'writes Markdown': [5, () => {
        const page = there(each => each.source);
        if (page) page.writeMarkdown();
        else there()?.openMarkdown();
      }],
      'is done with Markdown': [3, () => {
        const page = there(each => each.source);
        if (!page) return;
        if (page.source.answer !== 'stopped') page.apply();
        else if (chance(0.5)) page.apply(true);
        else page.leaveMarkdown();
      }],
    },
    commit: [4, () => there(page => page.field)?.commit()],
    'adds a picture': [2, () => {
      const page = there();
      const name = `F${made++}X`;
      page?.post({ t: 'media', action: 'files', files: [{ name: `${name}.png`, path: `lx://temp/${name}`, type: 'image/png', size: 24 }], at: { end: 'doc' } }, go => {
        go();
        const block = pictures().find(({ src }) => src === `lx://temp/${name}`);
        if (block) (chosen.set(block.id, name), (isApproved = true));
      });
    }],
    'two choices return in reverse order': [2, async () => {
      const picture = pick(pictures().filter(({ id, src }) => !given.has(id) && !src.includes('W') && uploads.get(chosen.get(id)) !== 'under way'));
      const page = there(each => !each.isHung && !each.mail.length);
      if (!picture || !page || weather.mail || source.getState().readOnly) return;
      const names = [`F${made++}X`, `F${made++}X`];
      const before = page.refused;
      const upload = chance(0.5);
      const choices = [];
      for (const name of names) {
        const { promise, resolve } = Promise.withResolvers();
        choices.push(() => resolve({ src: `https://up.example/${name}.png` }));
        if (upload) inFlight.set(name, promise);
        picking.push(upload ? { file: { name, path: 'lx://temp/' + name, size: 1, type: 'image/png' } } : promise);
        page.post({ t: 'media', action: 'pick', replacingId: picture.id, kind: 'image' });
        await wait(0);
      }
      isApproved = true;
      chosen.set(picture.id, names[1]);
      for (const give of choices.reverse()) {
        give();
        await wait(0);
      }
      if (page.refused !== before) fault('a second choice was called a failure');
      if (pictures().some(({ id, src }) => id === picture.id && fileIn(src) === names[0])) fault('the earlier choice replaced the later one');
    }],
    'replaces a picture': [2, () => {
      const [page, picture] = [there(), pick(pictures())];
      const name = `F${made++}X`;
      if (picture) page?.post({ t: 'media', action: 'files', files: [{ name: `${name}.png`, path: `lx://temp/${name}`, type: 'image/png', size: 24 }], at: { end: 'doc' }, replacingId: picture.id }, go => {
        const isThere = pictures().some(({ id }) => id === picture.id) && !source.getState().readOnly;
        // Taking it tells subscribers before the upload begins.
        if (isThere) (replacing.set(name, page), chosen.set(picture.id, name), uploads.set(name, 'under way'), (isApproved = true));
        go();
      });
    }],
    'gives a picture another address': [2, () => {
      const [page, picture] = [there(), pick(pictures())];
      if (!picture || !page) return;
      const word = `W${made++}X`;
      edit(page, { op: 'update', id: picture.id, attributes: { src: `https://a.example/${word}` } }, go => {
        const was = pictures().find(({ id }) => id === picture.id);
        go();
        if (!pictures().some(({ id, src }) => id === picture.id && src.endsWith(word))) return;
        words.add(word);
        told.add(word);
        letGo(was.src, 'another address given');
        given.set(picture.id, { word, before: Number(word.slice(1, -1)) });
        addresses.set(picture.id, `https://a.example/${word}`);
        // Shown before, it was given up for this; one that takes the place of another was not seen yet.
        if (fileIn(was.src) || uploads.get(chosen.get(picture.id)) !== 'under way') chosen.set(picture.id, undefined);
      });
    }],
    'copies a picture, with words of its own': [2, async () => {
      const [page, picture] = [there(), pick(pictures())];
      if (!picture || !page) return;
      const [id, word] = [`c${made++}`, `W${made++}X`];
      words.add(word);
      page.sent.set(id, word);
      edit(page, { op: 'insert', at: { end: 'doc' }, blocks: [{ ...picture, id, alt: word }] }, go => {
        go();
        page.sent.delete(id);
        const copy = pictures().find(each => each.id === id);
        if (copy) chosen.set(id, fileIn(copy.src));
        else letGo(word, 'refused');
      });
      if (chance(0.3)) edit(page, { op: 'delete', id: picture.id }, go => agreeing(go, 'its block removed'));
      await wait(50);
    }],
    'answers a file not uploaded': [3, () => {
      const item = pick(source.getState().waiting.filter(({ kind }) => kind === 'failed-upload'));
      if (!item) return;
      const isLeft = chance(0.6);
      const before = pictures();
      given.delete(item.id);
      if (isLeft) {
        forgotten.add(fileIn(before.find(({ id }) => id === item.id)?.src));
        letGo(before.find(({ id }) => id === item.id), 'left out');
        isApproved = true;
      }
      begun = undefined;
      void source.answerFailedUpload(item.id, isLeft ? 'leave-out' : 'retry');
      if (begun) chosen.set(item.id, begun);
      if (!isLeft) return;
      const gone = before.filter(({ id }) => !pictures().some(each => each.id === id)).map(({ id }) => id);
      if (gone.some(id => id !== item.id)) fault('left out with another:', gone);
      const block = pictures().find(({ id }) => id === item.id);
      if (block) chosen.set(item.id, fileIn(block.src));
      else chosen.delete(item.id);
    }],
    'removes a block': [1, () => {
      const page = there();
      const { doc } = source.getState();
      if (!page || doc.blocks.length < 3) return;
      const block = pick(doc.blocks);
      if (page.field?.id === block.id) {
        letGo(page.field.ops, 'its block removed');
        page.field = null;
      }
      edit(page, { op: 'delete', id: block.id }, go => {
        const before = current();
        go();
        if (source.getState().doc.blocks.some(({ id }) => id === block.id)) return;
        letGo(block, 'its block removed');
        // The titles of its links went with it; a definition stays.
        for (const word of words) if (before.includes(word) && !current().includes(word)) letGo(word, 'its block removed');
      });
    }],
    undoes: [1, () => {
      if (source.getState().readOnly) return;
      isApproved = true;
      agreeing(() => source.undo(), 'undone');
      // One word of it back is all of it back, though its Markdown may wait for another editor.
      if ([...dropped].some(word => shown().includes(word))) dropped.clear();
      isMerged ||= pages.some(page => page.source);
      asShown();
    }],
    'takes a change back, and the app is cut off': [1, async () => {
      const page = there(each => !each.source && !each.field);
      if (!page || source.getState().saveStatus !== 'saved') return;
      page.type();
      page.commit();
      await wait(pick([1, 50, 700]));
      if (page.isOpen) steps.undoes[1]();
      await wait(pick([1, 50, 700]));
      check();
      await steps['the app is cut off'][1]();
    }],
    'opens a window': [1, () => pages.length < 3 && void openPage()],
    'closes a window': [1, () => there()?.leave()],
    'loses a window': [2, () => there()?.close()],
    'a window hangs': [1, () => {
      const page = there();
      if (!page) return;
      page.isHung = true;
      void wait(30_000).then(() => (page.isHung = false));
    }],
    'dismisses a notice': [1, () => there(page => page.lost.size > 0)?.dismiss()],
    save: [3, () => {
      isApproved = true;
      void writes('saved', () => source.save(), isSaved);
      // A second press.
      if (chance(0.3)) void writes('saved', () => source.save(), isSaved);
    }],
    'saves on a page': [2, () => {
      const page = there();
      if (!page) return;
      isApproved = true;
      const requestId = `r${made++}`;
      page.commit();
      if (page.source?.isTyped) page.apply();
      // Refused before the source heard of the save, they stand in a notice of their page.
      let notices = '';
      void writes('saved', () => {
        page.post({ t: 'save', action: 'save', requestId }, go => {
          notices = textOf([pages.map(({ lost }) => [...lost.values()]), source.getState().waiting]);
          go();
        });
        return new Promise(resolve => page.answers.set(requestId, ok => resolve({ status: ok ? 'saved' : 'not' })));
      }, isSaved, () => notices);
    }],
    'saves anyway': [1, () => {
      isApproved = true;
      void source.save({ skipUnfinishedText: true });
    }],
    'saves a copy': [1, () => void writes('copy', () => source.saveAs(), isSaved)],
    'a file disappears and returns': [2, async () => {
      const state = source.getState();
      if (state.saveStatus !== 'saved' || state.unsaved !== 'none' || state.missing || weather.isSlow || weather.isGone) return;
      weather.isGone = true;
      await source.refresh();
      weather.isGone = false;
      const other = chance(0.5);
      const marker = 'Replacement ' + made++;
      if (other) {
        if (format === 'json') stored.doc = { ...stored.doc, blocks: [...stored.doc.blocks, paragraph(marker)] };
        else stored.text += '\n\n' + marker + '\n';
      }
      if (chance(0.5)) stored.version++;
      const result = await source.refresh({ discardEdits: chance(0.5) });
      if (other && result.status !== 'conflict') fault('replaced the only copy', marker);
      if (!other && result.status === 'conflict' && state.doc === source.getState().doc && textOf(state.doc) === textOf(stored.doc)) fault('asked about identical words');
    }],
    refresh: [2, async () => {
      const mine = run;
      const typed = [...words].filter(word => told.has(word) && onPages().includes(word) && !filed().includes(word));
      const { status } = await source.refresh();
      if (status === 'reloaded') asShown();
      const over = typed.filter(word => pages.some(({ field, isHung }) => field && isHung && textOf(field.ops).includes(word)));
      if (mine === run && status === 'reloaded' && over.length > 0) fault('loaded another version under what is typed:', over);
    }],
    'someone else saves': [1, () => {
      const before = textOf(read());
      const word = `other${made++}`;
      if (format === 'markdown' && stored.text.includes(value) && chance(0.5)) {
        log.push('  changes only the ' + part);
        return write({ text: stored.text.replace(value, word) }, 'theirs');
      }
      // Another name for a part, and nothing else.
      const name = `Part ${made++}`;
      // The same words, and other pictures.
      if (/https:.{0,20}F\d+X/.test(before) && chance(0.5)) return write(format === 'json' ? { doc: { ...stored.doc, blocks: stored.doc.blocks.map(block => (block.type === 'image' ? { ...block, src: `https://b.example/${word}` } : block)) } } : { text: stored.text.replace(/(?<=!\[[^\]]*\]\()[^)\s]+/g, `https://b.example/${word}`) }, 'theirs');
      if (chance(0.3)) return write(format === 'json' ? { doc: { ...stored.doc, blocks: stored.doc.blocks.map(block => (block.type === 'heading' ? { ...block, runs: [{ text: name }] } : block)) } } : { text: stored.text.replace(/(?<=^## )Part \d+/m, name) }, 'theirs');
      write(format === 'json'
        ? { doc: { ...stored.doc, blocks: [...stored.doc.blocks.slice(1), paragraph(word, { id: `o${made}` })] } }
        : { text: `${stored.text.split('\n\n').slice(1).join('\n\n').trim()}\n\n${word}\n` }, 'theirs');
      for (const each of words) if (before.includes(each) && !textOf(read()).includes(each)) takenOut.add(each);
    }],
    'answers a conflict': [3, () => {
      const open = conflictOf(source);
      if (!open || answering.has(open.id)) return;
      const how = pick(['mine', 'mine', 'theirs', 'copy', 'copy', 'copy']);
      log.push(`  ${how}`);
      if (how === 'theirs') {
        // This draft's pictures go with its words, and undo brings both back; only a file still to come for one it had is kept beside.
        for (const { id, src } of pictures()) if (src.startsWith('lx://temp/') || uploads.get(chosen.get(id)) !== 'under way') chosen.delete(id);
        replace();
        letGo(current(), 'theirs taken');
      }
      answering.add(open.id);
      isApproved = true;
      const answer = () => source.answerConflict(open.id, how).finally(() => {
        answering.delete(open.id);
        if (how !== 'mine') asShown();
      });
      void (how === 'theirs' ? answer() : writes(how === 'mine' ? 'saved' : 'copy', answer, isSettled));
    }],
    'answers a restored draft': [2, async () => {
      const question = restoredOf(source);
      if (!question) return;
      isApproved = true;
      if (chance(0.5)) return void source.answerRestoredDraft(question.id, 'keep');
      // All of it goes, unfinished Markdown too, but for what is stored, kept aside or typed since.
      const stays = textOf([read(), source.getState().waiting, pages.map(page => [page.field, [...page.sent.values()], [...page.lost.values()], page.source?.onItsWay > 0 ? page.source.text : '']), filed()]);
      const given = [...words].filter(word => told.has(word) && !stays.includes(word));
      const mine = run;
      replace();
      for (const word of given) letGo(word, 'gone back to the stored version');
      // A copy may have others that the stored version has not.
      const back = textOf([read(), pages.map(page => [page.field, [...page.sent.values()], page.source?.onItsWay > 0 && page.source.text])]);
      for (const word of words) if (!back.includes(word)) takenOut.add(word);
      // Text on its way from a page is news once it is there.
      const coming = textOf(pages.map(page => [page.source?.onItsWay > 0 && page.source.text, page.mail.length > 0 && [page.field, [...page.sent.values()]]]));
      const kept = textOf([read(), filed(), source.getState().waiting]);
      for (const word of words) if (coming.includes(word) && !kept.includes(word)) told.delete(word);
      const { status } = await source.answerRestoredDraft(question.id, 'discard');
      if (mine !== run) return;
      if (status !== 'settled') return void given.forEach(word => words.add(word));
      asShown();
      if (chance(0.4)) {
        const { revision } = source.getState();
        await wait(50);
        if (mine !== run || source.getState().revision !== revision) return;
        source.undo();
        asShown();
        log.push('  and undoes that');
        if (format === 'markdown') openPage();
        await wait(0);
        for (const word of given) if (shown().includes(word)) words.add(word);
        else fault('undoing Discard does not bring back', word);
        return;
      }
      given.forEach(word => dropped.add(word));
      if (chance(0.5)) return wait(50).then(steps['the app is cut off'][1]);
    }],
    'answers words kept aside': [2, () => {
      const page = there(p => p.aside);
      if (!page) return;
      const { aside } = page;
      const answer = pick([...(aside.kind === 'displaced-edit' ? ['insert'] : []), 'save-as', 'discard']);
      // With what its card has no words for, such as the size of a badge.
      if (answer === 'discard') letGo(source.getState().waiting.find(({ id }) => id === aside.id), 'discarded');
      if (answer === 'insert') isApproved = true;
      page.post({ t: 'answer', kind: aside.kind, id: aside.id, answer }, go => {
        go();
        for (const [id, name] of chosen) if (name && textOf(aside).includes(`/${name}.`)) chosen.set(id, fileIn(pictures().find(each => each.id === id)?.src));
      });
    }],
    'loads again': [1, () => {
      const force = chance(0.3);
      if (force) (given.clear(), chosen.clear(), replace(), letGo(current(), 'loaded again'), (isApproved = true));
      void source.refresh({ discardEdits: force }).then(() => (force && replace(), asShown()), () => {});
    }],
    'an agent reads some of it': [2, () => {
      const { doc: { blocks }, revision } = source.getState();
      const [from, to] = [0, 0].map(() => Math.floor(random() * blocks.length)).sort((a, b) => a - b);
      const how = pick([{}, { outline: true }, { range: { from: blocks[from].id, to: blocks[to].id } }, { search: 'W' }, { since: Math.max(1, ...[...seen.values()].map(each => each.revision)) }]);
      const { markup } = reader.read(how);
      for (const block of blocks) if (markup.includes(`id="${block.id}"`) && (!how.outline || block.type === 'heading')) seen.set(block.id, { is: asRead(block), revision });
    }],
    'an agent changes what it may have read': [3, () => {
      const { doc: { blocks }, revision } = source.getState();
      const isAll = chance(0.2);
      const block = pick(blocks.filter(each => each.runs));
      if (!block) return;
      const res = reader.apply([isAll ? { op: 'rewrite', markup: '<p>Anew.</p>' } : { op: 'text', target: { blockId: block.id }, from: 0, to: 0, insert: [{ text: 'Mine. ' }] }]);
      const over = isAll ? blocks : [block];
      const isKnown = over.every(each => seen.get(each.id)?.is === asRead(each));
      if (res.status === 'suggested' && !isKnown) fault('an agent writes over what it has not read:', over.map(({ id }) => id));
      if (res.reason === 'changed-since' && isKnown && over.every(each => seen.get(each.id).revision === revision) && !isAll) fault('an agent may not change what it has just read:', block.id);
      if (res.status === 'suggested') reader.undo(res.suggestionId);
    }],
    'the person closes the app': [2, async () => {
      const mine = run;
      const since = Date.now();
      isApproved ||= !restoredOf(source);
      const listed = await documents.saveAll();
      if (mine !== run) return;
      if (Date.now() - since > 26_000) fault(`closing took ${Date.now() - since} ms`);
      const isDue = source.getState().unsaved === 'in-memory';
      if (isDue !== (documents.unsaved === 'in-memory')) fault('of all documents it says', documents.unsaved);
      if (listed.status === 'safe') {
        settleAddresses();
        const held = [textOf([...device.values()]), filed()].join('\n');
        const lost = [...words].filter(word => shown().includes(word) && !held.includes(word));
        if (lost.length > 0) fault('it may close, it says, without', lost);
      }
    }],
    'an agent asks to save': [2, async () => {
      const own = asker();
      const wanted = [...words].filter(word => current().includes(word));
      const from = files.length;
      if ((await own.requestSave()).status === 'waiting') request = { wanted, from, since: source.getState().revision };
    }],
    'answers an agent’s request': [2, () => {
      const asked = saveRequestOf(source);
      if (!asked) return;
      if (chance(0.2)) return void source.answerSaveRequest(asked.id, 'decline');
      isApproved = true;
      void writes('saved', () => source.answerSaveRequest(asked.id, 'save'), isSettled);
    }],
    'stops an agent': [1, async () => {
      asker().activity('reading');
      source.stopAgent('asker');
      const was = source.getState().revision;
      const results = [asker().undo(), await asker().requestSave()];
      if (results.some(r => r.reason !== 'stopped') || source.getState().revision !== was) fault('an agent continued after Stop');
    }],
    'an agent moves tasks': [2, () => {
      const { doc, revision } = source.getState();
      const checked = doc.blocks.find(b => b.items?.some(item => item.checked));
      const other = pick(doc.blocks.filter(b => b.items && b.style !== 'task'));
      if (!checked || !other || source.getState().readOnly) return;
      const op = moveTasks(pick, checked.id, other.id, other.items[0].id);
      const res = asker().apply([op], { base: revision, mode: pick(['direct', 'suggest']) });
      const after = source.getState().doc;
      if (res.status === 'applied' ? !keepsTicks(doc, after) : after !== doc) fault('an agent took the tick off', checked.id);
    }],
    'two writers edit the badge': [2, () => {
      const own = asker();
      const badge = () => upgradeDocument(source.getState().doc, registry).blocks.find(b => b.id === 'g');
      if (!source.getState().doc.blocks.some(b => b.id === 'g' && b.version === 1) || source.getState().readOnly) return;
      own.read();
      const fields = pick([['name', 'note'], ['size', 'note'], ['color', 'note']]);
      const byAgent = pick([0, 1]);
      const edits = [];
      for (const [i, field] of fields.entries()) {
        const word = `W${made++}X`;
        const ops = [{ op: 'update', id: 'g', attributes: { [field]: word } }];
        const res = i === byAgent ? own.apply(ops, { base: source.getState().revision, mode: 'direct' }) : source.apply(ops, { by: 'person' });
        if (res.status !== 'applied') return;
        isApproved = true;
        words.add(word);
        told.add(word);
        edits.push({ id: res.batchId, field, word });
      }
      const at = pick([0, 1]);
      const undone = at === byAgent && chance(0.5) ? own.undo(edits[at].id) : source.undo(edits[at].id);
      if (undone.status === 'applied') letGo(edits[at].word, 'undone');
      const { field, word } = edits[1 - at];
      if (badge()?.attributes[field] !== word) fault('the badge lost', word);
    }],
    'an agent writes': [1, () => {
      const own = asker();
      own.read();
      own.apply([{ op: 'insert', at: { end: 'doc' }, blocks: [paragraph('By an agent.', { id: `a${made++}` })] }], { base: source.getState().revision, mode: 'direct' });
    }],
    'an agent appends after another window adds a heading': [1, () => {
      const own = asker();
      own.read();
      const mark = `private ${made++}`;
      const at = { end: 'doc' };
      const change = source.apply([{ op: 'insert', at, blocks: [heading(1, `Section ${made++}`)] }], { by: 'person' });
      if (change.status !== 'applied') return;
      isApproved = true;
      const result = own.apply([{ op: 'insert', at, blocks: [paragraph(mark)] }], { mode: pick(['direct', 'suggest']) });
      if (result.status !== 'refused') fault('an agent appended under a heading it never read', mark);
    }],
    'a cell is typed while another window moves rows and columns': [1, () => {
      const page = there(each => !each.field && !each.source && !each.mail.length && !each.isHung && !each.sent.size);
      if (!page || weather.mail || weather.isLocked || source.getState().readOnly) return;
      const value = pick(['0', '', 'red apple']);
      const grid = table(['Name', 'Pay', 'Tax'], [['Ann', value, value], ['Ben', value, value]]);
      if (source.apply([{ op: 'insert', at: { end: 'doc' }, blocks: [grid] }], { by: 'person' }).status !== 'applied') return;
      const { id, rows } = grid;
      const mark = `W${made++}X`;
      const row = pick([1, 2]);
      const col = pick([1, 2]);
      words.add(mark);
      const target = { blockId: id, field: { cell: [rows[row].id, col] } };
      const shared = value === 'red apple';
      const own = shared ? value + ' ' + mark : mark;
      page.rename(grid, own, { op: 'text', target, from: 0, to: value.length, insert: [{ text: own }] });
      if (shared) source.apply([{ op: 'text', target, from: 0, to: 3, insert: [{ text: 'green' }] }], { by: 'person' });
      const move = [{ op: 'table-row', id, action: 'move', rowId: rows[2].id, before: rows[1].id }, { op: 'table-column', id, action: 'move', index: 2, toIndex: 1 }];
      if (chance(0.5)) move.reverse();
      source.apply(move, { by: 'person' });
      page.commit();
      const written = source.getState().doc.blocks.find(b => b.id === id);
      if (plainText(written.rows[3 - row].cells[3 - col].runs) !== (shared ? 'green apple ' + mark : mark)) fault('the cell did not follow its row and column', mark);
    }],
    'an agent streams': [2, () => {
      const own = asker();
      const mark = `streamed ${made++}`;
      if (!streaming) {
        own.read();
        streaming = place();
        streaming.handle = own.stream({ at: { after: streaming.id }, mode: 'direct' });
        return;
      }
      const { handle, ...at } = streaming;
      streaming = undefined;
      handle.push(`<p>${mark}</p>`);
      landed(handle.finish(), mark, at);
    }],
    'an agent writes where it has read': [2, () => {
      if (!noted) return void (asker().read(), (noted = place()));
      const [mark, at] = [`noted ${made++}`, noted];
      noted = undefined;
      landed(asker().apply([{ op: 'insert', at: { after: at.id }, blocks: [paragraph(mark, { id: `a${made++}` })] }], { base: at.revision, mode: 'direct' }), mark, at);
    }],
    'a heading is renamed': [2, () => {
      const [page, block] = [there(), pick(source.getState().doc.blocks.filter(({ type, runs }) => type === 'heading' && /^Part \d+$/.test(plainText(runs))))];
      if (!page || !block || pages.some(({ field, sent }) => field?.id === block.id || sent.size > 0)) return;
      const name = `Part ${made++}`;
      const op = { op: 'text', target: { blockId: block.id }, from: 0, to: plainText(block.runs).length, insert: [{ text: name }] };
      if (chance(0.5)) return page.rename(block, name, op);
      if (chance(0.5)) return edit(page, op);
      asker().read();
      if (asker().apply([op], { base: source.getState().revision, mode: 'direct' }).status !== 'applied') return;
      // An agent knows what it wrote itself.
      for (const at of [streaming, noted]) if (at && partOf(at.id) === name) at.part = name;
    }],
    'an agent suggests twice in one line': [2, () => {
      const own = asker();
      own.read();
      const id = `a${made++}`;
      const apply = (op, mode) => own.apply([op], { base: source.getState().revision, mode });
      if (apply({ op: 'insert', at: { end: 'doc' }, blocks: [paragraph('abcdef', { id })] }, 'direct').status !== 'applied') return;
      const line = source.getState().doc.blocks.find(block => block.runs && plainText(block.runs) === 'abcdef');
      const [one, two] = ['1', '2'].map(text => {
        const [from, to] = [Math.floor(random() * 7), Math.floor(random() * 7)].sort((a, b) => a - b);
        return { from, to, text, is: apply({ op: 'text', target: { blockId: line.id }, from, to, insert: [{ text }] }, 'suggest').suggestionId };
      });
      if (!one.is || !two.is) return;
      const cut = ({ from, to }) => Array.from({ length: to - from }, (_, i) => from + i);
      const isInside = (a, b) => a.from === a.to && b.from < a.from && a.from < b.to;
      const isSame = cut(one).some(at => cut(two).includes(at)) || isInside(one, two) || isInside(two, one) || (one.from === one.to && two.from === two.to && one.from === two.from);
      const waits = ({ is }) => source.getState().waiting.some(({ suggestion }) => suggestion?.id === is);
      if (waits(one) === isSame || !waits(two)) fault(`of two suggestions, ${one.from}-${one.to} and ${two.from}-${two.to}, there ${waits(one) ? 'are both' : waits(two) ? 'is one' : 'is none'}`);
      const isTaken = chance(0.7);
      if (!isSame && !waits(one)) return;
      for (const each of chance(0.5) ? [one, two] : [two, one]) if (waits(each)) source.answerSuggestion(each.is, isTaken ? 'accept' : 'reject');
      if (isTaken) isApproved = true;
      if (isSame || !isTaken) return;
      const text = Array.from('abcdef ', (letter, at) => `${[one, two].filter(each => each.from === each.to && each.from === at).map(each => each.text).join('')}${[one, two].filter(each => each.from < each.to && each.from === at).map(each => each.text).join('')}${[one, two].some(each => cut(each).includes(at)) ? '' : letter}`).join('').trim();
      const now = plainText(source.getState().doc.blocks.find(({ id: own }) => own === line.id).runs);
      if (now !== text) fault(`both accepted, ${one.from}-${one.to} and ${two.from}-${two.to} make ${now}, not ${text}`);
    }],
    'answers what an agent suggests': [3, () => {
      if (source.getState().waiting.every(({ kind }) => kind !== 'suggestion')) return;
      const isTaken = chance(0.5);
      source.answerAllSuggestions(isTaken ? 'accept' : 'reject');
      if (isTaken) isApproved = true;
    }],
    'the file is locked or free again': [1, () => void (stored.isReadOnly = !stored.isReadOnly && chance(0.3))],
    'the weather turns': [2, () => Object.assign(weather, { reads: chance(0.3) ? 0.7 : 0, writes: chance(0.3) ? 0.7 : 0, saves: chance(0.3) ? 0.7 : 0, isSlow: chance(0.5), mail: pick([0, 0, 40, 700]), isLocked: chance(0.4), isGone: chance(0.1), isDeaf: chance(matter.includes('undoes') ? 0.4 : 0.15), hangs: chance(0.3) }) && hear()],
    'time passes': [6, async () => {
      const ms = pick([1, 50, 600, 3_000, 20_000]);
      await wait(ms);
      if (ms > 1_000 && weather.reads === 0 && restoredOf(source) && ![...device.values()].some(({ sources }) => sources?.length > 0) && source.getState().revision === restoredAt && textOf(source.getState().doc) === textOf(stored.doc)) fault('asks about a draft that says what is stored');
    }],
    'the app is cut off': [1, async () => {
      settleAddresses();
      const { unsaved, draftError } = source.getState();
      const isWarned = unsaved === 'in-memory';
      const here = textOf([shown(), read()]);
      // Written over on a page that did not say so yet: half a second's typing as a rule.
      const isBehind = isCutShort || pages.some(page => page.mail.length > 0 || (page.field && page.field.told !== page.field.text));
      run += 1;
      asked.clear();
      for (const write of pending) if (chance(0.5)) write();
      pending = [];
      weather.isGone = false;
      const unfinished = [...adrift, ...pages.filter(page => page.source?.isTyped).map(page => page.source.text)];
      for (const page of [...pages]) page.isOpen = false;
      pages = [];
      // The device may still hold what was given up.
      if (isWarned) dropped.clear();
      if (isWarned) for (const [name] of uploads) forgotten.add(name);
      const held = [textOf([...device.values()]), filed()].join('\n');
      for (const word of [...words]) {
        if (held.includes(word)) continue;
        if (!isWarned && told.has(word)) fault(`cut off while ${unsaved}, it loses`, word);
        letGo(word, isWarned ? 'lost, as warned' : 'never told');
      }
      const isIdle = !isWarned && unsaved === 'none' && draftError?.doing !== 'reading';
      const draft = device.get('jinshu:draft:d');
      const reuse = draft?.savedText && draft.baseVersion === read().version && !isWarned && !weather.reads && !weather.isSlow && chance(0.5);
      const extra = `Different file ${made++}`;
      if (reuse) {
        log.push('the same version on a different file');
        if (format === 'json') stored.doc = { ...stored.doc, blocks: [...stored.doc.blocks, paragraph(extra)] };
        else stored.text += `\n\n${extra}\n`;
      }
      await start();
      if (reuse && !current().includes(extra)) fault('the draft opened over a different file');
      if (isIdle) await wait(1_000);
      if (isIdle && restoredOf(source) && !conflictOf(source)) fault('nothing was unsaved, yet a draft is back');
      const back = isWarned || isBehind || draftError?.doing === 'reading' ? [] : [...wordsIn([source.getState().doc, pages[0].source?.text])].filter(word => !here.includes(word));
      if (back.length > 0) fault(`cut off while ${unsaved}, it brings back`, back);
      // The one page shows one of them, the others wait.
      adrift = unfinished.filter(text => text !== pages[0]?.source?.text && [...wordsIn(text)].every(word => held.includes(word)));
    }],
  };
  // These take words along that a later fault could have lost.
  const rare = new Set(['removes a block', 'loads again', 'undoes']);
  // Most runs dwell on one matter, so that its rarer turns come up.
  const matters = [
    [],
    ['adds a picture', 'replaces a picture', 'gives a picture another address', 'copies a picture, with words of its own', 'answers a file not uploaded', 'the app is cut off'],
    ['answers a restored draft', 'the app is cut off', 'opens Markdown', 'writes Markdown', 'time passes'],
    ['a window hangs', 'takes a link out', 'save', 'saves a copy', 'the weather turns'],
    ['someone else saves', 'answers a conflict', 'refresh', 'refresh', 'type', 'a window hangs'],
    ['takes a change back, and the app is cut off', 'undoes', 'the app is cut off', 'the weather turns', 'moves the block being typed in'],
    ['an agent asks to save', 'answers an agent’s request', 'save', 'type', 'stops an agent'],
    ['an agent streams', 'an agent writes where it has read', 'a heading is renamed', 'commit', 'time passes'],
  ];
  const matter = matters[seed % matters.length];
  const deck = Object.entries(steps).flatMap(([name, [weight]]) => Array(matter.includes(name) ? weight * 4 : weight).fill(name));

  let heard;
  let followed;
  let asking;
  const check = (isOver = false) => {
    const state = source.getState();
    settleAddresses();
    isMerged ||= (adrift.length > 0 || pages.some(page => page.source?.isTyped)) && pages.some(page => page.field || page.sent.size > 0);
    if (followed !== source) {
      followed = source;
      heard = state;
      asking = undefined;
      const own = source;
      let isRestored = restoredOf(own) !== undefined;
      own.subscribe(now => {
        if (own !== source) return;
        heard = now;
        // A draft the device gives late takes the place of what was shown, and of what a copy was asked for.
        if (!isRestored && restoredOf(own)) (replace(), asShown());
        isRestored = restoredOf(own) !== undefined;
      });
    }
    if (heard.saveStatus !== state.saveStatus || heard.unsaved !== state.unsaved) fault(`subscribers heard ${heard.saveStatus}, ${heard.unsaved}; it is ${state.saveStatus}, ${state.unsaved}`);
    const [inFiles, onDevice, here] = [filed(), textOf([...device.values()]), shown()];
    const known = [...words].filter(word => told.has(word));
    const lost = known.filter(word => !inFiles.includes(word) && !onDevice.includes(word) && !here.includes(word));
    if (lost.length > 0) fault('nowhere any more:', lost);
    if (isOver) return;
    const unstored = known.filter(word => !inFiles.includes(word));
    // It says as much when the device does not let it read what it kept.
    if (state.unsaved === 'none' && state.draftError?.doing !== 'reading' && unstored.length > 0) fault('nothing is unsaved, it says, but for', unstored);
    if (state.unsaved === 'on-device') {
      const left = unstored.filter(word => !onDevice.includes(word));
      if (left.length > 0) fault('on the device, it says, but for', left);
    }
    const inDraft = [current(), onPages()].join('\n');
    const left = unstored.filter(word => inDraft.includes(word));
    if (state.saveStatus === 'saved' && left.length > 0) fault('saved, it says, but for', left);
    for (const { saysTyping } of pages) {
      if (!saysTyping) continue;
      if (state.saveStatus === 'saved' || state.unsaved === 'none') fault(`${state.saveStatus}, ${state.unsaved}, while a page says something is typed`);
      if (saysTyping === 'something' && state.unsaved === 'on-device') fault('on the device, it says, before the words were told');
    }
    for (const { as, since } of asked) if (Date.now() - since > 250_000) fault(`${as}: asked for, and no answer`);
    const open = conflictOf(source);
    if (open && asking && open.remoteVersion === asking.remoteVersion && open.id !== asking.id && answering.size === 0 && !asking.isAnswered) fault('the same conflict asks anew');
    if (open?.id !== asking?.id) asking = open && { ...open };
    if (asking && answering.size > 0) asking.isAnswered = true;
    // An earlier draft that took the place of this one asks about itself.
    if (restoredOf(source)) asShown();
    for (const { id, src } of pictures()) {
      const name = chosen.get(id);
      // An address given since is the later choice, as a later file is.
      if (!name || Number(/[FW](\d+)X/.exec(src)?.[1]) >= Number(name.slice(1, -1)) || uploads.get(name) === 'under way' || isAsked(id) || files.some(({ as, text }) => as === 'copy' && text.includes(`/${name}.`))) continue;
      fault(`the picture ${name} chosen for ${id} is not there, and nobody is told`);
    }
    for (const [id, { word, before }] of given) {
      const src = pictures().find(each => each.id === id)?.src;
      if (src && !src.endsWith(word) && Number(fileIn(src)?.slice(1, -1)) < before) fault(`the address ${word} given to ${id} is written over by`, src);
    }
    if (request) {
      const [outcome] = asker().read({ since: request.since }).reviews.filter(({ kind, revision }) => kind === 'save' && revision > request.since).slice(-1);
      if (outcome?.outcome === 'saved' && !files.slice(request.from - 1).some(({ text }) => request.wanted.every(word => !words.has(word) || takenOut.has(word) || has(text, word)))) fault('an agent is told its request is saved, which it is not');
      if (outcome) request = undefined;
    }
  };

  await start();
  if (format === 'markdown' && hasStorage && chance(0.5)) {
    pages[0].openMarkdown();
    pages[0].writeMarkdown(true);
    pages[0].apply();
    await wait(100);
    if (chance(0.5)) await start();
    check();
  }
  for (let i = 0; i < STEPS; i++) {
    const name = pick(deck);
    if (rare.has(name) && !matter.includes(name) && chance(0.6)) continue;
    log.push(name);
    const doing = Promise.resolve(steps[name][1]());
    let isOver = false;
    void doing.finally(() => (isOver = true)).catch(() => {});
    const settles = async () => {
      for (let turns = 0; !isOver && turns < 2_000; turns++) await new Promise(setImmediate);
    };
    await settles();
    // The device answers late, and a file that hangs is given up.
    if (!isOver) {
      weather.isDeaf = false;
      hear();
      await wait(60_000);
    }
    await settles();
    if (isOver) await doing;
    else fault('never ends:', name);
    await wait(0);
    check();
    if (faults.length > 0) return { seed, step: i, faults, log };
  }
  // The weather clears, and in the end the next run has all of it.
  log.push('the end');
  Object.assign(weather, { reads: 0, writes: 0, saves: 0, isSlow: false, mail: 0, isLocked: false, isGone: false, isDeaf: false, hangs: false });
  hear();
  stored.isReadOnly = false;
  await wait(300_000);
  check();
  const { saveStatus, unsaved, waiting, missing } = source.getState();
  if (seed % 3 === 0 && !source.getState().readOnly && saveStatus !== 'saved' && unsaved !== 'none' && !missing && waiting.length === 0 && adrift.length === 0 && pages.every(page => !page.field && !page.source && page.sent.size === 0) && ![...device.values()].some(({ sources }) => sources?.length > 0)) fault('never saved by itself:', saveStatus);
  if (faults.length === 0 && hasStorage) {
    await start();
    for (let left = 20; asideOf(source) && left > 0; left--) {
      files.push({ as: 'aside', text: textOf(asideOf(source)) });
      await answerAside(source, 'discard');
    }
    // Each window shows one Markdown text left unfinished.
    for (let i = 0; i < 10; i++) openPage();
    device.clear();
    check(true);
  } else if (faults.length === 0) {
    // What a page left behind is on those that open next.
    adrift = [];
    for (let i = 0; i < 10; i++) openPage();
    check(true);
  }
  return { seed, step: STEPS, faults, log, words: words.size };
}

/** Two sources on one storage, as two processes are, two windows on each, an agent, and a draft that moves to another key: `log` is what happened. */
async function rivals(seed) {
  const random = randomOf(seed);
  Math.random = randomOf(~seed);
  const pick = list => list[Math.floor(random() * list.length)];
  const device = new Map();
  const files = [];
  const log = [];
  const words = new Set();
  let made = 0;
  let version = 1;
  const textOf = value => JSON.stringify(value) ?? '';
  const isMarkdown = seed % 3 === 0;
  // Of the first both write the same few things.
  const lines = ['Common.', ...Array.from({ length: seed % 2 ? 3 : 80 }, (_, i) => `No ${i}.`)];
  const sides = [];
  const PICTURE = 'https://a.example/first.png';
  const stored = isMarkdown ? { text: [...lines, `![Shore](${PICTURE})`, '[r]: https://a.example/base\n'].join('\n\n') } : { doc: createDocument({ blocks: [...lines.map((line, i) => paragraph(line, { id: `p${i}` })), image(PICTURE, { id: 'pic', alt: 'Shore' })] }) };
  /** Files chosen for a picture that has one: none is in a document until it is uploaded. */
  const chosen = new Set();
  /** One question for each picture, however many were chosen for it. */
  const isAskedIn = source => source.getState().waiting.some(({ kind }) => kind === 'failed-upload');
  const window = source => {
    const it = { revision: 0 };
    serveOn(source, { doc: 'd', role: 'editor' }, {
      closed: new Promise(resolve => (it.close = () => resolve({}))),
      onData: on => ((it.tell = on), () => (it.tell = () => {})),
      send: msg => {
        if (msg.t === 'snapshot' || msg.t === 'delta' || msg.t === 'ack') it.revision = Math.max(it.revision, msg.revision);
        if (msg.t === 'source') Object.assign(it, { source: msg.answer === 'open' ? msg : it.source, answer: msg.answer });
      },
    });
    return it;
  };
  const shownIn = ({ source }) => textOf([source.getState().doc, source.getState().waiting, source.file()]);
  const commonIn = ({ source }) => plainText(source.getState().doc.blocks.find(block => /common\./i.test(plainText(block.runs))).runs);
  /** The person let go of `text` in one window: that another still shows it says nothing of the device. */
  const settle = text => void sides.forEach(side => text.includes(commonIn(side)) && (side.mine = undefined));
  const lineIn = ({ source }) => pick(source.getState().doc.blocks.filter(block => /No \d+[.!]/.test(plainText(block.runs))));
  const open = async () => {
    const side = { isOn: true };
    side.docs = createJinshuSources(() => ({
      storage: {
        get: async k => structuredClone(device.get(k)),
        // Another key is on a slower device.
        set: async (k, v) => {
          const value = structuredClone(v);
          if (k.endsWith(':e')) await wait(pick([0, 40, 90]));
          if (side.isOn) device.set(k, value);
        },
        delete: async k => void (side.isOn && device.delete(k)),
      },
      ...(isMarkdown ? { format: 'markdown' } : {}),
      load: async () => ({ ...stored, version: `v${version}` }),
      save: async ({ text }) => (files.push(text), { status: 'saved', version: `v${++version}` }),
      media: {
        pick: async () => null,
        upload: async ({ name }) => {
          await wait(pick([30, 200]));
          if (random() < 0.5) throw new Error('offline');
          if (side.isOn) chosen.delete(name);
          return { src: `https://up.example/${name}` };
        },
      },
    }));
    side.source = await side.docs.open('d');
    side.windows = [window(side.source), window(side.source)];
    side.opened = commonIn(side);
    return side;
  };
  sides.push(await open(), await open());
  const letGo = value => {
    const text = textOf(value);
    for (const word of words) if (text.includes(word)) words.delete(word);
  };
  const steps = {
    'types what the other may have typed': side => {
      const { doc, revision } = side.source.getState();
      const was = commonIn(side);
      const text = pick(['Common.', 'NOT common.', 'maybe common.'].filter(each => each !== was));
      const { id } = doc.blocks.find(block => plainText(block.runs) === was);
      if (side.opened === was) settle(was);
      applyBatch(side.source, { batchId: `c${made++}`, origin: PERSON, base: revision, ops: [{ op: 'text', target: { blockId: id }, from: 0, to: was.length, insert: [{ text }] }] });
      side.mine = text;
      return text;
    },
    undoes: side => {
      // A suggestion also quotes what it was made for.
      const held = () => textOf([side.source.getState().doc, side.source.file(), side.source.getState().waiting.map(({ suggestion }) => suggestion?.ops)]);
      const [before, was] = [held(), commonIn(side)];
      side.source.undo();
      const after = held();
      letGo([...words].filter(word => before.includes(word) && !after.includes(word)));
      if (commonIn(side) === was) return;
      if (side.opened === was) settle(was);
      return (side.mine = commonIn(side));
    },
    types: side => {
      const { source } = side;
      const { revision } = source.getState();
      const word = `W${made++}X`;
      words.add(word);
      applyBatch(source, { batchId: word, origin: PERSON, base: revision, ops: [{ op: 'text', target: { blockId: lineIn(side).id }, from: 0, to: 0, insert: [{ text: `${word} ` }] }] });
      return word;
    },
    'types in a window': side => {
      const it = pick(side.windows);
      it.typed ??= { base: it.revision, block: lineIn(side) };
      const { base, block } = it.typed;
      const word = `W${made++}X`;
      words.add(word);
      it.typed.text = `${word} ${it.typed.text ?? plainText(block.runs)}`;
      it.typed.ops = [{ op: 'text', target: { blockId: block.id }, from: 0, to: plainText(block.runs).length, insert: [{ text: it.typed.text }] }];
      it.tell({ t: 'typing', typed: { base, ops: it.typed.ops } });
      return `${word} in ${block.id}`;
    },
    'corrects an address': side => {
      if (!isMarkdown) return;
      const it = pick(side.windows);
      it.tell({ t: 'source', action: 'open' });
      const { session, sections } = it.source;
      const word = `W${made++}X`;
      const was = sections.map(({ text, glue = '' }) => text + glue).join('');
      letGo(/(?<=\n\[r\]: )\S+/.exec(was)[0]);
      words.add(word);
      it.tell({ t: 'source', action: 'write', session, sections: [{ id: sections[0].id, text: was.replace(/(?<=\n\[r\]: )\S+/, `https://a.example/${word}`), glue: '' }], order: [sections[0].id] });
      it.tell({ t: 'source', action: 'apply' });
      if (it.answer === 'stopped') letGo(word);
      it.tell({ t: 'source', action: 'close' });
      return `${word}: ${it.answer}`;
    },
    'closes a window': side => {
      const it = pick(side.windows);
      it.close();
      side.windows[side.windows.indexOf(it)] = window(side.source);
    },
    'chooses another picture': side => {
      const block = side.source.getState().doc.blocks.find(({ type }) => type === 'image');
      if (!block) return;
      const name = `W${made++}X`;
      // The one chosen before, here or in a draft opened here, is not wanted any more.
      for (const each of side.photos ?? (isAskedIn(side.source) ? chosen : [])) letGo(each);
      side.photos = [name];
      letGo(block);
      words.add(name);
      chosen.add(name);
      pick(side.windows).tell({ t: 'media', action: 'files', files: [{ name, path: `lx://temp/${name}`, type: 'image/png', size: 9 }], at: { after: block.id }, replacingId: block.id });
      return name;
    },
    'leaves a file out': side => {
      const asked = side.source.getState().waiting.find(({ kind }) => kind === 'failed-upload');
      if (!asked) return;
      for (const each of side.photos ?? chosen) letGo(each);
      side.photos = [];
      void side.source.answerFailedUpload(asked.id, 'leave-out');
    },
    'has an agent suggest': side => {
      const agent = agentAs(side.source, { kind: 'agent', id: 'a' });
      const base = side.source.getState().revision;
      if (random() < 0.5) {
        const word = `W${made++}X`;
        words.add(word);
        agent.apply([{ op: 'insert', at: pick([{ end: 'doc' }, { after: lineIn(side).id }]), blocks: [paragraph(word, { id: `s${made++}` })] }], { base });
        return word;
      }
      const block = lineIn(side);
      const [mark] = /\d+[.!]/.exec(plainText(block.runs));
      agent.apply([{ op: 'edit', id: block.id, find: mark, replace: mark.endsWith('.') ? mark.replace('.', '!') : mark.replace('!', '.') }], { base });
    },
    'accepts what waits': ({ source }) => void source.answerAllSuggestions('accept'),
    // One process reopens the file under another name.
    'moves the draft': side => void (side === sides[0] && side.docs.moveDraft(...pick([['d', 'e'], ['e', 'd']]))),
    'time passes': () => wait(60),
    saves: ({ source }) => void source.save(),
    'discards what is kept aside': ({ source }) => {
      if (!asideOf(source)) return;
      letGo(asideOf(source));
      settle(textOf(asideOf(source)));
      void answerAside(source, 'discard');
    },
    'is cut off': async side => {
      const [{ unsaved, saveStatus }, own] = [side.source.getState(), commonIn(side)];
      side.isOn = false;
      const next = (sides[sides.indexOf(side)] = await open());
      const left = [...sides.map(shownIn), textOf([...device.values()]), files.at(-1) ?? lines[0]];
      if (unsaved !== 'in-memory' && saveStatus !== 'saved' && side.mine === own && !left.some(text => text.includes(own))) return `without ${own}`;
    },
  };
  const deck = ['types what the other may have typed', 'types what the other may have typed', 'types what the other may have typed', 'undoes', 'types', 'types', 'types', 'types in a window', 'types in a window', 'types in a window', 'types in a window', 'corrects an address', 'corrects an address', 'closes a window', 'has an agent suggest', 'has an agent suggest', 'chooses another picture', 'leaves a file out', 'accepts what waits', 'moves the draft', 'time passes', 'saves', 'discards what is kept aside', 'is cut off'];
  let most = 0;
  /** It says that the device has what is not in the file; undone back to the file it opened, it has nothing of its own. */
  const claims = side => side.source.getState().unsaved === 'on-device' && side.source.getState().saveStatus !== 'saved';
  for (let i = 0; i < STEPS; i++) {
    const [side, name] = [pick(sides), pick(deck)];
    log.push(`${sides.indexOf(side)} ${name} ${(await steps[name](side)) ?? ''}`);
    if (log.at(-1).includes('without ')) return { gone: [log.at(-1)], log, most };
    await wait(0);
    const held = [textOf([...device.values()]), ...files].join('\n');
    most = Math.max(most, device.get('jinshu:draft:d')?.asides?.length ?? 0);
    // What only the device has is what the next run finds.
    const gone = [...words].filter(word => !held.includes(word) && !sides.some(each => shownIn(each).includes(word) || each.photos?.includes(word) || (chosen.has(word) && isAskedIn(each.source))));
    for (const each of sides) if (claims(each) && each.mine === commonIn(each) && ![textOf([...device.values()]), files.at(-1) ?? lines[0]].some(text => text.includes(commonIn(each)))) gone.push(`${sides.indexOf(each)}: on the device, it says, but for ${commonIn(each)}`);
    if (gone.length > 0) return { gone, log, most };
  }
  await wait(1_000);
  for (const side of sides) side.isOn = false;
  // Whoever opens it next is shown all of it, under the key it was left at.
  const last = await Promise.all(['d', 'e'].map(async key => (await open()).docs.open(key)));
  const held = [...last.map(source => shownIn({ source })), ...files].join('\n');
  return { gone: [...words].filter(word => !held.includes(word) && !(chosen.has(word) && last.some(isAskedIn))), log, most };
}

describe('saving', () => {
  before(() => mock.method(console, 'error', () => {}));
  after(() => mock.restoreAll());

  it('two sources on one storage lose no word of each other, whoever writes, saves or is cut off', async () => {
    for (let seed = FROM; seed < FROM + Math.floor(RUNS / 2); seed++) {
      const { gone, log, most } = await rivals(seed);
      assert.deepEqual(gone, [], `run ${seed}:\n${log.join('\n')}`);
      assert.ok(most < 20, `run ${seed}: ${most} drafts were kept aside`);
    }
  });

  it('a window that opened the draft of another has nothing to ask that one about, until it adds something', async () => {
    const device = new Map();
    const open = () => createJinshuSources(() => ({
      storage: { get: async k => structuredClone(device.get(k)), set: async (k, v) => void device.set(k, structuredClone(v)), delete: async k => void device.delete(k) },
      load: async () => ({ doc: createDocument({ blocks: [paragraph('One.', { id: 'p' })] }), version: 'v1' }),
      save: async () => ({ status: 'saved' }),
    })).open('d');
    const type = async (source, text) => {
      const { doc, revision } = source.getState();
      applyBatch(source, { batchId: text, origin: PERSON, base: revision, ops: [{ op: 'text', target: { blockId: 'p' }, from: 0, to: plainText(doc.blocks[0].runs).length, insert: [{ text }] }] });
      await wait(50);
    };
    const first = await open();
    await type(first, 'First.');
    const second = await open();
    await wait(50);
    await type(first, 'First, longer.');
    assert.equal(asideOf(first), undefined);
    await type(second, 'Second.');
    await type(first, 'First, still longer.');
    assert.equal(plainText(asideOf(first).doc.blocks[0].runs), 'Second.');
  });

  it('no word the person typed is lost, whatever fails, wherever it is cut off', async () => {
    let kept = 0;
    for (let seed = FROM; seed < FROM + RUNS; seed++) {
      const { faults, step, log, words } = await live(seed);
      assert.deepEqual(faults, [], `run ${seed}, step ${step}:\n${log.slice(-25).join('\n')}`);
      kept += words;
    }
    assert.ok(kept > RUNS * 3, `only ${kept} words were followed to the end`);
  });
});

it('a later equal save belongs to the other device unless a reply was lost', async () => {
  for (let seed = FROM; seed < FROM + RUNS; seed++) {
    const random = randomOf(seed);
    const format = seed % 2 ? 'json' : 'markdown';
    const auto = seed % 4 < 2;
    const replies = Array.from({ length: 1 + Math.floor(random() * 3) }, () => random() < 0.25 ? 'lost' : 'failed');
    const attempts = [];
    const stored = { version: '1', text: format === 'json' ? JSON.stringify(createDocument({ blocks: [paragraph('Draft')] })) : 'Draft\n' };
    const source = await createJinshuSources(() => ({
      format, saveMode: auto ? 'auto' : 'manual', load: async () => ({ ...stored }),
      save: async ({ text, baseVersion }) => {
        if (stored.version === '1') {
          attempts.push(text);
          if (replies[attempts.length - 1] === 'lost') throw new Error('no reply');
          return { status: 'failed', error: 'offline' };
        }
        if (stored.version !== baseVersion) return { status: 'conflict', remoteVersion: stored.version, remoteText: stored.text };
        stored.text = text;
        return { status: 'saved', version: '3' };
      },
    })).open('d');
    const change = async (find, replace) => {
      const { id } = source.getState().doc.blocks[0];
      assert.equal(source.apply([{ op: 'edit', id, find, replace }]).status, 'applied');
      if (auto) await wait(1800);
      else await source.save();
    };
    for (const [i] of replies.entries()) await change(i ? 'Approved ' + i : 'Draft', 'Approved ' + (i + 1));
    const equal = Math.floor(random() * replies.length);
    stored.version = '2';
    stored.text = attempts[equal];
    if (random() < 0.5 && equal < replies.length - 1) await source.refresh();
    await change('Approved ' + replies.length, 'Declined');
    const ours = replies[equal] === 'lost';
    assert.equal(source.getState().saveStatus, ours ? 'saved' : 'conflict', JSON.stringify({ seed, replies, equal }));
    assert.ok(ours ? stored.text.includes('Declined') : stored.text === attempts[equal]);
  }
});

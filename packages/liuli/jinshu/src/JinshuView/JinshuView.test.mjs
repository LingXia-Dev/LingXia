import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample, zh } from '../testing/harness.mjs';
import { agentAs, createJinshuSource, serveOn } from '../testing/source.mjs';

const labelOf = node => node.props.ariaLabel;

// A block's element id: the nav's scope is the page's own `useId()`.
const block = (screen, id) => {
  const [node] = screen.queryAll(n => new RegExp(`^jinshu-.+-b-${id}$`).test(String(n.props.elementId ?? n.props.id ?? '')));
  return node.props.elementId ?? node.props.id;
};

test('Lesson: the title is a level-one heading and each block keeps its id', async () => {
  const screen = await renderExample('JinshuView/JinshuView', 'Lesson');
  assert.equal(textOf(screen.getByText('Limits')), 'Limits');
  for (const id of ['h1', 'p1', 'l1', 'c1', 'k1', 'f1']) assert.ok(screen.getByTestId(`lesson-block-${id}`), id);
});

test('Lesson: the file and code chrome speak the page language', async () => {
  const en = await renderExample('JinshuView/JinshuView', 'Lesson');
  assert.ok(en.getByText('12 pages · 470.7 KB'));
  const cn = await renderExample('JinshuView/JinshuView', 'Lesson', zh);
  assert.ok(cn.getByText('12页 · 470.7 KB'));
  const says = (screen, text) => screen.queryAll(node => node.text === text || node.props.text === text).length > 0;
  const [files, own] = [await renderExample('JinshuView/JinshuView', 'Attachments'), await renderExample('JinshuView/JinshuView', 'Attachments', zh)];
  assert.deepEqual([says(files, 'Open'), says(files, 'Download'), says(own, '打开'), says(own, '下载')], [true, true, true, true]);
});

test('text keeps to a reading measure, unless the content takes the full width', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  for (const attributes of ['', 'scrollable']) for (const width of ['prose', 'full']) {
    const screen = await renderPage(linked => `import { JinshuView } from ${JSON.stringify(`${linked}/src/JinshuView/JinshuView`)};
import { createDocument, paragraph } from ${JSON.stringify(`${linked}/src/schema/index`)};
const doc = createDocument({ blocks: [paragraph('Text', { id: 'p' })] });
export function render() {
  return <page><JinshuView doc={doc} contentWidth="${width}" ${attributes} /></page>;
}
`);
    const isHeld = screen.queryAll(n => n.props.maxWidthCh !== undefined).length > 0;
    assert.equal(isHeld, width === 'prose', `${width} ${attributes}`);
  }
});

test('a formula is read in words of the page language, not as its LaTeX', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const page = linked => `import { JinshuView } from ${JSON.stringify(`${linked}/src/JinshuView/JinshuView`)};
import { createDocument, mathBlock } from ${JSON.stringify(`${linked}/src/schema/index`)};
const doc = createDocument({ blocks: [mathBlock('\\\\frac{1}{x^2}', { id: 'm' })] });
export function render() {
  return <page><JinshuView doc={doc} data-testid="r" /></page>;
}
`;
  const formula = async options => labelOf((await renderPage(page, options)).getByTestId('r-block-m'));
  assert.equal(await formula(), '1 over x squared');
  assert.equal(await formula(zh), 'x 的平方 分之 1');
});

test('a command a formula does not know is drawn as it is written; one that only sets the style is not', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(linked => `import { JinshuView } from ${JSON.stringify(`${linked}/src/JinshuView/JinshuView`)};
import { createDocument, mathBlock } from ${JSON.stringify(`${linked}/src/schema/index`)};
const doc = createDocument({ blocks: [mathBlock('\\\\displaystyle \\\\farc x', { id: 'm' })] });
export function render() {
  return <page><JinshuView doc={doc} data-testid="r" /></page>;
}
`);
  const drawn = screen.queryAll(n => n.tag === 'text').map(n => n.text);
  assert.ok(drawn.includes('\\farc') && !drawn.includes('\\displaystyle'), drawn.join('|'));
});

test('Resume: the bar names the heading and offers to continue', async () => {
  const en = await renderExample('JinshuView/JinshuView', 'Resume');
  assert.ok(en.getByText('You stopped at “What a limit says”'));
  assert.ok(en.queryAll(node => labelOf(node) === 'Start from the beginning').length > 0);
  const cn = await renderExample('JinshuView/JinshuView', 'Resume', zh);
  assert.ok(cn.getByText('上次读到“What a limit says”'));
  assert.ok(cn.getByText('继续阅读'));
});

test('openAt: the block where a change landed scrolls into view on its first layout', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(
    linked => `import { JinshuView } from ${JSON.stringify(`${linked}/src/JinshuView/JinshuView`)};
import { createDocument, paragraph } from ${JSON.stringify(`${linked}/src/schema/index`)};
const doc = createDocument({ title: 'T', blocks: [paragraph('One.', { id: 'a' }), paragraph('Two.', { id: 'b' })] });
export function render() {
  return <page><JinshuView doc={doc} openAt="b" /></page>;
}
`,
  );
  const target = screen.queryAll(n => String(n.props.elementId ?? n.props.id ?? '').endsWith('-o-b'));
  assert.equal(target.length, 1);
  assert.ok(target[0].props.onLayout, 'reveals itself once laid out');
  assert.equal(screen.queryAll(n => String(n.props.elementId ?? n.props.id ?? '').endsWith('-o-a')).length, 0);
});

test('onLinkClick: a pressed link gives its address, and its block in details', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(
    linked => `import { useLocal } from '@lingxia/view';
import { JinshuView } from ${JSON.stringify(`${linked}/src/JinshuView/JinshuView`)};
import { createDocument, paragraph, run } from ${JSON.stringify(`${linked}/src/schema/index`)};
const doc = createDocument({ title: 'T', blocks: [paragraph([run('Read '), run('the guide', { link: 'https://guide.example/a' })], { id: 'a' })] });
export function render() {
  const heard = useLocal('');
  return <page><JinshuView doc={doc} onLinkClick={(href, { blockId }) => heard.set(href + ' ' + blockId)} /><text data-testid="heard">{heard.value}</text></page>;
}
`,
  );
  screen.press(screen.queryAll(n => n.tag === 'link')[0]);
  assert.equal(textOf(screen.getByTestId('heard')), 'https://guide.example/a a');
});

test('One document twice on a page: each instance scopes its element ids', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(
    linked => `import { useLocal } from '@lingxia/view';
import { JinshuView } from ${JSON.stringify(`${linked}/src/JinshuView/JinshuView`)};
import { JinshuEditor } from ${JSON.stringify(`${linked}/src/JinshuEditor/JinshuEditor`)};
import { JinshuDiff } from ${JSON.stringify(`${linked}/src/JinshuDiff/JinshuDiff`)};
import { useJinshuNav } from ${JSON.stringify(`${linked}/src/JinshuView/JinshuView`)};
import { createDocument, heading, paragraph, table } from ${JSON.stringify(`${linked}/src/schema/index`)};
const a = createDocument({ title: 'T', blocks: [heading(2, 'H', { id: 'h' }), paragraph('One.', { id: 'p' }), table(['A'], [['1']], { id: 't' })] });
const b = createDocument({ title: 'T', blocks: [heading(2, 'H', { id: 'h' }), paragraph('Two.', { id: 'p' })] });
export function render() {
  const nav = useJinshuNav();
  return <page>
    <button data-testid="go" onClick={() => nav.scrollTo('p')}><text>Go</text></button>
    <JinshuView doc={a} nav={nav} />
    <JinshuView doc={a} />
    <JinshuEditor doc={a} onChange={() => {}} confirmLeave={false} />
    <JinshuEditor doc={a} onChange={() => {}} confirmLeave={false} />
    <JinshuDiff before={a} after={b} />
    <JinshuDiff before={a} after={b} />
  </page>;
}
`,
  );
  const ids = screen.queryAll(n => typeof (n.props.elementId ?? n.props.id) === 'string').map(n => n.props.elementId ?? n.props.id);
  assert.deepEqual(ids.filter((id, i) => ids.indexOf(id) !== i), []);
  screen.press(screen.getByTestId('go'));
  const [asked] = JSON.parse(screen.host.__lingxiaTakeReveals());
  assert.equal(ids.indexOf(asked), ids.findIndex(id => id.endsWith('-b-p')), 'the nav scrolls the reader it was given to');
});

test('Course: with played-only, a chapter unlocks when the video plays up to it, not when it jumps there', async () => {
  const screen = await renderExample('JinshuView/JinshuView', 'Course');
  const status = { loadState: 'ready', currentTime: 0, duration: 10, live: false, canSeek: true, paused: false, ended: false, buffering: false, seeking: false,
    bufferedAhead: 10, videoWidth: 1280, videoHeight: 720, playbackRate: 1, volume: 1, muted: false, quality: 'auto', qualities: [], error: null };
  const at = s => screen.video(screen.queryAll(node => node.tag === 'video')[0], { ...status, currentTime: s }, [{ type: 'timeupdate', currentTime: s }]);
  // A chapter held back by the rule is a Liuli Button disabled with a reason: aria-disabled, kept in the Tab order.
  const open = title => screen.queryAll(node => labelOf(node)?.endsWith(title))[0].props.ariaDisabled !== 1;
  at(9);
  assert.equal(open('Worked examples'), false, 'a jump is not watching');
  for (let s = 0; s <= 3.5; s += 0.5) at(s);
  assert.equal(open('Three conditions'), true);
  assert.equal(open('Worked examples'), false);
});

test('Playback: each stretch played is reported once it ends, a jump is not, and a rule that forbids it takes it back', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  // Steps: the event, the second the player is at, and the seconds that went by.
  const play = at => ['play', at, 0];
  const to = (at, passed = 0.5) => ['timeupdate', at, passed];
  const seek = (at, passed = 0) => ['seeked', at, passed];
  const run = (from, end) => Array.from({ length: (end - from) * 2 }, (_, i) => to(from + (i + 1) / 2));
  for (const [what, policy, steps, ranges, seeks = []] of [
    ['a pause', {}, [play(0), ...run(0, 3), ['pause', 3.1, 0.1]], [[0, 3100]]],
    ['the end', {}, [play(8), ...run(8, 10), ['ended', 10, 0]], [[8000, 10_000, 'ended']]],
    ['played again from the end', {}, [play(8), ...run(8, 10), ['ended', 10, 0], play(0), to(0.5), ['pause', 1, 0.5]], [[8000, 10_000, 'ended'], [0, 1000]]],
    ['a change of speed', {}, [play(0), ...run(0, 2), ['ratechange', 2, 0, 2], to(3), to(4), ['pause', 4, 0]], [[0, 2000, 1], [2000, 4000, 2]]],
    ['a jump on', {}, [play(0), ...run(0, 2), to(7), to(7.5), ['pause', 8, 0.5]], [[0, 2000], [7000, 8000]]],
    ['a jump back', {}, [play(5), ...run(5, 7), to(1), to(1.5), ['pause', 2, 0.5]], [[5000, 7000], [1000, 2000]]],
    ['a jump while paused', {}, [play(0), ...run(0, 2), ['pause', 2, 0], to(7, 60), play(7), to(7.5), ['pause', 8, 0.5]], [[0, 2000], [7000, 8000]]],
    ['updates that waited while the page scrolled', {}, [play(0), to(0.5), to(6.5, 6), ['pause', 7, 0.5]], [[0, 7000]]],
    ['a short seek', {}, [play(0), to(1, 1), seek(1.5), to(2), ['pause', 2, 0]], [[0, 1000], [1500, 2000]]],
    ['a short forbidden seek', { seek: 'none' }, [play(0), to(1, 1), seek(1.5), seek(1), to(2, 1), ['pause', 2, 0]], [[0, 1000], [1000, 2000]], [1]],
    ['a seek after delayed updates', { seek: 'played-only' }, [play(0), to(1, 1), seek(7, 6), seek(1), to(2, 1), ['pause', 2, 0]], [[0, 1000], [1000, 2000]], [1]],
    ['less than a quarter second', {}, [play(3), ['pause', 3.2, 0.2]], []],
    ['no seeking', { seek: 'none' }, [play(0), ...run(0, 2), to(7), to(2), to(2.5), ['pause', 3, 0.5]], [[0, 2000], [2000, 3000]], [2]],
    ['only what was played, past it', { seek: 'played-only' }, [play(0), ...run(0, 3), to(8), to(3), ['pause', 3.5, 0.5]], [[0, 3000], [3000, 3500]], [3]],
    ['only what was played, within it', { seek: 'played-only' }, [play(0), ...run(0, 5), to(1), to(1.5), to(4.5), to(5), ['pause', 5, 0]], [[0, 5000], [1000, 1500], [4500, 5000]]],
  ]) {
    const screen = await renderPage(linked => `${pageImports(linked)}
import { audio } from ${JSON.stringify(`${linked}/src/schema/index`)};
const doc = createDocument({ blocks: [audio('https://example.com/a.mp3', { durationMs: 10_000, id: 'a1' })] });
export function render() {
  const log = useLocal('');
  return <page><JinshuView doc={doc} mediaPolicy={${JSON.stringify(policy)}} onObserve={events => log.set(log.value + events.map(e => JSON.stringify(e)).join('\\n') + '\\n')} /><text data-testid="log">{log.value}</text></page>;
}
`);
    const asked = [];
    screen.host.__lingxiaVideoCommand = (_player, op, value) => (asked.push([op, value]), '');
    let paused = true, rate = 1, now = 1_000, was = 0;
    for (const [type, at, passed, speed] of steps) {
      if (type === 'play') paused = false;
      if (type === 'pause' || type === 'ended') paused = true;
      rate = speed ?? rate;
      now += passed * 1000;
      const status = { loadState: 'ready', currentTime: at, duration: 10, live: false, canSeek: true, paused, ended: type === 'ended', buffering: false, seeking: false, bufferedAhead: 10, videoWidth: 0, videoHeight: 0, playbackRate: rate, volume: 1, muted: false, quality: 'auto', qualities: [], error: null };
      // As the engine tells them: a move first, and an end as a pause and then the end.
      const events = [
        ...(type === 'timeupdate' || type === 'seeked' || type === 'ended' || (type !== 'play' && Math.abs(at - was) >= 0.25) ? [{ type: 'timeupdate', currentTime: at }] : []),
        ...(type === 'ended' ? [{ type: 'pause', reason: 'api' }] : []),
        ...(type === 'timeupdate' ? [] : [{ type, ...(type === 'seeked' ? { currentTime: at } : {}), ...(speed ? { playbackRate: speed } : {}) }]),
      ];
      was = at;
      screen.fire(screen.queryAll(node => node.tag === 'video')[0], 'onVideoEvent', JSON.stringify({ status, events, timeStamp: now }));
    }
    const played = textOf(screen.getByTestId('log')).split('\n').filter(Boolean).map(line => JSON.parse(line)).filter(e => e.kind === 'played');
    assert.deepEqual(played.map((e, i) => [...e.range, ...(ranges[i]?.length === 3 ? [e.ended ? 'ended' : e.rate] : [])]), ranges, what);
    assert.deepEqual(asked, seeks.map(at => ['seek', at]), what);
  }
});

test('Course: with seek none, a seek goes back once, and resuming and playing again stay', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(linked => `${pageImports(linked)}
const doc = createDocument({ blocks: [video('https://example.com/a.mp4', { durationMs: 60_000, seek: 'none', id: 'v1' })] });
const progress = { blocks: {}, media: { v1: { src: 'https://example.com/a.mp4', played: [[0, 30000]], positionMs: 20000, durationMs: 60_000 } } };
export function render() {
  const log = useLocal('');
  return <page>
    <JinshuView doc={doc} progress={progress} onObserve={events => log.set(log.value + events.filter(e => e.kind === 'played').map(e => JSON.stringify(e.range)).join('\\n') + '\\n')} />
    <text data-testid="log">{log.value}</text>
  </page>;
}
`);
  const sent = [];
  screen.host.__lingxiaVideoCommand = (_player, op, value) => { if (op === 'seek') sent.push(value); return ''; };
  const status = { loadState: 'ready', currentTime: 0, duration: 60, live: false, canSeek: true, paused: false, ended: false, buffering: false, seeking: false,
    bufferedAhead: 10, videoWidth: 1280, videoHeight: 720, playbackRate: 1, volume: 1, muted: false, quality: 'auto', qualities: [], error: null };
  const tell = (currentTime, ...types) => screen.video(screen.queryAll(node => node.tag === 'video')[0], { ...status, currentTime }, types.map(type => ({ type, currentTime })));
  const landed = at => tell(at, 'timeupdate', 'seeked');
  const taken = () => sent.splice(0);

  tell(0, 'loadedmetadata');
  assert.deepEqual(taken(), [20], 'on where the reader was');
  landed(20);
  assert.deepEqual(taken(), [], 'the place it resumes at is not sent back');
  for (let at = 20.5; at <= 23; at += 0.5) tell(at, 'timeupdate');
  landed(40);
  assert.deepEqual(taken(), [23], 'a media key took it away');
  landed(23);
  assert.deepEqual(taken(), [], 'and that is the end of it');
  tell(23.5, 'timeupdate');
  landed(0);
  assert.deepEqual(taken(), [], 'playing again from the start');
  const ranges = textOf(screen.getByTestId('log')).split('\n').filter(Boolean).map(line => JSON.parse(line));
  assert.deepEqual(ranges, [[20000, 23000], [23000, 23500]], 'the part jumped over was not watched');
});

const pageImports = linked => `import { useLocal } from '@lingxia/view';
import { JinshuView } from ${JSON.stringify(`${linked}/src/JinshuView/JinshuView`)};
import { Outline } from '@liulidesign/core/Outline';
import { useJinshuNav } from ${JSON.stringify(`${linked}/src/JinshuView/JinshuView`)};
import { createDocument, details, heading, list, listItem, paragraph, run, video } from ${JSON.stringify(`${linked}/src/schema/index`)};
`;

test('Reading: the scroll reports through the nav; dwell, position and the outline follow it', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(
    linked => `${pageImports(linked)}
const doc = createDocument({ blocks: [heading(2, 'First', { id: 'h1' }), paragraph('One.', { id: 'p1' }), heading(2, 'Second', { id: 'h2' }), paragraph('Two.', { id: 'p2' })] });
export function render() {
  const nav = useJinshuNav();
  const log = useLocal('');
  return <page>
    <Outline {...nav.outline(doc)} />
    <scroll data-testid="scroll" onVisibleChange={nav.onVisibleChange}>
      <JinshuView doc={doc} nav={nav} onObserve={events => log.set(log.value + events.map(e => JSON.stringify(e)).join('\\n') + '\\n')} />
    </scroll>
    <text data-testid="log">{log.value}</text>
  </page>;
}
`,
  );
  const scroll = () => screen.getByTestId('scroll');
  const facts = () => textOf(screen.getByTestId('log')).split('\n').filter(Boolean).map(line => JSON.parse(line));
  screen.visible(scroll(), [{ id: block(screen, 'h1'), ratio: 1, top: 0 }, { id: block(screen, 'p1'), ratio: 1, top: 40 }]);
  screen.advance(4000);
  screen.visible(scroll(), [{ id: block(screen, 'h2'), ratio: 1, top: -40 }, { id: block(screen, 'p2'), ratio: 1, top: -5 }]);
  const got = facts();
  const dwell = got.filter(f => f.kind === 'dwell');
  assert.deepEqual(dwell.map(f => [f.blockId, f.dwellMs]), [['h1', 4000], ['p1', 4000]]);
  assert.ok(dwell.every(f => typeof f.contentHash === 'string'), 'dwell names the content it saw');
  assert.deepEqual(got.filter(f => f.kind === 'position').map(f => [f.blockId, f.offset]), [['h1', 0], ['p2', 5]]);
  assert.notEqual(got[0].sessionId, 'view', 'each mount is a session of its own');
  assert.deepEqual(got.map(f => f.seq), got.map((_, i) => i + 1));
  const tinted = screen.queryAll(n => n.tag === 'text' && textOf(n) === 'Second' && n.props.color === 'accent');
  assert.equal(tinted.length, 1, 'the outline tints the heading being read');
});

test('an outline of a stored document lists the headings its reader or editor shows, and follows them as they change', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  for (const [name, props] of [['JinshuView', ''], ['JinshuEditor', 'confirmLeave={false}']]) {
    const source = await sourceOf();
    const screen = await renderPage(
      linked => `import { useView } from '@lingxia/view';
import { Outline } from '@liulidesign/core/Outline';
import { ${name}, useJinshuNav } from ${JSON.stringify(`${linked}/src/index`)};
export function render() {
  const { actions } = useView();
  const nav = useJinshuNav();
  return <page>
    <Outline {...nav.outline()} data-testid="toc" />
    {actions?.syncDoc && <${name} channel={actions.syncDoc} docKey="w3" nav={nav} ${props} />}
  </page>;
}
`,
      { channels: { syncDoc: (params, channel) => serveOn(source, params, channel) } },
    );
    await screen.settle();
    const listed = () => screen.queryAll(n => n.tag === 'button' && /^toc-/.test(n.testId)).map(textOf);
    assert.deepEqual(listed(), ['Week 3'], name);
    await agentEditOn(source, 'h', 'Week 3', 'Week 4');
    await screen.settle();
    assert.deepEqual(listed(), ['Week 4'], name);
    screen.press(screen.getByTestId('toc-h'));
    assert.match(JSON.parse(screen.host.__lingxiaTakeReveals()).at(-1), /-b-h$/, name);
  }
});

test('Reading: dwell counts a block from when half of it shows, and not the time the page was hidden', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(
    linked => `${pageImports(linked)}
const doc = createDocument({ blocks: [heading(2, 'First', { id: 'h1' }), paragraph('One.', { id: 'p1' }), heading(2, 'Second', { id: 'h2' })] });
export function render() {
  const nav = useJinshuNav();
  const log = useLocal('');
  return <page>
    <scroll data-testid="scroll" onVisibleChange={nav.onVisibleChange}>
      <JinshuView doc={doc} nav={nav} onObserve={events => log.set(log.value + events.map(e => JSON.stringify(e)).join('\\n') + '\\n')} />
    </scroll>
    <text data-testid="log">{log.value}</text>
  </page>;
}
`,
  );
  const scroll = () => screen.getByTestId('scroll');
  const dwell = () => textOf(screen.getByTestId('log')).split('\n').filter(Boolean).map(line => JSON.parse(line)).filter(f => f.kind === 'dwell').map(f => [f.blockId, f.dwellMs]);
  // p1 peeks in at a fifth for three seconds: skimmed, not read.
  screen.visible(scroll(), [{ id: block(screen, 'h1'), ratio: 1, top: 0 }, { id: block(screen, 'p1'), ratio: 0.2, top: 820 }]);
  screen.advance(3000);
  screen.visible(scroll(), [{ id: block(screen, 'h2'), ratio: 1, top: 0 }]);
  assert.deepEqual(dwell(), [['h1', 3000]]);
  // h2 read for two seconds, then the page hides for a minute; the next report comes on return.
  screen.advance(2000);
  screen.fire(scroll(), 'onVisibleChange', JSON.stringify({ items: [{ id: block(screen, 'p1'), ratio: 1, top: 0 }], timeStamp: screen.now + 60_000 }));
  const [, last] = dwell().at(-1);
  assert.equal(dwell().at(-1)[0], 'h2');
  assert.ok(last <= 3000, `the hidden minute is not dwell (got ${last} ms)`);
});

test('In-page links scroll without a nav, opening the fold that holds a list item', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(
    linked => `${pageImports(linked)}
const doc = createDocument({ blocks: [
  paragraph([run('See '), run('the item', { link: '#i1' })], { id: 'p1' }),
  details('More', [list('bullet', [listItem('Hidden item', { id: 'i1' })], { id: 'l1' })], { id: 'd1' }),
] });
export function render() {
  return <page><JinshuView doc={doc} /></page>;
}
`,
  );
  const fold = () => screen.queryAll(n => n.tag === 'button' && textOf(n) === 'More')[0];
  assert.equal(fold().props.ariaExpanded, 0, 'folded at first');
  screen.press(screen.queryAll(n => n.tag === 'link')[0]);
  assert.equal(fold().props.ariaExpanded, 1);
  assert.equal(screen.queryAll(n => String(n.props.elementId ?? n.props.id ?? '').endsWith('-b-i1')).length, 1, 'the item carries the id the link reveals');
});

test('Played-only progress: what was watched before stays open, for the same source only', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const page = src => linked => `${pageImports(linked)}
const doc = createDocument({ blocks: [video('https://example.com/a.mp4', { durationMs: 10_000, chapters: [{ title: 'Start', atMs: 0 }, { title: 'Later', atMs: 6_000 }], id: 'v1' })] });
const progress = { blocks: {}, media: { v1: { src: ${JSON.stringify(src)}, played: [[0, 6500]], positionMs: 6500, durationMs: 10_000 } } };
export function render() {
  return <page><JinshuView doc={doc} progress={progress} mediaPolicy={{ seek: 'played-only' }} /></page>;
}
`;
  const open = (screen, title) => screen.queryAll(node => labelOf(node)?.endsWith(title))[0].props.ariaDisabled !== 1;
  assert.equal(open(await renderPage(page('https://example.com/a.mp4')), 'Later'), true);
  assert.equal(open(await renderPage(page('https://example.com/b.mp4')), 'Later'), false, 'a replaced video starts over');
});

test('Course rules on the video block: they tighten the app\'s policy, reach the player\'s scrubber and speeds, and its WebVTT shows as captions', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const page = (blockRules, appPolicy) => linked => `${pageImports(linked)}
const vtt = 'WEBVTT\\n\\n00:00.000 --> 00:05.000\\nHello there.';
const doc = createDocument({ blocks: [video('https://example.com/a.mp4', { durationMs: 10_000, chapters: [{ title: 'Start', atMs: 0 }, { title: 'Later', atMs: 6_000 }],
  subtitles: [{ lang: 'fr', label: 'Français', src: 'https://example.com/fr.vtt' }, { lang: 'en', label: 'English', vtt }], ...${JSON.stringify(blockRules)}, id: 'v1' })] });
export function render() {
  return <page><JinshuView doc={doc} mediaPolicy={${JSON.stringify(appPolicy)}} data-testid="c" /></page>;
}
`;
  const status = { loadState: 'ready', currentTime: 0, duration: 10, live: false, canSeek: true, paused: true, ended: false, buffering: false, seeking: false,
    bufferedAhead: 10, videoWidth: 1280, videoHeight: 720, playbackRate: 1, volume: 1, muted: false, quality: 'auto', qualities: [], error: null };
  const open = (screen, title) => screen.queryAll(node => labelOf(node)?.endsWith(title))[0].props.ariaDisabled !== 1;

  const screen = await renderPage(page({ seek: 'played-only', maxRate: 1.25 }, { seek: 'any', maxRate: 2 }));
  assert.equal(open(screen, 'Later'), false, 'the block holds its chapters back though the app allows any seek');
  screen.host.__lingxiaVideoCommand = () => '';
  screen.video(screen.queryAll(node => node.tag === 'video')[0], status);
  screen.slide(screen.getByTestId('c-video-v1-controls-scrub'), 9);
  assert.equal(screen.getByTestId('c-video-v1-controls-scrub').props.sliderValue, 1, 'the scrubber stops at what was played');
  screen.press(screen.getByTestId('c-video-v1-controls-settings'));
  const rates = screen.queryAll(node => String(node.testId ?? '').startsWith('c-video-v1-controls-rate-')).map(node => node.testId);
  assert.deepEqual(rates, ['c-video-v1-controls-rate-0.5', 'c-video-v1-controls-rate-0.75', 'c-video-v1-controls-rate-1', 'c-video-v1-controls-rate-1.25']);
  screen.video(screen.queryAll(node => node.tag === 'video')[0], { ...status, currentTime: 2 });
  assert.equal(textOf(screen.getByTestId('c-video-v1-captions')), 'Hello there.', 'the track that carries its text');

  screen.video(screen.queryAll(node => node.tag === 'video')[0], { ...status, canSeek: false });
  assert.equal(screen.queryAll(node => labelOf(node)?.endsWith('Start'))[0].props.enabled, 0, 'even a played chapter needs a player that can seek');

  const loose = await renderPage(page({ maxRate: 3 }, { seek: 'played-only', maxRate: 1.5 }));
  assert.equal(open(loose, 'Later'), false, 'a document cannot loosen the app\'s rule');
  loose.press(loose.getByTestId('c-video-v1-controls-settings'));
  assert.equal(loose.queryAll(node => node.testId === 'c-video-v1-controls-rate-2').length, 0);
});

test('Course: with seek none, a seek to the end goes back once without marking the end watched', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const sent = [];
  const screen = await renderPage(linked => `${pageImports(linked)}
const doc = createDocument({ blocks: [video('https://example.com/a.mp4', { durationMs: 60_000, seek: 'none', id: 'v1' })] });
const progress = { blocks: {}, media: { v1: { src: 'https://example.com/a.mp4', played: [[0, 30000]], positionMs: 20000, durationMs: 60_000 } } };
export function render() {
  const log = useLocal('');
  return <page>
    <JinshuView doc={doc} progress={progress} onObserve={events => log.set(log.value + events.filter(e => e.kind === 'played').map(e => JSON.stringify(e.range)).join('\\n') + '\\n')} />
    <text data-testid="log">{log.value}</text>
  </page>;
}
`);
  screen.host.__lingxiaVideoCommand = (_, op, value) => { if (op === 'seek') sent.push(value); return ''; };
  const status = { loadState: 'ready', currentTime: 0, duration: 60, live: false, canSeek: true, paused: false, ended: false, buffering: false, seeking: false,
    bufferedAhead: 10, videoWidth: 1280, videoHeight: 720, playbackRate: 1, volume: 1, muted: false, quality: 'auto', qualities: [], error: null };
  const report = (state, ...types) => screen.video(screen.queryAll(node => node.tag === 'video')[0], { ...status, ...state }, types.map(type => ({ type, currentTime: state.currentTime })));
  const tell = (currentTime, ...types) => report({ currentTime }, ...types);
  const landed = at => tell(at, 'timeupdate', 'seeked');
  const taken = () => sent.splice(0);

  tell(0, 'loadedmetadata');
  assert.deepEqual(taken(), [20], 'on where the reader was');
  landed(20);
  assert.deepEqual(taken(), [], 'the place it resumes at is not sent back');
  for (let at = 20.5; at <= 23; at += 0.5) tell(at, 'timeupdate');
  report({ currentTime: 40, seeking: true });
  landed(40);
  assert.deepEqual(taken(), [23], 'a media key took it away');
  landed(23);
  assert.deepEqual(taken(), [], 'and that is the end of it');
  tell(23.5, 'timeupdate');
  report({ currentTime: 60, paused: true, ended: true }, 'timeupdate', 'seeked', 'pause', 'ended');
  assert.deepEqual(taken(), [23.5], 'also from the end');
  landed(23.5);
  landed(0);
  assert.deepEqual(taken(), [], 'playing again from the start');
  const ranges = textOf(screen.getByTestId('log')).split('\n').filter(Boolean).map(line => JSON.parse(line));
  assert.deepEqual(ranges, [[20000, 23000], [23000, 23500]], 'the part jumped over was not watched');
});

// The reader on a live source, through the same channel messages Logic sends.
const live = async (source, { props = '', env } = {}) => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(
    linked => `import { useView } from '@lingxia/view';
import { JinshuView } from ${JSON.stringify(`${linked}/src/JinshuView/JinshuView`)};
function Reader() {
  const { actions } = useView();
  if (!actions?.syncDoc) return <view />;
  return <JinshuView channel={actions.syncDoc} docKey="w3" data-testid="w3" ${props} />;
}
export function render() {
  return <page><Reader /></page>;
}
`,
    { ...(env ? { env } : {}), channels: { syncDoc: (params, channel) => serveOn(source, params, channel) } },
  );
  await screen.settle();
  return screen;
};
const liveDoc = async () => {
  const { createDocument, heading, paragraph } = await import('../schema/index.ts');
  return createDocument({ title: 'Week 3', blocks: [heading(1, 'Week 3', { id: 'h' }), paragraph('First paragraph.', { id: 'p1' }), paragraph('Second paragraph.', { id: 'p2' })] });
};
const sourceOf = async () => {
  return createJinshuSource({ key: 'w3', defaultDoc: await liveDoc() });
};
const agentEditOn = async (source, id, find, replace) => {
  const { toolsOver } = await import('../testing/agent.mjs');
  return toolsOver({ w3: source }).edit({ key: 'w3', ops: [{ op: 'edit', id, find, replace }], mode: 'direct' });
};
const has = (screen, text) => screen.queryAll(n => n.tag === 'text' && textOf(n) === text).length > 0;
// The change bar at a block's start edge.
const markedBlocks = screen => screen.queryAll(n => n.props.insetInlineStart === -12 && n.props.width === 3 && n.props.background === 'accent')
  .map(n => n.parent.children.find(c => c !== n).props.elementId?.split('-b-').pop());
const pressNamed = (screen, name) => {
  const hit = screen.queryAll(n => n.tag === 'button' && (labelOf(n) === name || textOf(n) === name))[0];
  assert.ok(hit, `no button "${name}"`);
  screen.press(hit);
};

test('agent change while reading: a bar names the agent and the count, marks the block, View steps to it, Dismiss clears both; no Undo', async () => {
  const source = await sourceOf();
  const screen = await live(source);
  await agentEditOn(source, 'p2', 'Second', 'Agent');
  await screen.settle();
  assert.ok(has(screen, 'Codex changed 1 block'));
  assert.ok(has(screen, 'Agent paragraph.'));
  assert.ok(!has(screen, 'Undo this change'), 'a reader takes nothing back');
  assert.deepEqual(markedBlocks(screen), ['p2']);
  const bar = screen.getByTestId('w3-agent-bar');
  assert.equal(bar.props.role ?? bar.props.ariaRole, 'status');
  pressNamed(screen, 'View');
  await screen.settle();
  pressNamed(screen, 'Dismiss');
  await screen.settle();
  assert.ok(!has(screen, 'Codex changed 1 block'));
  assert.deepEqual(markedBlocks(screen), []);
  assert.equal(screen.queryAll(n => n.props['data-testid'] === 'w3-agent-bar' || n.props.testID === 'w3-agent-bar').length, 0);
});

test('agent change while away: the first reader to open is told, in its language', async () => {
  const { zh: zhEnv } = await import('../testing/harness.mjs');
  const source = await sourceOf();
  await agentEditOn(source, 'p1', 'First', 'Away');
  const screen = await live(source, { env: zhEnv.env });
  assert.ok(has(screen, '你不在时，Codex修改了1处'));
  const again = await live(source);
  assert.ok(!has(again, 'While you were away, Codex changed 1 block'), 'told once');
});

test('agent change undone elsewhere: the reader drops its bar', async () => {
  const source = await sourceOf();
  const screen = await live(source);
  const res = await agentEditOn(source, 'p2', 'Second', 'Agent');
  await screen.settle();
  assert.ok(has(screen, 'Codex changed 1 block'));
  source.undo(res.data.batchId);
  await screen.settle();
  assert.ok(!has(screen, 'Codex changed 1 block'));
  assert.ok(has(screen, 'Second paragraph.'));
});

test('agent writing: a mark names the agent above the block, with no Stop in a reader', async () => {
  const source = await sourceOf();
  const screen = await live(source);
  await agentEditOn(source, 'p2', 'Second', 'Agent');
  await screen.settle();
  assert.ok(has(screen, 'Codex is writing…'));
  assert.ok(!has(screen, 'Stop'));
  agentAs(source, source.getState().activities[0].origin).activity(null);
  await screen.settle();
  assert.ok(!has(screen, 'Codex is writing…'));
});

test('hasAgentActivity={false}: the change lands with no bar or mark', async () => {
  const source = await sourceOf();
  const screen = await live(source, { props: 'hasAgentActivity={false}' });
  await agentEditOn(source, 'p2', 'Second', 'Agent');
  await screen.settle();
  assert.ok(has(screen, 'Agent paragraph.'));
  assert.ok(!has(screen, 'Codex changed 1 block'));
  assert.ok(!has(screen, 'Codex is writing…'));
  assert.deepEqual(markedBlocks(screen), []);
});

// An 800-block document read with `scrollable`, as the engine's List builds it.
const longPage = (linked, extra = '') => `${pageImports(linked)}
const blocks = [];
for (let i = 0; i < 800; i++) blocks.push(i % 10 === 0 ? heading(2, 'Section ' + i, { id: 'b' + i }) : paragraph('Paragraph ' + i + '.', { id: 'b' + i }));
blocks[701] = video('https://example.com/v.mp4', { durationMs: 10_000, id: 'b701' });
const doc = createDocument({ title: 'Long', blocks });
export function render() {
  const nav = useJinshuNav();
  const log = useLocal('');
  return <page>
    <button data-testid="jump" onClick={() => nav.scrollTo('b700')}><text>Jump</text></button>
    <JinshuView doc={doc} nav={nav} scrollable ${extra} onObserve={events => log.set(log.value + events.map(e => JSON.stringify(e)).join('\\n') + '\\n')} className="grow basis-0 min-h-0" data-testid="r" />
    <text data-testid="log">{log.value}</text>
  </page>;
}
`;
const wired = value => (typeof value === 'string' ? JSON.parse(value) : value);
const builtBlocks = nodes => nodes.filter(n => /^r-block-b\d+$/.test(n.testId ?? '')).map(n => n.testId.slice('r-block-'.length));

test('scrollable: a long document builds only the rows near the screen, and a jump goes to its row', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const { decode } = await import('@lingxia/view/testing/wire');
  const screen = await renderPage(linked => longPage(linked));
  const list = () => screen.getByTestId('r-list');
  const keys = String(list().props.listItemKeys).split(',');
  assert.deepEqual([keys.length, keys[0], keys[701]], [802, '#head', 'b700'], 'the title row, every block by its id, the end mark');
  const first = builtBlocks(screen.nodes);
  assert.ok(first.length < 40, `a window of blocks, not 800 (built ${first.length})`);
  assert.equal(screen.lastRender().components < 40, true);

  screen.press(screen.getByTestId('jump'));
  const request = wired(list().props.listScroll);
  assert.deepEqual([request.index, request.align], [701, 'start'], 'the row of b700, after the title row');
  // Native picks the window around the anchor; the rows there are built, block 700 among them.
  const window = { start: 699, end: 705, leading: 699 * 60, trailing: 96 * 60 };
  const rows = decode(screen.host.__lingxiaPrepareWindows({ [list().props.listId]: window }));
  screen.host.__lingxiaCommit();
  assert.ok(rows.some(n => n.testId === 'r-block-b700'), 'block 700 shows');
  assert.ok(builtBlocks(rows).length < 10);
});

test('scrollable: a long document says where it ends, while its end shows; one that fits says nothing', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const { decode } = await import('@lingxia/view/testing/wire');
  const screen = await renderPage(linked => longPage(linked));
  const list = () => screen.getByTestId('r-list');
  const shown = (...rows) => screen.visible(list(), rows.map(([index, top]) => ({ index, ratio: 1, top })));
  const isMarked = () => {
    const rows = decode(screen.host.__lingxiaPrepareWindows({ [list().props.listId]: { start: 795, end: 802, leading: 795 * 60, trailing: 0 } }));
    screen.host.__lingxiaCommit();
    const row = rows.find(n => n.children?.some(child => child.testId === 'r-end'));
    const isSeen = row.children[0].props.opacity !== 0;
    assert.equal(Boolean(row.props.ariaHidden), !isSeen, 'heard only when seen');
    return isSeen;
  };
  shown([0, 0], [1, 40], [801, 600]);
  assert.equal(isMarked(), false, 'start and end at once: it fits');
  shown([1, -40], [801, 620]);
  assert.equal(isMarked(), false, 'only the mark made it scroll');
  shown([800, 500], [801, 620]);
  assert.equal(isMarked(), true, 'scrolled there');
  const drawn = screen.nodes;
  shown([800, 480], [801, 600]);
  assert.ok(screen.nodes === drawn, 'a step that changes nothing draws nothing');
  shown([799, 500], [800, 620]);
  assert.equal(isMarked(), false, 'the document grew');
  shown([1, -900], [801, 620]);
  assert.equal(isMarked(), true, 'one tall block, scrolled');
});

test('scrollable: the list reports by row key; dwell and position follow it', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(linked => longPage(linked));
  const list = () => screen.getByTestId('r-list');
  const facts = () => textOf(screen.getByTestId('log')).split('\n').filter(Boolean).map(line => JSON.parse(line));
  screen.visible(list(), [{ index: 0, ratio: 1, top: 0 }, { index: 1, ratio: 1, top: 60 }, { index: 2, ratio: 1, top: 100 }]);
  screen.advance(3000);
  screen.visible(list(), [{ index: 3, ratio: 1, top: -4 }]);
  const got = facts();
  assert.deepEqual(got.filter(f => f.kind === 'dwell').map(f => [f.blockId, f.dwellMs]), [['b0', 3000], ['b1', 3000]]);
  assert.deepEqual(got.filter(f => f.kind === 'position').map(f => [f.blockId, f.offset]), [['b0', 0], ['b2', 4]]);
});

test('scrollable: openAt and a jump without a nav anchor the list at the block row', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(
    linked => `import { JinshuView } from ${JSON.stringify(`${linked}/src/JinshuView/JinshuView`)};
import { createDocument, paragraph } from ${JSON.stringify(`${linked}/src/schema/index`)};
const blocks = [];
for (let i = 0; i < 300; i++) blocks.push(paragraph('Paragraph ' + i + '.', { id: 'b' + i }));
const doc = createDocument({ title: 'Long', blocks });
export function render() {
  return <page><JinshuView doc={doc} openAt="b250" scrollable progress={{ position: { blockId: 'b120', offset: 0 }, blocks: {}, media: {} }} className="grow basis-0 min-h-0" data-testid="r" /></page>;
}
`,
  );
  const anchor = () => wired(screen.getByTestId('r-list').props.listAnchor);
  assert.deepEqual({ ...anchor() }, { index: 251, align: 'start' }, 'opens at b250');
  screen.press(screen.getByTestId('r-resume'));
  assert.equal(wired(screen.getByTestId('r-list').props.listScroll).index, 121, 'Continue goes to b120');
});

test('Selection: every text a reader sees selects, however long the document, without the controls, bullets and line numbers', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const mount = props => renderPage(
    linked => `import { JinshuView } from ${JSON.stringify(`${linked}/src/JinshuView/JinshuView`)};
import { callout, codeBlock, createDocument, list, listItem, mathBlock, paragraph, table } from ${JSON.stringify(`${linked}/src/schema/index`)};
const doc = createDocument({ title: 'Long', blocks: [
  ...Array.from({ length: 80 }, (_, i) => paragraph('Paragraph ' + i, { id: 'p' + i })),
  list('ordered', [listItem('Buy milk', { id: 'i1' })], { id: 'l' }),
  table(['Week'], [['Limits']], { id: 't' }),
  callout('tip', [paragraph('Inside the tip', { id: 'cp' })], { id: 'c', title: 'Heads up' }),
  codeBlock('let a;', { id: 'k', language: 'ts' }),
  mathBlock('a^2', { id: 'm' }),
] });
export function render() { return <page><JinshuView doc={doc}${props} /></page>; }
`,
  );
  const selects = screen => screen.queryAll(n => {
    if (n.tag !== 'text') return false;
    for (let at = n; at; at = at.parent) if (at.props.userSelect !== undefined) return at.props.userSelect !== 'none';
    return false;
  }).map(textOf);
  const screen = await mount('');
  const shown = selects(screen);
  for (const text of ['Long', 'Paragraph 0', 'Paragraph 79', 'Buy milk', 'Week', 'Limits', 'Heads up', 'Inside the tip', 'let a;', 'a^2']) assert.ok(shown.includes(text), text);
  assert.ok(!shown.includes('1.') && !shown.includes('1') && !shown.includes('ts'), 'bullets, line numbers and the code header stay out');
  assert.equal(shown.filter(t => t.includes('a')).filter(t => t === 'a').length, 0, 'a formula copies as its LaTeX, not letter by letter');
  assert.deepEqual(selects(await mount(' userSelect="none"')), []);
});

const findPage = linked => `import { JinshuView, useJinshuNav } from ${JSON.stringify(`${linked}/src/JinshuView/JinshuView`)};
import { codeBlock, createDocument, details, list, listItem, paragraph, run, table } from ${JSON.stringify(`${linked}/src/schema/index`)};
const doc = createDocument({ title: 'Doc', blocks: [
  paragraph([run('The lim'), run('it one', { bold: true }), run(' and a limit two.')], { id: 'p1' }),
  table(['Week'], [['No Limit here']], { id: 't' }),
  details('More', [list('bullet', [listItem('Folded limit', { id: 'i1' })], { id: 'l1' })], { id: 'd1' }),
  codeBlock('let a;\\nlet limit;', { id: 'k', language: 'ts' }),
] });
export function render() {
  const nav = useJinshuNav();
  return <page><button data-testid="find" onClick={() => nav.openFind()}><text>Find</text></button><JinshuView doc={doc} nav={nav} data-testid="r" /></page>;
}
`;
const tinted = (screen, tone) => screen.queryAll(n => n.tag === 'span' && n.props.background === tone).map(textOf).join('|');

test('a file offers Open and Download only where the page takes them', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  for (const handler of ['', 'onFileClick={() => {}}']) {
    const screen = await renderPage(linked => `import { JinshuView } from ${JSON.stringify(`${linked}/src/index`)};
import { createDocument, fileBlock } from ${JSON.stringify(`${linked}/src/schema/index`)};
export function render() { return <page><JinshuView doc={createDocument({ blocks: [fileBlock('https://cdn.example/n.pdf', 'Notes', { id: 'f' })] })} ${handler} /></page>; }
`);
    assert.deepEqual(['Notes', 'Open', 'Download'].map(words => screen.queryAll(n => textOf(n) === words).length > 0), [true, handler !== '', handler !== '']);
  }
});

test('Find: Mod+F or the app\'s button opens it; every match is tinted, Enter steps through them, a fold opens for the one inside, Escape clears', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(findPage, { env: { pointer: 'fine', sizeClass: 'regular' } });
  const field = () => screen.queryAll(n => n.tag === 'input')[0];
  const told = () => textOf(screen.queryAll(n => n.props.role === 'status')[0]);
  const count = () => screen.queryAll(n => n.tag === 'text' && textOf(n).endsWith('/5'))[0].text;
  assert.equal(field(), undefined);
  assert.equal(screen.command('Mod+F'), true);
  for (const typed of ['li', 'lim', 'limit']) screen.type(field(), typed);
  assert.equal(count(), '1/5');
  assert.equal(told(), '', 'read aloud once the typing rests, not with every letter');
  await screen.advance(500);
  assert.equal(told(), '1 of 5');
  assert.equal(tinted(screen, 'accent-soft'), 'lim|it', 'the current match, across a change of marks');
  assert.equal(tinted(screen, 'warning-soft'), 'limit|Limit', 'the other matches on screen');
  screen.key(field(), 'Enter');
  assert.equal(tinted(screen, 'accent-soft'), 'limit');
  screen.key(field(), 'Enter');
  screen.key(field(), 'Enter');
  assert.equal(told(), '4 of 5');
  const fold = () => screen.queryAll(n => n.tag === 'button' && textOf(n) === 'More')[0];
  assert.equal(fold().props.ariaExpanded, 1);
  assert.equal(tinted(screen, 'accent-soft'), 'limit', 'the match in the fold');
  screen.press(fold());
  assert.equal(fold().props.ariaExpanded, 0, 'it closes again when asked');
  screen.key(field(), 'Shift+Enter');
  assert.equal(tinted(screen, 'accent-soft'), 'Limit', 'back to the table');
  screen.key(field(), 'Escape');
  assert.equal(field(), undefined);
  assert.ok(screen.queryAll(n => n.props.role === 'group').at(0).props.focusRequest, 'the keyboard goes on from the document');
  assert.equal(tinted(screen, 'warning-soft'), '');
  screen.press(screen.getByTestId('find'));
  assert.ok(field(), 'the app\'s button opens it too');
});

test('a scroll report redraws nothing of a reader that reports what is read', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(linked => `import { JinshuView } from ${JSON.stringify(`${linked}/src/JinshuView/JinshuView`)};
import { createDocument, heading, paragraph } from ${JSON.stringify(`${linked}/src/schema/index`)};
const doc = createDocument({ blocks: Array.from({ length: 300 }, (_, i) => i % 5 ? paragraph('Paragraph ' + i, { id: 'b' + i }) : heading(2, 'Heading ' + i, { id: 'b' + i })) });
export function render() {
  return <page><JinshuView doc={doc} onObserve={() => {}} scrollable className="grow basis-0 min-h-0" data-testid="r" /></page>;
}
`);
  const report = from => screen.visible(screen.getByTestId('r-list'), [0, 1, 2, 3].map(i => ({ index: from + i, ratio: 1, top: i * 60 })));
  report(1);
  for (const from of [3, 9, 20]) {
    screen.advance(1000);
    const before = screen.nodes;
    report(from);
    assert.ok(screen.nodes === before, `${screen.lastRender().components} components ran`);
  }
});

test('read aloud: a table is a grid of rows, headers and cells; a titled callout has its tone; a task is a checkbox', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(linked => `import { JinshuView } from ${JSON.stringify(`${linked}/src/JinshuView/JinshuView`)};
import { callout, createDocument, list, listItem, paragraph, table } from ${JSON.stringify(`${linked}/src/schema/index`)};
const doc = createDocument({ blocks: [
  table(['Name', 'Size'], [['a', '1'], ['b', '2']], { id: 't' }), callout('warning', [paragraph('x')], { title: [{ text: 'Mind the step' }] }), callout('tip', [paragraph('y')]),
  list('task', [listItem('Done one', { checked: true }), listItem('Open one', { checked: false })]),
] });
export function render() { return <page><JinshuView doc={doc} /></page>; }
`);
  const within = (node, role) => screen.queryAll(n => { let at = n; while (at && at !== node) at = at.parent; return at === node && n.props.role === role; });
  const [grid] = screen.queryAll(n => n.props.role === 'grid');
  const rows = within(grid, 'row');
  assert.deepEqual(rows.map(row => within(row, 'columnheader').length), [2, 0, 0]);
  assert.deepEqual(rows.map(row => within(row, 'gridcell').length), [0, 2, 2]);
  assert.deepEqual(screen.queryAll(n => n.props.role === 'group').map(labelOf), ['Warning'], 'an untitled one shows its tone as its title');
  const boxes = screen.queryAll(n => n.tag === 'checkbox');
  assert.deepEqual(boxes.map(n => [labelOf(n), Boolean(n.props.checked ?? n.props.value)]), [['Done one', true], ['Open one', false]]);
});

test('returning from Find announces a Markdown document by its leading heading', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(linked => `import { JinshuView, useJinshuNav } from ${JSON.stringify(`${linked}/src/JinshuView/JinshuView`)};
import { markdownToDocument } from ${JSON.stringify(`${linked}/src/schema/index`)};
const { doc } = markdownToDocument('# Week **three**');
export function render() {
  const nav = useJinshuNav();
  return <page><JinshuView doc={doc} nav={nav} /></page>;
}`, { env: { pointer: 'fine', sizeClass: 'regular' } });
  screen.command('Mod+F');
  screen.key(screen.queryAll(n => n.tag === 'input')[0], 'Escape');
  assert.equal(labelOf(screen.queryAll(n => n.props.role === 'group')[0]), 'Week three');
});

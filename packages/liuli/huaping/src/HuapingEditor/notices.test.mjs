// What waits for the person above the board, and how a suggestion's changes are counted and named.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderPage } from '../testing/harness.mjs';
import { flow, shape } from '../testing/make.mjs';
import { deleteOps, moveOps, textOps } from '../edit/edit.ts';
import { roughMeter } from '../geometry/text.ts';
import { ghostOf } from '../source/ghost.ts';

const drawing = flow();
const ghostFor = (ops, on = drawing) => ghostOf(on, { id: 's', origin: { kind: 'agent', id: 'a' }, ops, at: 1 });
const stepsOf = ghost => ghost.steps.map(({ kind, words, type, ends }) => [kind, ends && !words ? ends.map(end => end.words).join('>') : words || type]);

test('an arrow that followed a moved shape is shown but not counted', () => {
  const ghost = ghostFor(moveOps(drawing, ['login'], 40, 30));
  assert.deepEqual(stepsOf(ghost), [['move', 'Login']]);
  assert.ok(ghost.put.some(({ id }) => id === 'arrow'), 'the arrow still shows where it would run');
  assert.ok(ghost.put.some(({ id }) => id === 'login-text'));
  assert.equal(ghost.count, 1);
});

test('an arrow that changed by itself is counted', () => {
  const ghost = ghostFor([...moveOps(drawing, ['login'], 40, 30), { op: 'update', id: 'arrow', set: { strokeColor: '#e03131' } }]);
  assert.deepEqual(stepsOf(ghost).sort(), [['look', 'Login>Session'], ['move', 'Login']]);
});

test('a deleted shape takes its label along as one change, named by its words', () => {
  const ghost = ghostFor(deleteOps(drawing, ['session']));
  assert.deepEqual(stepsOf(ghost), [['delete', 'Session']]);
  assert.ok(ghost.gone.some(({ id }) => id === 'session-text'));
});

test('each kind of change has its name', () => {
  const kind = set => ghostFor([{ op: 'update', id: 'login', set }]).steps[0].kind;
  assert.equal(kind({ x: 9 }), 'move');
  assert.equal(kind({ width: 300 }), 'resize');
  assert.equal(kind({ angle: 1 }), 'turn');
  assert.equal(kind({ backgroundColor: '#ffc9c9' }), 'look');
  assert.equal(kind({ x: 9, backgroundColor: '#ffc9c9' }), 'change');
  assert.deepEqual(stepsOf(ghostFor(textOps(drawing, 'login', 'Welcome', roughMeter))), [['words', 'Login']], 'by the words on the drawing now');
  assert.deepEqual(stepsOf(ghostFor([{ op: 'add', elements: [shape('new', 'diamond', 0, 300, 90, 60)] }])), [['add', 'diamond']]);
});

/** The notices for a state of a drawing; the page keeps the review, and writes down what is said to Logic. */
const notices = ({ live = {}, ghost = null, props = '', width = 1000, env = {} } = {}) =>
  renderPage(
    linked => `import { useLocal } from '@lingxia/view';
import { Notices } from ${JSON.stringify(`${linked}/src/HuapingEditor/Notices`)};
const ghost: any = ${JSON.stringify(ghost)};
if (ghost) { ghost.replaced = new Set(ghost.replaced); ghost.altered = new Set(ghost.altered); }
export function render() {
  const review = useLocal<any>(null);
  const log = useLocal<string[]>([]);
  const camera = useLocal<any>(null);
  const copied = useLocal(false);
  const isRemote = useLocal(false);
  /** What the board does with a review put aside, and with the suggestions still waiting. */
  const left = useLocal<any>([]);
  const gone = useLocal<string[]>([]);
  const add = (line: unknown) => log.set([...log.value, JSON.stringify(line)]);
  void [copied, isRemote, left];
  const live: any = { suggestions: [], state: null, problem: null, agentBatch: null, lostWords: null, say: add, dismiss() {}, ...${JSON.stringify(live)} };
  if (!copied.value) live.copied = null;
  live.suggestions = live.suggestions.filter((each: any) => !gone.value.includes(each.id));
  live.say = (message: any) => { add(message); if (message.t === 'review') gone.set([...gone.value, message.id]); };
  return <page>
    <text data-testid="log">{log.value.join('\\n')}</text>
    <button data-testid="copied" onClick={() => copied.set(!copied.value)}><text>copied</text></button>
    <Notices live={live} suggestionIndex={0} onStep={() => {}} readOnly={false} ghost={live.suggestions.length ? ghost : null} isBefore={false} onBefore={() => {}} review={review.value} onReview={next => { if (next) left.set(next.left); review.set(next); }} agentBox={null} camera={camera} rest={{ x: 0, y: 0, zoom: 1 }} size={{ width: ${width}, height: 700 }} onShow={() => {}} asked={{ theirs: false }} testId="n" ${props} />
  </page>;
}
`,
    { env },
  );
const wordsOf = node => (node.text ?? '') + (node.children ?? []).map(wordsOf).join('');
const log = screen => wordsOf(screen.getByTestId('log')).split('\n').filter(Boolean).map(line => JSON.parse(line));
const has = (screen, id) => screen.queryAll(node => node.testId === id).length > 0;
const press = (screen, id) => screen.press(screen.getByTestId(id));
const pressed = (screen, label) => {
  let node = screen.queryAll(each => each.text === label || each.props?.ariaLabel === label).at(-1);
  while (node.tag !== 'button') node = node.parent;
  screen.press(node);
};

const LONG = 'A step whose words go on for much longer than any bar has room for';
const three = ghostFor([
  { op: 'update', id: 'login', set: { x: 40 } },
  { op: 'delete', ids: ['arrow'] },
  { op: 'add', elements: [{ ...shape('frame', 'frame', 0, 300, 400, 300), name: LONG }] },
]);
const plain = ghost => ({ ...ghost, replaced: [...ghost.replaced], altered: [...ghost.altered] });
const waiting = { live: { suggestions: [{ id: 's', origin: { kind: 'agent', id: 'a', label: 'Lingxi' }, ops: [], at: 1 }] }, ghost: plain(three) };
const at = (screen, place) => assert.ok(screen.getByText(`Change ${place} of 3`));

test('one by one, each change says what it does to what, with long words cut', async () => {
  const screen = await notices(waiting);
  assert.ok(screen.getByText('Lingxi suggests 3 changes'));
  press(screen, 'n-review-each');
  const said = [1, 2, 3].map(place => {
    at(screen, place);
    const text = wordsOf(screen.getByTestId('n-review').children[0]).replace(`Change ${place} of 3`, '');
    press(screen, 'n-review-next');
    return text;
  });
  at(screen, 1);
  assert.ok(said.includes('Move: Login'), said.join('|'));
  assert.ok(said.includes('Delete arrow: Login to Session'), said.join('|'));
  const long = said.find(text => text.startsWith('New: '));
  assert.ok(long.endsWith('…') && long.length < 50, long);
});

test('a link that comes with a change is told, as nothing on the drawing shows it', async () => {
  const one = ghostFor([{ op: 'update', id: 'login', set: { link: 'https://example.com' } }, { op: 'add', elements: [{ ...shape('doc', 'ellipse', 0, 300, 90, 60), link: 'https://elsewhere.example' }] }]);
  const screen = await notices({ ...waiting, ghost: plain(one) });
  press(screen, 'n-review-each');
  assert.ok(screen.getByText('Change: Login, with a link to https://example.com'));
  press(screen, 'n-review-next');
  assert.ok(screen.getByText('New: Ellipse, with a link to https://elsewhere.example'));
});

test('with a keyboard the arrows step and Enter keeps or leaves out; what is left out is not taken', async () => {
  const screen = await notices({ ...waiting, props: 'keys' });
  press(screen, 'n-review-each');
  const keep = () => screen.getByTestId('n-review-keep');
  assert.ok(wordsOf(screen.getByTestId('n-review')).includes('Enter'), 'the keys are told');
  screen.command('ArrowRight');
  at(screen, 2);
  screen.command('ArrowLeft');
  screen.command('ArrowLeft');
  at(screen, 3);
  screen.press(keep());
  screen.command('ArrowRight');
  at(screen, 1);
  press(screen, 'n-review-finish');
  assert.deepEqual(log(screen), [{ t: 'review', id: 's', answer: 'accept', only: three.ids.slice(0, 2) }]);
});

test('without a keyboard no keys are told, and none are taken from the page', async () => {
  const screen = await notices(waiting);
  press(screen, 'n-review-each');
  assert.ok(!wordsOf(screen.getByTestId('n-review')).includes('Enter'));
  screen.command('ArrowRight');
  at(screen, 1);
});

test('on a narrow board the original is an icon, still named', async () => {
  const [narrow, roomy] = [await notices({ ...waiting, width: 390 }), await notices(waiting)];
  assert.equal(wordsOf(narrow.getByTestId('n-before')), '');
  assert.equal(narrow.getByTestId('n-before').props.ariaLabel, 'Show original');
  assert.equal(wordsOf(roomy.getByTestId('n-before')), 'Show original');
});

const conflict = { live: { state: { saveStatus: 'conflict', conflictId: 'c', hasSaveAs: true } } };

test('neither side of a conflict is overwritten without a question that says what is lost', async () => {
  for (const [side, question] of [['mine', 'Keep mine'], ['theirs', 'Take the other one']]) {
    const screen = await notices({ live: { state: { saveStatus: 'conflict', conflictId: 'c', hasSaveAs: false } } });
    press(screen, `n-conflict-${side}`);
    assert.deepEqual(log(screen), [], 'asked first');
    pressed(screen, 'Cancel');
    assert.deepEqual(log(screen), []);
    press(screen, `n-conflict-${side}`);
    pressed(screen, question);
    assert.deepEqual(log(screen), [{ t: 'answer-conflict', id: 'c', answer: side }]);
  }
});

test('both versions and a copy are offered together, and replacing mine still asks first', async () => {
  const screen = await notices(conflict);
  assert.ok(has(screen, 'n-conflict-mine') && has(screen, 'n-conflict-copy'));
  press(screen, 'n-conflict-theirs');
  assert.ok(screen.getByText('The other version takes the place of what you drew since the last save. Undo brings yours back while the drawing is open.'));
  assert.deepEqual(log(screen), []);
  pressed(screen, 'Cancel');
  press(screen, 'n-conflict-copy');
  assert.deepEqual(log(screen), [{ t: 'answer-conflict', id: 'c', answer: 'copy' }], 'nothing is lost, so nothing is asked');
  assert.ok(has(screen, 'n-conflict-theirs'), 'the conflict is still there');
});

test('a draft that waits is tried again at once, and thrown away only after a question', async () => {
  const screen = await notices({ live: { state: { unreadDraftId: 'd' } } });
  press(screen, 'n-draft-discard');
  assert.deepEqual(log(screen), [], 'asked first');
  pressed(screen, 'Cancel');
  press(screen, 'n-draft-retry');
  press(screen, 'n-draft-discard');
  pressed(screen, 'Discard it');
  assert.deepEqual(log(screen), [{ t: 'answer-unread-draft', id: 'd', answer: 'bring-back' }, { t: 'answer-unread-draft', id: 'd', answer: 'discard' }]);
});

test('work of an earlier run is kept or given up with one press, and only where there may be drawn', async () => {
  const live = { state: { saveStatus: 'dirty', restoredDraftId: 'r' } };
  const screen = await notices({ live });
  press(screen, 'n-restored-discard');
  press(screen, 'n-restored-keep');
  assert.deepEqual(log(screen), [{ t: 'answer-restored-draft', id: 'r', answer: 'discard' }, { t: 'answer-restored-draft', id: 'r', answer: 'keep' }]);
  assert.ok(!has(await notices({ live, props: 'readOnly' }), 'n-restored'));
});

test('the other version can be looked at, and is put away with the conflict', async () => {
  const none = await notices(conflict);
  assert.ok(!has(none, 'n-conflict-show'), 'not offered where the board cannot show it');
  const screen = await notices({ ...conflict, props: 'isRemoteShown={isRemote.value} onRemote={is => { isRemote.set(is); add(is); }}' });
  press(screen, 'n-conflict-show');
  assert.equal(screen.getByTestId('n-conflict-show').props.ariaPressed, 1);
  press(screen, 'n-conflict-copy');
  // Both are told in one press; the page keeps the last line.
  assert.equal(screen.getByTestId('n-conflict-show').props.ariaPressed ?? 0, 0);
  assert.deepEqual(log(screen).at(-1), { t: 'answer-conflict', id: 'c', answer: 'copy' });
});

test('after a copy was saved it says so once, until it is dismissed', async () => {
  const screen = await notices({ live: { copied: 'mine' } });
  assert.ok(!has(screen, 'n-copied'));
  press(screen, 'copied');
  assert.match(wordsOf(screen.getByTestId('n-copied')), /saved as a copy.*other version/);
  pressed(screen, 'Dismiss');
  assert.ok(!has(screen, 'n-copied'));
});

test('Show is there while a bar or the notice covers part of the change', async () => {
  const { box } = three;
  const props = top => `camera={{ value: null } as any} rest={{ x: ${20 - box.x}, y: ${20 - box.y}, zoom: 0.5 }} inset={{ left: 0, top: ${top}, right: 0, bottom: 0 }}`;
  const shows = screen => has(screen, 'n-show');
  const at = async top => shows(await notices({ ...waiting, props: props(top) }));
  assert.equal(await at(0), false);
  assert.equal(await at(120), true);
});

test('a review put aside is taken up with what was left out', async () => {
  const screen = await notices({ ...waiting, props: 'left={left.value}' });
  press(screen, 'n-review-each');
  press(screen, 'n-review-keep');
  pressed(screen, 'Dismiss');
  press(screen, 'n-review-each');
  assert.equal(screen.getByTestId('n-review-keep').props.ariaPressed ?? 0, 0);
  assert.ok(screen.getByText('Accept 2'));
});

test('leaving out every change is a rejection, with its Undo; taking the next one does not bring it back', async () => {
  const [first] = waiting.live.suggestions;
  const screen = await notices({ ...waiting, live: { suggestions: [first, { ...first, id: 'next' }] } });
  const leaveOut = count => {
    press(screen, 'n-review-each');
    for (let i = 0; i < count; i++) {
      press(screen, 'n-review-keep');
      press(screen, 'n-review-next');
    }
    press(screen, 'n-review-finish');
  };
  leaveOut(3);
  leaveOut(1);
  assert.deepEqual(log(screen).map(({ id, answer }) => [id, answer]), [['s', 'reject'], ['next', 'accept']]);
  assert.ok(!has(screen, 'n-rejected'));
  const alone = await notices(waiting);
  press(alone, 'n-review-each');
  for (let i = 0; i < 3; i++) {
    press(alone, 'n-review-keep');
    press(alone, 'n-review-next');
  }
  press(alone, 'n-review-finish');
  press(alone, 'n-reopen');
  assert.deepEqual(log(alone).at(-1), { t: 'undo-batch', batch: 's' });
});

test('the answer to a review names what is taken', async () => {
  const answer = async leftOut => {
    const screen = await notices(waiting);
    press(screen, 'n-review-each');
    for (let i = 0; i < leftOut; i++) {
      press(screen, 'n-review-keep');
      press(screen, 'n-review-next');
    }
    press(screen, 'n-review-finish');
    return log(screen)[0];
  };
  assert.deepEqual(await answer(0), { t: 'review', id: 's', answer: 'accept' });
  assert.deepEqual((await answer(1)).only, three.ids.slice(1));
  assert.deepEqual((await answer(2)).only, three.ids.slice(2));
});

const gone = { missing: 'not-found', saveStatus: 'dirty', hasSave: true, hasSaveAs: true };
for (const [name, state, words, copy, again] of [
  ['with something to save', gone, /It was moved or deleted/, true, 'save'],
  ['with nothing to save', { ...gone, saveStatus: 'saved' }, /It was moved or deleted/, true, 'refresh'],
  ['that may not be reached', { ...gone, missing: 'access-revoked' }, /no longer has access/, true, 'save'],
  ['in an app that saves no copies', { ...gone, hasSaveAs: false }, /It was moved or deleted/, false, 'save'],
  ['while a conflict waits too', { ...gone, conflictId: 'c' }, /It was moved or deleted/, true, 'save'],
])
  test(`a drawing whose file is gone, ${name}, says so and offers what helps`, async () => {
    const screen = await notices({ live: { state } });
    assert.match(wordsOf(screen.getByTestId('n-file-missing')), words);
    assert.equal(has(screen, 'n-save-copy'), copy);
    press(screen, 'n-look-again');
    assert.deepEqual(log(screen).at(-1), { t: again });
  });

test('what the app says to the person stands with the failed save, and with the copy that failed', async () => {
  const message = 'Your plan is full';
  const save = await notices({ live: { state: { saveStatus: 'failed', hasSave: true, saveNotice: message } } });
  assert.match(wordsOf(save.getByTestId('n-save-failed')), new RegExp(message));
  const copy = await notices({ live: { problem: { code: 'COPY_FAILED', message: 'HTTP 507' }, problemNotice: message } });
  assert.match(wordsOf(copy.getByTestId('n-problem')), new RegExp(message));
  assert.doesNotMatch(wordsOf(copy.getByTestId('n-problem')), /507/);
});

test('a file that is not saved over can be saved as a copy', async () => {
  const screen = await notices({ live: { state: { saveStatus: 'failed', isNotWhole: true, hasSave: true, hasSaveAs: true } } });
  assert.ok(!has(screen, 'n-save-failed'), 'trying again would not help');
  press(screen, 'n-save-copy');
  assert.deepEqual(log(screen), [{ t: 'save-as' }]);
});

test('in RTL the left arrow follows Next and the right arrow goes back', async () => {
  const screen = await notices({ ...waiting, props: 'keys', env: { direction: 'rtl' } });
  press(screen, 'n-review-each');
  screen.command('ArrowLeft');
  at(screen, 2);
  screen.command('ArrowRight');
  at(screen, 1);
});

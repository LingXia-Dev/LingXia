// All taken back and all brought again, at random: each step on the way shows the drawing as it was between two steps.
import { it } from 'node:test';
import assert from 'node:assert/strict';
import { addOps, deleteOps, moveOps, resizeOps, styleOps, textOps, turnOps } from '../edit/edit.ts';
import { boundsOf } from '../geometry/box.ts';
import { roughMeter } from '../geometry/text.ts';
import { sketch } from '../schema/index.ts';
import { newId } from '../edit/create.ts';
import { renderPage } from '../testing/harness.mjs';
import { channel, shape } from '../testing/make.mjs';
import { dice } from '../testing/world.mjs';
import { createHuapingSource } from './source.ts';

const SEEDS = Number(process.env.SEEDS ?? 60);
const FIRST = Number(process.env.FIRST ?? 1);
const start = () => sketch().shape('a', 'rectangle', [0, 0, 140, 70], { text: 'First' }).shape('b', 'ellipse', [300, 0, 140, 70]).arrow('ab', 'a', 'b').drawing();
const isAdas = ({ id }) => id.startsWith('ada');
/** What there is to see, without what an agent has beside it. */
const seen = ({ elements }) => elements.filter(each => !each.isDeleted && !isAdas(each)).map(({ version, versionNonce, updated, index, boundElements, ...rest }) => Object.fromEntries(Object.entries(rest).filter(([, value]) => value !== null)));

function anyChange(random, drawing, count) {
  const pick = all => all[Math.floor(random() * all.length)];
  const all = drawing.elements.filter(each => !each.isDeleted && !isAdas(each) && ['rectangle', 'ellipse'].includes(each.type));
  const add = () => addOps(drawing, [shape(`s${count}`, 'rectangle', Math.floor(random() * 900), 200 + Math.floor(random() * 500), 140, 70)], roughMeter);
  if (all.length < 2) return add();
  const { id, ...one } = pick(all);
  const box = boundsOf(one);
  return pick([
    add,
    () => moveOps(drawing, [id], 1 + Math.floor(random() * 90), 7),
    () => moveOps(drawing, [id], 1 + Math.floor(random() * 90), 7),
    () => resizeOps(drawing, [id], box, { ...box, width: 100 + Math.floor(random() * 200) }, roughMeter),
    () => textOps(drawing, id, `word${count}`, roughMeter),
    () => styleOps(drawing, [id], { strokeWidth: 1 + count }, roughMeter),
    () => turnOps(drawing, [id], 0.1 + random(), [box.x, box.y], roughMeter),
    () => deleteOps(drawing, [id]),
  ])();
}

/** Drives `board` and keeps by itself the steps that there should be: one goes with the last only when that is its neighbor. */
async function walk(random, board, { hasAgent = false, keepsStep = false } = {}) {
  const done = [];
  let undone = [];
  const told = [];
  const turn = async (from, to, say) => {
    // What an agent did at once is not the person's to step back over: it stays where it is, and still parts what is around it.
    const [step] = from.splice(from.findLastIndex(({ other }) => other), 1);
    await say();
    assert.deepEqual(seen(board.now()), step.other, told.join(', '));
    to.push({ step: keepsStep ? step.step : null, other: step.mine, mine: step.other });
  };
  for (let count = 0; count < 30; count++) {
    const roll = random();
    const before = seen(board.now());
    if (roll < 0.15 && done.some(each => each.other)) {
      told.push('undo');
      await turn(done, undone, board.undo);
    } else if (roll < 0.22 && undone.length) {
      told.push('redo');
      await turn(undone, done, board.redo);
    } else if (hasAgent && roll < 0.35) {
      told.push('ada');
      board.agent(count);
      done.push({ step: null });
      assert.deepEqual(seen(board.now()), before);
    } else {
      const ops = anyChange(random, board.now(), count);
      const step = ['typed', 'cropped', `s${count}`][Math.floor(random() * 3)];
      told.push(`${ops[0]?.op} as ${step}`);
      await board.change(ops, step);
      const after = seen(board.now());
      if (JSON.stringify(before) === JSON.stringify(after)) continue;
      const last = done.at(-1);
      if (last?.step === step) last.mine = after;
      else done.push({ step, other: before, mine: after });
      undone = [];
    }
  }
  told.push('all back');
  const hasSteps = () => done.some(({ other }) => other);
  assert.equal(board.canUndo(), hasSteps());
  while (hasSteps()) await turn(done, undone, board.undo);
  assert.equal(board.canUndo(), false, told.join(', '));
  told.push('all again');
  while (undone.length) await turn(undone, done, board.redo);
  assert.equal(board.canRedo(), false);
}

for (const hasAgent of [false, true])
  it(`in a source${hasAgent ? ', with an agent that draws in between' : ''}`, async () => {
    for (let seed = FIRST; seed < FIRST + SEEDS; seed++) {
      const source = createHuapingSource({ key: 'k', load: async () => ({ drawing: start(), version: '1' }) });
      await source.open();
      const page = channel();
      source.serve({ role: 'editor' }, page);
      const now = () => source.getState().drawing;
      const ada = source.agent({ id: 'ada', label: 'Ada' });
      try {
        await walk(dice(seed), {
          now,
          change: (ops, step) => page.say({ t: 'ops', id: newId(), step, at: 1, ops }),
          undo: () => source.undo(), redo: () => source.redo(),
          canUndo: () => source.getState().canUndo, canRedo: () => source.getState().canRedo,
          agent: count => assert.equal(ada.edit(plan => plan.shape(`ada${count}`, 'rectangle', [count * 200, 2_000, 90, 60]), { mode: 'direct' }).status, 'applied'),
        }, { hasAgent });
      } catch (error) {
        error.message = `seed ${seed}: ${error.message}`;
        throw error;
      }
      await source.close({ force: true });
    }
  });

it('on a board the page holds', async () => {
  const screen = await renderPage(linked => `import { useLocal } from '@lingxia/view';
import { usePageDrawing } from ${JSON.stringify(`${linked}/src/internal/usePageDrawing`)};
export function render() {
  const first = useLocal<any>(null);
  return <page><input aria-label="First" data-testid="first" value="" onChange={text => first.set(JSON.parse(text))} />{first.value && <Board key={first.value.seed} first={first.value.drawing} />}</page>;
}
function Board({ first }: { first: any }) {
  const live = usePageDrawing(first, { onChange() {} });
  const on = (text: string) => { const { ops, step, t } = JSON.parse(text); if (t) live.say({ t } as never); else live.commit(ops, step); };
  return <view><input aria-label="Say" data-testid="on" value="" onChange={on} /><text data-testid="out">{JSON.stringify([live.now(), live.state])}</text></view>;
}`);
  for (let seed = FIRST; seed < FIRST + Math.ceil(SEEDS / 6); seed++) {
    screen.type(screen.getByTestId('first'), JSON.stringify({ seed, drawing: start() }));
    const out = () => { const { text, props } = screen.getByTestId('out'); return JSON.parse(text ?? props.text); };
    const say = message => screen.type(screen.getByTestId('on'), JSON.stringify(message));
    await walk(dice(seed), { now: () => out()[0], change: (ops, step) => say({ ops, step }), undo: () => say({ t: 'undo' }), redo: () => say({ t: 'redo' }), canUndo: () => out()[1].canUndo, canRedo: () => out()[1].canRedo }, { keepsStep: true });
  }
});

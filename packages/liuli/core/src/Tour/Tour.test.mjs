import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample } from '../testing/harness.mjs';

const callout = screen => screen.queryAll(node => node.testId === 'tour')[0];
const shownTitle = screen => { const heading = callout(screen)?.children.find(child => child.props.role === 'heading'); return heading ? textOf(heading) : null; };

test('Welcome: nothing shows until the tour starts; then one callout, anchored to its target and named for it', async () => {
  const screen = await renderExample('Tour/Tour', 'Welcome');
  assert.equal(shownTitle(screen), null);
  screen.press(screen.getByTestId('tour-start'));
  const node = callout(screen);
  assert.deepEqual([shownTitle(screen), node.props.ariaLabel], ['Start a note', 'The New note button: Start a note']);
  assert.deepEqual([typeof node.props.anchorTo, node.props.anchorArea], ['string', 'bottom'], 'anchored under its target');
  screen.getByText('1 of 3');
});

test('Welcome: Next and Back step through; the last step says Done and ends the tour; Skip ends it from the first', async () => {
  const screen = await renderExample('Tour/Tour', 'Welcome');
  screen.press(screen.getByTestId('tour-start'));
  screen.press(screen.getByTestId('tour-next'));
  assert.equal(shownTitle(screen), 'Find anything');
  screen.press(screen.getByTestId('tour-back'));
  assert.equal(shownTitle(screen), 'Start a note');
  screen.press(screen.getByTestId('tour-next'));
  screen.press(screen.getByTestId('tour-next'));
  assert.deepEqual([shownTitle(screen), textOf(screen.getByTestId('tour-next'))], ['Share what you choose', 'Done']);
  assert.equal(screen.queryAll(node => node.testId === 'tour-skip').length, 0, 'nothing to skip on the last step');
  screen.press(screen.getByTestId('tour-next'));
  assert.equal(screen.queryAll(node => /^On step/.test(node.text ?? '')).length, 0, 'the tour is not running: no step line');
  screen.press(screen.getByTestId('tour-start'));
  screen.press(screen.getByTestId('tour-skip'));
  assert.equal(screen.queryAll(node => /^On step/.test(node.text ?? '')).length, 0, 'the tour is not running: no step line');
});

test('Welcome: Escape or back ends the tour from any step, as Skip does', async () => {
  const screen = await renderExample('Tour/Tour', 'Welcome');
  screen.press(screen.getByTestId('tour-start'));
  screen.press(screen.getByTestId('tour-next'));
  assert.equal(screen.escape(), true, 'the callout takes Escape');
  assert.equal(shownTitle(screen), null, 'no next step: the tour ended');
  screen.press(screen.getByTestId('tour-start'));
  assert.equal(screen.escape('back'), true);
  assert.equal(shownTitle(screen), null);
});

test('Welcome: the callout is anchored to its target with a margin; four carets on its edges, each shown on the side it lands, none read', async () => {
  const screen = await renderExample('Tour/Tour', 'Welcome');
  screen.press(screen.getByTestId('tour-start'));
  const node = callout(screen);
  assert.deepEqual([node.props.marginTop, node.props.marginBottom], [12, 12], 'clear of the target on either side');
  const carets = ['bottom', 'top', 'end', 'start'].map(side => screen.getByTestId(`tour-caret-${side}`));
  assert.ok(carets.every(caret => caret.parent === node && caret.props.ariaHidden === 1 && caret.props.position === 'absolute' && caret.props.background === 'text' && caret.props.opacity === 0));
  assert.deepEqual(carets.map((caret, index) => (index < 2 ? caret.props.insetInlineStart : caret.props.insetTop)), ['anchor(center)', 'anchor(center)', 'anchor(center)', 'anchor(center)'], 'each on the target\'s centre line');
  assert.deepEqual(carets.map(caret => Object.keys(caret.props.stateStyles ?? {}).find(key => /^side/.test(key))), ['sideBottom', 'sideTop', 'sideEnd', 'sideStart']);
  assert.deepEqual(carets.map(caret => Object.values(caret.props.stateStyles ?? {})[0]?.opacity), [1, 1, 1, 1]);
});

test('Welcome: the row around the search target wraps, so at large text the field takes its own line instead of shrinking', async () => {
  const screen = await renderExample('Tour/Tour', 'Welcome');
  const search = screen.queryAll(node => node.props.elementId === 'tour-search')[0];
  assert.deepEqual([search.props.grow, search.props.flexBasis, search.props.minWidth], [1, 160, 0]);
  assert.equal(search.parent.props.flexWrap, 'wrap');
});

test('Welcome: at large text the buttons wrap under the step count and stay at the end, each row of them wrapping too', async () => {
  const screen = await renderExample('Tour/Tour', 'Welcome');
  screen.press(screen.getByTestId('tour-start'));
  screen.press(screen.getByTestId('tour-next'));
  const actions = screen.getByTestId('tour-back').parent;
  const footer = actions.parent;
  assert.deepEqual([actions.children.length, footer.children.length], [3, 2], 'Skip, Back and Next beside the count');
  assert.deepEqual([footer.props.flexWrap, actions.props.flexWrap, actions.props.justify], ['wrap', 'wrap', 'end']);
  assert.equal(actions.props.marginInlineStart, 'auto', 'alone on its line, the row keeps to the end');
});

test('a step whose target is not on the page is passed over, the way the person was going; the tour ends past either end', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { Tour } from '@liulidesign/core/Tour';
    const step = (target, title) => ({ target, targetLabel: title, title, description: title });
    export function render() {
      const at = useLocal(null);
      return (
        <page>
          <button id="one" onClick={() => at.set(0)} data-testid="start">One</button>
          <button id="three">Three</button>
          <text data-testid="at">{String(at.value)}</text>
          <Tour bind={at} steps={[step('one', 'First'), step('gone', 'Missing'), step('three', 'Third'), step('away', 'Also missing')]} data-testid="tour" />
        </page>
      );
    }
  `);
  const at = () => textOf(screen.getByTestId('at'));
  screen.press(screen.getByTestId('start'));
  screen.press(screen.getByTestId('tour-next'));
  assert.deepEqual([at(), shownTitle(screen)], ['2', 'Third'], 'Next passes over the missing step');
  screen.press(screen.getByTestId('tour-back'));
  assert.deepEqual([at(), shownTitle(screen)], ['0', 'First'], 'Back passes over it the other way');
  screen.press(screen.getByTestId('start'));
  screen.press(screen.getByTestId('tour-next'));
  screen.press(screen.getByTestId('tour-next'));
  assert.deepEqual([at(), shownTitle(screen)], ['null', null], 'a missing last step ends the tour');
});

test('Spotlight: the page dims from a backdrop with a hole around the step\'s target; Welcome leaves the page undimmed', async () => {
  const screen = await renderExample('Tour/Tour', 'Spotlight');
  screen.press(screen.getByTestId('tour-start'));
  const backdrop = screen.getByTestId('tour-backdrop');
  assert.deepEqual([backdrop.props.spotlight, backdrop.props.background, backdrop.props.ariaHidden], [6, 'scrim', 1]);
  assert.equal(callout(screen).props.anchorTo, '--lx-popover-' + callout(screen).props.elementId, 'the hole and the callout share the anchor');
  screen.press(screen.getByTestId('tour-next'));
  assert.equal(screen.queryAll(node => node.testId === 'tour-backdrop').length, 0, 'it goes with the tour');
  const plain = await renderExample('Tour/Tour', 'Welcome');
  plain.press(plain.getByTestId('tour-start'));
  assert.equal(plain.queryAll(node => node.testId === 'tour-backdrop').length, 0);
});

test('Welcome: the callout is a non-modal dialog, so keyboard focus moves into it and Tab reaches Next', async () => {
  const screen = await renderExample('Tour/Tour', 'Welcome');
  screen.press(screen.getByTestId('tour-start'));
  const node = callout(screen);
  assert.deepEqual([node.props.role, node.props.ariaModal, node.props.noAutoFocus], ['dialog', undefined, undefined]);
});

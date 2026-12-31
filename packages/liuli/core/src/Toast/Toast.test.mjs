import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample, renderPage, isSpinner } from '../testing/harness.mjs';
// A wire prop as text, to match against: a structured one is its JSON.
const text = value => typeof value === 'string' ? value : JSON.stringify(value);

const texts = (screen, role) => screen.queryAll(node => node.props.role === role && node.tag === 'text').map(textOf);
// What the live texts of a role say now, ignoring the cleared ones.
const live = (screen, role) => texts(screen, role).filter(text => text !== '');
const shown = screen => screen.queryAll(node => node.testId === 'toast');
const message = screen => textOf(shown(screen)[0].children.find(node => node.tag === 'text'));

test('Archive: a toast shows and is announced; Undo runs and closes it', async () => {
  const screen = await renderExample('Toast/Toast', 'Archive');
  assert.equal(shown(screen).length, 0);
  assert.deepEqual(live(screen, 'status'), []);
  screen.press(screen.getByTestId('archive-q3-plan'));
  assert.equal(shown(screen).length, 1);
  assert.equal(message(screen), '“Q3 plan” archived');
  assert.deepEqual(live(screen, 'status'), ['“Q3 plan” archived']);
  assert.deepEqual(live(screen, 'alert'), []);
  screen.press(screen.getByTestId('toast-action'));
  assert.equal(shown(screen).length, 0);
  screen.getByTestId('archive-q3-plan');
});

test('Archive: the dismiss button is named and closes the toast', async () => {
  const screen = await renderExample('Toast/Toast', 'Archive');
  screen.press(screen.getByTestId('archive-reading-list'));
  const dismiss = screen.getByTestId('toast-dismiss');
  assert.equal(dismiss.props.ariaLabel, 'Dismiss');
  screen.press(dismiss);
  assert.equal(shown(screen).length, 0);
  assert.equal(screen.queryAll(node => node.testId === 'archive-reading-list').length, 0);
});

test('Archive: a swipe to either side closes it; a drag back to rest keeps it', async () => {
  const screen = await renderExample('Toast/Toast', 'Archive');
  screen.press(screen.getByTestId('archive-q3-plan'));
  const card = () => screen.queryAll(node => node.props.drag !== undefined)[0];
  assert.equal(card().props.role, 'group');
  assert.equal(card().props.ariaLabel, '“Q3 plan” archived');
  screen.drag(card(), { phase: 'start' });
  screen.drag(card(), { phase: 'end', index: 1, velocity: 0 });
  assert.equal(shown(screen).length, 1);
  screen.drag(card(), { phase: 'end', index: 2, velocity: 900 });
  assert.equal(shown(screen).length, 0);
});

test('Tones: toasts queue and show one at a time; a danger toast is an alert', async () => {
  const screen = await renderExample('Toast/Toast', 'Tones');
  screen.press(screen.getByTestId('show-success'));
  screen.press(screen.getByTestId('show-danger'));
  assert.equal(shown(screen).length, 1);
  assert.equal(message(screen), 'Changes saved');
  assert.deepEqual(live(screen, 'status'), ['Changes saved']);
  screen.press(screen.getByTestId('toast-dismiss'));
  assert.equal(message(screen), 'Could not save the note');
  assert.deepEqual(live(screen, 'status'), []);
  assert.deepEqual(live(screen, 'alert'), ['Could not save the note']);
  screen.press(screen.getByTestId('toast-dismiss'));
  assert.equal(shown(screen).length, 0);
});

test('Tones: the same message twice in a row is announced twice, by a live text that was cleared first', async () => {
  const screen = await renderExample('Toast/Toast', 'Tones');
  screen.press(screen.getByTestId('show-success'));
  screen.press(screen.getByTestId('show-success'));
  const first = texts(screen, 'status');
  assert.deepEqual(first.filter(text => text !== ''), ['Changes saved']);
  screen.press(screen.getByTestId('toast-dismiss'));
  const second = texts(screen, 'status');
  assert.equal(message(screen), 'Changes saved');
  const speaking = second.findIndex(text => text === 'Changes saved');
  assert.ok(speaking >= 0);
  assert.equal(first[speaking], '', 'the live text now speaking was empty in the frame before, so its text changed');
});

test('Progress: a toast with the same id updates in place instead of queueing', async () => {
  const screen = await renderExample('Toast/Toast', 'Progress');
  screen.press(screen.getByTestId('upload'));
  screen.press(screen.getByTestId('upload'));
  assert.equal(shown(screen).length, 1);
  assert.equal(message(screen), 'Uploading photos: 2 of 3 done');
  screen.press(screen.getByTestId('upload'));
  assert.equal(message(screen), 'All 3 photos uploaded');
  screen.press(screen.getByTestId('toast-dismiss'));
  assert.equal(shown(screen).length, 0);
});

test('Progress: busy until done: a spinner, no glyph, reported busy, never closing by itself; the result closes on its own', async () => {
  const screen = await renderExample('Toast/Toast', 'Progress');
  screen.press(screen.getByTestId('upload'));
  const card = () => shown(screen)[0];
  const inside = node => [node, ...(node.children ?? []).flatMap(inside)];
  const marks = () => inside(card()).filter(isSpinner);
  assert.equal(card().props.ariaBusy, 1);
  assert.equal(marks().length, 1);
  assert.ok(marks()[0].props.ariaHidden);
  assert.equal(layer(screen).props.closeAfterMs, undefined);
  assert.deepEqual(live(screen, 'status'), ['Uploading photos: 1 of 3 done']);
  screen.press(screen.getByTestId('upload'));
  screen.press(screen.getByTestId('upload'));
  assert.equal(card().props.ariaBusy, undefined);
  assert.equal(layer(screen).props.closeAfterMs, 5000);
  assert.deepEqual(live(screen, 'status'), ['All 3 photos uploaded']);
});

test('Faces: at accessibility text sizes an action goes under its message; at the default size it sits beside it', async () => {
  for (const [textScale, isUnder] of [[1, false], [2, true]]) {
    const screen = await renderExample('Toast/Toast', 'Faces', { env: { textScale } });
    const retry = screen.queryAll(node => node.tag === 'text' && textOf(node) === 'Retry')[0];
    const card = screen.queryAll(node => node.children?.some(child => child.tag === 'text' && textOf(child) === 'Could not save the note'))[0];
    assert.equal(card.props.flexDirection === 'row' || card.props.direction === 'row', !isUnder, `textScale ${textScale}`);
    assert.ok(retry);
  }
});

test('Faces: an action label too long to sit beside the message goes under it, as at large text', async () => {
  const screen = await renderExample('Toast/Toast', 'Faces');
  const message = 'Could not save the note';
  const words = () => screen.queryAll(node => node.tag === 'text' && textOf(node) === message)[0];
  const face = () => { let at = words().parent; while (at.props.flexDirection !== 'row') at = at.parent; return at; };
  const beside = () => words().parent === face();
  // The action's own box, around its button.
  const action = () => screen.queryAll(node => node.tag === 'view' && node.children.length === 1 && node.children[0].tag === 'button' && textOf(node) === 'Retry')[0];
  assert.ok(beside());
  screen.layout(face(), { width: 358, height: 48 });
  screen.layout(action(), { width: 60, height: 32, minContentWidth: 60, maxContentWidth: 60 });
  assert.ok(beside(), 'a short label: beside the message');
  // "Retry" in a language 40% longer and more, on a phone's card: the message would be left a few words a line.
  screen.layout(action(), { width: 170, height: 32, minContentWidth: 170, maxContentWidth: 170 });
  assert.ok(!beside(), 'a long label: under the message, which keeps the card\'s width');
  assert.equal(textOf(action()), 'Retry');
});

test('like the reference, the toast sits in the bottom end corner on any screen, as wide as the region up to 400 pt', async () => {
  for (const pointer of ['coarse', 'fine']) {
    const screen = await renderExample('Toast/Toast', 'Tones', { env: { pointer } });
    screen.press(screen.getByTestId('show-info'));
    assert.deepEqual([region(screen).props.justify, region(screen).props.align, region(screen).props.paddingBottom], ['end', 'end', 16], pointer);
    // The top-layer box is the corner, not the page: on a touch screen the bottom row, with a pointer the card and its gap.
    const { insetTop, insetBottom, insetInlineStart, insetInlineEnd, insetLeft, insetRight } = region(screen).props;
    assert.deepEqual([insetTop, insetBottom, insetInlineStart, insetInlineEnd], [undefined, 0, undefined, 0], pointer);
    assert.deepEqual([insetLeft, insetRight], pointer === 'fine' ? [undefined, undefined] : [0, 0], pointer);
    const card = screen.getByTestId('toast').parent;
    assert.deepEqual([card.props.widthPercent ?? card.props.width, card.props.maxWidth], [100, 400], pointer);
  }
});

test('placement moves the toast to another corner, from its own edge; inset keeps an edge clear for the page\'s own bar', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const page = (props) => `
    import { Button } from '@liulidesign/core/Button';
    import { ToastRegion, useToast } from '@liulidesign/core/Toast';
    function Save() { const toast = useToast(); return <Button label="Save" onClick={() => toast.show({ message: 'Saved' })} data-testid="save" />; }
    export function render() { return <page><ToastRegion ${props}><Save /></ToastRegion></page>; }
  `;
  const top = await renderPage(page(`placement="top-start"`));
  top.press(top.getByTestId('save'));
  assert.deepEqual([region(top).props.justify, region(top).props.align], ['start', 'start']);
  assert.match(text(region(top).props.stateStyles?.starting), /"translate":\[0,-8\]/, 'it moves in from above');
  const clear = await renderPage(page(`inset={{ bottom: 64, end: 24 }}`));
  clear.press(clear.getByTestId('save'));
  assert.deepEqual([region(clear).props.marginBottom, region(clear).props.marginInlineEnd, region(clear).props.paddingBottom], [64, 24, 16], 'the page\'s bar as a margin; the gap stays');
  assert.match(text(region(clear).props.stateStyles?.starting), /"translate":\[0,8\]/, 'at the bottom it rises from below');
});

test('the toast clears the bars and the home indicator, and sits on an open keyboard', async () => {
  const insets = { top: 92, right: 0, bottom: 34, left: 0 };
  const phone = await renderExample('Toast/Toast', 'Tones', { env: { insets } });
  phone.press(phone.getByTestId('show-info'));
  assert.equal(region(phone).props.paddingBottom, 50);
  assert.equal(region(phone).props.paddingTop, 108);
  const typing = await renderExample('Toast/Toast', 'Tones', { env: { insets, keyboard: { height: 300 } } });
  typing.press(typing.getByTestId('show-info'));
  assert.equal(region(typing).props.paddingBottom, 16);
});

const region = screen => screen.queryAll(node => node.props.elementId !== undefined && typeof node.props.justify === 'string')[0];
// The top-layer box the popover lands in carries its wire fields.
const layer = screen => screen.queryAll(node => node.props.topLayer === 2)[0];

test('a toast without an action closes after the region\'s durationMs; the next one shows', async () => {
  const screen = await renderExample('Toast/Toast', 'Tones');
  screen.press(screen.getByTestId('show-success'));
  screen.press(screen.getByTestId('show-info'));
  assert.equal(layer(screen).props.closeAfterMs, 5000);
  screen.host.__lingxiaCloseAfter(region(screen).props.elementId);
  screen.rerender();
  assert.equal(message(screen), 'Link copied');
  screen.host.__lingxiaCloseAfter(region(screen).props.elementId);
  screen.rerender();
  assert.equal(shown(screen).length, 0);
});

test('a toast with an action never closes by itself', async () => {
  const screen = await renderExample('Toast/Toast', 'Archive');
  screen.press(screen.getByTestId('archive-q3-plan'));
  assert.equal(layer(screen).props.closeAfterMs, undefined);
});

test('a toast\'s own durationMs overrides the region\'s', async () => {
  const screen = await renderExample('Toast/Toast', 'Tones');
  screen.press(screen.getByTestId('show-warning'));
  assert.equal(layer(screen).props.closeAfterMs, 8000);
});

test('a showing toast leaves the rest of the page pressable: its top-layer box never covers the page', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  for (const placement of ['bottom-end', 'top-start']) for (const pointer of ['coarse', 'fine']) {
    const screen = await renderPage(`
      import { useLocal } from '@lingxia/view';
      import { Button } from '@liulidesign/core/Button';
      import { ToastRegion, useToast } from '@liulidesign/core/Toast';
      function Page() {
        const toast = useToast();
        const count = useLocal(0);
        return <view>
          <Button label="Save" onClick={() => toast.show({ message: 'Saved', action: { label: 'Undo', onClick: () => {} } })} data-testid="save" />
          <Button label="Count" onClick={() => count.set(count.value + 1)} data-testid="count" />
          <text data-testid="counted">{String(count.value)}</text>
        </view>;
      }
      export function render() { return <page><ToastRegion placement="${placement}"><Page /></ToastRegion></page>; }
    `, { env: { pointer } });
    screen.press(screen.getByTestId('save'));
    assert.equal(shown(screen).length, 1);
    // A box that met all four edges would sit over the whole page, and a press there would never reach it.
    const props = region(screen).props;
    const edges = ['insetTop', 'insetBottom'].filter(edge => props[edge] === 0).length + (props.insetLeft === 0 && props.insetRight === 0 ? 2 : [props.insetInlineStart, props.insetInlineEnd].filter(edge => edge === 0).length);
    assert.ok(edges < 4, `${placement} ${pointer}: the region meets ${edges} edges`);
    screen.press(screen.getByTestId('count'));
    assert.equal(screen.getByTestId('counted').text ?? screen.getByTestId('counted').children?.[0]?.text, '1', `${placement} ${pointer}: the press reached the page`);
    assert.equal(shown(screen).length, 1, 'and the undo toast stays');
  }
});

test('ToastRegion: takes several children and a page-bottom scroll, in one box that fills the page', async () => {
  const screen = await renderPage(`
    import { ToastRegion } from '@liulidesign/core/Toast';
    export function render() {
      return <page>
        <ToastRegion>
          <text data-testid="title">Inbox</text>
          <scroll data-testid="list"><text>One</text></scroll>
        </ToastRegion>
      </page>;
    }
  `);
  const box = screen.getByTestId('title').parent;
  assert.equal(screen.getByTestId('list').parent, box);
  assert.deepEqual([box.props.grow, box.props.minHeight], [1, 0]);
});

test('a failure shows as its errorText words in the danger tone; a cancel shows nothing', async () => {
  const screen = await renderPage(`
    import { Button } from '@liulidesign/core/Button';
    import { ToastRegion, useToast } from '@liulidesign/core/Toast';
    function Fail() {
      const toast = useToast();
      const fail = (error, options) => () => { try { throw error; } catch (e) { toast.show(e, options); } };
      return <view>
        <Button label="Cancel" onClick={fail(Object.assign(Error('stop'), { code: 'E_ABORT' }))} data-testid="cancel" />
        <Button label="Offline" onClick={fail(Object.assign(Error('down'), { code: 'E_NETWORK' }))} data-testid="offline" />
        <Button label="Broken" onClick={fail(Error('boom'), { fallback: "Couldn't save the note" })} data-testid="broken" />
      </view>;
    }
    export function render() { return <page><ToastRegion><Fail /></ToastRegion></page>; }
  `);
  screen.press(screen.getByTestId('cancel'));
  assert.equal(shown(screen).length, 0);
  screen.press(screen.getByTestId('offline'));
  assert.notEqual(message(screen), 'down', 'the message is for the log, never shown');
  assert.deepEqual(live(screen, 'alert'), [message(screen)], 'danger is announced at once');
  screen.press(screen.getByTestId('toast-dismiss'));
  screen.press(screen.getByTestId('broken'));
  assert.equal(message(screen), "Couldn't save the note");
});

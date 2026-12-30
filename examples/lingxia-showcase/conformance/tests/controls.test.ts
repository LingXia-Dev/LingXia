import { expect, test } from '@lingxia/test';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';
import { openDemo, rootOf } from './open-demo';
import { apart, lineRows, reveal, sameHue, sample, trackFill } from './pixels';

// The control, select and composition demos, driven as a user drives them.
test('the controls take a tap, a drag and typing as a user gives them', {
  id: 'VIEW-CONTROLS-001', app: SHOWCASE_APP_ID,
  covers: ['view:radio', 'view:slider', 'view:textarea'], start: openDemo('controls'),
}, async (t) => {
  const view = t.app.view;
  const values = view.testId('lab-controls-values');
  await expect(values).toHaveAttribute('data-state', 'size=m volume=40 notes=0');

  await view.testId('lab-controls-size-l').click();
  await expect(values).toHaveAttribute('data-state', /^size=l /);
  await expect(view.testId('lab-controls-size-xl')).not.toBeEnabled();

  // Filling the notes brings the slider above them on screen for the drag.
  await view.testId('lab-controls-notes').fill('two\nlines');
  await expect(values).toHaveAttribute('data-state', /notes=9$/);
  await view.drag(view.testId('lab-controls-volume'), { dx: 200, dy: 0, durationMs: 400 });
  await expect.poll(async () => Number(((await values.getAttribute('data-state')) ?? '').match(/volume=(\d+)/)?.[1])).toBeGreaterThan(40);
});

test('kit progress reads as a progressbar with its value, and without one while indeterminate', { covers: ['view:a11y'], start: openDemo('progress') }, async (t) => {
  const view = t.app.view;
  const upload = view.getByRole('progressbar', { name: 'Upload' });
  await expect(upload).toHaveValue('40');
  const storage = view.getByRole('progressbar', { name: 'Storage' });
  await expect(storage).toHaveValue('40');
  // Indeterminate: the role without a value.
  await expect(view.getByRole('progressbar', { name: 'Syncing' })).not.toHaveValue(/./);
  await expect(view.getByRole('progressbar', { name: 'Connecting' })).not.toHaveValue(/./);
  const more = view.testId('lab-progress-more');
  await more.scrollIntoView();
  await expect(more).toBeInViewport();
  await more.click();
  await expect(upload).toHaveValue('60');
  await expect(storage).toHaveValue('60');
  const width = async (id: string) => (await view.testId(id).boundingBox()).width;
  await expect.poll(async () => Math.round(await width('lab-progress-bar-fill') / await width('lab-progress-bar') * 100)).toBe(60);
});

test('a slider styled by parts reads its valuetext and grows its line and thumb while held', {
  id: 'VIEW-SLIDER-PRESS-001', app: SHOWCASE_APP_ID,
  covers: ['view:slider'], start: openDemo('controls'), timeout: 60_000,
}, async (t) => {
  const view = t.app.view;
  const scrub = view.getByRole('slider', { name: 'Scrub' });
  await expect(scrub).toHaveAttribute('aria-valuetext', '0:30 of 3:00');
  await reveal(t, scrub, 0.4);
  const box = await scrub.boundingBox();
  // The touch target is the slider's box though its thumb draws nothing at rest.
  const at: [number, number] = [box.x + box.width / 2, box.y + box.height / 2];
  const rest = await lineRows(t, scrub, false);
  const finger = await view.touch(at, { press: true });
  let held = rest;
  for (let i = 0; i < 6 && held <= rest; i++) {
    await new Promise<void>(resolve => setTimeout(resolve, 200));
    held = await lineRows(t, scrub, false);
  }
  await finger.moveTo([at[0] + box.width / 3, at[1]], { durationMs: 300 });
  const dragged = await t.waitFor(() => lineRows(t, scrub, false), {
    until: rows => rows > rest, timeout: 15_000,
  });
  await expect.poll(async () => (await scrub.getAttribute('aria-valuetext')) !== '0:30 of 3:00', {
    timeout: 15_000,
  }).toBe(true);
  const movedValue = await scrub.getAttribute('aria-valuetext');
  await finger.up();
  expect(held > rest && dragged > rest ? 'grew' : `same ${JSON.stringify({ rest, held, dragged })}`).toBe('grew');
  expect(movedValue).not.toBe('0:30 of 3:00');
  await expect.poll(async () => lineRows(t, scrub, false), { timeout: 15_000 }).toBe(rest);
});

test('a switch styled by parts recolours its track when on, and a disabled switch that is on keeps its accent', { start: openDemo('controls'), timeout: 60_000 }, async (t) => {
  const view = t.app.view;
  const power = view.getByRole('switch', { name: 'Power' });
  await reveal(t, power);
  const off = await trackFill(t, power);
  await power.click();
  await view.settled();
  await expect.poll(async () => apart(await trackFill(t, power), off), { timeout: 15_000 }).toBe(true);
  // The accent as this theme draws it: the track Power just took. Disabled, it fades but keeps that hue.
  const accent = await trackFill(t, power);
  const locked = await trackFill(t, view.getByRole('switch', { name: 'Locked on' }));
  expect(sameHue(locked, accent) ? 'accent' : `grey ${JSON.stringify({ locked, accent })}`).toBe('accent');
});

test('a long select label stays on one line', { start: openDemo('select') }, async (t) => {
  const view = t.app.view;
  const billing = view.getByRole('combobox', { name: 'Billing' });
  expect((await billing.boundingBox()).height).toBeLessThan(56);
});

test('a ring in the surface role paints the surface it sits on, and a role="img" avatar speaks only its name', { start: openDemo('rings') }, async (t) => {
  const view = t.app.view;
  await expect(view.getByRole('img', { name: 'Ada Lovelace' })).toHaveCount(1);
  await expect(view.getByRole('img', { name: 'Alan Turing' })).toHaveCount(1);
  await expect(view.getByRole('img', { name: 'AL' })).toHaveCount(0);
  const ada = view.testId('lab-avatar-ada'), alan = view.testId('lab-avatar-alan');
  await reveal(t, alan);
  const a = await ada.boundingBox(), b = await alan.boundingBox();
  // Mid-ring left of Alan, over Ada's fill; the stage just above the avatars.
  const [ring, stage] = await sample(t, [[b.x - 1, b.y + b.height / 2], [a.x + a.width / 2, a.y - 6]]);
  expect(apart(ring, stage) ? `ring ${JSON.stringify({ ring, stage })}` : 'matches').toBe('matches');
});

test('a provided value reaches List rows under rtl and follows its changes', { covers: ['view:list'], start: openDemo('shared') }, async (t) => {
  const view = t.app.view;
  // Rows of a List below the fold are not rendered yet; a tap on the picked row reveals it and changes nothing.
  await view.testId('lab-choice-alpha').click();
  await expect(view.testId('lab-choice-alpha-state')).toHaveText('md on');
  await expect(view.testId('lab-choice-beta-state')).toHaveText('md');
  await view.testId('lab-choice-beta').click();
  // The rows inherit the list's rtl: the label sits right of the state.
  const label = await view.testId('lab-choice-beta-label').boundingBox();
  const state = await view.testId('lab-choice-beta-state').boundingBox();
  expect(label.x).toBeGreaterThan(state.x);
  await expect(view.testId('lab-choice-beta-state')).toHaveText('md on');
  await expect(view.testId('lab-choice-alpha-state')).toHaveText('md');
  await view.testId('lab-choices-size').click();
  await expect(view.testId('lab-choice-gamma-state')).toHaveText('sm');
  await expect(view.testId('lab-choice-beta-state')).toHaveText('sm on');
  // Leaving the page unmounts the demo; coming back provides the defaults afresh.
  await t.app.nav.reset(openDemo('shared'));
  await view.testId('lab-choice-gamma').click();
  await expect(view.testId('lab-choice-gamma-state')).toHaveText('md on');
  await expect(view.testId('lab-choice-alpha-state')).toHaveText('md');
});

test('a popover opens from a List row that names it by a useId id', { id: 'VIEW-LIST-001', covers: ['view:popover', 'view:list'], start: openDemo('shared') }, async (t) => {
  const view = t.app.view;
  await view.testId('lab-choice-beta').click();
  await view.testId('lab-choice-gamma-more').click();
  await expect(view.testId('lab-choices-menu')).toBeVisible();
  await expect(view.testId('lab-choices-menu')).toContainText('menu for beta');
});

// A block link: the card opens a page; the button inside it keeps its own press.
test('a card that is a link opens its page, and the button in it keeps its own press', { covers: ['view:link'], start: openDemo('blockLink') }, async (t) => {
  const view = t.app.view;
  const app = t.app;
  const state = view.testId('lab-block-link-state');
  await expect(view.getByRole('link', { name: /Harbour at dusk/ })).toHaveCount(1);
  await view.testId('lab-block-link-like').click();
  await expect(state).toHaveAttribute('data-state', 'liked=true');
  expect((await app.nav.current()).name).toBe('view-controls');
  await view.testId('lab-block-link-card').press('Enter');
  await expect.poll(async () => (await app.nav.current()).name).toBe('motion-target');
  await app.nav.back();
  await expect.poll(async () => (await app.nav.current()).name).toBe('view-controls');
  await view.testId('lab-block-link-card').click();
  await expect.poll(async () => (await app.nav.current()).name).toBe('motion-target');
  await app.nav.back();
});

// A back taken while the push is still presenting: the push must not land over the page it returns to.
test('a back right after a push shows the page it returns to, at its size, taking presses', { covers: ['lx.nav.go', 'lx.nav.back'], start: openDemo('blockLink') }, async (t) => {
  const view = t.app.view;
  const app = t.app;
  const root = view.testId(rootOf('blockLink'));
  const size = await root.boundingBox();
  await app.nav.go({ page: 'motion-target' });
  await app.nav.back();
  expect((await app.nav.current()).name).toBe('view-controls');
  await expect.poll(async () => {
    const now = await root.boundingBox();
    return [now.width, now.height];
  }).toEqual([size.width, size.height]);
  await view.testId('lab-block-link-like').click();
  await expect(view.testId('lab-block-link-state')).toHaveAttribute('data-state', 'liked=true');
  expect((await app.nav.current()).name).toBe('view-controls');
});

import { test } from '@lingxia/test';

// Temporary: the held picture batch, light and dark, each with the target's box for cropping.
const pause = (ms: number) => new Promise<void>(resolve => setTimeout(resolve, ms));

type View = any;
async function still(view: View) {
  await view.settled().catch(() => {});
  let shot = await view.screenshot();
  for (let alike = 0, tries = 0; tries < 12 && alike < 2; tries += 1) {
    await pause(300);
    const next = await view.screenshot();
    alike = next.base64 === shot.base64 ? alike + 1 : 0;
    shot = next;
  }
  return shot;
}

async function capture(t: any, name: string, target: string | string[], prepare?: (view: View) => Promise<void>, scroll = true) {
  const view = t.app.view;
  for (const theme of ['light', 'dark'] as const) {
    await view.environment({ appearance: theme, still: true });
    await pause(300);
    if (prepare) await prepare(view);
    const ids = Array.isArray(target) ? target : [target];
    if (scroll) await view.testId(ids[ids.length - 1]).scrollIntoView().catch(() => {});
    await pause(400);
    const shot = await still(view);
    const boxes = [];
    for (const id of ids) boxes.push(await view.testId(id).boundingBox().catch(() => null));
    const box = boxes.reduce((a: any, b: any) => !a ? b : !b ? a : { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), width: Math.max(a.x + a.width, b.x + b.width) - Math.min(a.x, b.x), height: Math.max(a.y + a.height, b.y + b.height) - Math.min(a.y, b.y) }, null);
    const viewport = await view.viewport();
    await t.attach(`${name}-${theme}.png`, shot);
    await t.attach(`${name}-${theme}.json`, { box, viewport, width: shot.width, height: shot.height });
  }
  await view.environment(null);
}

test('pictures: calendar', { start: { page: 'calendar' }, timeout: 120_000 }, async (t) => {
  await capture(t, 'calendar-day', 'due');
  await capture(t, 'calendar-range', 'stay');
});

test('pictures: calendar month jump', { start: { page: 'calendar' }, timeout: 120_000 }, async (t) => {
  await t.app.view.testId('stay').scrollIntoView();
  await t.app.view.testId('stay-title').click();
  await capture(t, 'calendar-months', 'stay');
});

test('pictures: date range input', { start: { page: 'date-range-input' }, timeout: 120_000 }, async (t) => {
  await capture(t, 'date-range-fields', 'stay');
  await t.app.view.testId('stay').click();
  await pause(800);
  await capture(t, 'date-range-sheet', 'stay-calendar');
});

test('pictures: tool calls', { start: { page: 'message-bubble' }, timeout: 120_000 }, async (t) => {
  await capture(t, 'tool-calls', ['searched', 'delete']);
});

test('pictures: citation', { start: { page: 'citation' }, timeout: 120_000 }, async (t) => {
  await capture(t, 'citation', 'answer');
});

test('pictures: conversation scroll button', { start: { page: 'conversation-scroll-button' }, timeout: 120_000 }, async (t) => {
  const view = t.app.view;
  await view.testId('messages').scrollIntoView();
  // Read back to the start, then a message arrives: the button shows with one unseen.
  const list = await view.testId('messages').boundingBox();
  const x = list.x + list.width / 2;
  for (let i = 0; i < 3; i += 1) {
    const trace = await view.swipe({ from: [x, list.y + 40], to: [x, list.y + list.height - 20], durationMs: 600, hold: 150 });
    await t.attach(`swipe-${i}.json`, { trace, list });
  }
  await pause(800);
  await t.attach('after-swipe.json', { m10: await view.testId('message-m10').count(), m25: await view.testId('message-m24').count(), button: await view.testId('latest').count() });
  await view.testId('arrive').click();
  await pause(500);
  await capture(t, 'scroll-button', ['messages', 'arrive'], undefined, false);
});

test('pictures: composer', { start: { page: 'composer' }, timeout: 180_000 }, async (t) => {
  const view = t.app.view;
  await capture(t, 'composer-empty', ['reply', 'reply-send']);
  await capture(t, 'composer-triggers-empty', ['prompt', 'prompt-send']);
  await view.testId('prompt').scrollIntoView();
  await view.testId('prompt').click();
  await pause(800);
  await capture(t, 'composer-focused', ['prompt', 'prompt-send'], undefined, false);
  await view.testId('prompt').fill('Ask @');
  await pause(800);
  await capture(t, 'composer-typing', ['prompt-suggestions', 'prompt', 'prompt-send'], undefined, false);
});

test('pictures: jinshu math', { start: { page: 'jinshu-view' }, timeout: 120_000 }, async (t) => {
  await capture(t, 'jinshu-math', 'lesson-block-m1');
});

test('pictures: jinshu bottom', { start: { page: 'jinshu-view' }, timeout: 180_000 }, async (t) => {
  await capture(t, 'jinshu-bottom', 'resume', async (view) => {
    const vp = await view.viewport();
    for (let i = 0; i < 12; i++) await view.swipe({ from: [vp.width / 2, vp.height * 0.8], to: [vp.width / 2, vp.height * 0.2], durationMs: 150 });
    await pause(800);
  }, false);
});

test('pictures: jinshu states', { start: { page: 'jinshu-view' }, timeout: 180_000 }, async (t) => {
  const view = t.app.view;
  const { width } = await view.viewport();
  await capture(t, `jinshu-states-${Math.round(width)}`, 'resume');
});

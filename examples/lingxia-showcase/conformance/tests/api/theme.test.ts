import { expect, test, type JsonValue } from '@lingxia/test';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';

test('previewing, editing and repairing a theme preserves its source and the saved choice', {
  id: 'LOGIC-THEME-PREVIEW-001', app: SHOWCASE_APP_ID,
  covers: ['lx.control.preferences.theme.check', 'lx.control.preferences.theme.repair',
    'lx.control.preferences.theme.withColor'],
}, async ({ app }) => {
  const result = await app.logic.eval(({ lx }) => {
    const theme = lx.control.preferences.theme;
    const before = JSON.stringify(theme.get());
    const start = { colors: { canvas: { light: '#e0e0e0' } } };
    const keep = { color: 'text-muted', look: 'light' } as const;
    const draft = theme.withColor(start, keep, '#737373');
    const preview = theme.check(draft);
    const fixed = theme.repair(draft, { keep });
    if (!fixed) throw new Error('Expected a repair that keeps the chosen text color');
    const checked = theme.check(fixed.theme);
    const reset = theme.withColor(draft, keep, null);
    return {
      start, reset: JSON.stringify(reset), before, after: JSON.stringify(theme.get()),
      changed: preview.changed.light.includes(keep.color),
      otherLook: preview.changed.dark.includes(keep.color),
      conflict: preview.problems.some(p => p.color === keep.color && p.against === 'canvas' && p.look === 'light'),
      moved: fixed.moved.some(m => m.color === 'canvas' && m.look === 'light'),
      retained: checked.colors.light[keep.color], problems: checked.problems.length,
      draftStillInvalid: theme.check(draft).problems.length > 0,
      unrepairable: theme.repair({ accent: '#12' }) === undefined,
    };
  });
  expect(result.start).toEqual({ colors: { canvas: { light: '#e0e0e0' } } });
  expect(JSON.parse(result.reset)).toEqual(result.start);
  expect(result.changed).toBe(true);
  expect(result.otherLook).toBe(false);
  expect(result.conflict).toBe(true);
  expect(result.moved).toBe(true);
  expect(result.retained).toBe('#737373');
  expect(result.problems).toBe(0);
  expect(result.draftStillInvalid).toBe(true);
  expect(result.unrepairable).toBe(true);
  expect(result.after).toEqual(result.before);
});

test('theme writes reject invalid choices, notify on changes only and stop each observer independently', {
  id: 'LOGIC-THEME-PREFERENCE-001', app: SHOWCASE_APP_ID, timeout: 45_000,
  covers: ['lx.control.preferences.theme.get', 'lx.control.preferences.theme.set',
    'lx.control.preferences.theme.watch'],
}, async ({ app }) => {
  const result = await app.logic.eval({ timeout: 30_000 }, async ({ lx }) => {
    const theme = lx.control.preferences.theme;
    const original = theme.get();
    // An update can leave an obsolete choice on disk. Never overwrite one we cannot put back.
    if (theme.check(original).problems.length) throw new Error('Saved theme cannot be restored');
    const choice = { accent: original !== 'auto' && original.accent === '#0f766e' ? '#0f9d58' : '#0f766e',
      colors: { '*': 'auto' } } as const;
    const snapshot = (value: typeof original): JsonValue => JSON.parse(JSON.stringify(value));
    const events: JsonValue[] = [];
    const active: JsonValue[] = [];
    const stop = theme.watch(value => events.push(snapshot(value)));
    const initial = events.slice();
    const wait = async (values: typeof events) => {
      const deadline = Date.now() + 4_000;
      while (values.length < 2) {
        if (Date.now() >= deadline) throw new Error('Missing theme change: ' + JSON.stringify(values));
        await new Promise<void>(resolve => setTimeout(resolve, 20));
      }
    };
    try {
      let rejection = '';
      try { await theme.set({ radius: { lg: -1 } }); }
      catch (error) { rejection = (error as { code: string }).code; }
      const unchanged = snapshot(theme.get());
      await theme.set(choice);
      await wait(events);
      const saved = snapshot(theme.get());
      const unsubscribe = theme.watch(value => active.push(snapshot(value)));
      try {
        await theme.set(choice);
        stop();
        await theme.set({});
        await wait(active);
        return { original: snapshot(original), choice, initial, rejection, unchanged, saved, events, active, reset: snapshot(theme.get()) };
      } finally {
        unsubscribe();
      }
    } finally {
      try { stop(); } finally { await theme.set(original); }
    }
  });
  expect(result.initial).toEqual([result.original]);
  expect(result.rejection).toBe('E_INVALID_ARG');
  expect(result.unchanged).toEqual(result.original);
  expect(result.saved).toEqual(result.choice);
  expect(result.reset).toBe('auto');
  expect(result.events).toEqual([result.original, result.choice]);
  expect(result.active).toEqual([result.choice, 'auto']);
  const restored = await app.logic.eval(({ lx }) => JSON.stringify(lx.control.preferences.theme.get()));
  expect(JSON.parse(restored)).toEqual(result.original);
});

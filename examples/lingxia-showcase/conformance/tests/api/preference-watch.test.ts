import { expect, test } from '@lingxia/test';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';

test('language and appearance watches deliver the current value, follow changes and unsubscribe one observer without detaching another', {
  id: 'LOGIC-PREFERENCE-WATCH-001', app: SHOWCASE_APP_ID, start: { page: 'home' }, timeout: 60_000,
  covers: ['lx.app.language.get', 'lx.app.appearance.get',
    'lx.control.preferences.language.get', 'lx.control.preferences.appearance.get',
    'lx.control.preferences.language.set', 'lx.control.preferences.appearance.set',
    'lx.app.language.watch', 'lx.app.appearance.watch',
    'lx.control.preferences.language.watch', 'lx.control.preferences.appearance.watch'],
}, async ({ app }) => {
  const original = await app.logic.eval(({ lx }) => ({
    language: lx.control.preferences.language.get(),
    appearance: lx.control.preferences.appearance.get(),
  }));
  try {
    await app.logic.eval(async ({ lx }) => {
      await lx.control.preferences.language.set('zh-CN');
      await lx.control.preferences.appearance.set('dark');
    });
    await expect(app.view.testId('home-language-zh-CN')).toBeChecked();
    await expect(app.view.testId('home-appearance-dark')).toBeChecked();
    await expect(app.view.testId('home-tagline')).toContainText('轻量应用框架');
    await expect(app.view.testId('home-appearance-resolved')).toHaveText('深色');

    const result = await app.logic.eval({ timeout: 30_000 }, async ({ lx }) => {
      const prefs = lx.control.preferences;
      const state = () => [lx.app.language.get(), prefs.language.get(), lx.app.appearance.get(), prefs.appearance.get()];
      const cleanup = new Set<() => void>();
      // The first callback is synchronous. Later changes are events on the Logic worker,
      // so a resolved setter alone does not mean either observer has received its value.
      async function waitForChange(events: string[][], offset: number) {
        const deadline = Date.now() + 4_000;
        while (events[offset].length < 2 || events[offset + 1].length < 2) {
          if (Date.now() >= deadline) throw new Error('Missing preference event: ' + JSON.stringify(events));
          await new Promise<void>(resolve => setTimeout(resolve, 20));
        }
      }
      function listen() {
        const events: string[][] = [[], [], [], []];
        const stops: (() => void)[] = [];
        const initial: string[][] = [];
        function track(off: () => void) {
          initial.push([...events[stops.length]]);
          cleanup.add(off);
          stops.push(off);
        }
        track(lx.app.language.watch(value => events[0].push(value)));
        track(lx.control.preferences.language.watch(value => events[1].push(value)));
        track(lx.app.appearance.watch(value => events[2].push(value)));
        track(lx.control.preferences.appearance.watch(value => events[3].push(value)));
        function stop() {
          for (const off of stops) {
            off();
            cleanup.delete(off);
          }
        }
        return { events, stop, initial };
      }
      try {
        await prefs.language.set('en-US');
        await prefs.appearance.set('light');
        const first = listen();
        await prefs.language.set('zh-CN');
        await waitForChange(first.events, 0);
        const languageOnly = first.events.map(values => [...values]);
        await prefs.appearance.set('dark');
        await waitForChange(first.events, 2);
        const changed = state();
        // A second live observer proves the return transition actually fired after off().
        const second = listen();
        first.stop();
        await prefs.language.set('en-US');
        await waitForChange(second.events, 0);
        await prefs.appearance.set('light');
        await waitForChange(second.events, 2);
        return { initial: first.initial, secondInitial: second.initial, languageOnly,
          changed, returned: state(), stopped: first.events, active: second.events };
      } finally {
        for (const off of cleanup) off();
      }
    });
    const start = ['en-US', 'en-US', 'light', 'light'];
    const next = ['zh-CN', 'zh-CN', 'dark', 'dark'];
    expect(result.initial).toEqual(start.map(value => [value]));
    expect(result.secondInitial).toEqual(next.map(value => [value]));
    expect(result.languageOnly).toEqual([['en-US', 'zh-CN'], ['en-US', 'zh-CN'], ['light'], ['light']]);
    expect(result.changed).toEqual(next);
    expect(result.returned).toEqual(start);
    expect(result.stopped).toEqual(start.map((value, i) => [value, next[i]]));
    expect(result.active).toEqual(next.map((value, i) => [value, start[i]]));
    await expect(app.view.testId('home-language-en-US')).toBeChecked();
    await expect(app.view.testId('home-appearance-light')).toBeChecked();
    await expect(app.view.testId('home-tagline')).toContainText('Lightweight Application Framework');
    await expect(app.view.testId('home-appearance-resolved')).toHaveText('Light');
  } finally {
    await app.logic.eval(async ({ lx }, original) => {
      try {
        await lx.control.preferences.language.set(original.language);
      } finally {
        await lx.control.preferences.appearance.set(original.appearance);
      }
    }, original);
  }
});

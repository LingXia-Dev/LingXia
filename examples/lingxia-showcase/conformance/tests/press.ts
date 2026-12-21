import { expect } from '@lingxia/test';
import type { Fixture } from './pixels.js';

type Locator = ReturnType<Fixture['app']['view']['testId']>;

/** Acts on a control until `done` holds. On a software renderer a busy page drops a tap, or
 * answers it after the action budget, so another one is given. For a toggle, `wait` must
 * outlast a slow answer, or a late tap undoes the repeat. The caller asserts the outcome. */
export async function press(act: Locator | (() => Promise<unknown>), done: () => Promise<boolean>, { tries = 3, wait = 8_000 } = {}) {
  const go = typeof act === 'function' ? act : () => act.click({ timeout: 20_000 });
  for (let attempt = 0; attempt < tries && !(await done()); attempt++) {
    await go().catch(() => undefined);
    for (const until = Date.now() + wait; Date.now() < until && !(await done());) {
      await new Promise<void>(resolve => setTimeout(resolve, 250));
    }
  }
}

/** Presses `part` of a full-screen player's bar. While the picture plays the bar fades and the
 * picture takes a finger above it, so a press refused for the picture first shows the bar. */
export async function pressBar(view: Fixture['app']['view'], player: string, part: string) {
  const button = view.testId(`${player}-controls-full-${part}`);
  const pressed = await button.click().then(() => true, (error: Error) => {
    if (!/is covered by \[data-testid="[^"]*-controls-full-surface"\]/.test(error.message)) throw error;
    return false;
  });
  if (pressed) return;
  await view.testId(`${player}-controls-full-surface`).click();
  await expect.poll(() => view.testId(`${player}-controls-full-chrome`).opacity()).toBe(1);
  await button.click();
}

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

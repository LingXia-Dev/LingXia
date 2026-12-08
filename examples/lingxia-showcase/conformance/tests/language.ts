import type { Fixture } from '@lingxia/test';

/** Shows the app in `language` for the spec, then puts the user's preference back, also on failure. */
export async function inLanguage(t: Fixture, language: string): Promise<void> {
  const previous = await t.app.logic.eval(({ lx }) => lx.control.preferences.language.get());
  if (previous === language) return;
  t.defer(async () => { await t.app.logic.eval(async ({ lx }, back) => { await lx.control.preferences.language.set(back); }, previous); });
  await t.app.logic.eval(async ({ lx }, next) => { await lx.control.preferences.language.set(next); }, language);
}

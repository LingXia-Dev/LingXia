import type { Fixture, Locator } from '@lingxia/test';

/** Shows the app in `language` for the spec, then puts the user's preference back, also on failure. */
export async function inLanguage(t: Fixture, language: string): Promise<void> {
  const previous = await t.app.logic.eval(({ lx }) => lx.control.preferences.language.get());
  if (previous === language) return;
  t.defer(async () => { await t.app.logic.eval(async ({ lx }, back) => { await lx.control.preferences.language.set(back); }, previous); });
  await t.app.logic.eval(async ({ lx }, next) => { await lx.control.preferences.language.set(next); }, language);
}

// The failure screenshot can already show the restored language. Read the failing
// page during the spec, leaving the separate cleanup budget for restoration.
export async function recordLanguageFrame(t: Fixture, marker: Locator) {
  const text = await marker.textContent().catch(error => ({ error: String(error) }));
  const metrics = await t.app.view.metrics().catch(error => ({ error: String(error) }));
  const logic = await t.app.logic.eval({ timeout: 1_000 }, ({ lx }) => ({
    preference: lx.control.preferences.language.get(),
    resolved: lx.app.language.get(),
  })).catch(error => ({ error: String(error) }));
  await t.attach('language-before-restore.json', { text, metrics, logic });
}

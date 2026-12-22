import type { Automation, DesktopWindowInfo } from '@lingxia/logic/automation';
import type { TestApp } from '@lingxia/test';

const platform = globalThis.__LINGXIA_AUTOMATION_HOST__?.control?.platform?.toLocaleLowerCase();

/** Why a desktop spec skips on this host: the suite runs every file on every host. */
export const notDesktop: string | undefined =
  !platform || platform === 'macos' || platform === 'windows' ? undefined : 'macOS and Windows only';

/**
 * This app's main window among the desktop's. A title or process name does not tell it
 * from another LingXia app on screen (a Runner), whose windows need the OS grant.
 */
export async function hostDesktopWindow(automation: Pick<Automation, 'lxapps' | 'desktop'>): Promise<DesktopWindowInfo | undefined> {
  const own = await automation.lxapps.windows();
  const id = (own.find((window) => window.main) ?? own[0])?.id;
  return id === undefined ? undefined : (await automation.desktop.windows()).find((window) => window.id === id);
}

/**
 * Close every keyed terminal still in the layout. Registered as a file's `afterEach`, so a spec
 * that failed before its own cleanup cannot hand the next spec a terminal it did not open.
 */
export async function closeKeyedTerminals(app: TestApp): Promise<void> {
  if (notDesktop) return;
  const { identities } = await app.surfaceLayout();
  const keys = [...new Set(Object.values(identities).flatMap((owner) => (
    owner.declaration === 'terminal' && owner.key !== undefined ? [owner.key] : []
  )))];
  if (keys.length === 0) return;
  await app.logic.eval({ timeout: 10_000 }, async ({ lx }, keys) => {
    for (const key of keys) {
      const surface = lx.control.workspace.get({ declared: 'terminal', key });
      if (surface?.alive) await surface.close();
    }
  }, keys);
}

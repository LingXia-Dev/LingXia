import type { Automation, DesktopWindowInfo } from '@lingxia/logic/automation';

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

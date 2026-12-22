// The page runtime has a console; Liuli's types leave out the DOM's.
declare const console: { error(...parts: unknown[]): void };

/**
 * Logs an async action's rejection with the component and its label, so a failed action is never silent.
 * `E_ABORT` is not a failure: the page reset or closed under the action, often by the action itself.
 */
export function reportFailure(component: string, label: string, error: unknown): void {
  if ((error as { code?: unknown } | null)?.code === 'E_ABORT') return;
  console.error(`Liuli ${component} "${label}": the action failed`, error);
}

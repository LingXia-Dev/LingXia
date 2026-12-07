// The page runtime has a console; Liuli's types leave out the DOM's.
declare const console: { error(...parts: unknown[]): void };

/** Logs an async action's rejection with the component and its label, so a failed action is never silent. */
export function reportFailure(component: string, label: string, error: unknown): void {
  console.error(`Liuli ${component} "${label}": the action failed`, error);
}

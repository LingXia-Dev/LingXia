import { setMockedPage, type ActionMap, type Snapshot, type View } from "./runtime/shared/runtime.js";

/** One action call the View made. */
export interface ActionCall {
  readonly action: string;
  readonly payload: unknown;
}

/** The page state a test put in place with `mockView`. */
export interface MockedView<D> {
  /** Every action the View called, in order. */
  readonly calls: readonly ActionCall[];
  /** Replace whole keys, as Logic's `page.set`; components reading `useView` re-render. Throws after `restore`. */
  set(patch: Partial<D>): void;
  /** Read the real page again; call it after each test. */
  restore(): void;
}

/**
 * Make `useView` and `getView` return `data` and actions that record each call, so a WebView
 * page's View renders in jsdom without a host: `mockView<typeof page>({ data, actions })`. An
 * action without a stand-in resolves `undefined`.
 */
export function mockView<A = ActionMap, D = Snapshot>(options: {
  data: View<A, D>["data"];
  actions?: { readonly [K in keyof View<A, D>["actions"]]?: (payload?: any) => unknown };
}): MockedView<View<A, D>["data"]> {
  const calls: ActionCall[] = [];
  const given = (options.actions ?? {}) as Record<string, ((payload?: unknown) => unknown) | undefined>;
  // One function per name: a component may keep an action in a dependency list.
  const made = new Map<string, (payload?: unknown) => unknown>();
  const actions = new Proxy({} as ActionMap, {
    get(_, name) {
      if (typeof name !== "string" || name === "then") return undefined;
      let action = made.get(name);
      if (!action) {
        action = (payload?: unknown) => {
          calls.push({ action: name, payload });
          const stand = given[name];
          return stand ? stand(payload) : Promise.resolve(undefined);
        };
        made.set(name, action);
      }
      return action;
    },
  });
  const page = { snapshot: options.data as Snapshot, actions };
  setMockedPage(page);
  let restored = false;
  return {
    calls,
    set(patch) {
      // Setting it again would bring back a page another test no longer expects.
      if (restored) throw new Error("mockView: set() after restore(); call mockView again");
      // A new object, so `useSyncExternalStore` sees the change.
      page.snapshot = { ...page.snapshot, ...(patch as Snapshot) };
      setMockedPage(page);
    },
    restore() {
      restored = true;
      setMockedPage(null);
    },
  };
}

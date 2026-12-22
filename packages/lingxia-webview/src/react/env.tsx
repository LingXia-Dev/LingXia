import * as React from "react";
import { holdBackHandler } from "../bridge/index.js";
import { getEnv, sameEnvField, subscribeEnv, type Env, type SizeClass } from "../runtime/index.js";

const SizeClassContext = React.createContext<SizeClass | null>(null);

/**
 * Overrides `useEnv().sizeClass` and `[data-size-class]` CSS matching for its
 * subtree, such as a pane narrower than the window.
 */
export function SizeClassScope({ value, children }: { value: SizeClass; children?: React.ReactNode }) {
  return (
    <SizeClassContext.Provider value={value}>
      <div data-size-class={value} style={{ display: "contents" }}>
        {children}
      </div>
    </SizeClassContext.Provider>
  );
}

/**
 * The page's environment, as the GPU View's `useEnv()`. The component
 * re-renders only when a field it read changes, so one that reads only
 * `sizeClass` does not re-render while a window is dragged.
 */
export function useEnv(): Env {
  const scoped = React.useContext(SizeClassContext);
  const read = React.useRef(new Set<keyof Env>());
  const shown = React.useRef<Env>(getEnv());
  const [, rerender] = React.useReducer((n: number) => n + 1, 0);

  read.current = new Set();
  shown.current = getEnv();

  React.useEffect(
    () =>
      subscribeEnv(() => {
        const next = getEnv();
        const changed = [...read.current].some((key) => !sameEnvField(shown.current[key], next[key]));
        if (changed) rerender();
      }),
    [],
  );

  const env = scoped ? { ...shown.current, sizeClass: scoped } : shown.current;
  return new Proxy(env, {
    get(target, prop, receiver) {
      if (typeof prop === "string") read.current.add(prop as keyof Env);
      return Reflect.get(target, prop, receiver);
    },
  });
}

/** While `enabled` (by default), Back calls `onBack` instead of leaving; the newest handler wins, and Home is never caught. */
export function useBackHandler(onBack: () => void, options?: { enabled?: boolean }): void {
  const enabled = options?.enabled ?? true;
  const latest = React.useRef(onBack);
  React.useEffect(() => {
    latest.current = onBack;
  });
  React.useEffect(() => {
    if (!enabled) return undefined;
    return holdBackHandler(() => latest.current());
  }, [enabled]);
}

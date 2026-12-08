import { getHost, subscribeHost } from "../bridge/index.js";
import type { PageChromeLayoutSnapshot } from "./page-chrome.js";

export type SizeClass = "compact" | "regular";
/** A day of the week, 1 = Monday … 7 = Sunday, as Temporal and ISO 8601. */
export type Weekday = 1 | 2 | 3 | 4 | 5 | 6 | 7;

/** Logical edge insets. `inlineStart`/`inlineEnd` mirror `left`/`right` in LTR and flip in RTL. */
export interface Edges {
  readonly top: number;
  readonly right: number;
  readonly bottom: number;
  readonly left: number;
  readonly inlineStart: number;
  readonly inlineEnd: number;
}

/** A display hinge crossing the page, in page coordinates. */
export interface HingeRect {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
  readonly orientation: "vertical" | "horizontal";
  readonly posture: "flat" | "half-opened";
}

/**
 * The page's environment, field for field the GPU View's `env` where a
 * WebView can know it. Geometry is in CSS pixels.
 */
export interface Env {
  /** The effective appearance, as `<html data-theme>`. */
  readonly appearance: "light" | "dark";
  readonly viewport: Readonly<{ width: number; height: number }>;
  /** Host chrome over the page: the full-chrome strip, an immersive tab bar, the capsule's inline end. */
  readonly insets: Readonly<Edges>;
  readonly safeArea: Readonly<Edges>;
  /** Always `null`: the host reports fold geometry to GPU pages only. */
  readonly hinge: Readonly<HingeRect> | null;
  readonly keyboard: Readonly<{ height: number }>;
  /** The host's floating capsule in page coordinates, or `null`. */
  readonly capsule: Readonly<{ x: number; y: number; width: number; height: number }> | null;
  readonly pointer: "fine" | "coarse";
  /** `compact` below 600 logical pixels of the lxapp's width, else `regular`, with hysteresis. */
  readonly sizeClass: SizeClass;
  /** The page's text language: the display language narrowed to lxapp.json `languages`. */
  readonly language: string;
  readonly reducedMotion: boolean;
  readonly highContrast: boolean;
  readonly animatorDurationScale: number;
  readonly hourCycle: "h12" | "h23";
  /** IANA time zone, such as `Europe/Berlin`. */
  readonly timeZone: string;
  /** The week's first day for `language`'s region. */
  readonly firstWeekday: Weekday;
  readonly direction: "ltr" | "rtl";
  /** Whether the window can dock a `placement: 'aside'` beside the main. */
  readonly canDock: boolean;
  /** The person's text size over the default, from the document's root font size. */
  readonly textScale: number;
  /** WebView only: the page runs in the LingXia Runner. */
  readonly runner: boolean;
}

function media(query: string): boolean {
  return typeof window !== "undefined" && window.matchMedia?.(query).matches === true;
}

function hourCycle(language: string): "h12" | "h23" {
  try {
    return new Intl.DateTimeFormat(language, { hour: "numeric" }).resolvedOptions().hour12 ? "h12" : "h23";
  } catch {
    return "h23";
  }
}

function firstWeekday(language: string): Weekday {
  try {
    const locale = new Intl.Locale(language) as Intl.Locale & {
      getWeekInfo?: () => { firstDay: number };
      weekInfo?: { firstDay: number };
    };
    const day = (locale.getWeekInfo?.() ?? locale.weekInfo)?.firstDay;
    return day && day >= 1 && day <= 7 ? (day as Weekday) : 1;
  } catch {
    return 1;
  }
}

function textScale(root: HTMLElement | null): number {
  if (!root || typeof getComputedStyle !== "function") return 1;
  const size = parseFloat(getComputedStyle(root).fontSize);
  return Number.isFinite(size) && size > 0 ? size / 16 : 1;
}

function timeZone(): string {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
  } catch {
    return "UTC";
  }
}

/** The part of the layout viewport the on-screen keyboard covers. */
function keyboardHeight(): number {
  if (typeof window === "undefined" || !window.visualViewport) return 0;
  const { height, offsetTop } = window.visualViewport;
  return Math.max(0, Math.round(window.innerHeight - height - offsetTop));
}

function read(): Env {
  const host = getHost();
  const width = typeof window !== "undefined" ? window.innerWidth : 0;
  const height = typeof window !== "undefined" ? window.innerHeight : 0;
  const root = typeof document !== "undefined" ? document.documentElement : null;
  const direction: "ltr" | "rtl" = root?.dir === "rtl" ? "rtl" : "ltr";
  const chrome: PageChromeLayoutSnapshot | undefined =
    typeof window !== "undefined" ? window.lxPageChrome?.layout : undefined;
  const top = chrome?.topInset ?? 0;
  const bottom = chrome?.bottomInset ?? 0;
  const inlineEnd = chrome?.capsuleInlineEndInset ?? 0;
  const capsule = chrome?.capsuleRect
    ? Object.freeze({
        x: chrome.capsuleRect.left,
        y: chrome.capsuleRect.top,
        width: chrome.capsuleRect.width,
        height: chrome.capsuleRect.height,
      })
    : null;
  const theme = root?.getAttribute("data-theme");
  const dark = theme ? theme === "dark" : media("(prefers-color-scheme: dark)");
  const reducedMotion = media("(prefers-reduced-motion: reduce)");
  return Object.freeze({
    appearance: dark ? "dark" : "light",
    viewport: Object.freeze({ width, height }),
    insets: Object.freeze({
      top,
      right: direction === "rtl" ? 0 : inlineEnd,
      bottom,
      left: direction === "rtl" ? inlineEnd : 0,
      inlineStart: 0,
      inlineEnd,
    }),
    safeArea: Object.freeze({ top, right: 0, bottom, left: 0, inlineStart: 0, inlineEnd: 0 }),
    hinge: null,
    keyboard: Object.freeze({ height: keyboardHeight() }),
    capsule,
    pointer: media("(pointer: fine)") ? "fine" : "coarse",
    sizeClass: host.sizeClass,
    language: host.language || "en",
    reducedMotion,
    highContrast: media("(prefers-contrast: more)"),
    animatorDurationScale: reducedMotion ? 0 : 1,
    hourCycle: hourCycle(host.language || "en"),
    timeZone: timeZone(),
    firstWeekday: firstWeekday(host.language || "en"),
    direction,
    canDock: host.canDock,
    textScale: textScale(root),
    runner: host.runner,
  } satisfies Env);
}

/** Field equality, one level into nested objects. */
export function sameEnvField(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true;
  if (!a || !b || typeof a !== "object" || typeof b !== "object") return false;
  const aKeys = Object.keys(a);
  if (aKeys.length !== Object.keys(b).length) return false;
  return aKeys.every((key) =>
    Object.is((a as Record<string, unknown>)[key], (b as Record<string, unknown>)[key]),
  );
}

let current: Env | null = null;

/**
 * The page's environment. The same object is returned until a field changes,
 * so it composes with `useSyncExternalStore`.
 */
export function getEnv(): Env {
  const next = read();
  if (
    current === null ||
    (Object.keys(next) as (keyof Env)[]).some((key) => !sameEnvField(current![key], next[key]))
  ) {
    current = next;
  }
  return current;
}

const MEDIA_QUERIES = [
  "(prefers-color-scheme: dark)",
  "(prefers-reduced-motion: reduce)",
  "(prefers-contrast: more)",
  "(pointer: fine)",
];

/**
 * Follow the environment. Change-only: the listener runs when `getEnv()`
 * returns a new object. Returns an unsubscribe.
 */
export function subscribeEnv(listener: () => void): () => void {
  let last = getEnv();
  const check = () => {
    const next = getEnv();
    if (next === last) return;
    last = next;
    listener();
  };
  const stopHost = subscribeHost(check);
  if (typeof window === "undefined") return stopHost;
  window.addEventListener("resize", check, { passive: true });
  window.addEventListener("lxpagechromechange", check);
  window.visualViewport?.addEventListener("resize", check);
  const queries = MEDIA_QUERIES.map((query) => window.matchMedia?.(query)).filter(
    (query): query is MediaQueryList => Boolean(query),
  );
  for (const query of queries) query.addEventListener?.("change", check);
  return () => {
    stopHost();
    window.removeEventListener("resize", check);
    window.removeEventListener("lxpagechromechange", check);
    window.visualViewport?.removeEventListener("resize", check);
    for (const query of queries) query.removeEventListener?.("change", check);
  };
}

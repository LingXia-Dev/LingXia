import { roles, systemColors } from "../generated/roles.js";

const IDENT = /(^|[\s,(])((?:app\.)?[a-zA-Z][a-zA-Z0-9-]*)(?:\/(\d*\.?\d+))?(?=$|[\s,)])/g;
const FIXED = /^(?:#[0-9a-f]+|(?:rgba?|hsla?)\([^)]*\)|transparent)$/i;
const LIVE = /var\(|light-dark\(|currentcolor|color-mix\(/i;

/**
 * A View colour as CSS a WebView resolves: roles, `role/NN`, `app.*` and system colours become
 * the host's `--lx-*` variables. `live` says whether the browser must resolve it in place.
 */
export function rewriteColor(value: string): { css: string; live: boolean } {
  const text = value.trim();
  if (FIXED.test(text)) return { css: text, live: false };
  const css = text.replace(IDENT, (whole, lead: string, name: string, alpha: string | undefined) => {
    const lower = name.toLowerCase();
    const base = name.startsWith("app.")
      ? `var(--lx-app-${name.slice(4)})`
      : roles.has(name)
        ? `var(--lx-${name})`
        : systemColors[lower] && alpha === undefined
          ? `var(--lx-${systemColors[lower]})`
          : undefined;
    if (!base) return whole;
    return lead + (alpha === undefined ? base : `color-mix(in srgb, ${base} ${alpha}%, transparent)`);
  });
  return { css, live: LIVE.test(css) };
}

const DARK = "(prefers-color-scheme: dark)";

/** Whether the page shows dark: the runtime's `data-theme` stamp, else the system query. */
export function isDark(): boolean {
  const stamped = document.documentElement.getAttribute("data-theme");
  if (stamped === "dark" || stamped === "light") return stamped === "dark";
  return window.matchMedia?.(DARK).matches ?? false;
}

/**
 * Resolves colours against one `<canvas>`: `currentColor` is its CSS colour, roles its
 * variables. `undefined` is a colour the browser refuses, which the caller ignores, as the web does.
 */
export class ColorResolver {
  private readonly cache = new Map<string, string | undefined>();
  private readonly probe: HTMLSpanElement;

  constructor(canvas: HTMLCanvasElement) {
    // Fallback content of the canvas: never rendered, but it inherits the canvas's colour.
    this.probe = document.createElement("span");
    this.probe.style.display = "none";
    canvas.appendChild(this.probe);
  }

  clear(): void {
    this.cache.clear();
  }

  resolve = (value: string): string | undefined => {
    if (this.cache.has(value)) return this.cache.get(value);
    const { css, live } = rewriteColor(value);
    let resolved: string | undefined = css;
    if (live) {
      const style = this.probe.style;
      style.colorScheme = isDark() ? "dark" : "light";
      style.color = "";
      style.color = css;
      resolved = style.color ? getComputedStyle(this.probe).color : undefined;
    }
    this.cache.set(value, resolved);
    return resolved;
  };
}

const appearanceListeners = new Set<() => void>();
let watching = false;
let queued = false;

function notifyAppearance(): void {
  if (queued) return;
  queued = true;
  requestAnimationFrame(() => {
    queued = false;
    for (const listener of [...appearanceListeners]) listener();
  });
}

function watchAppearance(): void {
  if (watching) return;
  watching = true;
  // The host stamps `data-theme` and rewrites the roles `<style>` in place on a change.
  new MutationObserver(notifyAppearance).observe(document.documentElement, {
    attributes: true,
    attributeFilter: ["data-theme", "class", "style"],
  });
  new MutationObserver(notifyAppearance).observe(document.head, {
    subtree: true,
    childList: true,
    characterData: true,
  });
  for (const query of [DARK, "(prefers-contrast: more)"]) {
    window.matchMedia?.(query).addEventListener?.("change", notifyAppearance);
  }
}

/** Calls `listener` once a frame after the appearance, contrast or theme variables change. */
export function subscribeAppearance(listener: () => void): () => void {
  watchAppearance();
  appearanceListeners.add(listener);
  return () => appearanceListeners.delete(listener);
}

import type { Look } from '../draw/marks.ts';
import { type TextMeter, roughMeter } from '../geometry/text.ts';

interface Measuring {
  font: string;
  measureText(text: string): { readonly width: number };
}

/** Letters whose widths together no two fonts share. */
const PROBE = 'Wi1字';
const MOST_KEPT = 4_000;

const SHAPED_AT = 100;

/** Measures lines on a canvas made at the first one, and remembers them. */
export function createMeter(fonts: Look['fonts'], measuring: () => Measuring | null): { readonly meter: TextMeter; readonly renew: () => void } {
  let ctx: Measuring | null | undefined;
  let probed = '';
  const widths = new Map<string, number>();
  // Widths grow with the size, so each line is shaped once.
  const measured = (family: string, text: string) => {
    const font = `${SHAPED_AT}px ${family}`;
    ctx!.font = font;
    return ctx!.measureText(text).width / SHAPED_AT;
  };
  const probe = () => Object.values(fonts).map(family => measured(family, PROBE)).join();
  const meter: TextMeter = (line, size, role) => {
    if (ctx === undefined) {
      ctx = measuring();
      if (ctx) probed = probe();
    }
    if (!ctx) return roughMeter(line, size, role);
    const at = `${role}${line}`;
    let width = widths.get(at);
    if (width === undefined) {
      width = measured(fonts[role], line);
      if (widths.size > MOST_KEPT) widths.clear();
      widths.set(at, width);
    }
    return width * size;
  };
  return {
    meter,
    /** A font bundled with the app comes after the first frame: what was measured without it is forgotten. */
    renew() {
      if (!ctx) return;
      const now = probe();
      if (now !== probed) widths.clear();
      probed = now;
    },
  };
}

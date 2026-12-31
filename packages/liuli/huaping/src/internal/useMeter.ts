import { OffscreenCanvas, useRef } from '@lingxia/view';
import type { Look } from '../draw/marks';
import { createMeter } from './meter';

/** Where there is no canvas to measure on, as in a page's tests in Node, widths are estimated. */
function measuring() {
  try {
    return new OffscreenCanvas(1, 1).getContext('2d');
  } catch {
    return null;
  }
}

/** Measures text with the fonts the drawing is painted in. */
export function useMeter(fonts: Look['fonts']) {
  const kept = useRef<{ key: string; made: ReturnType<typeof createMeter> } | null>(null);
  const key = `${fonts.hand}|${fonts.sans}|${fonts.code}`;
  if (kept.current?.key !== key) kept.current = { key, made: createMeter(fonts, measuring) };
  kept.current.made.renew();
  return kept.current.made.meter;
}

import { report } from '../source/report';

const told = new Set<string>();

/** For `onLayout`. A board without a height shows nothing at all, so the app's developer reads why, once. */
export function checkHeight(name: 'HuapingView' | 'HuapingEditor', { width, height }: { readonly width: number; readonly height: number }): void {
  if (height > 0 || width === 0 || told.has(name)) return;
  told.add(name);
  report(`${name} has no height`, 'give it one with `className`: `grow` in a page or a column that has a height, or `h-96`.');
}

/** What stands otherwise in one text than in another, as the one stretch between what they share at both ends. */
export interface TextPatch {
  readonly from: number;
  /** How much they share at the end. */
  readonly rest: number;
  readonly put: string;
}

/** The longest `n` up to `most` for which `holds`, where it holds for every shorter one too. */
function longest(most: number, holds: (n: number) => boolean): number {
  if (holds(most)) return most;
  let [low, high] = [0, most];
  while (high - low > 1) {
    const middle = (low + high) >> 1;
    if (holds(middle)) low = middle;
    else high = middle;
  }
  return low;
}

/** How to make `to` of `was`. Compares by halves, as texts can be whole files. */
export function patchOf(was: string, to: string): TextPatch {
  const most = Math.min(was.length, to.length);
  const from = longest(most, n => to.startsWith(was.slice(0, n)));
  const rest = longest(most - from, n => n === 0 || to.endsWith(was.slice(-n)));
  return { from, rest, put: to.slice(from, to.length - rest) };
}

export const patched = (was: string, { from, rest, put }: TextPatch): string => was.slice(0, from) + put + (rest > 0 ? was.slice(-rest) : '');

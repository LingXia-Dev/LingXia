/** A document's Markdown source in stretches a field each holds, for the page that shows it and the Logic that reads it. */
import { isOverText, textPieces } from './longText.ts';
import type { TextSection, TextSectionGlue } from '../source/wire.ts';

export type { TextSection };

/** Small enough that a key in one is laid out at once. */
const SECTION_BYTES = 12_000;

/** `text` as sections cut at line ends, a single one when a field holds it all; `idOf` names each by its place. */
export function textSections(text: string, idOf: (index: number) => string, last: TextSectionGlue = ''): readonly TextSection[] {
  const pieces = isOverText(text) ? textPieces(text, SECTION_BYTES) : [text];
  return pieces.map((piece, index) => {
    const isLast = index === pieces.length - 1;
    const isLine = !isLast && piece.endsWith('\n');
    return { id: idOf(index), text: isLine ? piece.slice(0, -1) : piece, glue: isLast ? last : isLine ? '\n' : '' };
  });
}

/** `next`, with each part named as the one of `was` it stands in for, so its field stays. */
export function namedAs(was: readonly TextSection[], next: readonly TextSection[], idOf: () => string): readonly TextSection[] {
  let lead = 0;
  while (lead < next.length && was[lead]?.text === next[lead].text) lead += 1;
  let tail = 0;
  while (tail < Math.min(was.length, next.length) - lead && was[was.length - 1 - tail].text === next[next.length - 1 - tail].text) tail += 1;
  const between = was.slice(lead, was.length - tail);
  return next.map((part, at) => {
    const id = at < lead ? was[at].id : at >= next.length - tail ? was[at - next.length + was.length].id : between[at - lead]?.id;
    return { ...part, id: id ?? idOf() };
  });
}

export const sectionsText = (sections: readonly TextSection[]): string => sections.map(({ text, glue }) => text + glue).join('');

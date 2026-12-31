import { huapingText } from '../i18n/text';
import { nearIn } from '../schema/near';
import type { ArrowElement, DrawingElement } from '../schema/types';
import { wordsOf } from '../schema/words';

/** A name holds at most 1,024 bytes; a listener is lost long before. */
const MOST = 200;
/** Of each end of an arrow, whose own words come after both. */
const MOST_END = 60;

/** Words short enough to be a name. */
export function spoken(text: string, most = MOST): string {
  const line = text.replace(/\s+/g, ' ').trim();
  if (line.length <= most) return line;
  // Never half a character.
  return `${line.slice(0, most).replace(/[\ud800-\udbff]$/, '')}…`;
}

/** An id as a key or a test id: those hold 256 bytes, and a file's id can be anything. */
export function keyOf(id: string): string {
  if (/^[\x21-\x7e]{1,100}$/.test(id)) return id;
  let hash = 0;
  for (let i = 0; i < id.length; i++) hash = (Math.imul(hash, 31) + id.charCodeAt(i)) | 0;
  return `~${id.length}-${(hash >>> 0).toString(36)}`;
}

/** What a screen reader calls each element: its kind, what an arrow joins, and its words if it has any. */
export function namesOf(elements: readonly DrawingElement[]): (element: DrawingElement) => string {
  const words = wordsOf(elements);
  const near = nearIn({ elements });
  const kindOf = ({ type }: DrawingElement) => huapingText('@huaping.element', { type });
  const joined = ({ startBinding, endBinding }: ArrowElement) => {
    const [from, to] = [startBinding, endBinding].map(binding => {
      const end = binding && near.get(binding.elementId);
      return end && (spoken(words(end), MOST_END) || kindOf(end));
    });
    return from && to ? huapingText('@huaping.arrowBetween', { ends: huapingText('@huaping.fromTo', { from, to }) }) : null;
  };
  return element => {
    const type = (element.type === 'arrow' && joined(element)) || kindOf(element);
    const text = spoken(words(element));
    return text ? huapingText('@huaping.elementNamed', { type, text }) : type;
  };
}

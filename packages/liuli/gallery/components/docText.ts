import { useEnv } from '@lingxia/view';
import { docWords } from './docWords.generated';

/** FNV-1a of the English, as the doc generator computes it. */
function sourceHash(text: string): string {
  let hash = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) hash = Math.imul(hash ^ text.charCodeAt(i), 0x01000193) >>> 0;
  return hash.toString(16).padStart(8, '0');
}

/**
 * A component page's word in the page's language: its translation while that still translates this
 * English, else the English. Docs and examples stay English; only the gallery shows a translation.
 */
export function doc(key: string, english: string): string {
  const language = useEnv().language.split('-')[0];
  const entry = docWords[language]?.[key];
  return entry && entry[1] === sourceHash(english) ? entry[0] : english;
}

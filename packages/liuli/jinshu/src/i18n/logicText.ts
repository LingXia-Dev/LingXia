import { packageText, type PackageWords } from '@lingxia/logic';
import type { Problem } from '../schema/types.ts';
import { formatWordsWith } from './formatWords.ts';
import words from './words.ts';

/**
 * Jinshu's word `key` in `language`, for Logic, where `jinshuText` cannot run (it words a page's
 * render). An lxapp's catalogue overrides it by naming the key, as on a page.
 */
export function logicText(language: string, key: `@jinshu.${string}`, args?: Readonly<Record<string, unknown>>): string {
  return packageText(words as unknown as PackageWords, key, args, language);
}

/** What `FORMAT` problems lose, as distinct words in `language` for a person ("Highlight", "Audio"); agents keep `message`. */
export function formatProblemWords(problems: readonly Problem[], language: string): string[] {
  return formatWordsWith(problems, (key, args) => logicText(language, key, args));
}

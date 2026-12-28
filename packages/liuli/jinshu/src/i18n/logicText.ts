import { packageText, type PackageWords } from '@lingxia/logic';
import type { HistoryEntry, Problem } from '../schema/types.ts';
import { historyEntryWith, problemWordsWith } from './formatWords.ts';
import words from './words.ts';

/**
 * Jinshu's word `key` in `language`, for Logic, where `jinshuText` cannot run (it words a page's
 * render). An lxapp's catalogue overrides it by naming the key, as on a page.
 */
export function logicText(language: string, key: `@jinshu.${string}`, args?: Readonly<Record<string, unknown>>): string {
  return packageText(words as unknown as PackageWords, key, args, language);
}

/** What each problem says to a person, in `language`, each once; agents and logs keep `message`. */
export function formatProblemWords(problems: readonly Problem[], language: string): string[] {
  return problemWordsWith(problems, (key, args) => logicText(language, key, args));
}

/** What a step of `state.history` did, in `language`, for a list of the app's own: the words the editor's list has. Who did it is its `origin`. */
export function formatHistoryEntry(entry: HistoryEntry, language: string): string {
  return historyEntryWith(entry, (key, args) => logicText(language, key, args));
}

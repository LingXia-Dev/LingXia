import { type PackageWords, packageText } from '@lingxia/logic';
import type { Problem } from '../schema/types.ts';
import words from './words.ts';

/** Huaping's word `key` in `language`, for Logic. */
export const logicText = (language: string, key: `@huaping.${string}`, args?: Readonly<Record<string, unknown>>): string =>
  packageText(words as unknown as PackageWords, key, args, language);

/** What each problem says to a person, in `language`, each once; agents and logs keep `message`. */
export const formatProblemWords = (problems: readonly Problem[], language: string): string[] =>
  [...new Set(problems.map(({ code, by }) => logicText(language, '@huaping.problem', { code, by: by ? 'agent' : 'none', name: by ?? '' })))];

import { packageText } from '@lingxia/view';
import words from './words';

/** Huaping's word `key` in the page's language; an lxapp's catalogue overrides it by naming the key. */
export const huapingText = (key: `@huaping.${string}`, args?: Readonly<Record<string, unknown>>) => packageText(words, key, args);

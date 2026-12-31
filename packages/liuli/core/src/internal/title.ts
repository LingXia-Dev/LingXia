export { titleRecipe } from './title.recipe';

/** Letters that fill their squares or join: closer together they only crowd. */
const untightened = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}\p{Script=Arabic}]/u;

/** Whether a title that reads `text` is set a little tighter: not with such letters in it. A title of runs gives their plain text. */
export const isTightTitle = (text: string): boolean => !untightened.test(text);

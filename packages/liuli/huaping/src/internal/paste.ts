import type { Editor, PasteEvent } from '@lingxia/view';

const NAMED: Readonly<Record<string, string>> = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: ' ' };
const LINES = 'address|article|aside|blockquote|br|dd|div|dl|dt|figure|footer|form|h[1-6]|header|hr|li|main|nav|ol|p|pre|section|table|tr|ul';

const letterOf = (entity: string, name: string): string => {
  if (!name.startsWith('#')) return NAMED[name.toLowerCase()] ?? entity;
  const code = /^#x/i.test(name) ? parseInt(name.slice(2), 16) : Number(name.slice(1));
  return code > 0 && code <= 0x10ffff ? String.fromCodePoint(code) : entity;
};

/** The words of HTML as they are read, a line for each block. */
export function wordsOfHtml(html: string): string {
  return html
    .replace(/<!--[\s\S]*?-->/g, '')
    .replace(/<(head|script|style|template|title)\b[\s\S]*?<\/\1\s*>/gi, '')
    // What is laid out by hand keeps its lines and its spaces.
    .replace(/<pre\b[^>]*>([\s\S]*?)<\/pre\s*>/gi, pre => pre.replace(/<[^>]*>|\r?\n|[ \t]/g, part => (part.startsWith('<') ? part : /\n/.test(part) ? '<br>' : '&nbsp;')))
    .replace(/\s+/g, ' ')
    .replace(/<\/t[dh]\s*>\s*(?=<t[dh]\b)/gi, '\t')
    .replace(new RegExp(` ?</?(?:${LINES})\\b[^>]*> ?`, 'gi'), tag => (/^ ?<br/i.test(tag) ? '\n' : '\u0000'))
    .replace(/<[^>]*>/g, '')
    .replace(/&(#x?[\da-f]+|[a-z]+);/gi, letterOf)
    // Blocks that meet, or are within one another, begin one line and not several.
    .replace(/\s*\u0000[\s\u0000]*/g, '\n')
    .replace(/^\n+|\s+$/g, '');
}

/** What a paste says in words: its text, or the words of HTML that came without any. */
export const wordsOfPaste = ({ text, html }: Pick<PasteEvent, 'text' | 'html'>): string => text || (html ? wordsOfHtml(html) : '');

/** A paste into a field of words. One without text would leave nothing where something is selected, so it is taken here. */
export const pasteInto = (field: Editor, { isOneLine = false, onFiles }: { readonly isOneLine?: boolean; readonly onFiles?: (event: PasteEvent) => void } = {}) => (event: PasteEvent): void => {
  if (event.text) return;
  event.preventDefault();
  const words = wordsOfPaste(event);
  if (words) field.replaceRange(event.selection.start, event.selection.end, isOneLine ? words.replace(/\s+/g, ' ') : words);
  else if (event.files.length || event.omitted.includes('files')) onFiles?.(event);
};

const RTL_CHAR = /[\u0590-\u05FF\u0600-\u06FF\u0750-\u077F\u08A0-\u08FF\uFB50-\uFDFF\uFE70-\uFEFF]/;

/**
 * Direction for data text (emails, versions, device names, numbers with units):
 * `'ltr'` when it holds no right-to-left letter so it does not reorder on an RTL page,
 * `'auto'` otherwise so mixed text picks its own direction. Give the text `[text-align:match-parent]` too:
 * its own start may be the page's end.
 */
export function dataDirection(text: string | undefined): 'ltr' | 'auto' | undefined {
  if (!text) return undefined;
  return RTL_CHAR.test(text) ? 'auto' : 'ltr';
}

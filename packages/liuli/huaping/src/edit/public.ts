/** One element id or several, as an array or a set. */
export type ElementIds = string | Iterable<string>;

/** A string is one id, not a list of letters. */
export const idsOf = (ids: ElementIds): Set<string> => new Set(typeof ids === 'string' ? [ids] : ids);

/** A selection that is not there would show all of the drawing. */
export function checkIds(call: string, options: { readonly ids?: ElementIds }): void {
  if ('ids' in options && options.ids === undefined) throw new TypeError(`Huaping: \`${call}\` was given undefined as \`ids\`. Leave \`ids\` out for all of the drawing.`);
}

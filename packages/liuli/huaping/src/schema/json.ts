/** How deep a value of an element may go. A message takes 64 levels, and some of them go around the element. */
export const DEEPEST = 50;

const article = (name: string) => `${/^[aeiou]/i.test(name) ? 'an' : 'a'} ${name}`;
const isPlain = (value: object) => {
  const kind: object | null = Object.getPrototypeOf(value);
  return kind === null || Object.getPrototypeOf(kind) === null;
};

/** What in a value a file or a message cannot hold, and where, as in "customData.at is a Date"; null when it can hold all of it. */
export function notJson(value: unknown, path: string, levels = DEEPEST): string | null {
  if (value === null || typeof value === 'string' || typeof value === 'boolean') return null;
  if (typeof value === 'number') return Number.isFinite(value) ? null : `${path} is ${value}`;
  if (typeof value !== 'object') return `${path} is ${value === undefined ? 'undefined' : article(typeof value)}`;
  if (levels === 0) return `${path.slice(0, 60)} goes too deep`;
  if (Array.isArray(value)) {
    for (let i = 0; i < value.length; i++) {
      const wrong = notJson(value[i], `${path}[${i}]`, levels - 1);
      if (wrong) return wrong;
    }
    return null;
  }
  if (!isPlain(value)) return `${path} is ${article(value.constructor?.name || 'object of a class')}`;
  for (const [key, item] of Object.entries(value)) {
    // A field left undefined is a field left out.
    const wrong = item === undefined ? null : notJson(item, path ? `${path}.${key}` : key, levels - 1);
    if (wrong) return wrong;
  }
  return null;
}

import { noteWordOf } from '../schema/noteWords.ts';
import type { HistoryEntry, Problem } from '../schema/types.ts';

type Words = (key: `@jinshu.${string}`, args?: Readonly<Record<string, unknown>>) => string;

// Catalogue select arms are identifiers, so a kebab-case rule picks its arm in camelCase.
const ruleArm = (rule: string) => rule.replace(/-([a-z])/g, (_, c: string) => c.toUpperCase());

const blockName = (type: string, word: Words) => word('@jinshu.blockType', { type: type.startsWith('x-') ? 'custom' : type, level: '' }).trim();

/**
 * The `FORMAT` problems as words a person reads, one per distinct thing, in order. The document's `id`
 * is left out: the app's own key or file name is the document's identity.
 */
export function formatWordsWith(problems: readonly Problem[], word: Words): string[] {
  const out: string[] = [];
  for (const p of problems) {
    const s = p.subject;
    if (p.code !== 'FORMAT' || !s || 'limit' in s) continue;
    let text: string;
    if ('rule' in s) text = word('@jinshu.format.rule', { rule: ruleArm(s.rule) });
    else if ('mark' in s) text = word('@jinshu.format.mark', { mark: s.mark });
    else if ('field' in s) {
      if (s.field === 'id' && s.block === undefined) continue;
      const field = word('@jinshu.format.field', { field: s.field });
      text = s.block === undefined ? field : word('@jinshu.format.blockField', { block: blockName(s.block, word), field });
    } else text = blockName(s.block, word);
    if (!out.includes(text)) out.push(text);
  }
  return out;
}

const limitWords = ({ code, subject }: Problem, word: Words): string => (code === 'LIMIT' && subject && 'limit' in subject ? word('@jinshu.limit', { limit: ruleArm(subject.limit) }) : '');

/** Why a change was refused, for the person who made it: what the app's own rule said, the limits it is over, then what the file format cannot hold. */
export function refusalWordsWith(problems: readonly Problem[], word: Words): string[] {
  const own = problems.flatMap(p => p.notice || limitWords(p, word) || []);
  return [...new Set([...own, ...formatWordsWith(problems.filter(p => !p.notice), word)])];
}

/** What each problem says to a person, each once, in order; none is passed over but the document's `id`. */
export function problemWordsWith(problems: readonly Problem[], word: Words): string[] {
  return [...new Set(problems.flatMap(p => {
    if (p.notice) return p.notice;
    if (p.code === 'FORMAT' && p.subject) return formatWordsWith([p], word);
    return limitWords(p, word) || word('@jinshu.problem', { code: p.code });
  }))];
}

/** `formatWordsWith` joined as one line. */
export function formatLineWith(problems: readonly Problem[], word: Words): string {
  return formatWordsWith(problems, word).join(word('@jinshu.format.separator'));
}

/** A note: Jinshu's own word for the step, else what the writer said. */
export function noteWith(item: { readonly note?: string }, word: Words): string | undefined {
  const own = noteWordOf(item);
  return own ? word(own.key, own.args) : item.note;
}

/** What a history step did: its note and a few of its words. */
export function historyEntryWith(entry: HistoryEntry, word: Words): string {
  const { words } = entry;
  const note = noteWith(entry, word);
  if (!words) return note || word('@jinshu.editor.history.entry', { count: entry.blockIds.length });
  return note ? word('@jinshu.editor.history.noted', { note, text: words.text }) : word('@jinshu.editor.history.words', { kind: words.kind, text: words.text });
}

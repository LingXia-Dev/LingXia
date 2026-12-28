/** Who did what, as the history, the review bar and the notices say it. During render only. */
import { keyCaps, type KeyCommandName } from '@lingxia/view';
import { historyEntryWith, noteWith } from '../i18n/formatWords';
import { jinshuText } from '../i18n/text';
import { stepWords } from '../internal/stepWords';
import { opsOf } from '../schema/suggestions';
import type { HistoryEntry, JinshuDocument, Origin, OutdatedReason, Suggestion } from '../schema/types';

/** A tool's name with its keys, for its tooltip: `Bold ⌘B` on Apple, `Bold Ctrl+B` elsewhere. */
export function withKeys(label: string, chord: KeyCommandName | 'Mod+Z' | 'Mod+Shift+Z'): string {
  // Undo is the text field's own, no key a page may take, so its caps are drawn as another letter's.
  const letter = chord.endsWith('Z') ? 'Z' : undefined;
  const keys = keyCaps((letter ? chord.replace('Z', 'G') : chord) as KeyCommandName).keys.map(key => (letter && key === 'G' ? letter : key));
  return `${label} ${keys.join(keys.every(key => key.length === 1) ? '' : '+')}`;
}

/** Who made a change. */
export function originName(origin: Origin): string {
  const name = origin.label ?? (origin.kind === 'person' ? jinshuText('@jinshu.editor.origin.you') : origin.kind === 'app' ? jinshuText('@jinshu.editor.origin.app') : origin.id);
  return origin.via ? jinshuText('@jinshu.editor.origin.via', { name, via: origin.via }) : name;
}

/** A history or suggestion note: the editor's word, else the writer's text. */
export const noteText = (item: { readonly note?: string }): string | undefined => noteWith(item, jinshuText);

/** What a history step did: its note and a few of its words. */
export const stepText = (entry: HistoryEntry): string => historyEntryWith(entry, jinshuText);

/** What a suggestion asks for: its note, else its first words; `madeFor` is the document its places count in. */
export function suggestionText(sug: Suggestion, madeFor: JinshuDocument | null): string {
  const note = noteText(sug);
  if (note) return note;
  const words = madeFor && stepWords({ ops: opsOf(sug), beforeDoc: madeFor });
  return words ? jinshuText('@jinshu.editor.suggestion.words', { kind: words.kind, text: words.text }) : jinshuText('@jinshu.editor.suggestion.untitled');
}

/** Why a suggestion can only be rejected. */
export const outdatedWord = ({ reason }: { readonly reason: OutdatedReason }) =>
  reason === 'newer-words' ? '@jinshu.editor.suggestion.outdatedNewer' : '@jinshu.editor.suggestion.outdated';

/** Why an undo or redo changed nothing; `changedBy` are those who changed the same content since. */
export function refusalText(changedBy: readonly Origin[] | undefined, action: 'undo' | 'redo' = 'undo'): string {
  if (!changedBy?.length) return jinshuText('@jinshu.editor.history.refused', { action });
  const isYou = (origin: Origin) => origin.kind === 'person' && origin.label === undefined;
  if (changedBy.every(isYou)) return jinshuText('@jinshu.editor.history.refused.you', { action });
  const [first, ...others] = [...changedBy].sort((a, b) => Number(isYou(b)) - Number(isYou(a))).map(originName);
  const names = others.reduce((all, name, i) => jinshuText(i < others.length - 1 ? '@jinshu.editor.names.more' : '@jinshu.editor.names.last', { names: all, name }), first);
  return jinshuText('@jinshu.editor.history.refused.other', { action, name: names });
}

/** What going on all the same gives up. */
export const anywayText = (action: 'undo' | 'redo', changedBy: readonly Origin[]): string =>
  jinshuText(action === 'redo' ? '@jinshu.editor.history.redoAnyway.detail' : '@jinshu.editor.history.undoAnyway.detail', { count: changedBy.length });

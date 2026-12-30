/** What the reader has opened on a page: the page counts it among what it draws. */
import { useLocal, useRef, type Local } from '@lingxia/view';
import { togglesAround } from './findMarks';
import type { JinshuBlock } from '../schema/types';

export interface Presses {
  readonly opened: { current: ReadonlySet<string> };
  /** Counts the presses; read by what draws by them. */
  readonly tick: Local<number>;
}

export function usePresses(): Presses {
  const opened = useRef<ReadonlySet<string>>(new Set());
  const tick = useLocal(0);
  const held = useRef<Presses | null>(null);
  held.current ??= { opened, tick };
  return held.current;
}

export function press({ opened, tick }: Presses, name: string, isOpen: boolean): void {
  if (opened.current.has(name) === isOpen) return;
  const next = new Set(opened.current);
  if (isOpen) next.add(name);
  else next.delete(name);
  opened.current = next;
  tick.set(tick.value + 1);
}

/** Whether `name` is open; what asks draws again with each press. */
export function isPressed({ opened, tick }: Presses, name: string): boolean {
  void tick.value;
  return opened.current.has(name);
}

export interface OpenedMemo {
  readonly blocks: readonly JinshuBlock[];
  readonly pressed: ReadonlySet<string>;
  readonly shown: string;
  readonly opened: ReadonlySet<string>;
}
/** All that is open: what was pressed, and the toggles around `shown`, open for what is in them; the same set while they are. */
export function openedIn(memo: { current: OpenedMemo | null }, { opened }: Presses, blocks: readonly (JinshuBlock | undefined)[], shown: readonly string[]): ReadonlySet<string> {
  const tops = blocks.filter(block => block !== undefined);
  const key = shown.join('\n');
  const last = memo.current;
  if (last?.pressed === opened.current && last.shown === key && last.blocks.length === tops.length && last.blocks.every((block, i) => block === tops[i])) return last.opened;
  const around = new Set(opened.current);
  for (const block of tops) for (const id of shown) togglesAround(block, id, around);
  const isSame = last !== null && last.opened.size === around.size && [...around].every(id => last.opened.has(id));
  memo.current = { blocks: tops, pressed: opened.current, shown: key, opened: isSame ? last.opened : around };
  return memo.current.opened;
}

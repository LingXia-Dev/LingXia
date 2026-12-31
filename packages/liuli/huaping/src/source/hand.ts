import { report } from './report.ts';
import type { HuapingStorage, PersonsHand } from './types.ts';

const RECORD = 'huaping:hand';
const hands = new WeakMap<object, Promise<PersonsHand | null>>();
const writing = new WeakMap<object, Promise<void>>();

export interface HandPlace {
  /** What the person draws with is kept here for every board that has it; without one, for this drawing until it closes. */
  readonly storage?: HuapingStorage;
}

/** What the person last drew with. */
export function handIn(place: HandPlace): Promise<PersonsHand | null> {
  const { storage } = place;
  const known = hands.get(storage ?? place);
  if (known || !storage) return known ?? Promise.resolve(null);
  const read = storage.get(RECORD).then(
    kept => (typeof kept === 'object' ? (kept as PersonsHand | null) : null),
    error => {
      report('how the person last drew could not be read', error);
      return null;
    },
  );
  hands.set(storage, read);
  return read;
}

export function keepHand(place: HandPlace, change: PersonsHand): void {
  const { storage } = place;
  const next = handIn(place).then(was => ({ ...was, ...change, style: { ...was?.style, ...change.style } }));
  hands.set(storage ?? place, next);
  if (!storage) return;
  // One after the other, and what a later one replaces is not written.
  const write = Promise.all([next, writing.get(storage)]).then(([hand]) => (hands.get(storage) === next ? storage.set(RECORD, hand) : undefined));
  writing.set(storage, write.catch(error => report('how the person draws could not be kept', error)));
}

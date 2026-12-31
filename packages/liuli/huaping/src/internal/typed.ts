import { useRef } from '@lingxia/view';

/** What a field does with its letters, which it is given each time. */
export interface TypedField {
  /** Whether they say something that the drawing does not. */
  isChanged(letters: string): boolean;
  /** Puts them on the drawing while typing goes on, as one step with the rest that is typed there; false when that did not work. */
  take(letters: string): boolean;
  /** As `take`, once nobody types there any more. */
  end(letters: string): boolean;
}
interface Heard {
  readonly field: TypedField;
  readonly letters: string;
}
export type FieldName = 'words' | 'link' | 'color' | 'measure';
/** Told of all that is typed, and of a field that has ended. */
export type HearField = (name: FieldName, heard: Heard | null) => void;

/**
 * What every field for something of the drawing is given, as in `<input {...useTyped(…)} />`: by it a save takes in what is
 * typed there, and undo and the question before leaving know of it.
 */
export function useTyped(hear: HearField, name: FieldName, field: TypedField, onType?: (letters: string) => void): { readonly onChange: (letters: string) => void } {
  const latest = useRef(field);
  latest.current = field;
  const steady = useRef<TypedField | null>(null);
  steady.current ??= { isChanged: letters => latest.current.isChanged(letters), take: letters => latest.current.take(letters), end: letters => latest.current.end(letters) };
  return {
    onChange: letters => {
      onType?.(letters);
      hear(name, { field: steady.current!, letters });
    },
  };
}

/** The fields of a board that somebody types in. `onOpen` hears whether one of them has something that the drawing does not. */
export class TypedFields {
  private readonly all = new Map<FieldName, Heard & { readonly isOpen: boolean }>();

  /** Whether one has something that the drawing does not. */
  get isOpen(): boolean {
    return [...this.all.values()].some(({ isOpen }) => isOpen);
  }

  readonly hear = (name: FieldName, heard: Heard | null): void => {
    if (heard) this.all.set(name, { ...heard, isOpen: heard.field.isChanged(heard.letters) });
    else this.all.delete(name);
  };

  /** Puts what is typed so far on the drawing, and typing goes on; false when some could not be. */
  take(): boolean {
    let isAll = true;
    for (const [name, each] of [...this.all]) {
      if (!each.isOpen) continue;
      const isTaken = each.field.take(each.letters);
      // Until the next letter there is nothing in it that the drawing does not have.
      if (this.all.has(name)) this.all.set(name, { ...each, isOpen: !isTaken });
      isAll &&= isTaken;
    }
    return isAll;
  }

  /** Ends one, or all; false when what is in it could not be put on the drawing. */
  end(only?: FieldName, onLost?: (letters: string) => void): boolean {
    let isAll = true;
    for (const [name, { field, letters }] of [...this.all]) {
      if (only !== undefined && name !== only) continue;
      const isEnded = field.end(letters);
      if (isEnded || onLost) this.all.delete(name);
      if (!isEnded) onLost?.(letters);
      isAll &&= isEnded;
    }
    return isAll;
  }
}

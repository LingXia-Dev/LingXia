import { createContext } from '@lingxia/view';
import type { FieldLabelPlacement, FieldMarks } from '../Field/Field';

/** What a FormLayout sets for its fields: labels beside where it has the room, and one kind of mark. */
export const FormFields = createContext<{ labelPlacement: FieldLabelPlacement; marks: FieldMarks }>({ labelPlacement: 'above', marks: 'required' });

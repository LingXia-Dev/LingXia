import { createContext } from '@lingxia/view';
import type { FieldLabelPosition, FieldMarks } from '../Field/Field';

/** What a FormLayout sets for its fields: labels beside where it has the room, and one kind of mark. */
export const FormFields = createContext<{ labels: FieldLabelPosition; marks: FieldMarks }>({ labels: 'above', marks: 'required' });

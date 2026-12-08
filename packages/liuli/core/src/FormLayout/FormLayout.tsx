import { createContext, cx, useElement, useContext, type Child } from '@lingxia/view';
import type { FieldLabelPlacement, FieldMarks } from '../Field/Field';
import { FormFields } from '../internal/formFields';
import { formLayoutRecipe as r } from './FormLayout.recipe';
import { dataOf } from '../internal/data';

const Columns = createContext(1);

export interface FormLayoutProps {
  /** The fields, in reading order; a `FormSpan` takes a whole line. */
  children: Child;
  /** The most columns the fields may take, where the form is wide enough for them. @default 1 */
  columns?: 1 | 2;
  /** `beside` puts each label in a column next to its control, for a settings form on a wide screen; narrower than a field needs, labels go above. @default 'above' */
  labelPlacement?: FieldLabelPlacement;
  /** Which fields carry a mark: `required` draws an asterisk on the required ones; `optional` writes "optional" after the others, for a form where most fields are needed. @default 'required' */
  marks?: FieldMarks;
  /** The buttons that submit or leave the form, drawn after the fields. */
  actions?: Child;
  className?: string;
  'data-testid'?: string;
}

// Two columns need this much width: about 264 px a field, and the gap between.
const wideFrom = 560;
// A field with its label beside needs this much: a third for the label, the rest a usable control.
const besideFrom = 480;

/** A form's fields at one rhythm: a column on a phone, two where the form is wide enough. */
export function FormLayout({ children, columns = 1, labelPlacement = 'above', marks = 'required', actions, className, 'data-testid': testId, ...attributes }: FormLayoutProps) {
  const box = useElement();
  // Until it is measured the form is one column: right on a phone, and it never jumps narrower.
  const width = box.box?.width ?? 0;
  const shown = columns === 2 && width >= wideFrom ? 2 : 1;
  // Measured too: until then labels sit above, as they will on a phone.
  const placement = labelPlacement === 'beside' && width / shown >= besideFrom ? 'beside' : 'above';
  return (
    <FormFields.Provider value={{ labelPlacement: placement, marks }}>
    <Columns.Provider value={shown}>
      <view ref={box} data-testid={testId} {...dataOf(attributes)} className={cx(r.root.base, className)}>
        <view className={cx(r.fields.base, r.fields.columns[shown])}>{children}</view>
        {actions !== undefined && <view className={r.actions.base}>{actions}</view>}
      </view>
    </Columns.Provider>
    </FormFields.Provider>
  );
}

export interface FormSpanProps {
  children: Child;
  className?: string;
}

/** A field, or anything else, that takes the whole line of a two-column form. */
export function FormSpan({ children, className }: FormSpanProps) {
  const columns = useContext(Columns);
  return <view className={cx(r.span.base, columns === 2 && r.span.wide, className)}>{children}</view>;
}

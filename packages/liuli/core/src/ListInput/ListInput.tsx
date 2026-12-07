import { cx, type Child, type ReorderEvent } from '@lingxia/view';
import { liuliText } from '../i18n/text';
import { Button } from '../Button/Button';
import { Field, type FieldOwnProps } from '../Field/Field';
import { IconButton } from '../IconButton/IconButton';
import { listInputRecipe as r } from './ListInput.recipe';
import { dataOf } from '../internal/data';
import { ReorderGrip, useReorder } from '../internal/reorder';

/** A column of a row's fields, headed once over the rows. */
export interface ListInputColumn {
  /** The heading over the column: "Quantity". Each row's control still names itself, hidden: "Quantity 2". */
  label: string;
  /** Its share of the row's width beside the others'. @default 1 */
  grow?: number;
}

export type ListInputProps = FieldOwnProps & {
  /** One stable key per row, in order: an id, never the row's place. The app owns the rows. */
  rowKeys: readonly string[];
  /**
   * A row's controls, by its place from 0. Give each control its own label, hidden: "Phone 2". With `columns`,
   * an array of one control per column.
   */
  renderRow: (index: number) => Child;
  /** Fields side by side in every row, lined up down the rows under one heading each: line items, a name and a role. */
  columns?: readonly ListInputColumn[];
  /** Adds a row at the end. */
  onAdd: () => void;
  /** The words on the add button: "Add a phone number". Defaults to "Add" in the page's language. */
  addLabel?: string;
  /** Takes the row at this place away. */
  onRemove: (index: number) => void;
  /** Each remove button, named with what it removes: `index => \`Remove phone ${index + 1}\``. Defaults to "Remove item 2" in the page's language. */
  removeLabel?: (index: number) => string;
  /** The add button is disabled once there are this many rows. */
  max?: number;
  /** Rows cannot be removed at or below this many. @default 0 */
  min?: number;
  /**
   * Makes the rows reorderable by a grip at each row's start: a long press or a drag moves a row, and
   * arrows on the grip move it a place. Apply the move to your rows, `rowKeys` included.
   */
  onReorder?: (event: ReorderEvent) => void;
  /** Names each grip for assistive input. Defaults to "Reorder item 2" in the page's language. */
  reorderLabel?: (index: number) => string;
  className?: string;
  /** On the list; the add button gets `<testid>-add`, each remove button `<testid>-remove-<key>`, each grip `<testid>-grip-<key>`. */
  'data-testid'?: string;
};

/** A field made of rows the user adds and removes: phone numbers, links, line items. */
export function ListInput(props: ListInputProps) {
  const { rowKeys, renderRow, columns, onAdd, addLabel = liuliText('@liuli.add'), onRemove, removeLabel = (index: number) => liuliText('@liuli.removeItem', { number: index + 1 }), max, min = 0, onReorder: ownReorder, reorderLabel = (index: number) => liuliText('@liuli.reorderItem', { number: index + 1 }), className, 'data-testid': testId, ...field } = props;
  const { isDisabled = false } = field;
  const { onReorder, status } = useReorder(rowKeys.length, isDisabled ? undefined : ownReorder);
  const isFull = max !== undefined && rowKeys.length >= max;
  const cellsOf = (index: number) => {
    if (!columns) return renderRow(index);
    const cells = renderRow(index);
    if (!Array.isArray(cells) || cells.length !== columns.length) throw Error(`ListInput "${field.label}": with columns, renderRow returns one control per column`);
    return cells.map((cell, at) => <view key={String(at)} className={r.cell.base} style={{ flexGrow: columns[at].grow ?? 1 }}>{cell}</view>);
  };
  const rows = rowKeys.map((key, index) => (
    <view key={key} role="listitem" className={r.row.base}>
      <view className={cx(r.controls.base, columns && r.controls.columns)}>{cellsOf(index)}</view>
      <IconButton
        label={removeLabel(index)}
        icon="close"
        variant="ghost"
        isDisabled={isDisabled || rowKeys.length <= min}
        onClick={() => onRemove(index)}
        data-testid={testId && `${testId}-remove-${key}`}
      />
      {onReorder && <ReorderGrip label={reorderLabel(index)} data-testid={testId && `${testId}-grip-${key}`} />}
    </view>
  ));
  return (
    <Field {...field} className={className}>
      {control => (
        // With no rows there is no list, so the field's box carries its test id and data-* props.
        <view className={r.root.base} {...(rowKeys.length === 0 ? { 'data-testid': testId, ...dataOf(field) } : {})}>
          {rowKeys.length > 0 && (
            <view role="list" aria-label={control['aria-label']} aria-describedby={control['aria-describedby']} data-testid={testId} {...dataOf(field)} className={r.list.base}>
              {/* The controls name themselves; the headings are for the eye, over the cells they head and clear of the remove buttons. */}
              {columns && (
                // Built as a row is, a cell per column with the same shares and gaps, so each heading sits over its column.
                <view aria-hidden className={r.headings.base}>
                  <view className={cx(r.controls.base, r.controls.columns)}>
                    {columns.map((column, at) => (
                      <view key={String(at)} className={r.cell.base} style={{ flexGrow: column.grow ?? 1 }}>
                        <text className={r.heading.base}>{column.label}</text>
                      </view>
                    ))}
                  </view>
                  {/* The remove button's own size at every text size, unseen and out of reach. */}
                  <view inert className={r.headings.remove}><IconButton label={removeLabel(0)} icon="close" variant="ghost" hasTooltip={false} /></view>
                  {onReorder && <view className={r.headings.grip} />}
                </view>
              )}
              {onReorder ? <view onReorder={onReorder} className={r.rows.base}>{rows}</view> : rows}
            </view>
          )}
          <view className={r.add.base}>
            <Button label={addLabel} startIcon="add" size="sm" width="content" isDisabled={isDisabled || isFull} onClick={onAdd} data-testid={testId && `${testId}-add`} />
          </view>
          {status}
        </view>
      )}
    </Field>
  );
}

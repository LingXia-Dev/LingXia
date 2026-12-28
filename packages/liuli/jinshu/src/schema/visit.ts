/** Walking what blocks hold, well formed or not, by the field table. */
import { isRecord, COLUMN_FIELDS, LIST_ITEM_FIELDS, TABLE_CELL_FIELDS, TABLE_ROW_FIELDS, blockFields, type FieldSpec } from './fields.ts';

type Rec = Record<string, unknown>;

export interface Visitor {
  block?(block: Rec): void;
  /** Ids of list items, columns and table rows. */
  nestedId?(id: unknown): void;
  /** List items, columns and table rows themselves. */
  nested?(item: Rec): void;
  inlines?(list: unknown[]): void;
}

function nestedFieldsFor(spec: FieldSpec): readonly FieldSpec[] | undefined {
  switch (spec.type) {
    case 'items': return LIST_ITEM_FIELDS;
    case 'columns': return COLUMN_FIELDS;
    case 'rows': return TABLE_ROW_FIELDS;
    default: return undefined;
  }
}

function visitRecord(raw: Rec, fields: readonly FieldSpec[], visitor: Visitor): void {
  for (const f of fields) {
    const v = raw[f.name];
    if (!Array.isArray(v)) continue;
    if (f.type === 'inlines') visitor.inlines?.(v);
    else if (f.type === 'cells') for (const cell of v) { if (isRecord(cell)) visitRecord(cell, TABLE_CELL_FIELDS, visitor); }
    else if (f.type === 'blocks') visitBlocks(v, visitor);
    else {
      const nested = nestedFieldsFor(f);
      if (!nested) continue;
      for (const item of v) {
        if (!isRecord(item)) continue;
        visitor.nestedId?.(item.id);
        visitor.nested?.(item);
        visitRecord(item, nested, visitor);
      }
    }
  }
}

export function visitBlocks(blocks: readonly unknown[], visitor: Visitor): void {
  for (const b of blocks) {
    if (!isRecord(b)) continue;
    visitor.block?.(b);
    const fields = blockFields(b.type);
    if (fields) visitRecord(b, fields, visitor);
  }
}

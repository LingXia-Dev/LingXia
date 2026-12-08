// Type test, checked by `tsc`: a column names a field of the table's own rows, so a misspelt
// column fails to compile instead of showing empty cells.
import { Table, type TableColumn } from '../Table/Table';

interface Invoice { id: string; client: string; amount: number; issued: Date; tags: string[] }
const invoices: readonly Invoice[] = [];
const columns: readonly TableColumn<Invoice>[] = [
  { field: 'client', header: 'Client', renderCell: invoice => invoice.tags.join(', ') },
  { field: 'amount', header: 'Amount', align: 'end', compare: (a, b) => a.amount - b.amount },
];

export const named = [
  <Table label="Invoices" rows={invoices} columns={columns} keyField="id" />,
  <Table label="Invoices" rows={invoices} columns={[{ field: 'client', header: 'Client', format: (_, invoice) => invoice.client.toUpperCase() }]} keyField="id" />,
  <Table label="Loading" rows={[]} columns={[{ field: 'anything', header: 'Any' }]} keyField="anything" isLoading />,
  <Table label="Invoices" rows={invoices} columns={columns} keyField="id" sort={{ field: 'amount', direction: 'descending' }} hiddenColumns={['client']} isPresorted />,
];

export const misspelt = [
  // @ts-expect-error: no field "clinet"
  <Table label="Invoices" rows={invoices} columns={[{ field: 'clinet', header: 'Client' }]} keyField="id" />,
  // @ts-expect-error: no field "number"
  <Table label="Invoices" rows={invoices} columns={columns} keyField="number" />,
  // @ts-expect-error: "issued" holds a date, which a cell cannot show as it is
  <Table label="Invoices" rows={invoices} columns={[{ field: 'issued', header: 'Issued' }]} keyField="id" />,
  // @ts-expect-error: a key is required, so rows cannot share one by accident
  <Table label="Invoices" rows={invoices} columns={columns} />,
  // @ts-expect-error: no field "clinet" to sort by
  <Table label="Invoices" rows={invoices} columns={columns} keyField="id" sort={{ field: 'clinet', direction: 'ascending' }} />,
  // @ts-expect-error: no field "clinet" to hide
  <Table label="Invoices" rows={invoices} columns={columns} keyField="id" hiddenColumns={['clinet']} />,
];

export const shapes = [
  <Table label="Invoices" rows={invoices} columns={columns} keyField="id" maxHeight={400} hasMore loadMoreAction={async () => {}} />,
  <Table label="Invoices" rows={invoices} columns={columns} keyField="id" renderRowDetail={() => null} />,
  <Table label="Invoices" rows={invoices} columns={columns} keyField="id" rowChildren={() => []} onRowChildrenNeeded={() => {}} />,
  // @ts-expect-error: rows loaded at the end need a height to scroll to it
  <Table label="Invoices" rows={invoices} columns={columns} keyField="id" hasMore loadMoreAction={async () => {}} />,
  // @ts-expect-error: a row expands into its details or its own rows, not both
  <Table label="Invoices" rows={invoices} columns={columns} keyField="id" renderRowDetail={() => null} rowChildren={() => []} />,
];

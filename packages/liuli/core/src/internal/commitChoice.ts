// These controls can display an empty selection but only write a chosen string.
// Both nullable and non-nullable cells expose this single setter signature.
export function commitChoice(
  cell: { set: (value: string) => void } | undefined,
  value: string,
  notify?: (value: string) => void,
) {
  cell?.set(value);
  notify?.(value);
}

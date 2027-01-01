export interface OpenAtProps {
  readonly id: string;
  /** What the board was last opened at. The board sets it itself with its first size, so that the right part is the first thing drawn. */
  readonly opened: { current: string | undefined };
  readonly onOpen: (id: string) => void;
}

/** Asks once for what the page names after the board is there. */
export function OpenAt({ id, opened, onOpen }: OpenAtProps) {
  return <view key={id} aria-hidden onLayout={() => {
    if (opened.current === id) return;
    opened.current = id;
    onOpen(id);
  }} />;
}

import type { JinshuDiffMode, DocumentDiff } from '../schema/diff';
import type { JinshuDocument } from '../schema/types';
import type { JinshuDiffLabels } from './DiffEntry';
import { DiffRows } from './DiffRows';

export type { JinshuDiffLabels, JinshuDiffMode };

/** What to compare: two documents, or a diff already made. Null while it is not here yet, as `useRead`'s `value` is. */
export type JinshuDiffSubject =
  | {
      /** The earlier document. */
      readonly before: JinshuDocument | null;
      /** The later document. */
      readonly after: JinshuDocument | null;
      readonly diff?: never;
    }
  | {
      /** A diff made in Logic with `diffDocuments`, for a long document. */
      readonly diff: DocumentDiff | null;
      readonly before?: never;
      readonly after?: never;
    };

/** Props of `JinshuDiff`. */
export type JinshuDiffProps = JinshuDiffSubject & {
  /** `smart` shows words for a light edit and the whole block for a heavy one; `inline` always words; `block` always whole blocks. @default 'smart' */
  readonly mode?: JinshuDiffMode;
  /** What the two versions are called over a block shown as it was and as it is, such as their dates. @default "Before" and "After" */
  readonly labels?: JinshuDiffLabels;
  /** Turns a stored media address into one the page can load. */
  readonly resolveSrc?: (src: string) => string;
  /** Opens a link in a rendered block. Without this handler links are plain text. */
  readonly onLinkClick?: (href: string, details: { readonly blockId: string }) => void;
  readonly className?: string;
  readonly 'data-testid'?: string;
};

/** What changed between two versions of a document: a draft and its saved copy, a suggestion, a conflict. */
export function JinshuDiff(props: JinshuDiffProps) {
  return <DiffRows {...props} />;
}

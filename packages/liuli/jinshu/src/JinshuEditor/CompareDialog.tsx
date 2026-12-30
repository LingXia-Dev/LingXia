/** What taking the stored version in a save conflict, or applying stale Markdown text, would change, with the choices beside it. */
import type { Child } from '@lingxia/view';
import { Dialog } from '@liulidesign/core/Dialog';
import { jinshuText } from '../i18n/text';
import type { JinshuDiffProps } from '../JinshuDiff/JinshuDiff';
import { DiffRows } from '../JinshuDiff/DiffRows';
import { ROOM } from '../internal/cost';
import type { DocumentDiff } from '../schema/diff';
import { jinshuEditorRecipe as e } from './JinshuEditor.recipe';

/** What the dialog says it compares. */
export interface CompareWords {
  readonly title: string;
  readonly description: string;
  readonly before: string;
  readonly after: string;
  /** When there is nothing to compare with. */
  readonly unreadable: string;
}

export interface CompareDialogProps extends Pick<JinshuDiffProps, 'onLinkClick' | 'resolveSrc'> {
  readonly open: boolean;
  readonly onOpenChange: (open: boolean) => void;
  /** @default the draft and the stored version of a save conflict */
  readonly words?: CompareWords;
  /** From what the document is to what it would be; undefined until Logic has worked it out, null when it cannot be. */
  readonly diff: DocumentDiff | null | undefined;
  readonly compact: boolean;
  /** The answers, the main one last. */
  readonly actions: Child;
}

export function CompareDialog({ open, onOpenChange, words, diff, compact, actions, onLinkClick, resolveSrc }: CompareDialogProps) {
  const said: CompareWords = words ?? {
    title: jinshuText('@jinshu.editor.compare.title'),
    description: jinshuText('@jinshu.editor.compare.description'),
    before: jinshuText('@jinshu.editor.compare.mine'),
    after: jinshuText('@jinshu.editor.compare.theirs'),
    unreadable: jinshuText('@jinshu.editor.compare.unreadable'),
  };
  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      label={said.title}
      description={said.description}
      size={compact ? 'full' : 'lg'}
      actions={actions}
    >
      {diff ? <DiffRows onLinkClick={onLinkClick} resolveSrc={resolveSrc} room={ROOM / 2} diff={diff} labels={{ before: said.before, after: said.after }} /> : <text role="status" className={e.loading.base}>{diff === null ? said.unreadable : jinshuText('@jinshu.editor.compare.loading')}</text>}
    </Dialog>
  );
}

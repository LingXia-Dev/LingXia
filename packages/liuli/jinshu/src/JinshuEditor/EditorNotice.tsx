/** The bars over the document that say what happened to the person's text, and what they can do about it. */
import { dateParts, useElement, useEnv, useLocal, type Child } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { CopyButton } from '@liulidesign/core/CopyButton';
import { Timestamp } from '@liulidesign/core/Timestamp';
import type { AsideReason } from '../source/types';
import { drawText } from '../internal/InlineRuns';
import { lineOf } from '../internal/longText';
import { jinshuText } from '../i18n/text';
import { jinshuEditorRecipe as e } from './JinshuEditor.recipe';

const two = (n: number) => String(n).padStart(2, '0');

/** An instant as the person's own wall clock reads it. */
export function MomentText({ at, className }: { readonly at: number; readonly className?: string }) {
  const env = useEnv();
  const p = dateParts(at, { timeZone: env.timeZone || 'UTC' });
  return <Timestamp value={`${String(p.year).padStart(4, '0')}-${two(p.month)}-${two(p.day)}T${two(p.hour)}:${two(p.minute)}`} className={className} />;
}

export interface EditorNoticeProps {
  readonly title: string;
  readonly details?: readonly string[];
  /** The person's own words, shown as they typed them. */
  readonly quote?: string;
  readonly at?: number;
  /** The buttons, the main one last. */
  readonly children?: Child;
}

/** More reasons than this leave no room for the document on a phone. */
const MOST_DETAILS = 3;

export function EditorNotice({ title, details, quote, at, children }: EditorNoticeProps) {
  return (
    <view role="status" className={e.source.notice}>
      <text className={e.source.noticeTitle}>{title}</text>
      {details?.slice(0, MOST_DETAILS).map((detail, index) => <text key={index} className={e.source.noticeItem}>{lineOf(detail)}</text>)}
      {quote && drawText(quote, e.source.noticeQuote)}
      {at !== undefined && <MomentText at={at} className={e.source.noticeTime} />}
      {children && <view className={e.source.actions}>{children}</view>}
    </view>
  );
}

/** A draft of an earlier run was opened in place of the stored document. */
export function RestoredNotice({ updatedAt, onKeep, onDiscard }: { readonly updatedAt: number; readonly onKeep: () => void; readonly onDiscard: () => void }) {
  return (
    <EditorNotice title={jinshuText('@jinshu.editor.restored')} at={updatedAt}>
      <Button label={jinshuText('@jinshu.editor.restored.discard')} size="sm" variant="ghost" onClick={onDiscard} />
      <Button label={jinshuText('@jinshu.editor.restored.keep')} size="sm" variant="tonal" onClick={onKeep} />
    </EditorNotice>
  );
}

const asideWords = (reason: AsideReason | 'displaced'): readonly [title: string, detail: string] => {
  switch (reason) {
    case 'displaced': return [jinshuText('@jinshu.editor.aside.displaced'), jinshuText('@jinshu.editor.aside.displaced.detail')];
    case 'invalid': return [jinshuText('@jinshu.editor.aside.invalid'), jinshuText('@jinshu.editor.aside.invalid.detail')];
    case 'elsewhere': return [jinshuText('@jinshu.editor.aside.elsewhere'), jinshuText('@jinshu.editor.aside.elsewhere.detail')];
    case 'other-document': return [jinshuText('@jinshu.editor.aside.otherDocument'), jinshuText('@jinshu.editor.aside.otherDocument.detail')];
    case 'late': return [jinshuText('@jinshu.editor.aside.late'), jinshuText('@jinshu.editor.aside.late.detail')];
  }
};

export interface KeptNoticeProps {
  readonly text: string;
  /** Why it is in no document: of what an earlier run kept, or else of what was just typed. */
  readonly reason?: AsideReason | 'displaced';
  readonly isStale?: boolean;
  readonly reasons?: readonly string[];
  readonly at?: number;
  readonly onInsert?: () => void;
  readonly onSaveAs?: () => void;
  readonly onDiscard: () => void;
}

/** Words of theirs that are in no document: they can be copied, put in or saved, and discarding them takes a second press. */
export function KeptNotice({ text, reason, isStale, reasons, at, onInsert, onSaveAs, onDiscard }: KeptNoticeProps) {
  const confirming = useLocal(false);
  const safeButton = useElement();
  const confirm = (next: boolean) => {
    confirming.set(next);
    safeButton.focus();
  };
  const [title, ...details] = reason ? asideWords(reason) : isStale ? [jinshuText('@jinshu.editor.lost.stale')] : [jinshuText('@jinshu.editor.lost'), ...(reasons ?? [])];
  return (
    <EditorNotice title={title} details={details} quote={text} at={at}>
      {confirming.value ? (
        <>
          <Button ref={safeButton} label={jinshuText('@jinshu.editor.aside.keep')} size="sm" variant="ghost" onClick={() => confirm(false)} />
          <Button label={jinshuText('@jinshu.editor.aside.discardForGood')} size="sm" variant="destructive" onClick={onDiscard} />
        </>
      ) : (
        <>
          <Button ref={safeButton} label={jinshuText('@jinshu.editor.aside.discard')} size="sm" variant="ghost" onClick={() => confirm(true)} />
          <CopyButton text={text} label={jinshuText('@jinshu.editor.aside.copy')} size="sm" />
          {onSaveAs && <Button label={jinshuText('@jinshu.editor.saveAs')} size="sm" variant="tonal" onClick={onSaveAs} />}
          {onInsert && <Button label={jinshuText('@jinshu.editor.lost.insert')} size="sm" variant="tonal" onClick={onInsert} />}
        </>
      )}
    </EditorNotice>
  );
}

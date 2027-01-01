import { type Child, type ElementHandle, type Local, cx, useElement, useEnv, useKeyCommand, useLocal, useRef } from '@lingxia/view';
import { AlertDialog } from '@liulidesign/core/AlertDialog';
import { Button } from '@liulidesign/core/Button';
import { IconButton } from '@liulidesign/core/IconButton';
import { Menu } from '@liulidesign/core/Menu';
import { ToggleButton } from '@liulidesign/core/ToggleButton';
import type { Box } from '../geometry/box';
import { fileNotice } from '../internal/NoDrawing';
import { huapingText } from '../i18n/text';
import { type Camera, type Inset, type Size, isWithin } from '../internal/camera';
import { MOST_BYTES, bytesOf } from '../internal/messages';
import type { LiveDrawing, Said } from '../internal/useDrawing';
import type { ConflictAnswer, Origin, RestoredDraftAnswer, Suggestion } from '../source/types';
import type { Ghost, Named, Step } from '../source/ghost';
import { huapingEditorRecipe as r } from './HuapingEditor.recipe';

const nameOf = (origin: Origin) => origin.label ?? huapingText('@huaping.agentName');

/** From here on every button of a notice has room for its words. */
const ROOMY = 560;
const isNarrow = ({ width }: Size) => width < ROOMY;

interface NoticeProps {
  readonly text: string;
  /** Which one of several this is, before the text. */
  readonly place?: Child;
  /** Under it: why, in the agent's own words or the app's. */
  readonly note?: string;
  /** Keeps the text to one line. */
  readonly isCut?: boolean;
  /** One width whatever the text, so that the buttons stay under the pointer. */
  readonly isSteady?: boolean;
  /** Buttons small enough to stand beside the text on any board. */
  readonly isRow?: boolean;
  /** The buttons are too many to stand beside the text. */
  readonly isStacked?: boolean;
  readonly role?: 'status' | 'alert';
  /** The buttons. */
  readonly children?: Child;
  readonly testId?: string;
}

function Notice({ text, place, note, isCut = false, isSteady = false, isRow = isSteady, isStacked = false, role = 'status', children, testId }: NoticeProps) {
  return (
    <view role={role} className={cx(r.notice.base, (note || isSteady) && r.notice.wide, isRow && r.notice.row, isStacked && r.notice.stacked)} data-testid={testId}>
      <view className={cx(r.notice.words, isSteady && r.notice.wordsSteady)}>
        <view className={r.notice.line}>
          {typeof place === 'string' ? <text className={r.notice.place}>{place}</text> : place}
          <text className={cx(r.notice.text, isCut && r.notice.cut)}>{text}</text>
        </view>
        {note && <text className={r.notice.note}>{note}</text>}
      </view>
      {children && <view className={cx(r.notice.actions, isRow && r.notice.actionsRow)}>{children}</view>}
    </view>
  );
}

const Dismiss = ({ onClick, testId }: { onClick: () => void; testId?: string }) => <IconButton data-testid={testId} size="sm" keepFocus icon="close" label={huapingText('@huaping.dismiss')} onClick={onClick} />;

/** Something to compare with, on or off: in words where there is room for them. */
function Compare({ label, icon, value, size, onChange, testId }: { label: string; icon: 'history' | 'visible'; value: boolean; size: Size; onChange: (value: boolean) => void; testId?: string }) {
  const shared = { size: 'sm', variant: 'ghost', keepFocus: true, label, icon, value, onChange, 'data-testid': testId } as const;
  return isNarrow(size) ? <ToggleButton {...shared} labelHidden /> : <ToggleButton {...shared} />;
}

const BARE: Inset = { left: 0, top: 0, right: 0, bottom: 0 };

interface View {
  readonly camera: Local<Camera | null>;
  readonly rest: Camera;
  readonly size: Size;
  /** What the bars and the notices cover. */
  readonly inset?: Inset;
  readonly onShow: (box: Box) => void;
}

/** Brings a change into sight, and is there only while part of it is off the board or behind a bar. */
function ShowButton({ box, camera, rest, size, inset = BARE, onShow, testId }: View & { box: Box | null; testId?: string }) {
  if (!box || isWithin(box, camera.value ?? rest, size, inset)) return null;
  return <Button size="sm" variant="ghost" keepFocus label={huapingText('@huaping.show')} onClick={() => onShow(box)} data-testid={testId} />;
}

interface ConflictProps {
  readonly live: LiveDrawing;
  readonly id: string;
  readonly canSaveAs: boolean;
  readonly asked: { theirs: boolean };
  readonly size: Size;
  readonly isRemoteShown: boolean;
  readonly onRemote?: (isShown: boolean) => void;
  readonly onCopy: () => void;
  readonly testId?: string;
}

/** A component of its own, so that a question left open does not come back with the next conflict. */
function Conflict({ live, id: conflictId, canSaveAs, asked, size, isRemoteShown, onRemote, onCopy, testId }: ConflictProps) {
  const asking = useLocal<'mine' | 'theirs' | null>(null);
  asked.theirs = asking.value !== null;
  const answer = (given: ConflictAnswer) => {
    asking.set(null);
    if (isRemoteShown) onRemote?.(false);
    live.say({ t: 'answer-conflict', id: conflictId, answer: given });
  };
  const id = (name: string) => testId && `${testId}-${name}`;
  const question = (which: 'mine' | 'theirs', title: string, description: string, confirm: string) => (
    <AlertDialog
      key={which}
      open={asking.value === which}
      onOpenChange={isOpen => { if (!isOpen) asking.set(null); }}
      label={title}
      description={description}
      confirmLabel={confirm}
      cancelLabel={huapingText('@huaping.cancel')}
      destructive={which === 'mine'}
      confirmAction={() => answer(which)}
      data-testid={id(`ask-${which}`)}
    />
  );
  return (
    <Notice role="alert" text={huapingText('@huaping.conflict')} isStacked={isNarrow(size)} testId={testId}>
      {onRemote && <Compare label={huapingText('@huaping.showTheirs')} icon="visible" value={isRemoteShown} size={size} onChange={onRemote} testId={id('show')} />}
      <Button size="sm" variant="secondary" label={huapingText('@huaping.keepMine')} onClick={() => asking.set('mine')} data-testid={id('mine')} />
      <Button size="sm" variant="secondary" label={huapingText('@huaping.takeTheirs')} onClick={() => asking.set('theirs')} data-testid={id('theirs')} />
      {canSaveAs && <Button size="sm" variant="secondary" keepFocus label={huapingText('@huaping.saveCopy')} onClick={() => { onCopy(); answer('copy'); }} data-testid={id('copy')} />}
      {question('mine', huapingText('@huaping.keepMineTitle'), huapingText('@huaping.keepMineText'), huapingText('@huaping.keepMine'))}
      {question('theirs', huapingText('@huaping.takeTheirsTitle'), huapingText('@huaping.takeTheirsText'), huapingText('@huaping.takeTheirs'))}
    </Notice>
  );
}

/** A draft of an earlier time that is there and cannot be read: nothing takes its place until the person says so. */
function DraftWaits({ live, id, asked, testId }: Pick<ConflictProps, 'live' | 'id' | 'asked' | 'testId'>) {
  const isAsking = useLocal(false);
  asked.theirs = isAsking.value;
  return (
    <Notice role="alert" text={huapingText('@huaping.draftWaits')} testId={testId}>
      <Button size="sm" variant="secondary" keepFocus label={huapingText('@huaping.retry')} onClick={() => live.say({ t: 'answer-unread-draft', id, answer: 'bring-back' })} data-testid={testId && `${testId}-retry`} />
      <Button size="sm" variant="ghost" label={huapingText('@huaping.discardDraft')} onClick={() => isAsking.set(true)} data-testid={testId && `${testId}-discard`} />
      <AlertDialog
        open={isAsking.value}
        onOpenChange={isAsking.set}
        label={huapingText('@huaping.discardDraftTitle')}
        description={huapingText('@huaping.discardDraftText')}
        confirmLabel={huapingText('@huaping.discardDraft')}
        cancelLabel={huapingText('@huaping.cancel')}
        destructive
        confirmAction={() => live.say({ t: 'answer-unread-draft', id, answer: 'discard' })}
      />
    </Notice>
  );
}

/** Work of an earlier run is shown in place of the stored drawing. To go back is a step like any other, so nothing is asked twice. */
function Restored({ live, id, testId }: Pick<ConflictProps, 'live' | 'id' | 'testId'>) {
  const answer = (given: RestoredDraftAnswer) => live.say({ t: 'answer-restored-draft', id, answer: given });
  return (
    <Notice text={huapingText('@huaping.restored')} testId={testId}>
      <Button size="sm" variant="ghost" keepFocus label={huapingText('@huaping.restoredDiscard')} onClick={() => answer('discard')} data-testid={testId && `${testId}-discard`} />
      <Button size="sm" variant="secondary" keepFocus label={huapingText('@huaping.restoredKeep')} onClick={() => answer('keep')} data-testid={testId && `${testId}-keep`} />
    </Notice>
  );
}

/** Where the person is among a suggestion's changes, and which they left out. */
export interface Review {
  readonly at: number;
  readonly left: readonly string[];
}

export interface NoticesProps extends View {
  readonly recoveryActions?: Child;
  readonly live: LiveDrawing;
  /** Nothing can be decided on a drawing that may only be read. */
  readonly readOnly: boolean;
  readonly ghost: Ghost | null;
  readonly suggestionIndex: number;
  readonly onStep: (by: number) => void;
  /** Shows the drawing without the waiting suggestion, to compare. */
  readonly isBefore: boolean;
  readonly onBefore: (isBefore: boolean) => void;
  readonly review: Review | null;
  readonly onReview: (review: Review | null) => void;
  /** What was left out when the review of this suggestion was last put aside. */
  readonly left?: readonly string[];
  /** Around what the agent named in the last notice drew. */
  readonly agentBox: Box | null;
  /** Told whether a question is open. */
  readonly asked: { theirs: boolean };
  /** Puts words on the clipboard. */
  readonly onCopyWords: (words: string) => void;
  /** There is a keyboard: the changes of a suggestion are gone through with it too. */
  readonly keys?: boolean;
  /** Shows the drawing saved elsewhere, which a conflict is with, in place of the person's own. */
  readonly onRemote?: (isShown: boolean) => void;
  readonly isRemoteShown?: boolean;
  readonly testId?: string;
}

const MOST_NAME = 40;
/** All of it is what Copy gives. */
const MOST_LOST = 200;
const MOST_END = 16;
const MOST_LINK = 60;

function cut(text: string, most: number): string {
  // By whole characters: a cut through one would leave a broken letter.
  const letters = [...text.slice(0, most * 4)];
  return letters.length > most ? `${letters.slice(0, most - 1).join('').trimEnd()}…` : text;
}

const said = ({ type, words }: Named, most: number) => (words ? cut(words, most) : huapingText('@huaping.element', { type }));

/** A change in a few words: what it does, and to what. */
function stepText({ kind, ends, to, ...named }: Step): string {
  const isArrow = named.type === 'arrow';
  const ofArrow = kind === 'add' ? 'addArrow' : kind === 'delete' ? 'deleteArrow' : 'changeArrow';
  if (to !== undefined && named.words)
    return to ? huapingText('@huaping.step', { kind, name: huapingText('@huaping.reworded', { from: cut(named.words, MOST_END), to: cut(to, MOST_NAME) }) }) : huapingText('@huaping.step', { kind: kind === 'words' ? 'noWords' : kind, name: said(named, MOST_NAME) });
  if (to) return huapingText('@huaping.step', { kind, name: cut(to, MOST_NAME) });
  if (!ends || named.words) return huapingText('@huaping.step', { kind: isArrow && (kind === 'add' || kind === 'delete') ? ofArrow : kind, name: said(named, MOST_NAME) });
  const name = huapingText('@huaping.fromTo', { from: said(ends[0], MOST_END), to: said(ends[1], MOST_END) });
  return huapingText('@huaping.step', { kind: ofArrow, name });
}

/** With the address it would open, which nothing on the drawing shows. */
const withLink = (step: Step): string => (step.link ? huapingText('@huaping.stepLink', { step: stepText(step), link: cut(step.link, MOST_LINK) }) : stepText(step));

interface StepsProps {
  readonly suggestion: Suggestion;
  readonly ghost: Ghost;
  readonly review: Review;
  readonly onReview: (review: Review | null) => void;
  /** Told the suggestion turned down as a whole, or null when some of it was taken. */
  readonly onRejected: (id: string | null) => void;
  readonly live: LiveDrawing;
  readonly keys: boolean;
  readonly size: Size;
  /** The Keep button, which has the focus meanwhile. */
  readonly keep: ElementHandle;
  readonly testId?: string;
}

/** Which changes are taken; the others wait on. */
function partOf(ids: readonly string[], left: readonly string[]) {
  if (!left.length) return {};
  const only = ids.filter(id => !left.includes(id));
  // A message holds only so much.
  return bytesOf(only) < MOST_BYTES - 1_000 ? { only } : { except: left };
}

/** A suggestion gone through one change at a time: each is kept or left out, then those kept are taken together. */
function Steps({ suggestion, ghost, review, onReview, onRejected, live, keys, size, keep, testId }: StepsProps) {
  const { ids } = ghost;
  const at = Math.min(review.at, ids.length - 1);
  const chosen = review.left.filter(id => ids.includes(id));
  // A new arrow goes with a new shape that is left out.
  const left = ids.filter((id, i) => chosen.includes(id) || ghost.steps[i].needs.some(need => chosen.includes(need)));
  const isKept = !left.includes(ids[at]);
  const kept = ids.length - left.length;
  // Focus stays on Keep, which a press of Enter turns, and which leaves the arrows to the page.
  const tell = (next: Review) => {
    onReview(next);
    if (keys) keep.focus();
  };
  const go = (by: number) => tell({ at: (at + by + ids.length) % ids.length, left: chosen });
  const nextKey = useEnv().direction === 'rtl' ? 'ArrowLeft' : 'ArrowRight';
  useKeyCommand(['ArrowLeft', 'ArrowRight'], key => go(key === nextKey ? 1 : -1), { enabled: keys, repeat: true });
  const finish = () => {
    onReview(null);
    onRejected(kept ? null : suggestion.id);
    live.say({ t: 'review', id: suggestion.id, ...(kept ? { answer: 'accept', ...partOf(ids, left) } : { answer: 'reject' }) });
  };
  return (
    <Notice place={huapingText('@huaping.changePlace', { place: at + 1, count: ids.length })} text={withLink(ghost.steps[at])} isCut isSteady={!isNarrow(size)} note={keys ? huapingText('@huaping.reviewKeys') : undefined} testId={testId}>
      <IconButton size="sm" variant="ghost" keepFocus icon="chevron-start" label={huapingText('@huaping.findStep', { way: 'previous' })} onClick={() => go(-1)} data-testid={testId && `${testId}-previous`} />
      <IconButton size="sm" variant="ghost" keepFocus icon="chevron-end" label={huapingText('@huaping.findStep', { way: 'next' })} onClick={() => go(1)} data-testid={testId && `${testId}-next`} />
      <ToggleButton ref={keep} size="sm" variant="secondary" keepFocus label={huapingText('@huaping.keepChange')} icon="check" value={isKept} onChange={isOn => tell({ at, left: isOn ? chosen.filter(id => id !== ids[at] && !ghost.steps[at].needs.includes(id)) : [...chosen, ids[at]] })} data-testid={testId && `${testId}-keep`} />
      <Button size="sm" variant="primary" keepFocus label={huapingText('@huaping.acceptKept', { count: kept })} onClick={finish} data-testid={testId && `${testId}-finish`} />
      <Dismiss onClick={() => onReview(null)} />
    </Notice>
  );
}

/**
 * The one thing that waits for the person, most pressing first: a lost connection, a refused change, a stored drawing that
 * is gone, a save conflict, a draft that waits, one that was brought back, a failed save, what could not be read, a suggestion, an agent's change.
 */
export function Notices({ live, recoveryActions, readOnly, ghost, suggestionIndex, onStep, isBefore, onBefore, review, onReview, left = [], agentBox, asked, onCopyWords, keys = false, onRemote, isRemoteShown = false, testId, ...view }: NoticesProps) {
  const { state, problem, suggestions, agentBatch, copied } = live;
  const isUnreadableSeen = useLocal(false);
  const isRepairedSeen = useLocal(false);
  const isMissingSeen = useLocal(false);
  const isLargeSeen = useLocal(false);
  const isPartSeen = useLocal(false);
  /** The suggestion just turned down, until something else is said. */
  const rejected = useLocal<string | null>(null);
  /** One turned down before the suggestion now shown: its Undo does not come back. */
  const past = useRef<string | null>(null);
  const isCopySeen = useLocal(false);
  const keep = useElement();
  // `Conflict` says otherwise while it is there.
  asked.theirs = false;
  const id = (name: string) => testId && `${testId}-${name}`;
  if (live.isGone || live.isLost) {
    const words = live.missing && fileNotice(live.missing);
    return (
      <Notice role="alert" text={words?.title ?? huapingText(live.isGone ? '@huaping.gone' : '@huaping.lost')} note={words?.description} testId={id(live.isGone ? 'gone' : 'lost')}>
        {!live.isGone && <Button size="sm" variant="secondary" keepFocus label={huapingText('@huaping.reconnect')} clickAction={live.retry} />}
        {recoveryActions}
      </Notice>
    );
  }
  if (live.lostWords !== null)
    return (
      <Notice role="alert" text={huapingText('@huaping.wordsLeft')} note={cut(live.lostWords, MOST_LOST)} testId={id('words-left')}>
        <Button size="sm" variant="secondary" keepFocus label={huapingText('@huaping.copy')} onClick={() => onCopyWords(live.lostWords!)} data-testid={id('words-left-copy')} />
        <Dismiss onClick={live.dropWords} />
      </Notice>
    );
  if (problem)
    return (
      <Notice role="alert" text={huapingText('@huaping.problem', { code: problem.code, by: problem.by ? 'agent' : 'none', name: problem.by ?? '' })} note={live.problemNotice} isRow testId={id('problem')}>
        {live.again && <Button size="sm" variant="secondary" keepFocus label={huapingText('@huaping.withoutWords')} onClick={() => { live.dismiss(); live.say(live.again as Said); }} data-testid={id('without-words')} />}
        <Dismiss onClick={live.dismiss} />
      </Notice>
    );
  const copyNotice = (
    <Notice text={huapingText('@huaping.copied', { what: copied ?? 'mine' })} isRow testId={id('copied')}>
      <Dismiss onClick={() => isCopySeen.set(true)} />
    </Notice>
  );
  const saveCopy = !readOnly && state?.hasSaveAs ? <Button size="sm" variant="secondary" keepFocus label={huapingText('@huaping.saveACopy')} onClick={() => { isCopySeen.set(false); live.say({ t: 'save-as' }); }} data-testid={id('save-copy')} /> : null;
  if (copied === 'copy' && !isCopySeen.value) return copyNotice;
  if (state?.missing) {
    const { title, description } = fileNotice(state.missing);
    return (
      <Notice role="alert" text={title} note={description} isStacked={isNarrow(view.size)} testId={id('file-missing')}>
        {recoveryActions}
        {saveCopy}
        <Button size="sm" variant="secondary" keepFocus label={huapingText('@huaping.retry')} onClick={() => live.say({ t: !readOnly && state.hasSave && state.saveStatus !== 'saved' ? 'save' : 'refresh' })} data-testid={id('look-again')} />
      </Notice>
    );
  }
  if (state?.conflictId !== undefined) return <Conflict live={live} id={state.conflictId} canSaveAs={state.hasSaveAs} asked={asked} size={view.size} isRemoteShown={isRemoteShown} onRemote={onRemote} onCopy={() => isCopySeen.set(false)} testId={id('conflict')} />;
  if (state?.unreadDraftId !== undefined) return <DraftWaits live={live} id={state.unreadDraftId} asked={asked} testId={id('draft')} />;
  if (state?.restoredDraftId !== undefined && !readOnly) return <Restored live={live} id={state.restoredDraftId} testId={id('restored')} />;
  // One that saves itself is about to, unless that fails as well. A full device says more below.
  if (state?.draft === 'failed' && state.saveFailure !== 'device-full' && !suggestions.length && !(state.autoSaved && state.hasSave && state.saveStatus !== 'failed'))
    return (
      <Notice role="alert" text={huapingText('@huaping.notKept')} testId={id('not-kept')}>
        {state.hasSave && <Button size="sm" variant="secondary" keepFocus label={huapingText('@huaping.save')} clickAction={live.save} />}
      </Notice>
    );
  // While a suggestion waits, the corner alone says it.
  if (state?.saveStatus === 'failed' && !state.isNotWhole && (readOnly || !suggestions.length))
    return (
      <Notice role="alert" text={huapingText('@huaping.saveFailed', { auto: state.saveFailure === 'device-full' ? 'full' : state.saveFailure === 'too-large' ? 'large' : state.autoSaved ? 'yes' : 'no' })} note={state.saveNotice} testId={id('save-failed')}>
        {state.saveFailure !== 'too-large' && <Button size="sm" variant="secondary" keepFocus label={huapingText('@huaping.retry')} clickAction={live.save} data-testid={id('save-again')} />}
      </Notice>
    );
  if (copied && !isCopySeen.value) return copyNotice;
  if (state?.picturesMissing && !isMissingSeen.value)
    return (
      <Notice role="alert" text={huapingText('@huaping.picturesMissing', { count: state.picturesMissing })} isRow testId={id('pictures-missing')}>
        <Dismiss onClick={() => isMissingSeen.set(true)} />
      </Notice>
    );
  if (state?.isNotWhole && !readOnly && !isPartSeen.value)
    return (
      <Notice role="alert" text={huapingText('@huaping.notWhole')} isRow testId={id('not-whole')}>
        {saveCopy}
        <Dismiss onClick={() => isPartSeen.set(true)} />
      </Notice>
    );
  if (state?.isTooLarge && !readOnly && !isLargeSeen.value)
    return (
      <Notice role="alert" text={huapingText('@huaping.tooLarge')} isRow testId={id('too-large')}>
        <Dismiss onClick={() => isLargeSeen.set(true)} />
      </Notice>
    );
  if (state?.unreadable && !isUnreadableSeen.value)
    return (
      <Notice text={huapingText('@huaping.unreadable', { count: state.unreadable })} isRow testId={id('unreadable')}>
        <Dismiss onClick={() => isUnreadableSeen.set(true)} />
      </Notice>
    );
  if (state?.repaired && !isRepairedSeen.value)
    return (
      <Notice text={huapingText('@huaping.repaired', { count: state.repaired })} isRow testId={id('repaired')}>
        <Dismiss onClick={() => isRepairedSeen.set(true)} />
      </Notice>
    );
  if (readOnly) return null;
  const suggestion = suggestions[suggestionIndex];
  if (suggestion && suggestion.id !== rejected.value) past.current = rejected.value;
  if (suggestion && ghost?.ids.length && review) return <Steps suggestion={suggestion} ghost={ghost} review={review} onReview={onReview} onRejected={rejected.set} live={live} keys={keys} size={view.size} keep={keep} testId={testId && `${testId}-review`} />;
  if (suggestion && ghost) {
    const all = (answer: 'accept' | 'reject') => {
      rejected.set(null);
      live.say({ t: 'review-all', answer });
    };
    const steps = suggestions.length > 1 && (
      <view className={r.notice.steps}>
        <IconButton size="sm" variant="ghost" keepFocus icon="chevron-start" label={huapingText('@huaping.findStep', { way: 'previous' })} onClick={() => onStep(-1)} data-testid={id('suggestion-previous')} />
        <text className={r.notice.place}>{huapingText('@huaping.suggestionPlace', { place: suggestionIndex + 1, count: suggestions.length })}</text>
        <IconButton size="sm" variant="ghost" keepFocus icon="chevron-end" label={huapingText('@huaping.findStep', { way: 'next' })} onClick={() => onStep(1)} data-testid={id('suggestion-next')} />
      </view>
    );
    return (
      <Notice text={huapingText('@huaping.suggestion', { agent: nameOf(suggestion.origin), count: ghost.count })} isCut place={steps} note={suggestion.note} isStacked={isNarrow(view.size)} testId={id('suggestion')}>
        <ShowButton testId={id('show')} box={ghost.box} {...view} />
        {ghost.replaced.size + ghost.gone.length > 0 && <Compare label={huapingText('@huaping.before')} icon="history" value={isBefore} size={view.size} onChange={onBefore} testId={id('before')} />}
        {ghost.ids.length > 1 && <Button size="sm" variant="ghost" keepFocus label={huapingText('@huaping.reviewEach')} onClick={() => { onReview({ at: 0, left }); if (keys) keep.focus(); }} data-testid={id('review-each')} />}
        <Button size="sm" variant="secondary" keepFocus label={huapingText('@huaping.reject')} data-testid={id('suggestion-reject')} onClick={() => { rejected.set(suggestion.id); live.say({ t: 'review', id: suggestion.id, answer: 'reject' }); }} />
        <Button size="sm" variant="primary" keepFocus label={huapingText('@huaping.accept')} data-testid={id('suggestion-accept')} onClick={() => { rejected.set(null); live.say({ t: 'review', id: suggestion.id, answer: 'accept' }); }} />
        {steps && (
          <Menu label={huapingText('@huaping.more')} items={[
            { id: 'accept', label: huapingText('@huaping.acceptAll'), onClick: () => all('accept') },
            { id: 'reject', label: huapingText('@huaping.rejectAll'), onClick: () => all('reject') },
          ]}>
            <IconButton size="sm" variant="ghost" keepFocus icon="more" label={huapingText('@huaping.more')} data-testid={id('suggestion-more')} />
          </Menu>
        )}
      </Notice>
    );
  }
  if (rejected.value !== null && rejected.value !== past.current)
    return (
      <Notice text={huapingText('@huaping.rejected')} testId={id('rejected')}>
        <Button size="sm" variant="secondary" keepFocus label={huapingText('@huaping.undo')} onClick={() => { live.say({ t: 'undo-batch', batch: rejected.value! }); rejected.set(null); }} data-testid={id('reopen')} />
        <Dismiss onClick={() => rejected.set(null)} />
      </Notice>
    );
  if (agentBatch)
    return (
      <Notice text={huapingText('@huaping.agentDrew', { agent: nameOf(agentBatch.origin) })} testId={id('agent')}>
        <ShowButton testId={id('show')} box={agentBox} {...view} />
        <Button
          size="sm"
          variant="secondary"
          keepFocus
          label={huapingText('@huaping.undo')}
          data-testid={id('agent-undo')}
          onClick={() => live.say({ t: 'undo-batch', batch: agentBatch.id })}
        />
        <Dismiss testId={id('agent-dismiss')} onClick={live.dismiss} />
      </Notice>
    );
  return null;
}

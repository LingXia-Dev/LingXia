/** A suggestion under the block it is for: what it changes, taken or turned down as a whole or change by change. */
import { useLocal } from '@lingxia/view';
import { Badge } from '@liulidesign/core/Badge';
import { Button } from '@liulidesign/core/Button';
import { IconButton } from '@liulidesign/core/IconButton';
import { Tooltip } from '@liulidesign/core/Tooltip';
import { findBlockById, plainText } from '../schema/helpers';
import { inlinesAt } from '../schema/ops';
import { madeOn, type Rewording } from '../schema/suggestions';
import type { JinshuBlock, JinshuDocument, JinshuFormat, Suggestion } from '../schema/types';
import { drawRuns } from '../internal/Blocks';
import { lineOf, runPieces } from '../internal/longText';
import { firstOf, isLong } from '../internal/cost';
import { sizesOf } from '../internal/plan';
import { isPressed, press } from '../internal/presses';
import { Rows } from '../internal/Rows';
import { stableCallbacks } from '../internal/stable';
import { sharedEnds, wholeAt } from '../internal/wholeText';
import { jinshuText } from '../i18n/text';
import { DiffChange, shapeOfChange, ShowAll, spokenChange, WordsText, type ChangeEntry, type ChangePage } from '../JinshuDiff/DiffEntry';
import { changeName, FIRST_BLOCKS, FIRST_ROOM, firstRuns, rangePreview, shapesOfChanges, shownChange, type ShownChange } from './suggestionChanges';
import { originName, outdatedWord, suggestionText } from './words';
import { jinshuEditorRecipe as e } from './JinshuEditor.recipe';

export interface SuggestionCardProps {
  readonly sug: Suggestion;
  /** The block it is for; undefined when that is gone. */
  readonly block: JinshuBlock | undefined;
  readonly doc: JinshuDocument | null;
  readonly format: JinshuFormat;
  readonly page: ChangePage;
  /** `only` lists ids from `suggestion.changes`. Omit it to answer all changes. */
  readonly onAccept: (id: string, only?: readonly string[]) => void;
  readonly onReject: (id: string, only?: readonly string[]) => void;
}

export function SuggestionCard({ sug, block, doc, format, page, onAccept, onReject }: SuggestionCardProps) {
  const answers = stableCallbacks(useLocal(0), { onAccept, onReject });
  const isOutdated = sug.status === 'outdated';
  // Drawn on what it was made for: against the text there now its places would cut words in two.
  const base = madeOn(sug, doc);
  const word = rangePreview(sug, base);
  const target = word && (isOutdated && base ? findBlockById(base, word.target.blockId) : block);
  const isMany = sug.changes.length > 1;
  const shapes = word && target ? null : shapesOfChanges(sug, base, page.screen, page.presses.opened.current);
  return (
    <view className={e.suggestion.base}>
      <view className={e.suggestion.header}>
        <view className={e.suggestion.meta}>
          <Badge label={originName(sug.origin)} tone="info" size="sm" />
          {sug.status === 'outdated' && <Badge label={jinshuText(outdatedWord(sug))} tone="warning" size="sm" />}
          <text className={e.suggestion.note}>{lineOf(suggestionText(sug, base))}</text>
        </view>
        <view className={e.suggestion.actions}>
          {!isOutdated && <Button label={jinshuText(isMany ? '@jinshu.editor.suggestion.acceptGroup' : '@jinshu.editor.suggestion.accept')} size="sm" variant="tonal" onClick={() => onAccept(sug.id)} />}
          <Button label={jinshuText(isMany ? '@jinshu.editor.suggestion.rejectGroup' : '@jinshu.editor.suggestion.reject')} size="sm" variant="ghost" onClick={() => onReject(sug.id)} />
        </view>
      </view>
      {word && target ? (
        <RangeChange word={word} text={textOf(target, base, word)} />
      ) : (
        base && (
          <Rows
            className={e.suggestion.changes}
            items={sug.changes}
            isLong={shapes!.isList}
            sizes={shapes!.isList ? sizesOf(shapes!.rows, page.screen, row => row, page.small) : undefined}
            load={page.load}
            keyOf={change => change.id}
            renderRow={change => (
              <OneChange
                key={change.id}
                id={sug.id}
                only={change.id}
                change={shownChange(change, base, format)}
                canAnswer={isMany && !isOutdated}
                page={page}
                {...answers}
              />
            )}
          />
        )
      )}
    </view>
  );
}

function ChangeActions({ onAccept, onReject }: { readonly onAccept: () => void; readonly onReject: () => void }) {
  const accept = jinshuText('@jinshu.editor.suggestion.acceptOne');
  const reject = jinshuText('@jinshu.editor.suggestion.rejectOne');
  return (
    <view className={e.suggestion.actions}>
      <Tooltip content={accept} placement="top"><IconButton label={accept} icon="check" size="sm" variant="tonal" onClick={onAccept} /></Tooltip>
      <Tooltip content={reject} placement="top"><IconButton label={reject} icon="close" size="sm" onClick={onReject} /></Tooltip>
    </view>
  );
}

/** One change of a suggestion, as the document's own diff shows it: its first blocks, all of them on a press. */
function OneChange({ id, only, change: { entries, title }, canAnswer, page, onAccept, onReject }: Pick<SuggestionCardProps, 'page' | 'onAccept' | 'onReject'> & {
  readonly id: string;
  readonly only: string;
  readonly change: ShownChange;
  /** By itself, being one of several. */
  readonly canAnswer: boolean;
}) {
  const name = changeName(id, only);
  const isOpen = isPressed(page.presses, name);
  const actions = canAnswer ? <ChangeActions onAccept={() => onAccept(id, [only])} onReject={() => onReject(id, [only])} /> : null;
  if (title) {
    return (
      <view className={e.suggestion.change}>
        <view className={e.suggestion.header}>
          <text className={e.suggestion.context}>{jinshuText('@jinshu.editor.suggestion.title')}</text>
          {actions}
        </view>
        <WordsText words={[...(title.before ? [{ kind: 'delete' as const, text: title.before }] : []), ...(title.after ? [{ kind: 'insert' as const, text: title.after }] : [])]} />
      </view>
    );
  }
  if (entries.length === 0) {
    return (
      <view className={e.suggestion.header}>
        <text className={e.suggestion.context}>{jinshuText('@jinshu.editor.suggestion.refused')}</text>
        {actions}
      </view>
    );
  }
  const { screen, small, presses } = page;
  const first = firstOf(entries.slice(0, FIRST_BLOCKS), FIRST_ROOM, entry => shapeOfChange(entry, screen).all.nodes);
  const shown = isOpen ? entries : first;
  const room = Math.floor(FIRST_ROOM / first.length);
  const nameOf = (entry: ChangeEntry) => `${name}${entry.kind}-${entry.id}`;
  const shapeIn = (entry: ChangeEntry) => shapeOfChange(entry, screen, { room, name: nameOf(entry), opened: presses.opened.current });
  const long = isLong(shown, shapeIn);
  return (
    <view className={e.suggestion.change}>
      <Rows
        className={e.suggestion.change}
        items={shown}
        isLong={long}
        sizes={long ? sizesOf(shown, screen, shapeIn, small) : undefined}
        load={page.load}
        keyOf={entry => `${entry.kind}-${entry.id}`}
        renderRow={(entry, index) => <DiffChange key={`${entry.kind}-${entry.id}`} entry={entry} actions={index === 0 ? actions : null} room={room} page={page} name={nameOf(entry)} />}
      />
      {entries.length > first.length && <ShowAll count={entries.length} unit="block" isOpen={isOpen} onToggle={() => press(presses, name, !isOpen)} />}
    </view>
  );
}

const AROUND = 24;

/** New words for part of a text, with a little of what is around them; for the same words in other marks, the marks. */
function RangeChange({ word, text }: { readonly word: Rewording; readonly text: string }) {
  const was = text.slice(word.from, word.to);
  const now = plainText(word.insert);
  if (was === now) {
    return (
      <view className={e.suggestion.formatOnly}>
        <text className={e.suggestion.context}>{jinshuText('@jinshu.editor.suggestion.formatOnly')}</text>
        {drawRuns({ runs: firstRuns(word.insert), opts: { blockId: word.target.blockId }, className: e.suggestion.diff })}
      </view>
    );
  }
  // What the two sides share is context, so only the change is struck and inserted.
  const { head, tail } = sharedEnds(was, now);
  const from = word.from + head;
  const to = word.to - tail;
  const before = `${from > AROUND ? '…' : ''}${text.slice(wholeAt(text, from - AROUND), from)}`;
  const after = `${text.slice(to, wholeAt(text, to + AROUND))}${to + AROUND < text.length ? '…' : ''}`;
  const removed = was.slice(head, was.length - tail);
  const added = now.slice(head, now.length - tail);
  const words = [{ text: before }, { text: removed, isNew: false }, { text: added, isNew: true }, { text: after }];
  return (
    <>
      {runPieces(words.filter(({ text }) => text !== '')).map((piece, index) => (
        <text key={index} aria-label={spokenChange(
          piece.filter(word => word.isNew !== true).map(word => word.text).join(''),
          piece.filter(word => word.isNew !== false).map(word => word.text).join(''),
        )} className={e.suggestion.diff}>{piece.map(({ text, isNew }, at) => <span key={at} className={isNew === undefined ? e.suggestion.context : isNew ? e.suggestion.added : e.suggestion.removed}>{text}</span>)}</text>
      ))}
    </>
  );
}

/** The text a rewording counts in: the block's own, or the named field's. */
function textOf(block: JinshuBlock, doc: JinshuDocument | null, { target: { blockId, field } }: Rewording): string {
  // `block` is the one the card stands under; the text may be an item's, or a block's inside it.
  const inner = blockId !== block.id && doc ? inlinesAt(doc, blockId, field) : null;
  if (inner) return plainText(inner);
  if (block.type === 'code') return block.code;
  if (block.type === 'math') return block.latex;
  if (field === 'title' && block.type === 'callout') return plainText(block.title ?? []);
  if (field === 'summary' && block.type === 'details') return plainText(block.summary);
  if (field === 'caption' && (block.type === 'image' || block.type === 'video')) return plainText(block.caption ?? []);
  if (typeof field === 'object' && block.type === 'table') return plainText(block.rows.find(row => row.id === field.cell[0])?.cells[field.cell[1]]?.runs ?? []);
  return 'runs' in block && Array.isArray(block.runs) ? plainText(block.runs) : '';
}

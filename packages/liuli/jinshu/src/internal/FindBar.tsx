/** The find field with its count, steps and options, over a document being read or edited. */
import { useEnv, useId, useTimer, type Local, type Child, type Editor } from '@lingxia/view';
import { IconButton } from '@liulidesign/core/IconButton';
import type { IconDefinition } from '@liulidesign/core/Icon';
import { Menu } from '@liulidesign/core/Menu';
import { ToggleButton } from '@liulidesign/core/ToggleButton';
import { Tooltip } from '@liulidesign/core/Tooltip';
import { pasteWords } from './textTools';
import { jinshuText } from '../i18n/text';
import { jinshuViewRecipe as r } from '../JinshuView/JinshuView.recipe';

/** The toggles as editors draw them: `Aa` and `.*`. */
const MATCH_CASE_ICON: IconDefinition = { paths: ['M2.5 18L7 6l4.5 12M4.2 13.5h5.6', 'M20.5 11.5V18M20.5 15.25a2.75 2.75 0 1 0 -5.5 0a2.75 2.75 0 1 0 5.5 0'] };
const REGEX_ICON: IconDefinition = { paths: ['M16 5v8M12.5 7l7 4M19.5 7l-7 4', 'M6 18.5a1.5 1.5 0 1 0 0.01 0'] };

/** The most matches Find counts and steps through; past it the count reads "999+". */
export const FIND_CAP = 999;

export interface FindBarProps {
  readonly field: Editor;
  readonly query: Local<string>;
  readonly matchCase: boolean;
  readonly regex: boolean;
  /** The typed regular expression is not one. */
  readonly isInvalid: boolean;
  /** Matches found, and the place of the current one among them. */
  readonly count: number;
  readonly at: number;
  readonly isCapped: boolean;
  /** How many Replace all has just replaced, and how many could not take the text, said in place of the count. */
  readonly replaced?: { readonly count: number; readonly skipped?: number } | null;
  readonly onQueryChange: (query: string) => void;
  readonly onMatchCaseChange: (on: boolean) => void;
  readonly onRegexChange: (on: boolean) => void;
  readonly onStep: (by: 1 | -1) => void;
  readonly onOpenChange: (open: boolean) => void;
  /** Escape, where it does more than close. */
  readonly onEscape?: () => void;
  /** Before the field. */
  readonly start?: Child;
  /** Under the field's row. */
  readonly children?: Child;
}

export function FindBar({ field, query, matchCase, regex, isInvalid, count, at, isCapped, replaced = null, onQueryChange, onMatchCaseChange, onRegexChange, onStep, onOpenChange, onEscape = () => onOpenChange(false), start, children }: FindBarProps) {
  const isCoarse = useEnv().pointer === 'coarse';
  const errorId = useId();
  // Said once the typing rests, not with every letter.
  const typing = useTimer();
  const changeQuery = (text: string) => {
    typing.after(400);
    if (query.value !== text) query.set(text);
    onQueryChange(text);
  };
  const result = isInvalid ? jinshuText('@jinshu.editor.find.invalid')
    : !query.value ? ''
    : replaced !== null ? jinshuText('@jinshu.editor.find.replaced', { count: replaced.count, skipped: replaced.skipped ?? 0 })
    : count === 0 ? jinshuText('@jinshu.editor.find.count', { count: 0 })
    : jinshuText('@jinshu.editor.find.position', { at: at + 1, count, more: isCapped ? 'yes' : 'no' });
  const previous = jinshuText('@jinshu.editor.find.previous');
  const next = jinshuText('@jinshu.editor.find.next');
  const caseLabel = jinshuText('@jinshu.editor.find.matchCase');
  const regexLabel = jinshuText('@jinshu.editor.find.regex');
  const close = jinshuText('@jinshu.editor.find.close');
  return (
    <view className={r.findBar.base}>
      <view className={r.findBar.row}>
        {start}
        <input
          ref={field}
          aria-label={jinshuText('@jinshu.editor.find.field')}
          bind={query}
          placeholder={jinshuText('@jinshu.editor.find.placeholder')}
          autoFocus
          aria-invalid={isInvalid}
          aria-describedby={isInvalid ? errorId : undefined}
          onChange={changeQuery}
          onPaste={event => pasteWords(event, query.value, changeQuery)}
          keys={{
            Enter: event => { event.preventDefault(); onStep(1); },
            'Shift+Enter': event => { event.preventDefault(); onStep(-1); },
            Escape: event => { event.preventDefault(); onEscape(); },
          }}
          className={r.findBar.field}
        />
        {isInvalid ? (
          <text id={errorId} className={r.findBar.error}>{result}</text>
        ) : (
          query.value !== '' && (
            // Short, so that a phone keeps the whole bar on one line; the status says it in full.
            <text aria-hidden className={r.findBar.count}>{replaced !== null || count === 0 ? result : `${at + 1}/${count}${isCapped ? '+' : ''}`}</text>
          )
        )}
        <text role="status" className={r.findBar.spoken}>{typing.running && !replaced ? '' : result}</text>
        <view className={r.findBar.group}>
          <Tooltip content={previous} placement="bottom"><IconButton label={previous} icon="chevron-up" size="sm" disabled={count === 0} onClick={() => onStep(-1)} /></Tooltip>
          <Tooltip content={next} placement="bottom"><IconButton label={next} icon="chevron-down" size="sm" disabled={count === 0} onClick={() => onStep(1)} /></Tooltip>
          {isCoarse ? (
            <Menu
              label={jinshuText('@jinshu.editor.find.options')}
              size="sm"
              items={[
                { type: 'checkbox', id: 'case', label: caseLabel, value: matchCase, onChange: onMatchCaseChange },
                { type: 'checkbox', id: 'regex', label: regexLabel, value: regex, onChange: onRegexChange },
              ]}
            >
              <IconButton label={jinshuText('@jinshu.editor.find.options')} icon="sliders" size="sm" variant={matchCase || regex ? 'tonal' : 'ghost'} />
            </Menu>
          ) : (
            <>
              <Tooltip content={caseLabel} placement="bottom"><ToggleButton label={caseLabel} icon={MATCH_CASE_ICON} labelHidden variant="ghost" size="sm" value={matchCase} onChange={onMatchCaseChange} /></Tooltip>
              <Tooltip content={regexLabel} placement="bottom"><ToggleButton label={regexLabel} icon={REGEX_ICON} labelHidden variant="ghost" size="sm" value={regex} onChange={onRegexChange} /></Tooltip>
            </>
          )}
        </view>
        <Tooltip content={close} placement="bottom"><IconButton label={close} icon="close" size="sm" onClick={() => onOpenChange(false)} /></Tooltip>
      </view>
      {children}
    </view>
  );
}

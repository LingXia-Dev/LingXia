// Text & input demos of the View catalogue: each is the body of one demo.
import { Fragment, t as message, useElement, useEnv, useId, useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Readout, useSay } from './demo';
import { labels, readouts } from './text';

export function TextLayoutDemo() {
  const t = useSay();
  return (
    <>
      <view className="flex-row gap-6">
        <view className="items-end">
          {['1,111.10', '808.08', '10.00'].map(value => <text key={value} className="text-sm tabular-nums slashed-zero">{value}</text>)}
        </view>
        <text data-testid="lab-text-pre-line" className="grow basis-0 text-sm whitespace-pre-line">{t(labels.preLine)}</text>
      </view>
      <text translate="no" data-testid="lab-text-pre-wrap" className="p-2 rounded bg-surface-sunken text-xs font-mono whitespace-pre-wrap">{'{\n  "indent": true\n}'}</text>
      <text translate="no" data-testid="lab-text-break-all" className="text-xs break-all">https://example.com/a/very/long/path/without/any/spaces/to/break/at</text>
    </>
  );
}

// An email and a URL in a box too narrow for either: they break at their separators.
export function AddressesDemo() {
  const t = useSay();
  return (
    <view data-testid="lab-addresses-box" className="w-40 gap-2 p-3 rounded-lg border border-line">
      <text data-testid="lab-addresses-email" className="text-base">{t(labels.addressEmail)}</text>
      <text data-testid="lab-addresses-link" className="text-base">{t(labels.addressLink)}</text>
    </view>
  );
}

export function RichTextDemo() {
  const presses = useLocal(0);
  const t = useSay();
  return (
    <>
      {useEnv().language.startsWith('zh') ? (
        <text translate="no" data-testid="lab-rich-paragraph" className="text-sm leading-relaxed">
          套餐<span className="font-semibold text-text">按月</span>续订，除非你先<span className="bg-surface-sunken font-mono">取消</span>。请在
          <span className="italic line-through text-muted">签署</span>同意之前阅读
          <link data-testid="lab-rich-link" onClick={() => presses.set(presses.value + 1)} className="active:text-text">服务条款与<span className="font-semibold">隐私政策</span></link>。
        </text>
      ) : (
        <text translate="no" data-testid="lab-rich-paragraph" className="text-sm leading-relaxed">
          Plans renew <span className="font-semibold text-text">monthly</span> unless you{' '}
          <span className="bg-surface-sunken font-mono">cancel</span> first. Read the{' '}
          <link data-testid="lab-rich-link" onClick={() => presses.set(presses.value + 1)} className="active:text-text">terms of service and <span className="font-semibold">privacy policy</span></link>
          {' '}before you <span className="italic line-through text-muted">sign</span> agree.
        </text>
      )}
      <Readout data-testid="lab-rich-presses" state={`Link pressed ${presses.value} times`}>{t(readouts.presses(presses.value))}</Readout>
    </>
  );
}

const updated = '2026-10-01';

// A long document: numbered clauses, inline runs, a clamped preview and a definitions grid.
export function DocumentDemo() {
  const t = useSay();
  const body = t(labels.docBody);
  const clauses = t(labels.docTerms).split('|').map((term, index) => ({ heading: t(labels.docClause(index + 1)), term, body }));
  return (
    <scroll data-testid="lab-document-scroll" className="h-80 rounded-lg border border-line overscroll-contain">
      <view className="gap-4 p-3 max-w-[68ch]">
        <text className="text-xs text-muted tabular-nums">{`${t(labels.updated)} ${updated}`}</text>
        {clauses.map((clause, index) => (
          <view key={clause.heading} className="gap-2">
            <text role="heading" aria-level={3} className="text-base font-semibold">{`${index + 1}. ${clause.heading}`}</text>
            <text className="text-sm leading-relaxed select-text">
              {message.rich('lab.label.docDefinition', {
                body: clause.body, word: clause.term, section: index + 2,
                term: c => <span className="font-semibold">{c}</span>,
                ref: c => <span className="font-mono text-xs bg-surface-sunken">{c}</span>,
                annex: c => <span className="italic">{c}</span>,
              })}
            </text>
            <text className="text-xs text-faint line-clamp-2">{clause.body.repeat(3)}</text>
          </view>
        ))}
        <text role="heading" aria-level={3} className="text-base font-semibold">{t(labels.definitions)}</text>
        <view data-testid="lab-document-terms" className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1">
          {clauses.map(clause => <Fragment key={clause.term}><Term word={clause.term} meaning={clause.heading} /></Fragment>)}
        </view>
      </view>
    </scroll>
  );
}

export function SelectionDemo() {
  const t = useSay();
  return (
    <>
      <text data-testid="lab-select-text" className="text-sm select-text">{t(labels.selectHint('LX-2024-88412'))}</text>
      <text translate="no" data-testid="lab-select-all" className="font-mono text-sm px-2 py-1 rounded bg-surface-sunken select-all">8F3A-77C2-91D0</text>
      <view className="select-text"><text data-testid="lab-select-inherited" className="text-xs text-muted">{t(labels.selectInherited)}</text></view>
    </>
  );
}

// A typeahead: suggestions sit under the field in a manual popover while the caret stays in the
// text. Arrows move the active option, Enter takes it, Escape closes; a tap on one takes it too.
export function TypeaheadDemo() {
  const fruits = ['Apple', 'Apricot', 'Banana', 'Cherry', 'Grape'];
  const query = useLocal('');
  const open = useLocal(false);
  const active = useLocal(0);
  const last = useLocal('none');
  const matches = fruits.filter(name => name.toLowerCase().startsWith(query.value.toLowerCase()));
  const shown = open.value && matches.length > 0;
  const take = (name: string) => { query.set(name); open.set(false); last.set(`picked ${name}`); };
  const t = useSay();
  return (
    <>
      <view id="lab-type-field" data-testid="lab-type-field" className="rounded-lg border border-line-strong bg-surface">
        <input data-testid="lab-type-input" value={query.value} aria-label={t(labels.fruit)} placeholder={t(labels.fruit)} className="px-3 py-2 text-sm"
          role="combobox" aria-expanded={shown} aria-controls="lab-type-list" aria-autocomplete="list"
          aria-activedescendant={shown ? `lab-type-option-${active.value}` : undefined}
          onChange={text => { query.set(text); open.set(true); active.set(0); }}
          onFocus={() => { open.set(true); last.set('focus'); }}
          onBlur={() => { open.set(false); last.set('blur'); }}
          onSubmit={() => last.set('submit')}
          keys={{
            ArrowDown: event => { event.preventDefault(); active.set(Math.min(matches.length - 1, active.value + 1)); },
            ArrowUp: event => { event.preventDefault(); active.set(Math.max(0, active.value - 1)); },
            Enter: event => { if (!open.value || !matches[active.value]) return; event.preventDefault(); take(matches[active.value]); },
            Escape: event => { event.preventDefault(); open.set(false); last.set('escape'); },
          }} />
      </view>
      <popover id="lab-type-list" mode="manual" anchor="lab-type-field" open={shown} onOpenChange={next => open.set(next)}
        role="listbox" aria-label={t(labels.fruits)} data-testid="lab-type-list" className="w-40 rounded-lg border border-line-strong bg-surface p-1">
        {matches.map((name, index) => (
          <button key={name} id={`lab-type-option-${index}`} role="option" aria-selected={index === active.value}
            data-testid={`lab-type-option-${name}`} onClick={() => take(name)}
            className={`px-3 py-2 rounded-md text-sm ${index === active.value ? 'bg-surface-sunken' : ''}`}>{name}</button>
        ))}
      </popover>
      <Readout data-testid="lab-type-state" state={`open=${shown} active=${active.value} last=${last.value}`}>{t(readouts.suggestions(shown, active.value, last.value))}</Readout>
      <input data-testid="lab-type-readonly" value="Read only" readOnly aria-label={t(labels.reference)}
        className="px-3 py-2 rounded-lg border border-line-strong bg-surface-sunken text-sm" />
    </>
  );
}

// A field's hint, error, required and invalid states, a tooltip, and a dialog that interrupts.
export function FormSemanticsDemo() {
  const zip = useLocal('');
  const confirm = useLocal(false);
  const hint = useId();
  const error = useId();
  const invalid = zip.value.length > 0 && !/^\d{5}$/.test(zip.value);
  const t = useSay();
  return (
    <>
      <view role="group" aria-label={t(labels.delivery)} data-testid="lab-form-group" className="gap-1">
        <input data-testid="lab-form-zip" bind={zip} aria-label={t(labels.zipCode)} aria-required aria-invalid={invalid}
          aria-describedby={invalid ? `${hint} ${error}` : hint} placeholder="12345"
          className={`px-3 py-2 rounded-lg border bg-surface text-sm ${invalid ? 'border-danger' : 'border-line-strong'}`} />
        <text id={hint} className="text-xs text-muted">{t(labels.fiveDigits)}</text>
        {invalid ? <text id={error} data-testid="lab-form-error" className="text-xs text-danger">{t(labels.notZip)}</text> : null}
        <text role="tooltip" data-testid="lab-form-tip" className="text-xs text-muted">{t(labels.deliverCity)}</text>
      </view>
      <Button data-testid="lab-form-delete" variant="secondary" onClick={() => confirm.set(true)} label={t(labels.deleteAddress)} />
      <dialog bind={confirm} role="alertdialog" aria-label={t(labels.deleteAddressAsk)} data-testid="lab-form-confirm"
        className="w-72 p-4 gap-3 rounded-2xl bg-surface-raised">
        <text className="text-sm">{t(labels.cannotRestore)}</text>
        <Button variant="primary" data-testid="lab-form-keep" onClick={() => confirm.set(false)} label={t(labels.keepIt)} />
      </dialog>
    </>
  );
}

export function Term({ word, meaning }: { word: string; meaning: string }) {
  return <><text className="text-sm font-semibold">{word}</text><text className="text-xs text-muted">{meaning}</text></>;
}

// A parent box over three: it is checked when all are, mixed when some are.
export function PartlyDemo() {
  const picked = useLocal<readonly boolean[]>([false, false, false]);
  const t = useSay();
  const names = t(labels.toppings).split('|');
  const count = picked.value.filter(Boolean).length;
  const all = count === names.length;
  return (
    <>
      <view className="flex-row items-center gap-3">
        <checkbox data-testid="lab-partly-all" value={all} indeterminate={count > 0 && !all} aria-label={t(labels.allToppings)}
          onChange={next => picked.set(names.map(() => next))} />
        <text className="text-sm font-medium">{t(labels.allToppings)}</text>
      </view>
      <view className="ps-9 gap-2">
        {names.map((name, index) => (
          <view key={name} className="flex-row items-center gap-3">
            <checkbox data-testid={`lab-partly-${index}`} value={picked.value[index]} aria-label={name}
              onChange={next => picked.set(picked.value.map((was, at) => (at === index ? next : was)))} />
            <text className="text-sm">{name}</text>
          </view>
        ))}
      </view>
      <Readout data-testid="lab-partly-state" state={`checked=${count} of=${names.length}`}>{t(readouts.partly(count, names.length))}</Readout>
    </>
  );
}

// A link's trigger and its note from one component, mid-sentence: the note takes no room in the line.
function Conditions() {
  const t = useSay();
  return (
    <>
      <link data-testid="lab-notes-link" popoverTarget="lab-notes-note">{t(labels.notesLink)}</link>
      <popover id="lab-notes-note" data-testid="lab-notes-note" className="max-w-60 px-3 py-2 rounded-lg border border-line bg-surface-raised">
        <text className="text-xs text-text">{t(labels.notesBody)}</text>
      </popover>
    </>
  );
}

// A link that opens a note, one that shows a hint, and a hint on a link that wraps onto two lines.
export function LinkNotesDemo() {
  const t = useSay();
  const hint = 'max-w-56 px-3 py-2 rounded-lg border border-line bg-surface-raised';
  return (
    <>
      <text data-testid="lab-notes-sentence" className="text-sm leading-relaxed">
        {t(labels.notesLead)}<Conditions />{t(labels.notesEnd)}
      </text>
      <text data-testid="lab-hint-sentence" className="text-sm leading-relaxed">
        {t(labels.hintLead)}<link data-testid="lab-hint-link" interestFor="lab-hint-note" onClick={() => {}}>{t(labels.hintLink)}</link>{t(labels.hintEnd)}
      </text>
      <text data-testid="lab-wrap-sentence" className="w-44 text-sm leading-relaxed">
        {t(labels.wrapLead)}<link data-testid="lab-wrap-link" interestFor="lab-wrap-note" onClick={() => {}}>{t(labels.wrapLink)}</link>{t(labels.notesEnd)}
      </text>
      <popover id="lab-hint-note" mode="hint" role="tooltip" data-testid="lab-hint-note" className={hint}>
        <text className="text-xs text-text">{t(labels.hintBody)}</text>
      </popover>
      <popover id="lab-wrap-note" mode="hint" role="tooltip" data-testid="lab-wrap-note" className={hint}>
        <text className="text-xs text-text">{t(labels.wrapBody)}</text>
      </popover>
    </>
  );
}

// A link that takes no press beside one that does.
export function LinkOffDemo() {
  const taps = useLocal(0);
  const t = useSay();
  return (
    <>
      <text data-testid="lab-link-paragraph" className="text-sm leading-relaxed">
        {t(labels.linkOffLead)}
        <link data-testid="lab-link-disabled" disabled onClick={() => taps.set(taps.value + 100)} className="text-faint">{t(labels.linkOffOld)}</link>
        {t(labels.linkOffMid)}
        <link data-testid="lab-link-enabled" onClick={() => taps.set(taps.value + 1)}>{t(labels.linkOffNew)}</link>.
      </text>
      <Readout data-testid="lab-link-state" state={`taps=${taps.value}`}>{t(readouts.taps(taps.value))}</Readout>
    </>
  );
}

/** The Text & input group: every demo the text table names, drawn by its body. */
// Decoration lines in their own style and color: on a term, on a link and through a struck word.
export function UnderlinesDemo() {
  const t = useSay();
  return (
    <text data-testid="lab-underlines-text" className="text-base leading-relaxed">
      {t(labels.underLead)}<span data-testid="lab-underlines-term" className="underline decoration-dotted decoration-accent/60">{t(labels.underTerm)}</span>
      {t(labels.underMid)}<link data-testid="lab-underlines-link" onClick={() => {}} className="decoration-dashed decoration-danger">{t(labels.underLink)}</link>
      {t(labels.underEnd)}<span className="line-through decoration-muted">{t(labels.underStruck)}</span>.
    </text>
  );
}

// Two thumbs on one track: the pair while it moves, and the pair where the press ended.
export function RangeDemo() {
  const range = useLocal<readonly [number, number]>([20, 60]);
  const done = useLocal('none');
  const t = useSay();
  return (
    <>
      <slider data-testid="lab-range-price" aria-label={t(labels.rangeName)} thumbLabels={[t(labels.rangeLow), t(labels.rangeHigh)]} min={0} max={100} step={10}
        values={range.value} onChange={next => range.set(next)} onChangeEnd={next => done.set(`${next[0]}-${next[1]}`)} />
      <Readout data-testid="lab-range-state" state={`low=${range.value[0]} high=${range.value[1]} done=${done.value}`}>{t(readouts.range(range.value[0], range.value[1], done.value))}</Readout>
    </>
  );
}

// Fields by type: each asks the system for its own keyboard or picker. The two narrow ones truncate:
// the placeholder and the resting value end in an ellipsis; focused, the value scrolls.
export function FieldsDemo() {
  const code = useLocal('');
  const amount = useLocal('');
  const day = useLocal('');
  const time = useLocal('');
  const email = useLocal('accounts.payable.northwest@billing.example.com');
  const t = useSay();
  const field = 'px-3 py-2 rounded-lg border border-line-strong bg-surface text-sm';
  return (
    <>
      <input data-testid="lab-input-otp" bind={code} aria-label={t(labels.otp)} inputMode="numeric" maxLength={6} autoComplete="one-time-code" enterKeyHint="done" placeholder={t(labels.otpHint)} className={field} />
      <input data-testid="lab-input-amount" bind={amount} aria-label={t(labels.amount)} type="number" min={1} max={500} step={0.5} enterKeyHint="next" placeholder={t(labels.amountHint)} className={field} />
      <view className="flex-row gap-2">
        <input data-testid="lab-input-date" bind={day} aria-label={t(labels.billingDate)} type="date" min="2024-01-01" placeholder={t(labels.pickDate)} className={`grow basis-0 ${field}`} />
        <input data-testid="lab-input-time" bind={time} aria-label={t(labels.reminderTime)} type="time" placeholder={t(labels.pickTime)} className={`grow basis-0 ${field}`} />
      </view>
      <input data-testid="lab-input-name" aria-label={t(labels.name)} autoComplete="name" autoCapitalize="words" spellCheck={false} placeholder={t(labels.fullName)} className={field} />
      <view className="flex-row gap-2">
        <input data-testid="lab-input-truncate-empty" aria-label={t(labels.invoiceEmail)} type="email" placeholder={t(labels.invoiceEmailHint)} className={`w-40 truncate ${field}`} />
        <input data-testid="lab-input-truncate" bind={email} aria-label={t(labels.billingEmail)} type="email" placeholder={t(labels.billingEmail)} className={`grow basis-0 min-w-0 truncate ${field}`} />
      </view>
      <Readout data-testid="lab-input-values" state={`code=${code.value} amount=${amount.value} date=${day.value} time=${time.value}`}>
        {t(readouts.fields(code.value, amount.value, day.value, time.value))}
      </Readout>
    </>
  );
}

// One field per number keyboard: `type="number"` and `inputMode="decimal"` ask for digits with a
// point, `inputMode="numeric"` for digits alone. Each says under it what the user should see.
export function KeyboardsDemo() {
  const number = useLocal('');
  const numeric = useLocal('');
  const decimal = useLocal('');
  const t = useSay();
  const field = 'px-3 py-2 rounded-lg border border-line-strong bg-surface text-sm';
  const column = 'grow basis-0 min-w-0 gap-1';
  return (
    <>
      <view className="flex-row gap-2">
        <view className={column}>
          <input data-testid="lab-key-number" bind={number} aria-label={t(labels.numberType)} type="number" placeholder="2.5" className={field} />
          <text className="text-xs text-muted">{t(labels.keyNumber)}</text>
        </view>
        <view className={column}>
          <input data-testid="lab-key-numeric" bind={numeric} aria-label={t(labels.numericMode)} inputMode="numeric" placeholder="42" className={field} />
          <text className="text-xs text-muted">{t(labels.keyNumeric)}</text>
        </view>
        <view className={column}>
          <input data-testid="lab-key-decimal" bind={decimal} aria-label={t(labels.decimalMode)} inputMode="decimal" placeholder="0.75" className={field} />
          <text className="text-xs text-muted">{t(labels.keyDecimal)}</text>
        </view>
      </view>
      <Readout data-testid="lab-key-values" state={`number=${number.value} numeric=${numeric.value} decimal=${decimal.value}`}>
        {t(readouts.keyboards(number.value, numeric.value, decimal.value))}
      </Readout>
    </>
  );
}

/** The Text and the Input groups: every demo the text table names, drawn by its body. */
export const textDemos = {
  paragraphs: TextLayoutDemo,
  addresses: AddressesDemo,
  runs: RichTextDemo,
  document: DocumentDemo,
  selecting: SelectionDemo,
  underlines: UnderlinesDemo,
  linkNotes: LinkNotesDemo,
  linkOff: LinkOffDemo,
};
// A sign-in form for the system password manager: it offers a saved login to fill, and submitting
// the password (or leaving the page) offers to save what was typed.
export function SignInDemo() {
  const user = useLocal('');
  const password = useLocal('');
  const sent = useLocal('');
  const secret = useElement();
  const t = useSay();
  const field = 'px-3 py-2 rounded-lg border border-line-strong bg-surface text-sm';
  const submit = () => sent.set(user.value);
  return (
    <>
      <input data-testid="lab-signin-user" bind={user} aria-label={t(labels.username)} autoComplete="username" autoCapitalize="none"
        spellCheck={false} enterKeyHint="next" onSubmit={() => secret.focus()} placeholder={t(labels.username)} className={field} />
      <input data-testid="lab-signin-password" ref={secret} bind={password} aria-label={t(labels.password)} type="password" autoComplete="current-password"
        enterKeyHint="go" onSubmit={submit} placeholder={t(labels.password)} className={field} />
      <Button data-testid="lab-signin-submit" variant="primary" onClick={submit} label={t(labels.signIn)} />
      <Readout data-testid="lab-signin-state" state={`user=${sent.value}`}>{t(readouts.signedIn(sent.value))}</Readout>
    </>
  );
}

export const inputDemos = {
  suggestions: TypeaheadDemo,
  partly: PartlyDemo,
  range: RangeDemo,
  fields: FieldsDemo,
  keyboards: KeyboardsDemo,
  form: FormSemanticsDemo,
  signIn: SignInDemo,
};

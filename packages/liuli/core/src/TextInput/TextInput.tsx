import { cx, useElement, useId, useLocal, type AutoComplete, type Child, type ClickEvent, type Editor, type EditorCommandEvent, type ElementHandle, type Local, type PasteEvent, type TextChangeEvent } from '@lingxia/view';
import { liuliText } from '../i18n/text';
import { useControlSize } from '../density';
import { Field, type FieldOwnProps } from '../Field/Field';
import type { IconRef } from '../Icon/Icon';
import { describedBy } from '../internal/describedBy';
import { Glyph, glyphGrowth, useTextGrowth } from '../internal/Glyph';
import { SpinnerMark } from '../internal/spinner';
import { textInputRecipe as r } from './TextInput.recipe';
import { inputGroupRecipe } from '../InputGroup/InputGroup.recipe';
import { joinedCorners, joinedPlace, useJoined } from '../internal/joined';
import { useInCluster } from '../internal/cluster';
import { dataOf } from '../internal/data';
import { dataDirection } from '../internal/direction';
import { editingOf } from '../internal/editing';

/** Controlled by the app (`value` + `onChange`), or bound to a View-local cell (`bind`). */
export type TextInputBinding =
  | {
      /** A text cell (`useLocal('')`) the control reads and writes. */
      bind: Local<string>;
      value?: never;
      onChange?: (value: string, event: TextChangeEvent) => void;
    }
  | {
      bind?: never;
      /** The app's value; pass `onChange` with it. */
      value: string;
      /** Keep the value as the person types. Record undo steps only when `event.composing` is false. */
      onChange: (value: string, event: TextChangeEvent) => void;
    };

export type TextInputType = 'text' | 'password' | 'email' | 'number' | 'tel';
export type TextInputMode = 'text' | 'numeric' | 'decimal' | 'tel' | 'email';
export type TextInputEnterKeyHint = 'enter' | 'done' | 'go' | 'next' | 'previous' | 'search' | 'send';
export type TextInputAutoCapitalize = 'none' | 'sentences' | 'words' | 'characters';

interface Editing {
  /** Before a paste goes in, with its `text`, `html` and `files`. */
  onPaste?: (event: PasteEvent) => void;
  /** Copy, from a key, a menu or the selection bar; `copy()` in the handler takes the place of the selected text. */
  onCopy?: (event: EditorCommandEvent) => void;
  /** Cut; as `onCopy`, and the field then removes the selected text. */
  onCut?: (event: EditorCommandEvent) => void;
  /** Undo, from a key, a menu, the selection bar or a gesture. Goes with `onRedo`. */
  onUndo?: (event: EditorCommandEvent) => void;
  /** Redo. Goes with `onUndo`. */
  onRedo?: (event: EditorCommandEvent) => void;
  /** Select all, from a key, a menu or the selection bar. */
  onSelectAll?: (event: EditorCommandEvent) => void;
  /** Whether the menus offer Undo; left out, they do. Needs `onUndo`. */
  canUndo?: boolean;
  /** Whether the menus offer Redo; left out, they do. Needs `onRedo`. */
  canRedo?: boolean;
  /** Whether the menus offer the Copy and Cut you handle; left out, they do while text is selected. Needs `onCopy` or `onCut`. */
  canCopy?: boolean;
}

/**
 * What the person asks of the text, heard before the field does it, exactly as on the View's `<input>`:
 * the field goes on by itself unless the handler calls `event.preventDefault()`.
 */
export type TextEditingProps = Editing & (
  | Required<Pick<Editing, 'onUndo' | 'onRedo'>>
  | { onUndo?: never; onRedo?: never; canUndo?: never; canRedo?: never }
) & (
  | Required<Pick<Editing, 'onCopy'>>
  | Required<Pick<Editing, 'onCut'>>
  | { canCopy?: never }
);

export type TextInputProps = FieldOwnProps & TextInputBinding & TextEditingProps & {
  /** A `useElement()` or `useEditor()` handle on the text field: to focus it, or edit its text, from code, as a Popover's `initialFocus`. */
  ref?: ElementHandle | Editor;
  /** A button that empties the text, shown while there is text. @default false */
  hasClear?: boolean;
  /** Names the clear button. Defaults to "Clear" and the field's label, in the page's language. */
  clearLabel?: string;
  /** A hint shown while empty; never a substitute for `label`. */
  placeholder?: string;
  /** `password` hides the text and adds a button that shows it. A search is a SearchField. @default 'text' */
  type?: TextInputType;
  inputMode?: TextInputMode;
  autoComplete?: AutoComplete;
  /** The label of the keyboard's action key; `onSubmit` runs on it. */
  enterKeyHint?: TextInputEnterKeyHint;
  autoCapitalize?: TextInputAutoCapitalize;
  /** Unset follows the platform. */
  spellCheck?: boolean;
  /** Focus it when it first appears. @default false */
  autoFocus?: boolean;
  maxLength?: number;
  /** Shows the value without letting it be changed; it can still be selected, copied and focused. For a value that does not apply, use `disabled`. @default false */
  readOnly?: boolean;
  /** A spinner while the app checks or fetches the value, in `startIcon`'s place or else at the end of the box; the field reports busy and stays editable. @default false */
  loading?: boolean;
  /** An icon by name from the set, or a definition, inside the box, before the text, 16 px in the muted color. */
  startIcon?: IconRef;
  /** Fixed text inside the box before the value, as the app writes it: "$", "https://". Read with the description. */
  prefix?: string;
  /** Fixed text inside the box after the value: a unit such as "kg" or "%". Read with the description. */
  suffix?: string;
  /** A node inside the box after the value and any suffix, such as a small IconButton. The clear and show-password buttons come after it. */
  endContent?: Child;
  /** The keyboard's action key, or Enter. */
  onSubmit?: (value: string) => void;
  /** Runs when the editor takes focus. */
  onFocus?: () => void;
  /** Runs when the editor loses focus: the moment to check a value the person has finished typing. */
  onBlur?: () => void;
  /** Runs on Escape while the editor has focus, to abandon an edit such as an inline rename; Escape then no longer closes an overlay around it. */
  onCancel?: () => void;
  /** Classes for the field column. */
  className?: string;
  /** Classes for the bordered box. */
  controlClassName?: string;
  /** On the editor. */
  'data-testid'?: string;
};

/** A labeled one-line text editor. */
export function TextInput(props: TextInputProps) {
  const {
    label, labelHidden, description, status, required, hasRequiredMark, optionalLabel, info, disabled: ownDisabled = false, disabledMessage, size: ownSize,
    placeholder, type, inputMode, autoComplete, enterKeyHint, autoCapitalize, spellCheck, autoFocus = false, maxLength, readOnly = false, loading = false,
    startIcon, prefix, suffix, endContent, onSubmit, onFocus, onBlur, onCancel, className, controlClassName, 'data-testid': testId,
  } = props;
  // In an InputGroup the group is named, placed and sized; the field takes the room the others leave.
  const group = useJoined();
  const disabled = ownDisabled || group?.disabled === true;
  const joined = group?.edge ?? null;
  const edgeStatus = status?.type ?? group?.status;
  const size = useControlSize(ownSize ?? group?.size);
  const text = props.bind ? props.bind.value : props.value;
  const isPassword = type === 'password';
  const revealed = useLocal(false);
  // A SearchField's editor asks for the search keyboard and semantics.
  const isSearch = (props as { lxSearch?: boolean }).lxSearch === true;
  const isClustered = useInCluster();
  const isGlass = (props as { lxGlass?: boolean }).lxGlass === true;
  const onClear = (props as { lxOnClear?: () => void }).lxOnClear;
  const editorType = isPassword && revealed.value ? undefined : isSearch ? 'search' : type;
  // The icon lane and its marks grow with the text, as a Button's icon does.
  const mark = useTextGrowth(16, glyphGrowth);
  const leading = startIcon === undefined ? undefined : loading ? <SpinnerMark style={mark} className={r.spinner.base} /> : <Glyph name={startIcon} side={16} className={r.searchIcon.base} />;
  // Clearing hides the clear button; focus moves to the editor rather than falling to the page.
  const own = useElement();
  const field = props.ref ?? own;
  const clear = ({ timeStamp }: ClickEvent) => {
    props.bind?.set('');
    props.onChange?.('', Object.freeze({ composing: false, timeStamp }));
    onClear?.();
    field.focus();
  };
  const inputClass = cx(r.input.base, r.input.size[size], type === 'tel' && r.input.tel);
  // A phone number is written from left to right in every language; its placeholder may be words.
  const dir = type !== 'tel' ? undefined : text === '' ? dataDirection(placeholder) : 'ltr';
  const id = useId();
  const [prefixId, suffixId] = [`${id}-prefix`, `${id}-suffix`];
  return (
    <Field
      label={label}
      labelHidden={labelHidden || (joined !== null && joined !== 'only')}
      description={description}
      status={status}
      required={required}
      hasRequiredMark={hasRequiredMark}
      optionalLabel={optionalLabel}
      info={info}
      disabled={disabled}
      disabledMessage={disabledMessage}
      size={size}
      className={cx(joined && joinedPlace[joined], joined && joined !== 'only' && inputGroupRecipe.grows, className)}
    >
      {control => (
        <view className={cx(r.box.base, isGlass && r.box.glass, isClustered && r.box.clustered, r.box.size[size], joined && joinedCorners[joined], edgeStatus && r.box.status[edgeStatus], readOnly && r.box.readOnly, disabled && r.box.disabled, controlClassName)}>
          {leading !== undefined && <view aria-hidden style={mark} className={r.icon.base}>{leading}</view>}
          {prefix !== undefined && <text id={prefixId} className={cx(r.adornment.base, r.input.size[size])}>{prefix}</text>}
          {props.bind ? (
            <input
              bind={props.bind}
              onChange={props.onChange}
              aria-label={control['aria-label']}
              aria-describedby={describedBy(prefix !== undefined && prefixId, suffix !== undefined && suffixId, control['aria-describedby'])}
              aria-invalid={control['aria-invalid']}
              aria-required={control['aria-required']}
              data-testid={testId} {...dataOf(props)}
              placeholder={placeholder}
              type={editorType}
              dir={dir}
              inputMode={inputMode}
              autoComplete={autoComplete}
              enterKeyHint={enterKeyHint}
              autoCapitalize={autoCapitalize}
              spellCheck={spellCheck}
              autoFocus={autoFocus}
              maxLength={maxLength}
              readOnly={readOnly || undefined}
              aria-busy={loading || undefined}
              disabled={control.disabled}
              ref={field}
              onSubmit={onSubmit && (({ value }) => onSubmit(value))}
              onFocus={onFocus}
              onBlur={onBlur}
              {...editingOf(props)}
              keys={onCancel && { Escape: event => { event.preventDefault(); onCancel(); } }}
              className={inputClass}
            />
          ) : (
            <input
              value={props.value}
              onChange={props.onChange}
              aria-label={control['aria-label']}
              aria-describedby={describedBy(prefix !== undefined && prefixId, suffix !== undefined && suffixId, control['aria-describedby'])}
              aria-invalid={control['aria-invalid']}
              aria-required={control['aria-required']}
              data-testid={testId} {...dataOf(props)}
              placeholder={placeholder}
              type={editorType}
              dir={dir}
              inputMode={inputMode}
              autoComplete={autoComplete}
              enterKeyHint={enterKeyHint}
              autoCapitalize={autoCapitalize}
              spellCheck={spellCheck}
              autoFocus={autoFocus}
              maxLength={maxLength}
              readOnly={readOnly || undefined}
              aria-busy={loading || undefined}
              disabled={control.disabled}
              ref={field}
              onSubmit={onSubmit && (({ value }) => onSubmit(value))}
              onFocus={onFocus}
              onBlur={onBlur}
              {...editingOf(props)}
              keys={onCancel && { Escape: event => { event.preventDefault(); onCancel(); } }}
              className={inputClass}
            />
          )}
          {suffix !== undefined && <text id={suffixId} className={cx(r.adornment.base, r.input.size[size])}>{suffix}</text>}
          {endContent !== undefined && <view className={r.end.base}>{endContent}</view>}
          {loading && startIcon === undefined && <SpinnerMark style={mark} className={r.spinner.base} />}
          {props.hasClear && text !== '' && !disabled && !readOnly && (
            <button aria-label={props.clearLabel ?? liuliText('@liuli.clearField', { label })} onClick={clear} data-testid={testId !== undefined ? `${testId}-clear` : undefined} className={r.clear.base}>
              <Glyph name="close" side={16} className={r.clearIcon.base} />
            </button>
          )}
          {isPassword && (
            <button
              aria-label={liuliText(revealed.value ? '@liuli.hidePassword' : '@liuli.showPassword')}
              onClick={() => revealed.set(!revealed.value)}
              disabled={disabled}
              data-testid={testId !== undefined ? `${testId}-reveal` : undefined}
              className={r.clear.base}
            >
              <Glyph name={revealed.value ? 'hidden' : 'visible'} side={16} className={r.clearIcon.base} />
            </button>
          )}
        </view>
      )}
    </Field>
  );
}

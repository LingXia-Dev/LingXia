import { cx, useElement, useId, useLocal, useRef, type DropEvent, type ElementHandle } from '@lingxia/view';
import { attachOf, type AttachEvent } from '../attach';

export type { AttachEvent };
export type { AttachReason } from '../attach';
import { liuliText } from '../i18n/text';
import { Progress } from '../Progress/Progress';
import { Field, type FieldOwnProps } from '../Field/Field';
import { IconButton } from '../IconButton/IconButton';
import { Glyph } from '../internal/Glyph';
import { HoverHint } from '../internal/HoverHint';
import { fileInputRecipe as r } from './FileInput.recipe';
import type { TransferProgress } from '../Progress/Progress';
import { dataOf } from '../internal/data';

export interface FileInputFile {
  /** Identifies the file: what `onRemove` carries, and `<testid>-<id>` on its row. */
  id: string;
  name: string;
  /** A line under the name, as the app writes it: "4.2 MB", "Uploading, 64%", "Too large: 25 MB at most". */
  detail?: string;
  /** Sending: a ring at the end of the row. A number from 0 to 100, `true` while the amount is unknown, or the upload's streamed progress. */
  progress?: number | true | TransferProgress | null;
  /** Marks the row as failed; say why in `detail`. @default false */
  failed?: boolean;
}

export type FileInputProps = FieldOwnProps & {
  /** A `useElement()` handle on the button that picks a file: to focus it from code, as a Popover's `initialFocus`. */
  ref?: ElementHandle;
  /** The chosen files, in order. The app owns the list. */
  files: readonly FileInputFile[];
  /** Opens the app\'s own picker, in Logic. Liuli cannot read files. */
  onPick: () => void;
  /** The words on the button: "Choose files", "Add a photo". Defaults to "Choose files" in the page's language. */
  pickLabel?: string;
  /** Takes a file out of the list. */
  onRemove: (id: string) => void;
  /** Files dragged in from the desktop, as copies in the app's temp storage (`lx://temp/…`); the button lights while a drag is over the field. The app adds them to `files`, and says so when `omitted` has `"files"`. */
  onAttach?: (event: AttachEvent) => void;
  /** Each remove button, named with what it removes: `name => \`Remove ${name}\``. Defaults to "Remove <name>" in the page's language. */
  removeLabel?: (name: string) => string;
  /** Each ring, named with what is sending: `name => \`Uploading ${name}\``. Defaults to "Uploading <name>" in the page's language. */
  progressLabel?: (name: string) => string;
  className?: string;
  /** On the button; the list gets `<testid>-files`, each file's remove button `<testid>-remove-<id>`. */
  'data-testid'?: string;
};

/** Files the user chose, with a button that opens the app\'s picker. */
export function FileInput(props: FileInputProps) {
  const { files, onPick, pickLabel = liuliText('@liuli.chooseFiles'), onRemove, onAttach, removeLabel = (name: string) => liuliText('@liuli.removeNamed', { name }), progressLabel = (name: string) => liuliText('@liuli.uploadingNamed', { name }), className, 'data-testid': testId, ...field } = props;
  const hintBase = `${useId()}-name`;
  const { status, disabled = false } = field;
  const over = useLocal(false);
  const drops = onAttach !== undefined && !disabled;
  // A removed file takes its focused button with it: focus goes to the next file's remove button, else the previous
  // one's, else the picker. It moves only once the file is gone, as the field's next layout shows, since the app may
  // decline or confirm first.
  const removers = useRef(new Map<string, ElementHandle>()).current;
  for (const id of removers.keys()) if (!files.some(file => file.id === id)) removers.delete(id);
  const ownPick = useElement();
  const pick = props.ref ?? ownPick;
  const latest = useRef(files);
  latest.current = files;
  const pending = useRef<{ id: string; target: ElementHandle } | null>(null);
  const remove = (index: number) => {
    const neighbour = files[index + 1] ?? files[index - 1];
    const target = neighbour === undefined ? undefined : removers.get(neighbour.id);
    pending.current = { id: files[index].id, target: target ?? pick };
    onRemove(files[index].id);
  };
  const settle = () => {
    const removal = pending.current;
    if (removal && !latest.current.some(file => file.id === removal.id)) { pending.current = null; removal.target.focus(); }
  };
  return (
    <Field {...field} className={className}>
      {control => (
        <view
          onLayout={settle}
          className={r.root.base}
          {...(drops ? {
            onDropOver: (event: { over: boolean }) => over.set(event.over),
            onDrop: (event: DropEvent) => { over.set(false); onAttach(attachOf(event, 'drop')); },
          } : {})}
        >
          <button
            ref={pick}
            aria-label={`${control['aria-label']}: ${pickLabel}`}
            aria-describedby={control['aria-describedby']}
            disabled={control.disabled}
            onClick={onPick}
            data-testid={testId} {...dataOf(field)}
            className={cx(r.pick.base, status && r.pick.status[status.type], drops && over.value && r.pick.over)}
          >
            <Glyph name="upload" side={20} className={r.pickIcon.base} />
            <text className={r.pickLabel.base}>{pickLabel}</text>
          </button>
          {files.length > 0 && (
            <view role="list" aria-label={control['aria-label']} data-testid={testId && `${testId}-files`} className={r.list.base}>
              {files.map((file, index) => (
                <view key={file.id} role="listitem" data-testid={testId && `${testId}-${file.id}`} className={cx(r.file.base, file.failed && r.file.failed)}>
                  <Glyph name={file.failed ? 'error' : 'file'} side={20} className={r.fileIcon.base} />
                  <view className={r.fileText.base}>
                    {/* A name long enough to be cut can be read whole under a resting pointer or a long press. */}
                    <text aria-label={file.name} interestFor={file.name.length > 24 ? `${hintBase}-${index}` : undefined} className={r.name.base}>{file.name}</text>
                    {file.name.length > 24 && <HoverHint id={`${hintBase}-${index}`} text={file.name} />}
                    {file.detail !== undefined && <text className={cx(r.detail.base, file.failed && r.detail.failed)}>{file.detail}</text>}
                  </view>
                  {file.progress !== undefined && (
                    <Progress shape="ring" label={progressLabel(file.name)} {...(typeof file.progress === 'number' ? { value: file.progress } : { progress: file.progress === true ? null : file.progress })} size="sm" />
                  )}
                  <RemoveButton removers={removers} id={file.id} label={removeLabel(file.name)} disabled={disabled} onClick={() => remove(index)} testId={testId && `${testId}-remove-${file.id}`} />
                </view>
              ))}
            </view>
          )}
        </view>
      )}
    </Field>
  );
}

/** A file's remove button, its handle kept by file id so a removal can hand focus to a neighbour. */
function RemoveButton({ removers, id, label, disabled, onClick, testId }: {
  removers: Map<string, ElementHandle>;
  id: string;
  label: string;
  disabled: boolean;
  onClick: () => void;
  testId?: string;
}) {
  const handle = useElement();
  removers.set(id, handle);
  return <IconButton ref={handle} label={label} icon="close" size="sm" disabled={disabled} onClick={onClick} data-testid={testId} />;
}

import { createContext } from '@lingxia/view';

/** What `useAlertDialog().confirm` asks; the AlertDialog props it does not manage itself. */
export interface ConfirmOptions {
  /** The question, as the title and the dialog's accessible name ("Delete this note?"). */
  label: string;
  /** What happens if the person goes on. */
  description?: string;
  /** Names the action by its outcome ("Delete"). */
  confirmLabel: string;
  /** Draws the action in the danger colour. @default false */
  isDestructive?: boolean;
  /** Names the cancel button. Defaults to "Cancel" in the page's language. */
  cancelLabel?: string;
  /** Runs on confirm with the button loading; a failure stays in the dialog to try again, and the promise resolves only on success or cancel. */
  action?: () => Promise<unknown>;
  /** Shown in the dialog when `action` fails. */
  failedMessage?: string;
}

export interface AlertDialogHost {
  /** Asks, and resolves `true` once confirmed (after `action` succeeds), `false` on cancel or when another confirm replaces it. */
  confirm(options: ConfirmOptions): Promise<boolean>;
}

export const AlertHostContext = createContext<AlertDialogHost>({
  confirm(): never { throw Error('Liuli: useAlertDialog() needs a ToastRegion above it'); },
});

import type {
  JinshuMissingReason,
  JinshuSaveAsRequest,
  JinshuSaveRequest,
  JinshuSourceOptions,
  SaveResult,
} from './types.ts';

/** Structural slice of `FileHandle` that Jinshu uses; `FileHandle` fits as-is. */
export interface JinshuFile {
  readonly name: string;
  stat(): Promise<{ readonly version: string; readonly writable: boolean }>;
  readText(): Promise<{ readonly text: string; readonly version: string; readonly writable: boolean }>;
  write(
    data: string,
    options: { readonly baseVersion: string } | { readonly overwrite: true },
  ): Promise<{ readonly outcome: 'saved' | 'conflict'; readonly version: string }>;
}

export interface FileSourceAdapterOptions {
  /** Wired to the editor's "Save as…" action (e.g. via `lx.pick.saveFile`). */
  readonly saveAs?: (request: JinshuSaveAsRequest) => Promise<{ readonly saved: boolean }>;
  /** @default 'auto' */
  readonly saveMode?: 'manual' | 'auto';
}

/** Why a file call failed for good, if it did: the file is gone, or the app cannot reach it. */
export function missingReasonOf(error: unknown): JinshuMissingReason | undefined {
  if (!error || typeof error !== 'object') return undefined;
  const { code, reason } = error as { code?: unknown; reason?: unknown };
  // A handle the host evicted or forgot: the file may well exist.
  if (reason === 'accessRevoked' || reason === 'handleForgotten') return 'access-revoked';
  return code === 'E_NOT_FOUND' ? 'not-found' : undefined;
}

function isFileTooLargeError(err: unknown): boolean {
  if (!err || typeof err !== 'object') return false;
  const { reason } = err as { reason?: unknown };
  return reason === 'fileTooLarge';
}

export function fileSourceOptions(
  file: JinshuFile,
  options?: FileSourceAdapterOptions,
): Omit<JinshuSourceOptions, 'key'> {
  return {
    format: 'markdown',
    saveMode: options?.saveMode ?? 'auto',
    label: file.name,
    saveAs: options?.saveAs,
    async load() {
      try {
        const { text, version, writable } = await file.readText();
        return { text, version, readOnly: !writable };
      } catch (err) {
        if (isFileTooLargeError(err)) {
          throw new Error('File is too large to edit (16 MiB limit)');
        }
        throw err;
      }
    },
    async getVersion() {
      try {
        const { version, writable } = await file.stat();
        return { version, readOnly: !writable };
      } catch (err) {
        const reason = missingReasonOf(err);
        if (reason) return { missing: true, reason };
        throw err;
      }
    },
    async save({ text, baseVersion }: JinshuSaveRequest): Promise<SaveResult> {
      try {
        const written = await file.write(text, { baseVersion });
        if (written.outcome === 'saved') {
          return { status: 'saved', version: written.version };
        }
        // Re-read after conflict: `remoteVersion` MUST come from `remote.version`, never
        // `written.version`, in case a third external write landed between `write` and `readText`.
        const remote = await file.readText();
        return {
          status: 'conflict',
          remoteText: remote.text,
          remoteVersion: remote.version,
        };
      } catch (err) {
        const { code, reason } = (err && typeof err === 'object' ? err : {}) as { code?: unknown; reason?: unknown };
        return {
          status: 'failed',
          error: err instanceof Error ? err.message : String(err),
          ...(typeof code === 'string' ? { code } : {}),
          ...(typeof reason === 'string' ? { reason } : {}),
        };
      }
    },
  };
}

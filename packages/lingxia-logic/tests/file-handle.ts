import type {
  FileHandle,
  FileHandleWriteOptions,
  Lx,
  PickEditableFileResult,
  PickFileResult,
  SaveFileResult,
} from '../src/index.js';

declare const lx: Lx;
import type { TerminalSettingsWriteResult } from '../src/internal/terminal-settings.js';

// pick.file overloads: default -> PickedFile; mode: 'readwrite' -> FileHandle.
async function checkPickOverloads(handle: FileHandle) {
  const ro: PickFileResult = await lx.pick.file({ filters: [{ extensions: ['md'] }], startIn: 'lx://userdata' });
  // @ts-expect-error a FileHandle startIn is only for editable picks and saveFile
  void lx.pick.file({ startIn: handle });
  const rw: PickEditableFileResult = await lx.pick.file({
    mode: 'readwrite',
    filters: [{ name: 'Markdown', extensions: ['md'] }],
    startIn: handle,
  });
  const savedData: SaveFileResult = await lx.pick.saveFile({
    suggestedName: 'notes.md',
    data: '# Notes\n',
    startIn: handle,
  });
  const savedFrom: SaveFileResult = await lx.pick.saveFile({
    suggestedName: 'export.bin',
    from: 'lx://userdata/export.bin',
  });
  const resolved: FileHandle = await lx.fs.handle(handle.id);

  if (rw.status === 'ok') {
    const read = await rw.file.readText();
    const res = await rw.file.write(read.text, { baseVersion: read.version });
    const _outcome: 'saved' | 'conflict' = res.outcome;
    await rw.file.write('forced', { overwrite: true });
    void _outcome;
  }

  // @ts-expect-error mode is not accepted by lx.pick.files
  void lx.pick.files({ mode: 'readwrite' });

  // @ts-expect-error a FileHandle startIn is only for editable picks and saveFile
  void lx.pick.directory({ startIn: handle });

  // @ts-expect-error saveFile cannot take both data and from
  void lx.pick.saveFile({ suggestedName: 'x.md', data: 'a', from: 'lx://userdata/a.md' });

  // @ts-expect-error FileHandle.write cannot take both baseVersion and overwrite
  const badWrite: FileHandleWriteOptions = { baseVersion: 'v1', overwrite: true };

  void [ro, savedData, savedFrom, resolved, badWrite];
}

// TerminalSettingsWriteResult resolves a version mismatch as outcome 'conflict'.
function checkTerminalOutcome(result: TerminalSettingsWriteResult) {
  const _outcome: 'saved' | 'conflict' = result.outcome;
  const _rev: number = result.snapshot.revision;
  void [_outcome, _rev];
}

void [checkPickOverloads, checkTerminalOutcome];

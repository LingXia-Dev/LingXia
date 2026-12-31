import { hilog } from '@kit.PerformanceAnalysisKit';
import { LxLog } from '../../app/LxLog';
import { Want } from '@kit.AbilityKit';
import wantConstant from '@ohos.ability.wantConstant';
import common from '@ohos.app.ability.common';
import picker from '@ohos.file.picker';
import { Lingxia } from '../../app/Lingxia';
import { PdfSingleViewerOverlayManager } from './document/PdfSinglePageViewerOverlay';
import { LocalFileChooserOverlayManager, resolveLocalFileChooserRoot } from './file/LocalFileChooserOverlay';
import { MediaPreviewOverlayManager, MediaPreviewPageParams, MediaPreviewItem } from './media/MediaPreviewOverlay';
import fileUri from '@ohos.file.fileuri';
import fs from '@ohos.file.fs';
import { fileShare } from '@kit.CoreFileKit';
import { systemShare } from '@kit.ShareKit';
import { uniformTypeDescriptor } from '@kit.ArkData';
import { BusinessError } from '@kit.BasicServicesKit';
import { onCallback } from 'liblingxia.so';

const DOMAIN = 0x0000;
const TAG = 'LingXia.File';
const ACTION_VIEW = 'ohos.want.action.viewData';
// Business code 6000: surfaces to JS as E_NOT_SUPPORTED.
const ERR_FEATURE_NOT_SUPPORTED = '6000';

interface UriCreator {
  createUriFromPath?(path: string): string | undefined;
}

interface ValidatedRequest {
  context: common.UIAbilityContext;
  normalizedMime: string | undefined;
}

export class LxAppFile {
  private static validate(caller: string, filePath: string, mimeType: string): ValidatedRequest | undefined {
    if (!filePath || filePath.length === 0) {
      hilog.warn(DOMAIN, TAG, `${caller}: empty file path`);
      return undefined;
    }
    const context = Lingxia.context;
    if (!context) {
      hilog.warn(DOMAIN, TAG, `${caller}: UIAbility context unavailable`);
      return undefined;
    }
    const normalizedMime = mimeType && mimeType.length > 0 ? mimeType : undefined;
    return { context, normalizedMime };
  }

  public static openDocument(filePath: string, mimeType: string = '', showMenu: boolean = true): boolean {
    return LxAppFile.reviewDocument(filePath, mimeType, showMenu) ||
      LxAppFile.openDocumentExternal(filePath, mimeType, showMenu);
  }

  public static reviewDocument(filePath: string, mimeType: string = '', showMenu: boolean = true): boolean {
    const req = LxAppFile.validate('reviewDocument', filePath, mimeType);
    if (!req) {
      return false;
    }

    const isPdf = (req.normalizedMime && req.normalizedMime.toLowerCase() === 'application/pdf') || filePath.toLowerCase().endsWith('.pdf');
    if (isPdf) {
      const title = getDisplayName(filePath);
      const shareHandler = () => shareDocument(req.context, filePath, req.normalizedMime);
      PdfSingleViewerOverlayManager.show(filePath, { title, showMenu, onShare: shareHandler });
      return true;
    }

    const isImage = (req.normalizedMime && req.normalizedMime.toLowerCase().startsWith('image/')) ||
      /\.(jpg|jpeg|png|webp|gif|bmp|heic|heif)$/i.test(filePath);
    if (isImage) {
      const item: MediaPreviewItem = {
        id: filePath,
        uri: filePath.startsWith('file://') ? filePath : `file://${filePath}`,
        mediaType: 0,
      };
      const params: MediaPreviewPageParams = {
        items: [item],
        initialIndex: 0,
        advance: 'manual',
        showIndexIndicator: false,
      };
      MediaPreviewOverlayManager.show(params);
      return true;
    }

    hilog.info(DOMAIN, TAG, `reviewDocument: no native review handler for ${filePath}`);
    return false;
  }

  public static openDocumentExternal(filePath: string, mimeType: string = '', showMenu: boolean = true): boolean {
    const req = LxAppFile.validate('openDocumentExternal', filePath, mimeType);
    if (!req) {
      return false;
    }

    launchSystemViewer(req.context, filePath, req.normalizedMime, showMenu);
    return true;
  }

  public static fileHandleCall(
    callbackId: string,
    op: string,
    argsJson: string
  ): boolean {
    const id = String(callbackId ?? '').trim();
    if (!id) {
      return false;
    }
    const emitError = (code: string, reason: string | undefined, message: string): void => {
      const err: Record<string, string> = { 'code': code, 'message': message };
      if (reason) {
        err['reason'] = reason;
      }
      onCallback(id, true, JSON.stringify({ error: err }));
    };

    let args: Record<string, Object> = {};
    try {
      args = JSON.parse(argsJson) as Record<string, Object>;
    } catch (e) {
      emitError('E_INVALID_ARG', undefined, `invalid argsJson: ${String(e)}`);
      return true;
    }

    const mapError = (rawError: Object): void => {
      const err = rawError as BusinessError;
      if (err?.code === 13900002) {
        emitError('E_NOT_FOUND', undefined, 'file not found');
      } else if (err?.code === 13900012) {
        emitError('E_PERMISSION_DENIED', 'accessRevoked', 'access revoked');
      } else {
        // Provider messages can carry the file's URI: only fixed text leaves here.
        emitError('E_IO', undefined, 'file operation failed');
      }
    };

    const startInUri = handleStartInDirectory(String(args['startIn'] ?? ''));

    if (op === 'open') {
      const context = Lingxia.context;
      if (!context) {
        emitError('E_IO', undefined, 'UIAbility context unavailable');
        return true;
      }
      const options = new picker.DocumentSelectOptions();
      options.maxSelectNumber = 1;
      const filters = parseDocumentFilters(JSON.stringify(args['filters'] ?? []));
      if (filters.length > 0) {
        options.fileSuffixFilters = filters;
      }
      if (startInUri) {
        options.defaultFilePathUri = startInUri;
      }
      const viewPicker = new picker.DocumentViewPicker(context);
      viewPicker.select(options)
        .then((uris: Array<string>) => {
          if (!uris || uris.length === 0) {
            onCallback(id, true, JSON.stringify({ canceled: true }));
            return;
          }
          const uri = uris[0];
          onCallback(id, true, JSON.stringify({
            canceled: false,
            grant: uri,
            name: getDisplayName(uri),
          }));
        })
        .catch((rawError: Object): void => mapError(rawError));
      return true;
    }

    if (op === 'save') {
      const context = Lingxia.context;
      if (!context) {
        emitError('E_IO', undefined, 'UIAbility context unavailable');
        return true;
      }
      const suggestedName = String(args['suggestedName'] ?? 'untitled');
      const payloadPath = String(args['payloadPath'] ?? '');
      const options = new picker.DocumentSaveOptions();
      options.newFileNames = [suggestedName];
      const suffixes = parseDocumentFilters(JSON.stringify(args['filters'] ?? []));
      if (suffixes.length > 0) {
        options.fileSuffixChoices = suffixes.map((ext: string) => `.${ext}`);
      }
      if (startInUri) {
        options.defaultFilePathUri = startInUri;
      }
      const viewPicker = new picker.DocumentViewPicker(context);
      viewPicker.save(options)
        .then(async (uris: Array<string>) => {
          if (!uris || uris.length === 0) {
            onCallback(id, true, JSON.stringify({ canceled: true }));
            return;
          }
          const uri = uris[0];
          // An abort while the dialog was open deleted the staged payload: drop the late choice.
          if (!(await fs.access(payloadPath))) {
            try { await fs.unlink(uri); } catch (_) {}
            onCallback(id, true, JSON.stringify({ canceled: true }));
            return;
          }
          try {
            await copyIntoGrant(payloadPath, uri);
            const stamp = await statGrant(uri);
            onCallback(id, true, JSON.stringify({
              canceled: false,
              grant: uri,
              name: getDisplayName(uri),
              stamp: stamp,
            }));
          } catch (rawError) {
            mapError(rawError as Object);
          }
        })
        .catch((rawError: Object): void => mapError(rawError));
      return true;
    }

    const grant = String(args['grant'] ?? '');
    if (op === 'retain' || op === 'release') {
      if (!grant) {
        emitError('E_INVALID_ARG', undefined, `${op} grant: missing grant`);
        return true;
      }
      if (!canIUse('SystemCapability.FileManagement.AppFileService.FolderAuthorization')) {
        // Nothing was ever persisted here, so a release has nothing to give back.
        if (op === 'release') {
          onCallback(id, true, '{}');
        } else {
          emitError('E_NOT_SUPPORTED', undefined, 'retain grant: no FolderAuthorization on this device');
        }
        return true;
      }
      const policy: fileShare.PolicyInfo = {
        uri: grant,
        operationMode: fileShare.OperationMode.READ_MODE | fileShare.OperationMode.WRITE_MODE,
      };
      // A persisted grant reaches the file only once activated in this process: activate first,
      // and persist only a grant not persisted yet (a fresh pick). A refusal leaves the handle
      // launch-only; in a host without FILE_ACCESS_PERSIST each call is refused, by a throw or a
      // rejection.
      let step = op === 'retain' ? 'activate' : 'revoke';
      const start: Promise<void> = Promise.resolve();
      const call: Promise<void> = op === 'retain'
        ? start.then((): Promise<void> => fileShare.activatePermission([policy])).catch((rawError: Object): Promise<void> => {
          if (!isNotPersisted(rawError)) {
            throw rawError as Error;
          }
          step = 'persist';
          return fileShare.persistPermission([policy]).then((): Promise<void> => {
            step = 'activate after persist';
            return fileShare.activatePermission([policy]);
          });
        })
        : start.then((): Promise<void> => fileShare.revokePermission([policy])).catch((rawError: Object): void => {
          // A grant never persisted has nothing to revoke, nor has a host that may not persist.
          if (!isNotPersisted(rawError) && (rawError as BusinessError)?.code !== 201) {
            throw rawError as Error;
          }
        });
      call
        .then((): void => {
          onCallback(id, true, op === 'retain' ? JSON.stringify({ grant: grant }) : '{}');
        })
        .catch((rawError: Object): void => {
          const failure = grantError(rawError);
          const message = `${op} grant failed at ${step}: ${failure.message}`;
          LxLog.w(TAG, message);
          emitError(failure.code, undefined, message);
        });
      return true;
    }

    if (op === 'retained') {
      // HarmonyOS cannot list persisted grants.
      onCallback(id, true, JSON.stringify({ grants: [] }));
      return true;
    }

    if (op === 'stat') {
      statGrant(grant)
        .then((stamp: Record<string, Object>): void => {
          onCallback(id, true, JSON.stringify({ stamp: stamp }));
        })
        .catch((rawError: Object): void => mapError(rawError));
      return true;
    }

    if (op === 'read') {
      const destPath = String(args['destPath'] ?? '');
      const maxBytes = Number(args['maxBytes'] ?? 16 * 1024 * 1024);
      readGrant(grant, destPath, maxBytes)
        .then((outcome: GrantReadOutcome) => {
          if (outcome.stamp) {
            onCallback(id, true, JSON.stringify({ stamp: outcome.stamp }));
            return;
          }
          fs.unlink(destPath).catch(() => {});
          if (outcome.tooLarge) {
            emitError('E_QUOTA', 'fileTooLarge', `file exceeds ${maxBytes} byte limit`);
          } else {
            emitError('E_IO', undefined, 'file changed while reading twice in a row');
          }
        })
        .catch((rawError: Object) => {
          fs.unlink(destPath).catch(() => {});
          mapError(rawError);
        });
      return true;
    }

    if (op === 'replace') {
      const srcPath = String(args['srcPath'] ?? '');
      const replace = async (): Promise<Record<string, Object> | undefined> => {
        if (!(await isGrantWritable(grant))) {
          return undefined;
        }
        await copyIntoGrant(srcPath, grant);
        return await statGrant(grant);
      };
      replace()
        .then((stamp: Record<string, Object> | undefined) => {
          if (stamp) {
            onCallback(id, true, JSON.stringify({ stamp: stamp }));
          } else {
            emitError('E_PERMISSION_DENIED', 'fileReadOnly', 'file is read-only');
          }
        })
        .catch((rawError: Object): void => mapError(rawError));
      return true;
    }

    emitError('E_NOT_SUPPORTED', undefined, `unknown op ${op}`);
    return true;
  }

  public static readFileReference(
    callbackId: string,
    reference: string,
    destPath: string,
    maxBytesRaw: string
  ): boolean {
    const id = String(callbackId ?? '').trim();
    if (!id) {
      return false;
    }
    const maxBytes = maxBytesRaw && maxBytesRaw.trim().length > 0 ? Number(maxBytesRaw) : -1;
    let srcFile: fs.File | null = null;
    let dstFile: fs.File | null = null;
    try {
      srcFile = fs.openSync(reference, fs.OpenMode.READ_ONLY);
      dstFile = fs.openSync(destPath, fs.OpenMode.CREATE | fs.OpenMode.TRUNC | fs.OpenMode.WRITE_ONLY);
      const buf = new ArrayBuffer(64 * 1024);
      let total = 0;
      while (true) {
        const read = fs.readSync(srcFile.fd, buf);
        if (read <= 0) {
          break;
        }
        total += read;
        if (maxBytes >= 0 && total > maxBytes) {
          fs.closeSync(dstFile);
          dstFile = null;
          try { fs.unlinkSync(destPath); } catch (_) {}
          const quota: Record<string, string> = {
            'code': 'E_QUOTA', 'message': `file exceeds the ${maxBytes} byte limit`,
          };
          onCallback(id, true, JSON.stringify({ error: quota }));
          return true;
        }
        fs.writeSync(dstFile.fd, buf, { length: read });
      }
      onCallback(id, true, JSON.stringify({ bytes: total }));
      return true;
    } catch (rawError) {
      try { fs.unlinkSync(destPath); } catch (_) {}
      const err = rawError as BusinessError;
      const code = err?.code === 13900002 ? 'E_NOT_FOUND'
        : err?.code === 13900012 ? 'E_PERMISSION_DENIED'
        : 'E_IO';
      const failure: Record<string, string> = { 'code': code, 'message': err?.message ?? String(rawError) };
      onCallback(id, true, JSON.stringify({ error: failure }));
      return true;
    } finally {
      if (srcFile) { try { fs.closeSync(srcFile); } catch (_) {} }
      if (dstFile) { try { fs.closeSync(dstFile); } catch (_) {} }
    }
  }

  public static chooseFile(
    callbackId: string,
    multiple: string,
    title: string,
    startIn: string,
    filtersJson: string
  ): boolean {
    const context = Lingxia.context;
    const id = String(callbackId ?? '').trim();
    if (!context || !id) {
      if (id) {
        onCallback(id, false, '1000');
      }
      return false;
    }

    const localRoot = String(multiple ?? '') !== '1' ? resolveLocalFileChooserRoot(startIn) : null;
    if (localRoot) {
      return LocalFileChooserOverlayManager.show({
        title: title && title.length > 0 ? title : '',
        rootPath: localRoot,
        mode: 'file',
        callbackId: id,
        filters: parseLocalChooserFilters(filtersJson),
      });
    }

    const options = new picker.DocumentSelectOptions();
    options.maxSelectNumber = String(multiple ?? '') === '1' ? 500 : 1;
    const filters = parseDocumentFilters(filtersJson);
    if (filters.length > 0) {
      options.fileSuffixFilters = filters;
    }

    const viewPicker = new picker.DocumentViewPicker(context);
    viewPicker.select(options)
      .then((paths: Array<string>) => {
        onCallback(id, true, JSON.stringify({
          canceled: !paths || paths.length === 0,
          paths: paths ?? []
        }));
      })
      .catch((rawError: Object) => {
        reportDocumentPickerFailure(id, 'chooseFile', rawError);
      });
    return true;
  }

  public static chooseDirectory(
    callbackId: string,
    title: string,
    startIn: string
  ): boolean {
    const context = Lingxia.context;
    const id = String(callbackId ?? '').trim();
    if (!context || !id) {
      if (id) {
        onCallback(id, false, '1000');
      }
      return false;
    }

    const localRoot = resolveLocalFileChooserRoot(startIn);
    if (localRoot) {
      return LocalFileChooserOverlayManager.show({
        title: title && title.length > 0 ? title : '',
        rootPath: localRoot,
        mode: 'directory',
        callbackId: id,
        filters: [],
      });
    }

    // FOLDER mode needs this syscap, which only 2-in-1 devices have. Elsewhere
    // select() shows nothing and resolves [] at once, indistinguishable from a
    // user cancel, so refuse up front.
    if (!canIUse('SystemCapability.FileManagement.UserFileService.FolderSelection')) {
      LxLog.w(TAG, 'chooseDirectory: system folder picker unsupported on this device');
      onCallback(id, false, ERR_FEATURE_NOT_SUPPORTED);
      return false;
    }

    const options = new picker.DocumentSelectOptions();
    options.selectMode = picker.DocumentSelectMode.FOLDER;
    options.maxSelectNumber = 1;

    const viewPicker = new picker.DocumentViewPicker(context);
    viewPicker.select(options)
      .then((uris: Array<string>) => {
        if (!uris || uris.length === 0) {
          onCallback(id, true, JSON.stringify({ canceled: true, paths: [] }));
          return;
        }
        // The runtime grants and reads directories by filesystem path; the
        // picker's temporary authorization covers that path.
        const folder = new fileUri.FileUri(uris[0]);
        onCallback(id, true, JSON.stringify({
          canceled: false,
          paths: [folder.path],
          names: [folder.name]
        }));
      })
      .catch((rawError: Object) => {
        reportDocumentPickerFailure(id, 'chooseDirectory', rawError);
      });
    return true;
  }
}

// "Changed mid-read twice in a row" is the contract's failure.
const FILE_HANDLE_READ_ATTEMPTS = 2;
const COPY_CHUNK_BYTES = 64 * 1024;

interface GrantReadOutcome {
  stamp?: Record<string, Object>;
  tooLarge: boolean;
}

interface GrantFailure {
  code: string;
  message: string;
}

/** A fileShare refusal as its codes alone, for the log and the wire: its text can name the file. */
function grantError(rawError: Object): GrantFailure {
  const err = rawError as BusinessError<Array<fileShare.PolicyErrorResult>>;
  const policies = Array.isArray(err?.data)
    ? ` policies=[${err.data.map((r: fileShare.PolicyErrorResult) => r.code).join(',')}]`
    : '';
  const message = `code=${err?.code}${policies}`;
  // 201: the permission check failed; 13900001: a policy refused (codes above); 801: no capability.
  if (err?.code === 201 || err?.code === 13900001) {
    return { code: 'E_PERMISSION_DENIED', message: message };
  }
  if (err?.code === 801) {
    return { code: 'E_NOT_SUPPORTED', message: message };
  }
  return { code: 'E_IO', message: message };
}

// `fileShare.PolicyErrorCode.PERMISSION_NOT_PERSISTED`; the device's runtime enum does not carry it.
const POLICY_NOT_PERSISTED = 4;

/** `activatePermission` or `revokePermission` refused only because the grant was never persisted. */
function isNotPersisted(rawError: Object): boolean {
  const err = rawError as BusinessError<Array<fileShare.PolicyErrorResult>>;
  return err?.code === 13900001 && Array.isArray(err.data) &&
    err.data.some((r: fileShare.PolicyErrorResult) => r.code === POLICY_NOT_PERSISTED);
}

async function closeQuietly(file: fs.File | null): Promise<void> {
  if (file) {
    try { await fs.close(file); } catch (_) {}
  }
}

async function statGrantRaw(uri: string): Promise<fs.Stat> {
  const file = await fs.open(uri, fs.OpenMode.READ_ONLY);
  try {
    return await fs.stat(file.fd);
  } finally {
    await closeQuietly(file);
  }
}

// Writes go to the file in place (no temp sibling), so write access to the file is the whole check.
async function isGrantWritable(uri: string): Promise<boolean> {
  let file: fs.File | null = null;
  try {
    file = await fs.open(uri, fs.OpenMode.WRITE_ONLY);
    return true;
  } catch (rawError) {
    const err = rawError as BusinessError;
    if (err?.code === 13900002) {
      throw rawError as Error;
    }
    return false;
  } finally {
    await closeQuietly(file);
  }
}

function grantStamp(uri: string, size: number, mtime: number, writable: boolean): Record<string, Object> {
  const stamp: Record<string, Object> = {
    'name': getDisplayName(uri),
    'size': size,
    'writable': writable,
  };
  if (mtime > 0) {
    stamp['modifiedNs'] = `${Math.floor(mtime)}000000000`;
  }
  return stamp;
}

async function statGrant(uri: string): Promise<Record<string, Object>> {
  const st = await statGrantRaw(uri);
  return grantStamp(uri, st.size, st.mtime, await isGrantWritable(uri));
}

/** Copies `uri` into `destPath`; -1 when it exceeds `maxBytes`. */
async function copyGrantOnce(uri: string, destPath: string, maxBytes: number): Promise<number> {
  let src: fs.File | null = null;
  let dst: fs.File | null = null;
  try {
    src = await fs.open(uri, fs.OpenMode.READ_ONLY);
    dst = await fs.open(destPath, fs.OpenMode.CREATE | fs.OpenMode.TRUNC | fs.OpenMode.WRITE_ONLY);
    const buf = new ArrayBuffer(COPY_CHUNK_BYTES);
    let total = 0;
    while (true) {
      const n = await fs.read(src.fd, buf);
      if (n <= 0) {
        break;
      }
      total += n;
      if (total > maxBytes) {
        return -1;
      }
      await fs.write(dst.fd, buf, { length: n });
    }
    return total;
  } finally {
    await closeQuietly(src);
    await closeQuietly(dst);
  }
}

// A read that raced a writer must not be paired with the writer's version.
async function readGrant(uri: string, destPath: string, maxBytes: number): Promise<GrantReadOutcome> {
  for (let attempt = 0; attempt < FILE_HANDLE_READ_ATTEMPTS; attempt++) {
    const before = await statGrantRaw(uri);
    if (before.size > maxBytes) {
      return { tooLarge: true };
    }
    const total = await copyGrantOnce(uri, destPath, maxBytes);
    if (total < 0) {
      return { tooLarge: true };
    }
    const after = await statGrantRaw(uri);
    if (after.size === before.size && after.mtime === before.mtime && total === after.size) {
      return { stamp: grantStamp(uri, total, after.mtime, await isGrantWritable(uri)), tooLarge: false };
    }
  }
  return { tooLarge: false };
}

// Opens the source before truncating the target, so a missing source never empties it.
async function copyIntoGrant(srcPath: string, uri: string): Promise<void> {
  let src: fs.File | null = null;
  let dst: fs.File | null = null;
  try {
    src = await fs.open(srcPath, fs.OpenMode.READ_ONLY);
    dst = await fs.open(uri, fs.OpenMode.WRITE_ONLY | fs.OpenMode.TRUNC);
    const buf = new ArrayBuffer(COPY_CHUNK_BYTES);
    while (true) {
      const n = await fs.read(src.fd, buf);
      if (n <= 0) {
        break;
      }
      await fs.write(dst.fd, buf, { length: n });
    }
    await fs.fsync(dst.fd);
  } finally {
    await closeQuietly(src);
    await closeQuietly(dst);
  }
}

// The picker opens in a folder: a handle's file URI gives its parent, a path is taken as the folder.
function handleStartInDirectory(startIn: string): string | undefined {
  if (!startIn) {
    return undefined;
  }
  try {
    if (startIn.startsWith('file://')) {
      return new fileUri.FileUri(startIn).getFullDirectoryUri();
    }
    if (startIn.startsWith('/')) {
      return fileUri.getUriFromPath(startIn);
    }
  } catch (error) {
    hilog.warn(DOMAIN, TAG, `startIn ${startIn} ignored: ${error}`);
  }
  return undefined;
}

function reportDocumentPickerFailure(callbackId: string, operation: string, rawError: Object): void {
  // DocumentViewPicker resolves user cancellation with an empty URI array.
  const error = rawError as BusinessError;
  LxLog.e(TAG, `${operation}: DocumentViewPicker failed, code=${error.code}, message=${error.message}`);
  onCallback(callbackId, false, '1000');
}

function parseDocumentFilters(filtersJson: string): Array<string> {
  if (!filtersJson || filtersJson.trim().length === 0) {
    return [];
  }
  try {
    const parsed = JSON.parse(filtersJson) as Array<string>;
    return (parsed ?? [])
      .map((raw: string) => String(raw ?? '').trim().replace(/^\./, ''))
      .filter((raw: string) => raw.length > 0 && raw.indexOf('/') < 0);
  } catch (_error) {
    return [];
  }
}

function parseLocalChooserFilters(filtersJson: string): Array<string> {
  if (!filtersJson || filtersJson.trim().length === 0) {
    return [];
  }
  try {
    const parsed = JSON.parse(filtersJson) as Array<string>;
    return (parsed ?? [])
      .map((raw: string) => String(raw ?? '').trim())
      .filter((raw: string) => raw.length > 0);
  } catch (_error) {
    return [];
  }
}

function launchSystemViewer(context: common.UIAbilityContext, filePath: string, mimeType?: string, showMenu: boolean = true): void {
  const uri = resolveUri(context, filePath);
  // Build Want to open directly with WPS Office
  const want: Want = {
    action: ACTION_VIEW,
    uri: uri,
    flags: wantConstant.Flags.FLAG_AUTH_READ_URI_PERMISSION,
    bundleName: 'cn.wps.moffice_eng',
    abilityName: 'cn.wps.moffice.documenteditor.DocumentEditorActivity'
  };
  if (mimeType && mimeType.length > 0) {
    want.type = mimeType;
  }
  hilog.info(DOMAIN, TAG, `Opening with WPS: uri=${uri}, bundleName=${want.bundleName}`);
  context.startAbility(want).catch((err: Error) => {
    LxLog.e(TAG, `Failed to open with WPS: ${err.message}, trying system viewer`);
    // Fallback to system viewer if WPS is not available
    const fallbackWant: Want = {
      action: ACTION_VIEW,
      uri: uri,
      flags: wantConstant.Flags.FLAG_AUTH_READ_URI_PERMISSION
    };
    if (mimeType && mimeType.length > 0) {
      fallbackWant.type = mimeType;
    }
    context.startAbility(fallbackWant).catch((err2: Error) => {
      LxLog.e(TAG, `openDocument startAbility error: ${err2.message}`);
    });
  });
}

function shareDocument(context: common.UIAbilityContext, filePath: string, mimeType?: string): void {
  const fileName = getDisplayName(filePath);

  hilog.info(DOMAIN, TAG, `shareDocument: filePath=${filePath}, fileName=${fileName}, type=${mimeType}`);

  // Get URI from file path
  const uri = fileUri.getUriFromPath(filePath);
  hilog.info(DOMAIN, TAG, `shareDocument: converted URI=${uri}`);

  // Get UTD type based on file extension - use COMPOSITE_OBJECT for PDF
  let utdTypeId = uniformTypeDescriptor.getUniformDataTypeByFilenameExtension('.pdf', uniformTypeDescriptor.UniformDataType.COMPOSITE_OBJECT);
  hilog.info(DOMAIN, TAG, `shareDocument: UTD type=${utdTypeId}`);

  // Use ShareKit systemShare API - following official sample code pattern
  const shareData = new systemShare.SharedData({
    utd: utdTypeId,
    uri: uri,
    title: fileName,
    description: 'PDF Document'
  });

  const controller = new systemShare.ShareController(shareData);

  controller.on('dismiss', () => {
    hilog.info(DOMAIN, TAG, 'Share panel dismissed');
  });

  controller.show(context, {
    previewMode: systemShare.SharePreviewMode.DETAIL,
    selectionMode: systemShare.SelectionMode.SINGLE
  }).then(() => {
    hilog.info(DOMAIN, TAG, 'Share panel shown successfully');
  }).catch((err: Error) => {
    LxLog.e(TAG, `shareDocument error: ${err.message}, code: ${(err as BusinessError).code}`);
  });
}

function getDisplayName(filePath: string): string {
  try {
    const decoded = decodeURIComponent(filePath);
    const segments = decoded.split('/');
    return segments.length > 0 ? segments[segments.length - 1] : decoded;
  } catch (_) {
    const segments = filePath.split('/');
    return segments.length > 0 ? segments[segments.length - 1] : filePath;
  }
}

function resolveUri(context: common.UIAbilityContext, filePath: string): string {
  const creator = (context as UriCreator).createUriFromPath;
  if (creator && typeof creator === 'function') {
    try {
      const created = creator(filePath);
      if (created && created.length > 0) {
        return created;
      }
    } catch (error) {
      hilog.warn(DOMAIN, TAG, `createUriFromPath failed: ${error}`);
    }
  }
  // Try fileuri.getUriFromPath for datashare/file scheme
  try {
    const uri = fileUri.getUriFromPath(filePath);
    if (uri && uri.length > 0) { return uri; }
  } catch (error) {
    hilog.warn(DOMAIN, TAG, `fileuri.getUriFromPath failed: ${error}`);
  }
  // Fallback: ensure a scheme is present
  if (filePath.startsWith('file://') || filePath.startsWith('content://') || filePath.startsWith('datashare://')) {
    return filePath;
  }
  return `file://${filePath}`;
}

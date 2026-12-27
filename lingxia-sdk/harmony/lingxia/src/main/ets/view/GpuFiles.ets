import { unifiedDataChannel, uniformDataStruct, uniformTypeDescriptor } from '@kit.ArkData';
import { pasteboard } from '@kit.BasicServicesKit';
import { common } from '@kit.AbilityKit';
import { fileIo, fileUri } from '@kit.CoreFileKit';
import { image } from '@kit.ImageKit';
import { LxLog } from '../app/LxLog';
import { Lingxia } from '../app/Lingxia';
import { GpuInputLimits } from './generated/GpuInput';

const TAG = 'LingXia.GpuFiles';
const FILE_SCHEME = 'file://';

/** What another app hands over: a file's address, or a picture that is in no file. */
export type GpuHandedFile = string | image.PixelMap;

const TEXT_TYPES: string[] = [
  uniformTypeDescriptor.UniformDataType.TEXT,
  uniformTypeDescriptor.UniformDataType.PLAIN_TEXT,
  uniformTypeDescriptor.UniformDataType.HTML,
  uniformTypeDescriptor.UniformDataType.HYPERLINK,
];

const FILE_TYPES: string[] = [
  uniformTypeDescriptor.UniformDataType.FILE,
  uniformTypeDescriptor.UniformDataType.FILE_URI,
  uniformTypeDescriptor.UniformDataType.IMAGE,
  uniformTypeDescriptor.UniformDataType.VIDEO,
  uniformTypeDescriptor.UniformDataType.AUDIO,
];

/** A file that is open, as the library takes it. */
export interface GpuPageFile {
  fd: number;
  name: string;
  mime: string;
}

let pictures = 0;

/** The clipboard's files. A picture that is in a file as well is taken from there. */
export function clipboardFiles(data: pasteboard.PasteData): GpuHandedFile[] {
  const files: GpuHandedFile[] = [];
  const drawn: GpuHandedFile[] = [];
  for (let i = 0; i < data.getRecordCount(); i++) {
    const record = data.getRecord(i);
    if (record.mimeType === pasteboard.MIMETYPE_TEXT_URI) {
      if (record.uri?.startsWith(FILE_SCHEME)) {
        files.push(record.uri);
      }
    } else if (record.mimeType === pasteboard.MIMETYPE_PIXELMAP && record.pixelMap) {
      drawn.push(record.pixelMap);
    }
  }
  return files.length > 0 ? files : drawn;
}

function isOf(type: string, kinds: string[]): boolean {
  return kinds.includes(type) ||
    kinds.some((kind: string) => uniformTypeDescriptor.getTypeDescriptor(type)?.belongsTo(kind) ?? false);
}

/** Whether data of these types has a file or a picture. Text with a drawing of itself is text. */
function hasFiles(types: string[]): boolean {
  return types.some((type: string) => isOf(type, FILE_TYPES)) ||
    (types.includes(uniformTypeDescriptor.UniformDataType.OPENHARMONY_PIXEL_MAP) &&
      !types.some((type: string) => isOf(type, TEXT_TYPES)));
}

/** The types a drag names. The SDK declares a record of sizes by type; the system hands over a list of pairs. */
function summaryTypes(summary: Object): string[] {
  return Array.isArray(summary)
    ? (summary as Object[]).map((pair: Object) => String((pair as Object[])[0]))
    : Object.keys(summary);
}

/** Whether a drag carries files. */
export function carriesFiles(event: DragEvent): boolean {
  try {
    return hasFiles(summaryTypes(event.getSummary().summary as Object));
  } catch (_) {
    return false;
  }
}

/** A dropped record's file; empty when it has none this knows to read. */
function recordFile(record: unifiedDataChannel.UnifiedRecord): GpuHandedFile {
  const types = record.getTypes();
  if (types.includes(uniformTypeDescriptor.UniformDataType.FILE_URI)) {
    const file = record.getEntry(uniformTypeDescriptor.UniformDataType.FILE_URI) as uniformDataStruct.FileUri;
    return file.oriUri ?? '';
  }
  switch (record.getType()) {
    case uniformTypeDescriptor.UniformDataType.IMAGE:
      return (record as unifiedDataChannel.Image).imageUri ?? '';
    case uniformTypeDescriptor.UniformDataType.VIDEO:
      return (record as unifiedDataChannel.Video).videoUri ?? '';
    case uniformTypeDescriptor.UniformDataType.AUDIO:
      return (record as unifiedDataChannel.Audio).audioUri ?? '';
    case uniformTypeDescriptor.UniformDataType.FILE:
      return (record as unifiedDataChannel.File).uri ?? '';
    default:
      break;
  }
  if (types.includes(uniformTypeDescriptor.UniformDataType.OPENHARMONY_PIXEL_MAP)) {
    const drawn = record.getEntry(uniformTypeDescriptor.UniformDataType.OPENHARMONY_PIXEL_MAP);
    return (drawn as uniformDataStruct.PixelMap).pixelMap ?? '';
  }
  return '';
}

/** The files of a drop, one entry each, also for one that cannot be read. */
export function droppedFiles(event: DragEvent): GpuHandedFile[] {
  try {
    return event.getData().getRecords()
      .filter((record) => !TEXT_TYPES.includes(record.getType()))
      .map((record) => recordFile(record));
  } catch (error) {
    LxLog.w(TAG, `the drop was not read: ${error}`);
    return [];
  }
}

/** Only another app's files are read: an address of this app's own could name a private one. */
function foreign(uri: string): boolean {
  const parts = decodeURIComponent(uri).match(/^file:\/\/([^\/]+)(\/.*)$/);
  if (parts === null || parts[2].split('/').includes('..')) {
    return false;
  }
  const own = (Lingxia.context as common.UIAbilityContext).applicationInfo.name;
  // The file manager's addresses are paths as they are.
  return parts[1] !== own && (parts[1] !== 'docs' || parts[2].startsWith('/storage/'));
}

function mimeOf(name: string): string {
  const dot = name.lastIndexOf('.');
  if (dot <= 0) {
    return '';
  }
  try {
    const type = uniformTypeDescriptor.getUniformDataTypeByFilenameExtension(name.slice(dot));
    return uniformTypeDescriptor.getTypeDescriptor(type)?.mimeTypes[0] ?? '';
  } catch (_) {
    return '';
  }
}

async function openPicture(picture: image.PixelMap): Promise<fileIo.File> {
  const path = `${(Lingxia.context as common.UIAbilityContext).cacheDir}/gpu-picture-${pictures++}.png`;
  const file = await fileIo.open(path,
    fileIo.OpenMode.CREATE | fileIo.OpenMode.TRUNC | fileIo.OpenMode.READ_WRITE);
  const packer = image.createImagePacker();
  try {
    await packer.packToFile(picture, file.fd, { format: 'image/png', quality: 100 });
    // A new descriptor: this one stands at the picture's end.
    return await fileIo.open(path, fileIo.OpenMode.READ_ONLY);
  } finally {
    fileIo.closeSync(file);
    fileIo.unlinkSync(path);
    packer.release();
  }
}

/** Opens what was handed over for the length of `take`, at most `TRANSFER_FILES`; `omitted` when
 *  something was left out. `take` always runs. */
export async function withOpenFiles(
  handed: GpuHandedFile[],
  take: (files: GpuPageFile[], omitted: boolean) => void,
): Promise<void> {
  const open: fileIo.File[] = [];
  const files: GpuPageFile[] = [];
  for (const one of handed.slice(0, GpuInputLimits.TRANSFER_FILES)) {
    try {
      if (typeof one !== 'string') {
        const file = await openPicture(one);
        open.push(file);
        files.push({ fd: file.fd, name: 'image.png', mime: 'image/png' });
      } else if (foreign(one)) {
        const file = await fileIo.open(one, fileIo.OpenMode.READ_ONLY);
        open.push(file);
        const name = new fileUri.FileUri(one).name;
        files.push({ fd: file.fd, name: name, mime: mimeOf(name) });
      }
    } catch (error) {
      LxLog.w(TAG, `a pasted or dropped file was not opened: ${error}`);
    }
  }
  try {
    take(files, files.length < handed.length);
  } finally {
    open.forEach((file) => fileIo.closeSync(file));
  }
}

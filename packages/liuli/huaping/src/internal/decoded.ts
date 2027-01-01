/** What of an `ImageBitmap` is needed here. */
interface Bitmap {
  readonly width: number;
  readonly height: number;
  close(): void;
}

/** A picture as the canvas draws it, and the size it has in the file, which is what a crop is measured in. */
export interface Decoded<Image> {
  readonly image: Image;
  readonly width: number;
  readonly height: number;
}

const MEGAPIXEL = 1024 * 1024;
/** All bitmaps of a page share 256 MiB: those of all its boards take half of it, which leaves room for one being decoded and for the rest of the page. */
export const MOST_PIXELS = 32 * MEGAPIXEL;
const MOST_EACH = 4 * MEGAPIXEL;
const LEAST_EACH = MEGAPIXEL / 16;

/** The pixels one of `count` pictures may have. In steps, so that a new picture seldom means to make all others smaller. */
export function pixelsEach(count: number): number {
  let most = MOST_EACH;
  while (most * count > MOST_PIXELS && most > LEAST_EACH) most /= 2;
  return most;
}

interface Board {
  readonly count: number;
  /** The room for each picture changed. */
  resize(): void;
  /** Some room is free that was not. */
  retry(): void;
}

/** What the boards of a page share: the room for their pictures, and the line in which they are decoded. */
export function pictureRoom() {
  const boards = new Set<Board>();
  let last: Promise<unknown> = Promise.resolve();
  let each = MOST_EACH;
  return {
    boards,
    each: () => each,
    recount() {
      const now = pixelsEach([...boards].reduce((sum, { count }) => sum + count, 0));
      if (now === each) return;
      each = now;
      for (const board of boards) board.resize();
    },
    freed() {
      for (const board of boards) board.retry();
    },
    /** One after another: twenty photos decoded at once would take more than a page may have. */
    inTurn(run: () => Promise<void>) {
      last = last.then(run);
    },
  };
}
const ofPage = pictureRoom();
const isFull = (error: unknown) => /QuotaExceeded/.test(String((error as Error | null)?.name) + String(error));

/** Holds the pictures of a drawing decoded, each no larger than there is room for. */
export function decodedPictures<Image extends Bitmap>(decode: (address: string) => Promise<Image>, shrink: (image: Image, width: number) => Promise<Image>, onChange: () => void, room = ofPage) {
  /** Null for one that cannot be decoded. */
  const pictures = new Map<string, Decoded<Image> | null>();
  const asked = new Map<string, { readonly most: number; readonly address: string }>();
  /** Those there was no room for. */
  const starved = new Set<string>();

  const load = async (id: string, ask: { readonly most: number; readonly address: string }) => {
    const isWanted = () => asked.get(id) === ask;
    if (!isWanted()) return;
    const old = pictures.get(id) ?? null;
    // One held smaller than there is room for by now is read again.
    const isLarger = old !== null && old.image.width < old.width && old.image.width * old.image.height < ask.most;
    let first: Image | null = null;
    let image: Image | null = null;
    try {
      first = old && !isLarger ? old.image : await decode(ask.address);
      const { width, height } = old ?? first;
      const scale = Math.sqrt(ask.most / (first.width * first.height));
      image = scale < 1 ? await shrink(first, Math.max(1, Math.floor(first.width * scale))) : first;
      if (image === old?.image) return;
      if (isWanted()) {
        pictures.set(id, { image, width, height });
        old?.image.close();
      } else image.close();
      if (first !== image && first !== old?.image) first.close();
    } catch (error) {
      if (first && first !== old?.image) first.close();
      if (!isWanted() || old) return;
      pictures.set(id, null);
      if (isFull(error)) starved.add(id);
    }
    if (isWanted() && pictures.get(id) !== old) onChange();
  };
  const drop = (id: string) => {
    asked.delete(id);
    starved.delete(id);
    pictures.get(id)?.image.close();
    pictures.delete(id);
  };
  const ask = (id: string, address: string) => {
    const next = { most: room.each(), address };
    asked.set(id, next);
    room.inTurn(() => load(id, next));
  };
  const board: Board = {
    get count() {
      return asked.size;
    },
    resize() {
      const most = room.each();
      for (const [id, { most: before, address }] of asked) {
        const held = pictures.get(id);
        if (held === null) continue;
        // Larger only when it is much: around a limit, each picture put in or taken off would read all of them again.
        if (most < before || (most >= before * 4 && (!held || held.image.width < held.width))) ask(id, address);
      }
    },
    retry() {
      for (const id of [...starved]) {
        starved.delete(id);
        pictures.delete(id);
        ask(id, asked.get(id)!.address);
      }
    },
  };

  return {
    pictures: pictures as ReadonlyMap<string, Decoded<Image> | null>,
    isComing: (id: string) => asked.has(id) && !pictures.has(id),
    /** Decodes what is new among the pictures a drawing shows, by id with their addresses, and lets go of what it shows no more. */
    show(addresses: ReadonlyMap<string, string>) {
      const gone = [...asked.keys()].filter(id => !addresses.has(id));
      gone.forEach(drop);
      const fresh = [...addresses].filter(([id]) => !asked.has(id));
      // Counted before any of them is decoded.
      for (const [id, address] of fresh) asked.set(id, { most: 0, address });
      if (asked.size) room.boards.add(board);
      room.recount();
      for (const [id, address] of fresh) if (asked.get(id)!.most !== room.each()) ask(id, address);
      if (gone.length) room.freed();
    },
    end() {
      const hadAny = asked.size > 0;
      for (const id of [...asked.keys()]) drop(id);
      room.boards.delete(board);
      room.recount();
      if (hadAny) room.freed();
    },
  };
}

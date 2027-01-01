import { it } from 'node:test';
import assert from 'node:assert/strict';
import { MOST_PIXELS, decodedPictures, pictureRoom } from './decoded.ts';

/** A page that counts the pixels it holds, and takes no more than View does. */
function canvas(size = () => [1920, 1440], { room = 64 * 1024 * 1024, boards = 1 } = {}) {
  const live = new Set();
  let most = 0;
  const bitmap = (width, height) => {
    if (pixels() + width * height > room) throw Object.assign(new Error('past the budget'), { name: 'QuotaExceededError' });
    const made = { width, height, close: () => live.delete(made) };
    live.add(made);
    most = Math.max(most, pixels());
    return made;
  };
  const pixels = () => [...live].reduce((sum, { width, height }) => sum + width * height, 0);
  const shared = pictureRoom();
  const shelves = Array.from({ length: boards }, () => decodedPictures(
    async address => {
      if (address === 'broken') throw new Error('no picture');
      return bitmap(...size(address));
    },
    async (image, width) => {
      if (!live.has(image)) throw new Error('closed');
      return bitmap(width, Math.ceil((width * image.height) / image.width));
    },
    () => {},
    shared,
  ));
  return { shelf: shelves[0], shelves, live, pixels, most: () => most };
}
const named = names => new Map(names.map(name => [name, name]));
const settled = () => new Promise(resolve => setImmediate(resolve));
const photos = count => Array.from({ length: count }, (_, n) => `photo-${n}`);

it('sixty photos, put in one after another, all show and never take more than a page has', async () => {
  const { shelf, live, pixels, most } = canvas();
  for (let n = 1; n <= 60; n++) {
    shelf.show(named(photos(n)));
    await settled();
  }
  assert.equal(live.size, 60);
  assert.ok(photos(60).every(id => shelf.pictures.get(id).image && !shelf.isComing(id)));
  assert.ok(pixels() <= MOST_PIXELS, `${pixels()}`);
  assert.ok(most() < 64 * 1024 * 1024, `${most()} at worst`);
  assert.deepEqual([shelf.pictures.get('photo-0').width, shelf.pictures.get('photo-0').height], [1920, 1440], 'a crop is measured in the size of the file');
  shelf.end();
  assert.equal(live.size, 0);
});

it('all at once they are decoded one after another', async () => {
  const { shelf, live, most } = canvas();
  shelf.show(named(photos(60)));
  assert.ok(shelf.isComing('photo-59'));
  await settled();
  assert.equal(live.size, 60);
  assert.ok(most() < 40 * 1024 * 1024, `${most()} at worst`);
});

it('a picture that is taken off is let go of, also while it is decoded, and comes back with an undo', async () => {
  const { shelf, live } = canvas();
  shelf.show(named(['a', 'b']));
  shelf.show(named(['a']));
  await settled();
  assert.deepEqual([...shelf.pictures.keys()], ['a']);
  assert.equal(live.size, 1);
  shelf.show(named([]));
  assert.equal(live.size, 0);
  shelf.show(named(['a']));
  await settled();
  assert.ok(shelf.pictures.get('a').image);
});

it('one that cannot be decoded is known as such and holds up no other', async () => {
  const { shelf } = canvas();
  shelf.show(named(['broken', 'a']));
  await settled();
  assert.equal(shelf.pictures.get('broken'), null);
  assert.equal(shelf.isComing('broken'), false);
  assert.ok(shelf.pictures.get('a').image);
});

it('the boards of a page share what it has: eight photos on each of five all show', async () => {
  const { shelves, pixels } = canvas(undefined, { boards: 5 });
  for (const shelf of shelves) {
    shelf.show(named(photos(8)));
    await settled();
  }
  assert.ok(shelves.every(({ pictures }) => photos(8).every(id => pictures.get(id))));
  assert.ok(pixels() <= MOST_PIXELS);
});

it('a photo made small among many is sharp again once it is alone', async () => {
  const { shelf } = canvas(() => [4000, 3000]);
  const widthOf = () => shelf.pictures.get('photo-0').image.width;
  shelf.show(named(photos(1)));
  await settled();
  const alone = widthOf();
  shelf.show(named(photos(60)));
  await settled();
  assert.ok(widthOf() < alone / 2);
  shelf.show(named(photos(1)));
  await settled();
  assert.equal(widthOf(), alone);
});

it('one the page had no room for is tried again when another board goes', async () => {
  const { shelves: [first, second] } = canvas(() => [2000, 2000], { boards: 2, room: 5_000_000 });
  first.show(named(['a']));
  await settled();
  second.show(named(['b']));
  await settled();
  assert.equal(second.pictures.get('b'), null);
  first.end();
  await settled();
  assert.ok(second.pictures.get('b'));
});

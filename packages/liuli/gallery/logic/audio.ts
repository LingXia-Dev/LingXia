// One player every gallery page shares, so AudioPlayer's Playing example plays real music. Pages
// `follow` its state as `data.audio` and list these actions in their own `setup`.
import { isLxError, lx, type AudioQueueItem, type AudioRepeat } from '@lingxia/logic';

// Public domain and CC0 recordings on Wikimedia Commons, streamed as the Commons MP3 transcodes.
const commons = 'https://upload.wikimedia.org/wikipedia/commons/transcoded';
const tracks: AudioQueueItem[] = [
  {
    id: 'gymnopedie',
    title: 'Gymnopédie No. 1',
    artist: 'Erik Satie · Robin Alciatore',
    album: 'Public domain',
    source: `${commons}/9/90/Erik_Satie_-_gymnopedies_-_la_1_ere._lent_et_douloureux.ogg/Erik_Satie_-_gymnopedies_-_la_1_ere._lent_et_douloureux.ogg.mp3`,
  },
  {
    id: 'nocturne-15-1',
    title: 'Nocturne in F major, Op. 15 No. 1',
    artist: 'Frédéric Chopin',
    album: 'CC0',
    source: `${commons}/5/56/Chopin_-_Nocturne_Op._15_no._1_in_F_major.ogg/Chopin_-_Nocturne_Op._15_no._1_in_F_major.ogg.mp3`,
  },
  {
    id: 'nocturne-72',
    title: 'Nocturne in E minor, Op. posth. 72',
    artist: 'Frédéric Chopin',
    album: 'CC0',
    source: `${commons}/c/cd/Chopin_Nocturne_in_Em%2C_Op._posth._72.ogg/Chopin_Nocturne_in_Em%2C_Op._posth._72.ogg.mp3`,
  },
];

export const player = lx.audio.createPlayer();

// A command a later one replaced needs no handling; anything else shows in the player's own state.
const quietly = async (command: () => Promise<unknown> | void) => {
  try {
    await command();
  } catch (error) {
    if (!(isLxError(error) && error.code === 'E_ABORT')) console.warn('gallery audio:', error);
  }
};
// Streams nothing until the first play.
const loaded = () => player.state.get().queue.length > 0;

export const audioPlay = () => quietly(() => (loaded() ? player.play() : player.load(tracks, { autoplay: true })));
export const audioPause = () => quietly(() => player.pause());
export const audioSeek = ({ positionMs }: { positionMs: number }) => quietly(() => player.seek(positionMs));
export const audioNext = () => quietly(() => player.next());
export const audioPrevious = () => quietly(() => player.previous());
export const audioSkipTo = ({ index }: { index: number }) =>
  quietly(() => (loaded() ? player.skipTo(index) : player.load(tracks, { startIndex: index, autoplay: true })));
export const audioRate = ({ rate }: { rate: number }) => quietly(() => player.setPlaybackRate(rate));
export const audioRepeat = ({ mode }: { mode: AudioRepeat }) => quietly(() => player.setRepeat(mode));

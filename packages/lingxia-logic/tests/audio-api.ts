import type {
  AudioInterruptionReason,
  AudioPlaybackState,
  AudioPlayer,
  AudioPlayerState,
  AudioQueueItem,
  AudioRoute,
  Live,
  Lx,
  LxErrorReason,
  Sound,
} from "../src/index.js";

declare const lx: Lx;
declare const signal: AbortSignal;

// `lx.audio` is non-optional; unsupported hosts reject `E_NOT_SUPPORTED`.
const player: AudioPlayer = lx.audio.createPlayer({ focus: "duck", output: "auto", proximity: true, playbackRate: 1.5, signal });
const routeLive: Live<AudioRoute> = lx.audio.route;
void routeLive;

// One `Live` draws the whole player, position and queue included.
const stateLive: Live<AudioPlayerState> = player.state;
const currentPlayback: AudioPlaybackState = player.state.get().playback;
const offState: () => void = player.state.watch((state) => {
  const playback: AudioPlaybackState = state.playback;
  const position: number = state.positionMs;
  const duration: number | null = state.durationMs;
  const queue: readonly AudioQueueItem[] = state.queue;
  const rate: number = state.playbackRate;
  const title: string | undefined = state.item?.title;
  void playback, position, duration, queue, rate, title;
}, { signal });

const offItem: () => void = player.onItemChange(({ index, item, reason }) => {
  const id: string | undefined = item.id;
  void index, id, reason;
}, { signal });

const offInterruption: () => void = player.onInterruption(({ phase, reason, shouldResume, resumed }) => {
  const r: AudioInterruptionReason = reason;
  void phase, r, shouldResume, resumed;
}, { signal });

// @ts-expect-error position arrives on `state`, not a separate tick event
player.onTime(() => {});
// @ts-expect-error an item's end shows as `onItemChange` (`auto`) or `state.playback === 'ended'`
player.onEnded(() => {});
// @ts-expect-error the route is `lx.audio.route`
player.onRouteChange(() => {});
// @ts-expect-error the queue lives on `state`
void player.queue;
// @ts-expect-error interruptions are per player
lx.audio.onInterruption(() => {});
// @ts-expect-error the route is not part of a player's state
void player.state.get().route;
void stateLive, currentPlayback, offState, offItem, offInterruption;

// Audio error sub-reasons belong to the unified `LxErrorReason` union.
const audioReasons: readonly LxErrorReason[] = [
  "audioFormatUnsupported",
  "audioOutputUnsupported",
  "audioDisposed",
  "audioInterrupted",
  "audioNotLoaded",
  "microphoneInUse",
  "appHidden",
];
void audioReasons;

async function commands() {
  const loaded: void = await player.load("lx://lxapp/assets/intro.mp3", { autoplay: true });
  await player.load({ source: "lx://lxapp/assets/a.mp3", id: "a", title: "A", artist: "Someone", artwork: "lx://lxapp/assets/a.jpg" });
  await player.load(
    [{ id: "a", source: { url: new URL("https://cdn.example.com/a.m3u8"), type: "application/x-mpegURL" } }],
    { startIndex: 0 },
  );
  // @ts-expect-error a source object names its `url`
  await player.load({ source: { path: "lx://lxapp/a.mp3" } });
  // @ts-expect-error the Referer policy is not an audio option
  await player.load({ source: { url: "https://cdn.example.com/a.mp3", referrerPolicy: "origin" } });
  await player.play();
  await player.seek(1_000);
  player.setVolume(0.5);
  player.setPlaybackRate(2);
  // @ts-expect-error `setPlaybackRate`, as on a video player
  player.setRate(2);
  player.setRepeat("all");
  // @ts-expect-error repeat modes are a closed set
  player.setRepeat("shuffle");
  // @ts-expect-error a sound cannot take exclusive focus
  await lx.audio.loadSound("lx://lxapp/tap.wav", { focus: "exclusive" });
  const sound: Sound = await lx.audio.loadSound({ bytes: new Uint8Array(0), type: "audio/wav" }, { signal });
  const voice = sound.play({ pan: -1, volume: 0.6, playbackRate: 1.2 });
  await voice.ended;
  void loaded;
}
void commands;

const unwatch: () => void = lx.audio.route.watch((route) => {
  void route.output, route.name;
}, { signal });
void unwatch;

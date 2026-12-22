import {
  definePage,
  isLxError,
  lx,
  type AudioPlaybackState,
  type AudioPlayer,
  type AudioPlayerState,
  type AudioQueueItem,
  type AudioRepeat,
  type Sound,
} from '@lingxia/logic';

const REMOTE_TRACK = 'https://interactive-examples.mdn.mozilla.net/media/cc0-audio/t-rex-roar.mp3';
const RATES = [1, 1.5, 2, 0.5] as const;
const REPEATS: readonly AudioRepeat[] = ['off', 'all', 'one'];

const TRACKS: ReadonlyArray<{ id: string; title: string; notes: readonly number[] }> = [
  { id: 'tone-c', title: 'Tone · C major arpeggio', notes: [261.63, 329.63, 392, 523.25] },
  { id: 'tone-a', title: 'Tone · A minor arpeggio', notes: [220, 261.63, 329.63, 440] },
];

// 16-bit mono PCM WAV of `notes` played in sequence, faded to avoid clicks.
function toneWav(notes: readonly number[], noteSeconds: number): Uint8Array {
  const rate = 22050;
  const perNote = Math.round(rate * noteSeconds);
  const samples = perNote * notes.length;
  const wav = new Uint8Array(44 + samples * 2);
  const view = new DataView(wav.buffer);
  const ascii = (offset: number, text: string) => {
    for (let i = 0; i < text.length; i++) view.setUint8(offset + i, text.charCodeAt(i));
  };
  ascii(0, 'RIFF'); view.setUint32(4, 36 + samples * 2, true); ascii(8, 'WAVE'); ascii(12, 'fmt ');
  view.setUint32(16, 16, true); view.setUint16(20, 1, true); view.setUint16(22, 1, true);
  view.setUint32(24, rate, true); view.setUint32(28, rate * 2, true); view.setUint16(32, 2, true);
  view.setUint16(34, 16, true); ascii(36, 'data'); view.setUint32(40, samples * 2, true);
  const fade = Math.round(rate * 0.02);
  for (let n = 0; n < notes.length; n++) {
    for (let i = 0; i < perNote; i++) {
      const envelope = Math.min(1, i / fade, (perNote - i) / fade);
      const value = Math.sin((i / rate) * 2 * Math.PI * notes[n]) * 6000 * envelope;
      view.setInt16(44 + (n * perNote + i) * 2, Math.round(value), true);
    }
  }
  return wav;
}

function formatMs(ms: number | null | undefined): string {
  if (ms == null || !Number.isFinite(ms)) return '--:--';
  const total = Math.max(0, Math.floor(ms / 1000));
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, '0')}`;
}

export default definePage({
  data: {
    supported: true,
    earpiece: false,
    playback: 'idle' as AudioPlaybackState,
    trackTitle: '',
    index: -1,
    hasNext: false,
    tracks: [] as Array<{ id: string; title: string }>,
    positionText: '--:--',
    durationText: '--:--',
    progress: 0,
    rate: 1,
    repeat: 'off' as AudioRepeat,
    muted: false,
    volume: 1,
    output: 'auto',
    routeText: '',
    soundReady: false,
    eventLog: [] as string[],
  },
  setup(page) {
    let player: AudioPlayer | null = null;
    let sound: Sound | null = null;

    const log = (line: string) => {
      page.update((d) => {
        d.eventLog = [line, ...d.eventLog].slice(0, 8);
      });
    };

    const failed = (what: string, error: unknown) => log(`${what} failed: ${isLxError(error) ? error.code : String(error)}`);

    // One `state` draws the whole player: transitions and the position ticks while playing.
    const syncState = (state: AudioPlayerState) => {
      const index = state.index ?? -1;
      page.update((d) => {
        d.playback = state.playback;
        d.index = index;
        const tracksChanged =
          d.tracks.length !== state.queue.length
          || state.queue.some((item, i) => {
            const cur = d.tracks[i];
            return cur.id !== (item.id ?? String(i)) || cur.title !== (item.title ?? item.id ?? '');
          });
        if (tracksChanged) {
          d.tracks = state.queue.map((item, i) => ({ id: item.id ?? String(i), title: item.title ?? item.id ?? '' }));
        }
        // `next()` rejects past the last item unless the queue repeats.
        d.hasNext = index >= 0 && (state.repeat === 'all' || index + 1 < state.queue.length);
        d.trackTitle = state.item?.title ?? '';
        d.positionText = formatMs(state.positionMs);
        d.durationText = formatMs(state.durationMs);
        d.progress = state.durationMs ? Math.min(1, state.positionMs / state.durationMs) : 0;
        d.rate = state.playbackRate;
        d.repeat = state.repeat;
        d.muted = state.muted;
        d.volume = state.volume;
        d.output = state.output;
      });
    };

    const run = async (label: string, command: (p: AudioPlayer) => Promise<unknown> | void) => {
      if (!player) return;
      try {
        await command(player);
      } catch (error) {
        // Replaced by a later command (a second tap): nothing went wrong.
        if (isLxError(error, 'E_ABORT')) return;
        failed(label, error);
        throw error;
      }
    };

    return {
      async onLoad() {
        if (!lx.supports('audio')) {
          page.update((d) => { d.supported = false; });
          return;
        }
        const sub = { signal: page.signal };
        page.update((d) => { d.earpiece = lx.supports('audio.output.earpiece'); });

        lx.audio.route.watch((route) => {
          page.update((d) => {
            d.routeText = route.name ? `${route.output} · ${route.name}` : route.output;
          });
        }, sub);

        const p = lx.audio.createPlayer({ signal: page.signal });
        player = p;
        p.state.watch((state) => syncState(state), sub);
        p.onItemChange(({ index, reason }) => log(`item ${index} (${reason})`), sub);
        p.onError(({ code, reason }) => log(reason ? `error ${code} (${reason})` : `error ${code}`), sub);
        p.onInterruption(({ phase, reason }) => log(`interruption ${phase} (${reason})`), sub);

        try {
          const root = `${lx.fs.userCache}/audio-demo`;
          await lx.fs.mkdir(root, { recursive: true });
          const queue: AudioQueueItem[] = [];
          for (const track of TRACKS) {
            const path = `${root}/${track.id}.wav`;
            await lx.fs.write(path, toneWav(track.notes, 0.6), { overwrite: true });
            queue.push({ source: path, id: track.id, title: track.title });
          }
          queue.push({ source: REMOTE_TRACK, id: 'remote', title: 'Remote · T-Rex roar (MDN, CC0)' });
          await p.load(queue);

          sound = await lx.audio.loadSound(
            { bytes: toneWav([880], 0.15), type: 'audio/wav' },
            { maxVoices: 4, signal: page.signal },
          );
          page.update((d) => { d.soundReady = true; });
        } catch (error) {
          // The player and its controls stay usable without the generated tracks or the beep.
          failed('setup', error);
        }
      },
      actions: {
        async togglePlay() {
          await run('play', (p) => (p.state.get().playback === 'playing' ? p.pause() : p.play()));
        },
        async stop() {
          await run('stop', (p) => p.stop());
        },
        async previous() {
          await run('previous', (p) => p.previous());
        },
        async next() {
          await run('next', (p) => p.next());
        },
        async skipTo(params: { index: number }) {
          await run('skipTo', (p) => p.skipTo(params.index));
        },
        async seekBy(params: { deltaMs: number }) {
          await run('seek', (p) => p.seek(Math.max(0, p.state.get().positionMs + params.deltaMs)));
        },
        async cycleRate() {
          await run('setPlaybackRate', (p) => {
            const current = p.state.get().playbackRate;
            const idx = RATES.indexOf(current as (typeof RATES)[number]);
            p.setPlaybackRate(RATES[(idx + 1) % RATES.length]);
          });
        },
        async cycleRepeat() {
          await run('setRepeat', (p) => {
            const current = p.state.get().repeat;
            p.setRepeat(REPEATS[(REPEATS.indexOf(current) + 1) % REPEATS.length]);
          });
        },
        async setRepeat(params: { repeat: AudioRepeat }) {
          await run('setRepeat', (p) => p.setRepeat(params.repeat));
        },
        async toggleMute() {
          await run('setMuted', (p) => p.setMuted(!p.state.get().muted));
        },
        async setVolume(params: { volume: number }) {
          await run('setVolume', (p) => p.setVolume(params.volume));
        },
        async toggleOutput() {
          await run('setOutput', (p) =>
            p.setOutput(p.state.get().output === 'earpiece' ? 'auto' : 'earpiece'),
          );
        },
        playSound(params: { pan: number }) {
          sound?.play({ pan: params.pan });
        },
        stopSounds() {
          sound?.stopAll();
        },
      },
    };
  },
});

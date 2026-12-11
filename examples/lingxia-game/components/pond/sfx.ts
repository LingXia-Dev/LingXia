import { AudioBufferSourceNode, GainNode, OscillatorNode } from '@lingxia/view';
import type { AudioBuffer, AudioContext } from '@lingxia/view';

/** Pond's sound on one AudioContext: files decoded once, any number playing at once. */
export class Sfx {
  /** Every sound goes through it; `volume` 0 mutes. */
  readonly output: GainNode;
  /** Settles once every file is in; a file that fails is logged by name and left out. */
  readonly loaded: Promise<void>;
  private sounds = new Map<string, AudioBuffer>();

  /** `files` maps names to package paths of wav, ogg, mp3 or flac files, fetched in parallel. */
  constructor(readonly context: AudioContext, files: Record<string, string>) {
    this.output = new GainNode(context);
    this.output.connect(context.destination);
    this.loaded = Promise.all(Object.entries(files).map(([name, path]) => this.load(name, path))).then(() => {});
  }

  get volume() { return this.output.gain.value; }
  set volume(value: number) { this.output.gain.value = value; }

  /** Plays `name` from the start; one not loaded yet is skipped: a game never waits on a sound. */
  play(name: string, { volume = 1, playbackRate = 1, loop = false } = {}) {
    const buffer = this.sounds.get(name);
    if (!buffer) return null;
    const source = new AudioBufferSourceNode(this.context, { buffer, loop, playbackRate });
    const gain = new GainNode(this.context, { gain: volume });
    source.connect(gain).connect(this.output);
    source.start();
    return source;
  }

  /** A short rising blip at `frequency` Hz: synthesized, so it needs no file. */
  blip(frequency: number, { volume = 0.25, duration = 0.12 } = {}) {
    const now = this.context.currentTime;
    const tone = new OscillatorNode(this.context, { type: 'sine', frequency });
    const gain = new GainNode(this.context, { gain: 0 });
    tone.frequency.exponentialRampToValueAtTime(frequency * 1.6, now + duration);
    gain.gain.linearRampToValueAtTime(volume, now + 0.01);
    gain.gain.exponentialRampToValueAtTime(0.001, now + duration);
    tone.connect(gain).connect(this.output);
    tone.start(now);
    tone.stop(now + duration + 0.02);
  }

  private async load(name: string, path: string) {
    try {
      const response = await fetch(path);
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      this.sounds.set(name, await this.context.decodeAudioData(await response.arrayBuffer()));
    } catch (error) {
      console.warn(`Sfx: ${name} (${path}) did not load: ${error}`);
    }
  }
}

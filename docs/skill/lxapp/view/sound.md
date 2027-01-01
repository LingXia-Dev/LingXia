# View page sound

Game sound in page code. A player, a queue or music that outlives the page plays through
`lx.audio` in Logic.

- `AudioContext` (from `@lingxia/view`, also a global) mixes gain, stereo panner, panner, biquad
  filter, dynamics compressor, buffer source and oscillator nodes. A call to another node's
  factory or constructor, `OfflineAudioContext`, `@pixi/sound` and `howler` fail the build; a
  feature test (`ctx.createConvolver?.()`, `if (ctx.createConvolver)`) passes. `connect(param)`
  modulates per sample on gain, pan and oscillator frequency/detune, per 128 frames elsewhere.
  `HRTF` mixes equal-power.
- Limits: buffers hold 1 or 2 channels; `AudioContext({ sampleRate })` other than the device's throws
  `NotSupportedError`; oscillators have no `setPeriodicWave` (`type: 'custom'` throws).
- Make it once in `onContext` or an event handler (after an `await` too) and keep it (a ref or the game
  state). It is the page's: silent while the page is hidden, playing when it shows. At module
  scope it throws `InvalidStateError`. One per page: a second logs `VIEW_AUDIO`
  (`useRef(new Game())` makes one per render).
- `decodeAudioData` reads wav, ogg (Vorbis), mp3 and flac; AAC rejects `EncodingError`. Load the
  bytes with `fetch(path)`. A page holds 128 MiB decoded. One buffer source per play.
- Never await `resume()`: it waits while the page is hidden or another app has the audio.
  `navigator.audioSession.type`: `auto` (default) and `ambient` mix and obey the silent switch;
  `playback` stops other apps' audio and asks again when the page shows after losing it.
- three caches one `AudioContext` for the module's life and makes its own otherwise: call
  `THREE.AudioContext.setContext(context)` on every open, before an `AudioListener`. Importing
  `AudioContext` from `three`, or three audio without `setContext`, fails `VIEW_AUDIO`.

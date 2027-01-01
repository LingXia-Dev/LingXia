import { expect, test } from '@lingxia/test';
import { bindFixture } from '@lingxia/test/showcase/helpers/poll.js';
import { SHOWCASE_APP_ID } from '@lingxia/test/showcase/helpers/app.js';

// Output itself is not asserted: these tests observe reactive state, events, and LxError codes/reasons.

test('player lifecycle, queue, Live state, and LxError codes through lx.audio', {
  id: 'LOGIC-AUDIO-001',
  covers: [
    'lx.audio.createPlayer',
    'lx.audio.route',
    'lx.audio.route.get',
    'lx.audio.route.watch',
    'AudioPlayer.state',
    'AudioPlayer.load',
    'AudioPlayer.play',
    'AudioPlayer.pause',
    'AudioPlayer.stop',
    'AudioPlayer.seek',
    'AudioPlayer.next',
    'AudioPlayer.previous',
    'AudioPlayer.skipTo',
    'AudioPlayer.setVolume',
    'AudioPlayer.setMuted',
    'AudioPlayer.setPlaybackRate',
    'AudioPlayer.setRepeat',
    'AudioPlayer.setOutput',
    'AudioPlayer.onItemChange',
    'AudioPlayer.onError',
    'AudioPlayer.dispose',
  ],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app, namespace } = bindFixture(t, 'LOGIC-AUDIO-001');
  const result = await app.logic.eval(async ({ lx }, namespace) => {
    if (!lx.supports('audio')) return { supported: false } as const;
    const wait = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
    const root = `${lx.fs.userCache}/${namespace}`;
    await lx.fs.mkdir(root, { recursive: true });
    const tone = `${root}/tone.wav`;
    const rate = 8000;
    const samples = rate;
    const wav = new Uint8Array(44 + samples * 2);
    const view = new DataView(wav.buffer);
    const ascii = (offset: number, text: string) => {
      for (let i = 0; i < text.length; i++) view.setUint8(offset + i, text.charCodeAt(i));
    };
    ascii(0, 'RIFF'); view.setUint32(4, 36 + samples * 2, true); ascii(8, 'WAVE'); ascii(12, 'fmt ');
    view.setUint32(16, 16, true); view.setUint16(20, 1, true); view.setUint16(22, 1, true);
    view.setUint32(24, rate, true); view.setUint32(28, rate * 2, true); view.setUint16(32, 2, true);
    view.setUint16(34, 16, true); ascii(36, 'data'); view.setUint32(40, samples * 2, true);
    for (let i = 0; i < samples; i++) {
      view.setInt16(44 + i * 2, Math.round(Math.sin((i / rate) * 2 * Math.PI * 440) * 3000), true);
    }
    await lx.fs.write(tone, wav, { overwrite: true });
    const garbage = `${root}/garbage.mp3`;
    await lx.fs.write(garbage, 'not audio at all', { overwrite: true });

    const failure = (error: unknown) => {
      const e = error as { code?: string; reason?: string };
      return [e.code ?? null, e.reason ?? null] as const;
    };
    const out: Record<string, unknown> = { supported: true };
    const routes: string[] = [];
    const unwatch = lx.audio.route.watch((route) => routes.push(route.output));
    out.firstRouteSync = routes.length === 1;
    unwatch();
    out.route = lx.audio.route.get().output;

    const ac = new AbortController();
    const player = lx.audio.createPlayer({ timeUpdateIntervalMs: 100 });
    const playbacks: string[] = [];
    const items: string[] = [];
    const errors: Array<readonly [string | null, string | null]> = [];
    // Position ticks: `state` delivers a moving position while playing, with no transition.
    let ticks = 0;
    let lastPlayingPosition = -1;
    const offState = player.state.watch((s) => {
      if (playbacks[playbacks.length - 1] !== s.playback) playbacks.push(s.playback);
      if (s.playback === 'playing' && lastPlayingPosition >= 0 && s.positionMs > lastPlayingPosition) ticks++;
      lastPlayingPosition = s.playback === 'playing' ? s.positionMs : -1;
    });
    player.onItemChange((e) => items.push(`${e.index}:${e.reason}:${e.item.id ?? ''}`), { signal: ac.signal });
    player.onError((e) => errors.push([e.code, e.reason ?? null]), { signal: ac.signal });

    try {
      out.idle = player.state.get().playback;
      try {
        out.loaded = (await player.load(tone)) === undefined;
      } catch (error) {
        if ((error as { code?: string })?.code === 'E_NOT_SUPPORTED') {
          return { supported: false, reason: 'host audio playback unavailable (E_NOT_SUPPORTED)' } as const;
        }
        throw error;
      }
      out.afterLoad = player.state.get().playback;
      out.loadedDuration = typeof player.state.get().durationMs;
      await player.play();
      out.afterPlay = player.state.get().playback;
      await wait(400);
      out.advanced = player.state.get().positionMs > 0;
      await player.pause();
      await player.seek(200);
      const afterSeek = player.state.get();
      out.afterSeek = [afterSeek.playback, Math.abs(afterSeek.positionMs - 200) < 60, afterSeek.seeking];
      player.setVolume(0.4);
      player.setMuted(true);
      player.setPlaybackRate(1.5);
      const configured = player.state.get();
      out.settings = [configured.volume, configured.muted, configured.playbackRate];
      player.setPlaybackRate(1);
      player.setMuted(false);
      await player.stop();
      const stopped = player.state.get();
      out.afterStop = [stopped.playback, stopped.positionMs];

      // A load replaced by a later one rejects E_ABORT. Handle it at once: it rejects while the
      // later load is awaited, and a rejection without a handler then is an unhandled failure.
      const replaced = player.load(tone).then(() => 'resolved', failure);
      await player.load(
        [{ id: 'a', title: 'Tone A', source: tone }, { id: 'b', source: { url: tone } }],
        { autoplay: true },
      );
      out.replaced = await replaced;
      const queued = player.state.get();
      out.queue = [queued.queue.length, queued.item?.title ?? null];
      // Two one-second items; a host may take a while to prepare the second.
      for (let deadline = Date.now() + 8_000; player.state.get().playback !== 'ended' && Date.now() < deadline;) {
        await wait(100);
      }
      const queueEnd = player.state.get();
      out.queueEnd = [queueEnd.playback, queueEnd.index];
      await player.skipTo(1);
      await player.previous();
      out.afterPrevious = player.state.get().index;
      await player.next();
      out.afterNext = player.state.get().index;
      out.nextBeyondEnd = await player.next().then(() => 'resolved', failure);
      player.setRepeat('all');
      out.wrapNext = await player.next().then(() => player.state.get().index, failure);
      out.earpiece = lx.supports('audio.output.earpiece')
        ? 'supported'
        : await player.setOutput('earpiece').then(() => 'resolved', failure);
    } finally {
      player.dispose();
      offState();
      ac.abort();
    }
    out.disposed = await player.play().then(() => 'resolved', failure);
    out.disposedSetter = (() => {
      try { player.setVolume(1); return 'set'; } catch (error) { return failure(error); }
    })();

    // Repeat 'one' restarts the item in place: the position wraps, still playing.
    const looping = lx.audio.createPlayer({ repeat: 'one', timeUpdateIntervalMs: 100 });
    let loops = 0;
    let lastPosition = 0;
    looping.state.watch((s) => {
      if (s.playback === 'playing' && s.positionMs + 300 < lastPosition) loops++;
      lastPosition = s.positionMs;
    });
    try {
      await looping.load(tone, { autoplay: true });
      for (let waited = 0; loops < 2 && waited < 6_000; waited += 100) await wait(100);
      out.repeatOne = [loops >= 2, looping.state.get().playback];
    } finally {
      looping.dispose();
    }
    out.playbacks = playbacks;
    out.items = items;
    out.ticks = ticks;

    out.idlePlay = await lx.audio.createPlayer().play().then(() => 'resolved', failure);
    out.relative = await lx.audio.createPlayer().load('relative.wav').then(() => 'resolved', failure);
    out.missing = await lx.audio.createPlayer()
      .load(`${root}/missing.wav`).then(() => 'resolved', failure);
    const broken = lx.audio.createPlayer();
    const brokenErrors: Array<readonly [string, string | null]> = [];
    broken.onError((e) => brokenErrors.push([e.code, e.reason ?? null]));
    out.garbage = await broken.load(garbage).then(() => broken.state.get().playback, failure);
    const brokenErr = broken.state.get().error;
    out.garbageState = brokenErr ? [brokenErr.code, brokenErr.reason ?? null] : null;
    out.brokenErrors = brokenErrors;
    broken.dispose();
    await lx.fs.remove(root, { recursive: true }).catch(() => {});
    return out;
  }, namespace);

  if (!result.supported) t.skip("lx.supports('audio') is false on this host");
  const r = result as Record<string, unknown>;
  expect(r.firstRouteSync).toBe(true);
  expect(typeof r.route).toBe('string');
  expect(r.idle).toBe('idle');
  expect(r.loaded).toBe(true);
  expect(r.loadedDuration).toBe('number');
  expect(r.afterLoad).toBe('paused');
  expect(r.afterPlay).toBe('playing');
  expect(r.advanced).toBe(true);
  expect(r.afterSeek).toEqual(['paused', true, false]);
  expect(r.settings).toEqual([0.4, true, 1.5]);
  expect(r.afterStop).toEqual(['stopped', 0]);
  expect(r.replaced).toEqual(['E_ABORT', null]);
  expect(r.queue).toEqual([2, 'Tone A']);
  expect(r.queueEnd).toEqual(['ended', 1]);
  expect(r.afterPrevious).toBe(0);
  expect(r.afterNext).toBe(1);
  expect(r.nextBeyondEnd).toEqual(['E_INVALID_ARG', null]);
  expect(r.wrapNext).toBe(0);
  if (r.earpiece !== 'supported') expect(r.earpiece).toEqual(['E_NOT_SUPPORTED', 'audioOutputUnsupported']);
  expect(r.disposed).toEqual(['E_INVALID_STATE', 'audioDisposed']);
  expect(r.disposedSetter).toEqual(['E_INVALID_STATE', 'audioDisposed']);
  expect(r.repeatOne).toEqual([true, 'playing']);
  const playbacks = r.playbacks as string[];
  for (const state of ['idle', 'loading', 'paused', 'playing', 'stopped', 'ended', 'disposed']) {
    expect(playbacks.includes(state)).toBe(true);
  }
  const items = r.items as string[];
  for (const item of ['0:load:', '0:load:a', '1:auto:b', '1:skip:b']) {
    expect(items.includes(item)).toBe(true);
  }
  expect(r.ticks as number).toBeGreaterThan(0);
  expect(r.idlePlay).toEqual(['E_INVALID_STATE', 'audioNotLoaded']);
  expect(r.relative).toEqual(['E_INVALID_ARG', null]);
  expect(r.missing).toEqual(['E_NOT_FOUND', null]);
  expect(r.garbage).toEqual(['E_NOT_SUPPORTED', 'audioFormatUnsupported']);
  expect(r.garbageState).toEqual(['E_NOT_SUPPORTED', 'audioFormatUnsupported']);
  expect(r.brokenErrors).toEqual([['E_NOT_SUPPORTED', 'audioFormatUnsupported']]);
});

test('exclusive focus, mix participants, and polyphonic sounds', {
  id: 'LOGIC-AUDIO-002',
  covers: [
    'lx.audio.loadSound',
    'AudioPlayer.onInterruption',
    'Sound.play',
    'Sound.stopAll',
    'Sound.dispose',
    'Sound.durationMs',
    'SoundVoice.stop',
    'SoundVoice.ended',
  ],
  app: SHOWCASE_APP_ID,
}, async (t) => {
  const { app, namespace } = bindFixture(t, 'LOGIC-AUDIO-002');
  const result = await app.logic.eval(async ({ lx }, namespace) => {
    if (!lx.supports('audio')) return { supported: false } as const;
    const wait = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
    const root = `${lx.fs.userCache}/${namespace}`;
    await lx.fs.mkdir(root, { recursive: true });
    const rate = 8000;
    const samples = rate * 3;
    const wav = new Uint8Array(44 + samples * 2);
    const view = new DataView(wav.buffer);
    const ascii = (offset: number, text: string) => {
      for (let i = 0; i < text.length; i++) view.setUint8(offset + i, text.charCodeAt(i));
    };
    ascii(0, 'RIFF'); view.setUint32(4, 36 + samples * 2, true); ascii(8, 'WAVE'); ascii(12, 'fmt ');
    view.setUint32(16, 16, true); view.setUint16(20, 1, true); view.setUint16(22, 1, true);
    view.setUint32(24, rate, true); view.setUint32(28, rate * 2, true); view.setUint16(32, 2, true);
    view.setUint16(34, 16, true); ascii(36, 'data'); view.setUint32(40, samples * 2, true);
    for (let i = 0; i < samples; i++) {
      view.setInt16(44 + i * 2, Math.round(Math.sin((i / rate) * 2 * Math.PI * 330) * 2000), true);
    }
    const tone = `${root}/long.wav`;
    await lx.fs.write(tone, wav, { overwrite: true });

    const failure = (error: unknown) => {
      const e = error as { code?: string; reason?: string };
      return [e.code ?? null, e.reason ?? null] as const;
    };
    const out: Record<string, unknown> = { supported: true };
    const first = lx.audio.createPlayer();
    const second = lx.audio.createPlayer();
    const ambient = lx.audio.createPlayer({ focus: 'mix' });
    const interruptions: string[] = [];
    first.onInterruption((e) => interruptions.push(`${e.phase}:${e.reason}:${e.shouldResume}`));
    try {
      try {
        await Promise.all([first.load(tone), second.load(tone), ambient.load(tone)]);
      } catch (error) {
        if ((error as { code?: string })?.code === 'E_NOT_SUPPORTED') {
          return { supported: false, reason: 'host audio playback unavailable (E_NOT_SUPPORTED)' } as const;
        }
        throw error;
      }
      await first.play();
      await ambient.play();
      await second.play();
      await wait(200);
      out.focus = [
        first.state.get().playback,
        second.state.get().playback,
        ambient.state.get().playback,
      ];
      out.interruptions = interruptions;
    } finally {
      first.dispose();
      second.dispose();
      ambient.dispose();
    }

    const sound = await lx.audio.loadSound(
      { bytes: wav.slice(0, 44 + rate * 2), type: 'audio/wav' },
      { maxVoices: 2 },
    );
    out.soundDuration = sound.durationMs;
    const started = Date.now();
    await sound.play({ volume: 0.5, pan: -1 }).ended;
    out.voiceMs = Date.now() - started;
    const looping = sound.play({ loop: true });
    looping.stop();
    await looping.ended;
    const a = sound.play({ loop: true });
    const b = sound.play({ loop: true });
    const c = sound.play({ loop: true });
    await a.ended;
    out.stolen = true;
    sound.stopAll();
    await Promise.all([b.ended, c.ended]);
    sound.dispose();
    out.afterDispose = (() => {
      try { sound.play(); return 'played'; } catch (error) {
        return failure(error);
      }
    })();
    out.exclusiveSound = await lx.audio
      .loadSound(tone, { focus: 'exclusive' as never })
      .then(() => 'resolved', failure);
    const preAborted = new AbortController();
    preAborted.abort();
    out.abortedSound = await lx.audio
      .loadSound(tone, { signal: preAborted.signal })
      .then(() => 'resolved', failure);
    await lx.fs.remove(root, { recursive: true }).catch(() => {});
    return out;
  }, namespace);

  if (!result.supported) t.skip("lx.supports('audio') is false on this host");
  const r = result as Record<string, unknown>;
  expect(r.focus).toEqual(['paused', 'playing', 'playing']);
  expect(r.interruptions).toEqual(['began:focusTaken:false']);
  expect(r.soundDuration as number).toBeGreaterThan(900);
  expect(r.voiceMs as number).toBeGreaterThan(500);
  expect(r.stolen).toBe(true);
  expect(r.afterDispose).toEqual(['E_INVALID_STATE', 'audioDisposed']);
  expect(r.exclusiveSound).toEqual(['E_INVALID_ARG', null]);
  expect(r.abortedSound).toEqual(['E_ABORT', null]);
});

test('a pre-aborted lx.audio.record never opens a resource', {
  id: 'LOGIC-RECORD-ABORT-001',
  covers: ['lx.audio.record'],
  app: SHOWCASE_APP_ID,
}, async t => {
  const { app } = bindFixture(t, 'LOGIC-RECORD-ABORT-001');
  const result = await app.logic.eval(async ({ lx }) => {
    if (!lx.supports('audio.record')) return null;
    const controller = new AbortController();
    controller.abort();
    const recording = lx.audio.record({ signal: controller.signal });
    const phase = recording.state.get().phase;
    const code = await recording.result.then(
      () => 'unexpected success',
      (error: unknown) => (error as { code: string }).code,
    );
    return { phase, code };
  });
  if (!result) return t.skip("lx.supports('audio.record') is false on this host");
  expect(result).toEqual({ phase: 'ended', code: 'E_ABORT' });
});

test('a recording is a WAV file of the samples its chunks carried', {
  id: 'LOGIC-RECORD-CLIP-001',
  covers: ['lx.audio.record'],
  app: SHOWCASE_APP_ID,
}, async t => {
  const { app } = bindFixture(t, 'LOGIC-RECORD-CLIP-001');
  const result = await app.logic.eval(async ({ lx }) => {
    if (!lx.supports('audio.record') || !lx.supports('device.permission.microphone')
      || await lx.device.permission.get('microphone') !== 'granted') return null;
    const clips = [];
    for (const sampleRate of [16000, 24000] as const) {
      const recording = lx.audio.record({ sampleRate, maxDurationMs: 10_000 });
      const states: { phase: string; durationMs: number; level: number }[] = [];
      recording.state.watch(state => {
        states.push({ ...state });
        if (state.durationMs >= 1000) recording.stop();
      });
      const clip = await recording.result;
      // Read late, and still from the first sample.
      const sizes: number[] = [];
      const samples = new Uint8Array(clip.size - 44);
      let offset = 0;
      for await (const chunk of recording.chunks) {
        sizes.push(chunk.length);
        samples.set(chunk, offset);
        offset += chunk.length;
      }
      const file = await lx.fs.file(clip.path).bytes();
      const view = new DataView(file.buffer, file.byteOffset);
      const ascii = (at: number) => String.fromCharCode(...file.subarray(at, at + 4));
      clips.push({
        clip, states, sizes, offset,
        fileSize: file.length,
        tags: [ascii(0), ascii(8), ascii(12), ascii(36)],
        riffSize: view.getUint32(4, true),
        format: [view.getUint16(20, true), view.getUint16(22, true), view.getUint32(24, true), view.getUint16(34, true)],
        dataSize: view.getUint32(40, true),
        same: samples.every((byte, index) => byte === file[44 + index]),
      });
    }
    return clips;
  });
  if (!result) return t.skip('the microphone permission is not granted on this host');
  for (const { clip, states, sizes, ...file } of result) {
    expect(clip.endedBy).toBe('stop');
    expect(clip.type).toBe('audio/wav');
    expect(file.tags).toEqual(['RIFF', 'WAVE', 'fmt ', 'data']);
    expect(file.format).toEqual([1, 1, clip.sampleRate, 16]);
    expect(file.fileSize).toBe(clip.size);
    expect(file.riffSize).toBe(clip.size - 8);
    expect(file.dataSize).toBe(clip.size - 44);
    expect(file.offset).toBe(clip.size - 44);
    expect(file.same).toBe(true);
    expect(clip.durationMs).toBeGreaterThan(999);
    const hundredMs = clip.sampleRate / 5;
    expect(sizes.slice(0, -1).every(size => size === hundredMs)).toBe(true);
    expect(sizes[sizes.length - 1]).toBeLessThanOrEqual(hundredMs);

    expect(states[0]).toEqual({ phase: 'opening', durationMs: 0, level: 0 });
    expect(states[states.length - 1]).toEqual({ phase: 'ended', durationMs: clip.durationMs, level: 0 });
    // One every 50 ms of sound, a few merged on a busy device.
    expect(states.filter(state => state.phase === 'recording').length).toBeGreaterThan(12);
    expect(states.every(state => state.level >= 0 && state.level <= 1)).toBe(true);
  }
});

test('a live recording refuses another, an ending one hands over the microphone', {
  id: 'LOGIC-RECORD-TURN-001',
  covers: ['lx.audio.record'],
  app: SHOWCASE_APP_ID,
}, async t => {
  const { app } = bindFixture(t, 'LOGIC-RECORD-TURN-001');
  const result = await app.logic.eval(async ({ lx }) => {
    if (!lx.supports('audio.record') || !lx.supports('device.permission.microphone')
      || await lx.device.permission.get('microphone') !== 'granted') return null;
    type Recording = ReturnType<typeof lx.audio.record>;
    const heard = (recording: Recording) => new Promise<void>((resolve, reject) => {
      recording.result.catch(reject);
      recording.state.watch(state => { if (state.durationMs > 0) resolve(); });
    });
    const outcome = (recording: Recording) => recording.result.then(
      clip => clip.endedBy as string,
      (error: unknown) => {
        const { code, reason } = error as { code: string; reason?: string };
        return reason ? `${code}:${reason}` : code;
      },
    );
    const first = lx.audio.record();
    await heard(first);
    const refused = await outcome(lx.audio.record());
    first.cancel();
    const second = lx.audio.record();
    await heard(second);
    second.stop();
    const third = lx.audio.record({ maxDurationMs: 200 });
    const ended = await Promise.all([outcome(first), outcome(second), outcome(third)]);
    // Given up before it opens.
    const fourth = lx.audio.record();
    fourth.stop();
    return [refused, ...ended, await outcome(fourth)];
  });
  if (!result) return t.skip('the microphone permission is not granted on this host');
  expect(result).toEqual(['E_INVALID_STATE:microphoneInUse', 'E_ABORT', 'stop', 'maxDuration', 'E_ABORT']);
});

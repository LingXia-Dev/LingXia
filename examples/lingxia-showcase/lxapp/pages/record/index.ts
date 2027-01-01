import { definePage, isLxError, lx, type AudioClip, type AudioPlayer, type AudioPlayerState, type AudioRecording } from '@lingxia/logic';
import { native } from '@lingxia/native';
import { languages } from './languages';
import { recognize, type Settings } from './speech';

type Playback = Pick<AudioPlayerState, 'playback' | 'buffering' | 'positionMs' | 'durationMs'>;

export default definePage({
  data: {
    supported: false, opening: false, recording: false, working: false,
    durationMs: 0, levels: Array<number>(40).fill(0), size: 0, clipRate: 0,
    audio: null as Playback | null,
    asrFailed: false, denied: false, failed: false,
    language: 'zh', installed: false, downloading: false, progress: 0, downloadBytes: 0, modelError: false,
    text: '', partial: '', results: [] as {engine:string; text:string; elapsed:number; first:number}[],
  },
  setup(page) {
    let player: AudioPlayer | undefined;
    let active: AudioRecording | undefined;
    let clip: AudioClip | undefined;
    let job: AbortController | undefined;
    let download: AbortController | undefined;
    const names = {tiny:'TinyASR', openai:'OpenAI', qwen:'Qwen', deepseek:'DeepSeek'};

    function cancelJob() { job?.abort(); }

    let asked = '';
    let missing: {url:string; bytes:number}[] = [];

    // The language and its pack's state change in one step, so the page never shows one without the other.
    async function status(language: string) {
      asked = language;
      const pack = await native.speech.status({language}).catch(() => undefined);
      if (language !== asked) return;
      missing = pack?.missing ?? [];
      page.set({language, installed:pack?.installed ?? false, modelError:!pack,
        downloadBytes:missing.reduce((sum, file) => sum + file.bytes, 0)});
    }

    async function run(settings: Settings, source: AudioClip | AudioRecording) {
      const controller = new AbortController();
      job = controller;
      const signal = AbortSignal.any([controller.signal, page.signal, AbortSignal.timeout(125000)]);
      const start = Date.now();
      let first = 0, final = '';
      const language = page.data.language;
      page.set({working:true, text:'', partial:'', asrFailed:false});
      try {
        await recognize(settings, language, source, signal, (text,partial) => {
          if (signal.aborted) return;
          if (!first && (text || partial)) first = Math.max(1, Date.now() - start);
          final = text;
          page.set({text, partial});
        });
        if (!signal.aborted) {
          const engine = names[settings.engine] + (settings.engine === 'tiny' ? ' · ' + (languages.find(item => item.value === language)?.label ?? language) : '');
          page.update(d => {
            d.results = [{engine, text:final, first, elapsed:Date.now()-start}, ...d.results].slice(0, 8);
            d.text = d.partial = '';
          });
        }
      } catch {
        if (!controller.signal.aborted && !page.signal.aborted) page.set({asrFailed:true});
      } finally {
        job = undefined;
        page.set({working:false, partial:''});
      }
    }

    /** Loads the clip at once, so Play starts without a wait. */
    async function ready(next: AudioClip) {
      if (!player) {
        player = lx.audio.createPlayer({signal:page.signal});
        player.state.watch(({playback, buffering, positionMs, durationMs}) => {
          if (clip) page.set({audio:{playback, buffering, positionMs, durationMs}});
        }, {signal:page.signal});
      }
      await player.load(next.path).catch(error => console.error('recording playback', error));
    }

    return {
      onLoad() {
        page.set({supported:lx.supports('audio.record')});
        void status(page.data.language);
      },
      actions: {
        language({language}:{language:string}) { return status(language); },
        async install() {
          if (download || active || job) return;
          const language = page.data.language;
          download = new AbortController();
          const signal = AbortSignal.any([download.signal,page.signal]);
          page.set({downloading:true, progress:0, modelError:false});
          const files: string[] = [];
          try {
            const total = page.data.downloadBytes;
            let done = 0;
            for (const {url, bytes} of missing) {
              const task = lx.network.download(url, {signal});
              for await (const {loaded} of task) {
                const progress = Math.floor(100 * (done + loaded) / total);
                if (progress !== page.data.progress) page.set({progress});
              }
              files.push((await task.result).path);
              done += bytes;
            }
            await native.speech.install({language, files});
            await status(language);
          } catch (error) {
            await status(language);
            if (!signal.aborted) {
              console.error('speech model', error);
              page.set({modelError:true});
            }
          } finally {
            download = undefined;
            page.set({downloading:false});
          }
        },
        cancelDownload() { download?.abort(); },
        async remove() {
          if (download || active || job) return;
          const language = page.data.language;
          try { await native.speech.remove({language}); await status(language); }
          catch { page.set({modelError:true}); }
        },
        async start({rate, asr}: {rate: 16000 | 24000; asr?: Settings}) {
          if (active || job || download) return;
          clip = undefined;
          page.set({failed:false, denied:false, asrFailed:false, size:0, durationMs:0, audio:null,
            levels:Array<number>(40).fill(0), results:[], text:'', partial:''});
          void player?.stop();
          const session = lx.audio.record({sampleRate:rate, signal:page.signal});
          active = session;
          session.state.watch(({phase,durationMs,level}) => page.update(d => {
            d.opening = phase === 'opening';
            d.recording = phase === 'recording';
            d.durationMs = durationMs;
            if (phase === 'recording') d.levels = [...d.levels.slice(1),level];
          }));
          if (asr?.live) void run(asr, session);
          try {
            const result = await session.result;
            clip = result;
            page.set({size:result.size, clipRate:result.sampleRate, durationMs:result.durationMs});
            if (asr && !asr.live) void run(asr, result);
            void ready(result);
          } catch (error) {
            cancelJob();
            const denied = isLxError(error, 'E_PERMISSION_DENIED');
            page.set({denied, failed:!denied && !isLxError(error,'E_ABORT'), asrFailed:false});
          } finally {
            active = undefined;
          }
        },
        openSettings() { return lx.device.permission.openSettings('microphone'); },
        retry(settings: Settings) {
          if (clip && !active && !job && !download) return run(settings,clip);
        },
        stop() { active?.stop(); },
        cancel() { active?.cancel(); job?.abort(); page.set({text:'',partial:''}); },
        copy({text}:{text:string}) { return lx.clipboard.writeText(text); },
        play() { return player?.play(); },
        pause() { return player?.pause(); },
      },
    };
  },
});

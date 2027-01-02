import { lx, type AudioClip, type AudioRecording } from '@lingxia/logic';
import { native } from '@lingxia/native';

export type Engine = 'tiny' | 'openai' | 'qwen' | 'deepseek';
export type Settings = { engine: Engine; live: boolean; apiKey: string };
type Update = (text: string, partial: string) => void;

async function* filePackets(clip: AudioClip) {
  const wav = await lx.fs.file(clip.path).bytes();
  if (wav.byteLength !== clip.size) throw Error('Incomplete WAV');
  // Only the recorder's own canonical WAV files reach this page.
  for (let i = 44; i < wav.length; i += 3200) yield wav.subarray(i, i + 3200);
}

async function local(language: string, packets: AsyncIterable<Uint8Array>, signal: AbortSignal, update: Update) {
  const channel = await native.speech.listen({language});
  const close = () => channel.close();
  let ack: (() => void) | undefined;
  let lost = false, done = false;
  channel.onData(event => {
    done = event.done;
    update(event.text, event.partial);
    ack?.();
  });
  void channel.closed.then(() => { lost = true; ack?.(); });
  signal.addEventListener('abort', close);
  async function send(samples: number[]) {
    if (signal.aborted || lost) throw Error('Speech session closed');
    await new Promise<void>(resolve => {
      ack = resolve;
      channel.send({samples});
    });
    ack = undefined;
    if (lost && !done) throw Error('Speech engine interrupted');
  }
  try {
    for await (const packet of packets) {
      const bytes = new DataView(packet.buffer, packet.byteOffset, packet.byteLength);
      const samples = new Array<number>(packet.byteLength / 2);
      for (let i = 0; i < samples.length; i++) samples[i] = bytes.getInt16(i * 2, true);
      await send(samples);
    }
    await send([]);
    if (!done) throw Error('Missing transcript');
  } finally {
    signal.removeEventListener('abort', close);
    close();
  }
}

function base64(bytes: Uint8Array) {
  let binary = '';
  for (let i = 0; i < bytes.length; i += 8192) {
    binary += String.fromCharCode(...bytes.subarray(i, i + 8192));
  }
  return btoa(binary);
}

type Provider = 'openai' | 'qwen' | 'deepseek';

async function transcribeFile(provider: Provider, key: string, clip: AudioClip, signal: AbortSignal) {
  const wav = await lx.fs.file(clip.path).bytes();
  if (wav.length !== clip.size) throw Error('Incomplete WAV');
  const headers: Record<string, string> = {Authorization: 'Bearer ' + key};
  let url: string;
  let body: FormData | string;
  if (provider === 'qwen') {
    url = 'https://dashscope.aliyuncs.com/compatible-mode/v1/chat/completions';
    headers['Content-Type'] = 'application/json';
    const data = 'data:audio/wav;base64,' + base64(wav);
    body = JSON.stringify({model:'qwen3-asr-flash', messages:[{role:'user',
      content:[{type:'input_audio', input_audio:{data}}]}]});
  } else {
    url = provider === 'openai' ? 'https://api.openai.com/v1/audio/transcriptions'
      : 'https://api.deepseek.com/v1/tools/asr';
    body = new FormData();
    body.append('file', new Blob([wav], {type:'audio/wav'}), 'speech.wav');
    if (provider === 'openai') body.append('model', 'gpt-transcribe');
  }
  const res = await fetch(url, {method:'POST', headers, body, redirect:'error', signal});
  if (!res.ok) throw Error('Transcription failed');
  const result = await res.json() as {text?:string; choices?:{message?:{content?:string}}[]};
  const text = provider === 'qwen' ? result.choices?.[0]?.message?.content : result.text;
  if (typeof text !== 'string') throw Error('Invalid transcript');
  return text;
}

async function stream(provider: 'openai' | 'qwen', key: string, recording: AudioRecording,
  signal: AbortSignal, update: Update) {
  const openai = provider === 'openai';
  const address = openai ? 'wss://api.openai.com/v1/realtime?intent=transcription'
    : 'wss://dashscope.aliyuncs.com/api-ws/v1/realtime?model=qwen3-asr-flash-realtime';
  const socket = await lx.network.webSocket(address, {headers:{Authorization:'Bearer ' + key}, signal});
  const emit = (type: string, fields = {}) => socket.send(JSON.stringify({event_id:crypto.randomUUID(), type, ...fields}));
  let ended = false, partial = '', committed = '', ready = false;
  try {
    const session = openai ? {type:'transcription', audio:{input:{format:{type:'audio/pcm',rate:24000},
      transcription:{model:'gpt-live-transcribe'}, turn_detection:null}}}
      : {modalities:['text'], input_audio_format:'pcm', sample_rate:16000, turn_detection:null};
    await emit('session.update', {session});
    async function upload() {
      for await (const packet of recording.chunks) {
        await emit('input_audio_buffer.append', {audio:base64(packet)});
      }
      ended = true;
      await emit('input_audio_buffer.commit');
    }
    for await (const msg of socket.messages) {
      if (typeof msg !== 'string') continue;
      const e = JSON.parse(msg);
      switch (e.type) {
        case 'error':
        case 'conversation.item.input_audio_transcription.failed': throw Error('Transcription failed');
        case 'session.updated':
          if (!ready) {
            ready = true;
            void upload().catch(() => socket.close());
          }
          break;
        case 'input_audio_buffer.committed': committed = e.item_id; break;
        case 'conversation.item.input_audio_transcription.delta':
          partial += e.delta;
          update('', partial);
          break;
        case 'conversation.item.input_audio_transcription.text':
          partial = (e.text || '') + (e.stash || '');
          update('', partial);
          break;
        case 'conversation.item.input_audio_transcription.completed':
          if (!ended || (committed && committed !== e.item_id) || typeof e.transcript !== 'string')
            throw Error('Invalid transcript');
          update(e.transcript, '');
          if (!openai) await emit('session.finish').catch(() => {});
          return;
      }
    }
    throw Error('Missing transcript');
  } finally {
    socket.close();
  }
}

export async function recognize(settings: Settings, language: string, source: AudioClip | AudioRecording,
  signal: AbortSignal, update: Update) {
  const {engine, apiKey} = settings;
  if (engine === 'tiny') {
    if (source.sampleRate !== 16000) throw Error('TinyASR needs 16 kHz');
    return local(language, 'chunks' in source ? source.chunks : filePackets(source), signal, update);
  }
  const key = apiKey.trim();
  if (!key) throw Error('API key required');
  if ('chunks' in source) {
    if (engine === 'deepseek') throw Error('File only');
    return stream(engine, key, source, signal, update);
  }
  update(await transcribeFile(engine, key, source, signal), '');
}

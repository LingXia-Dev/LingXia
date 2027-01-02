import { languages } from '../../lxapp/pages/record/languages.ts';
import { readFileSync } from 'node:fs';
import { stripTypeScriptTypes } from 'node:module';
import test from 'node:test';
import assert from 'node:assert/strict';

// Exercise the page adapter with the same acknowledgement ordering as the native channel.
function adapter(lx, native, fetch) {
  const src = readFileSync(new URL('../../lxapp/pages/record/speech.ts', import.meta.url), 'utf8');
  const js = stripTypeScriptTypes(src).replace(/^import .*$/gm, '').replace('export async function','async function');
  return Function('lx', 'native', 'fetch', js + '\nreturn recognize;')(lx, native, fetch);
}

for (const live of [true,false]) {
  test('offline ' + (live ? 'stream' : 'WAV') + ' uses mono signed PCM and acknowledges the tail', async () => {
    const raw = Uint8Array.of(0,128,255,127,255,255);
    const packets = [];
    let notify;
    const closed = Promise.withResolvers();
    const recognize = adapter({fs:{file:() => ({bytes:async () => Uint8Array.of(...Array(44).fill(0), ...raw)})}},
      {speech:{listen:async () => ({
        closed:closed.promise, close:closed.resolve, onData(fn){notify=fn;},
        send({samples}){
          packets.push(samples);
          const done = samples.length === 0;
          queueMicrotask(() => notify({text:done?'你好':'', partial:done?'':'你', done}));
        },
      })}});
    const clip = live ? {chunks:[raw]} : {size:50,path:'lx://temp/sample.wav'};
    const events = [];
    await recognize({engine:'tiny'},'zh',{sampleRate:16000,...clip},new AbortController().signal,
      (...args) => events.push(args));
    assert.deepEqual(packets,[[-32768,32767,-1],[]]);
    assert.deepEqual(events,[['','你'],['你好','']]);
  });
}

for (const [engine,host] of Object.entries({openai:'api.openai.com',qwen:'dashscope.aliyuncs.com',deepseek:'api.deepseek.com'})) {
  test(engine + ' sends the WAV directly with a bearer key and refuses redirects', async () => {
    const audio = Buffer.from('sample');
    const recognize = adapter({fs:{file:()=>({bytes:async()=>audio})}}, {}, async (url,init) => {
      assert.equal(new URL(url).origin, 'https://' + host);
      assert.equal(init.headers.Authorization,'Bearer fixture');
      assert.equal(init.redirect,'error');
      if (engine === 'qwen') {
        assert.equal(JSON.parse(init.body).messages[0].content[0].input_audio.data,
          'data:audio/wav;base64,' + audio.toString('base64'));
      } else {
        assert.equal(await init.body.get('file').text(),'sample');
        assert.equal(init.body.get('model'),engine === 'openai' ? 'gpt-transcribe' : null);
      }
      return Response.json(engine === 'qwen' ? {choices:[{message:{content:'你好'}}]} : {text:'你好'});
    });
    let text;
    await recognize({engine,apiKey:'fixture'},'en',{size:6},new AbortController().signal,t=>{text=t;});
    assert.equal(text,'你好');
  });
  if (engine === 'deepseek') continue;
  test(engine + ' streams directly and waits for a matching final transcript', async () => {
    const sent = [], events = [];
    const committed = Promise.withResolvers();
    const recognize = adapter({network:{webSocket:async (url,options) => {
      assert.equal(new URL(url).origin, 'wss://' + host);
      assert.equal(options.headers.Authorization,'Bearer fixture');
      return {
        messages:(async function*(){
          yield JSON.stringify({type:'session.updated'});
          await committed.promise;
          yield JSON.stringify({type:'input_audio_buffer.committed',item_id:'1'});
          yield JSON.stringify({type:'conversation.item.input_audio_transcription.completed',item_id:'1',transcript:'ok'});
        })(),
        async send(raw){
          const e = JSON.parse(raw);
          sent.push(e);
          if (e.type === 'input_audio_buffer.commit') committed.resolve();
        },
        close(){},
      };
    }}});
    await recognize({engine,apiKey:'fixture'},'en',{chunks:[Uint8Array.of(0,255)]},
      new AbortController().signal,t=>events.push(t));
    assert.equal(sent[1].audio,'AP8=');
    assert.deepEqual(events,['ok']);
  });
}

test('every selectable language maps to its pinned native model', () => {
  const rust = readFileSync(new URL('../../native/speech/src/models.rs', import.meta.url), 'utf8');
  const packs = [...rust.matchAll(/&\[\s*("[^\]]+)\],\s*Pack\s*\{/g)];
  const choices = packs.flatMap(([,list]) => {
    const codes = [...list.matchAll(/"([^"]+)"/g)].map(m => m[1]);
    return codes.map(code => [code === 'zh-Hans' ? 'zh' : code, codes[0]]);
  });
  assert.equal(packs.length,37);
  assert.equal(new Set(choices.map(([id])=>id)).size,94);
  assert.deepEqual(languages.map(({value,pack})=>[value,pack]).sort(),choices.sort());
});

test('an empty key and DeepSeek live mode fail before any network call', async () => {
  let requests = 0;
  const fail = () => { requests++; throw Error('unexpected request'); };
  const recognize = adapter({network:{webSocket:fail},fs:{file:fail}}, {}, fail);
  for (const [engine,apiKey] of [['deepseek','fixture'],['openai',' '],['qwen','']]) {
    await assert.rejects(recognize({engine,apiKey},'en',{chunks:[]},new AbortController().signal,()=>{}));
  }
  assert.equal(requests,0);
});

test('provider errors never surface provider text or authorization', async () => {
  const recognize = adapter({fs:{file:()=>({bytes:async()=>new Uint8Array(2)})}}, {},
    async () => new Response('bad key: fixture', {status:401}));
  await assert.rejects(recognize({engine:'openai',apiKey:'fixture'},'en',{size:2},
    new AbortController().signal,()=>{}), {message:'Transcription failed'});
});

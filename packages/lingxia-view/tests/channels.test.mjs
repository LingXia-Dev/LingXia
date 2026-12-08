import { test } from 'node:test';
import assert from 'node:assert/strict';
import { configureActions, createView, takeActionRequests, takeActionErrors, receiveActionResponse, reset, describe, h } from '../src/internal.js';
const catalog = {__names:['ticker'],__modes:{ticker:'call'}};
function start() {
  configureActions(catalog);
  const view=createView({},{});
  const promise=view.channels.open('ticker',{symbol:'AAPL'});
  const [request]=takeActionRequests().map(JSON.parse);
  const frame=(kind,fields={})=>receiveActionResponse({v:2,kind,id:request.id,...fields});
  return {view,promise,request,frame};
}
test('channel establishment replays initial data and preserves independent sequences',async()=>{
  const {promise,request,frame}=start();
  assert.deepEqual(request,{v:2,kind:'ch.open',id:request.id,topic:'ticker',cap:'page',params:{symbol:'AAPL'}});
  frame('ch.ack',{ok:true});frame('ch.data',{seq:0,payload:{type:'init'}});
  const channel=await promise,seen=[];
  channel.onData(v=>seen.push(v));
  assert.deepEqual(seen,[{type:'init'}]);assert.equal(Object.isFrozen(seen[0]),true);
  channel.send({symbol:'MSFT'});channel.send({symbol:'TSLA'});
  assert.deepEqual(takeActionRequests().map(JSON.parse).map(x=>[x.kind,x.seq,x.payload.symbol]),[['ch.data',0,'MSFT'],['ch.data',1,'TSLA']]);
  frame('ch.data',{seq:2,payload:{type:'tick'}});
  assert.equal(seen.length,2);channel.close({code:'E_ABORT',message:'finished',reason:'doneReading'});
  assert.deepEqual(takeActionRequests().map(JSON.parse)[0],{v:2,kind:'ch.close',id:request.id,error:{code:'E_ABORT',message:'finished',reason:'doneReading'}});
  assert.equal(frame('ch.data',{seq:3,payload:'late'}),false);
  assert.throws(()=>channel.send({}),{code:'BRIDGE_STREAM_CLOSED'});
  // Its own close reaches `closed` as the error Logic receives, named and frozen.
  const {error}=await channel.closed;
  assert.deepEqual([error.name,error.code,error.message,error.reason,Object.isFrozen(error)],['AbortError','E_ABORT','finished','doneReading',true]);
});
test('a close by this end ends the iterator, and a code outside the grammar is refused',async()=>{
  const {promise,frame}=start();frame('ch.ack',{ok:true});const channel=await promise;
  assert.throws(()=>channel.close({code:'oops'}),/'oops' is not an error code/);
  assert.throws(()=>channel.close({code:'VIEW_LIMIT'}),/is not an error code/);
  const reader=channel[Symbol.asyncIterator](),next=reader.next();
  channel.close({code:'OUT_OF_STOCK',message:'sold'});
  assert.deepEqual(await next,{done:true,value:undefined});
  assert.equal((await channel.closed).error.code,'OUT_OF_STOCK');
});
test('malformed frames and duplicate ack leave the valid channel usable',async()=>{
  const {promise,frame}=start();
  assert.throws(()=>frame('ch.data',{seq:0,payload:1}),/before acknowledgement/);
  assert.throws(()=>frame('ch.ack',{ok:'yes'}),/VIEW_CHANNEL: frame takes \{ v: 2, kind: 'ch\.ack'\|'ch\.data'\|'ch\.close'.*?; got /);
  frame('ch.ack',{ok:true});const channel=await promise;
  assert.throws(()=>frame('ch.ack',{ok:true}),/duplicate/);
  assert.throws(()=>frame('ch.data',{seq:1,payload:1}),/sequence/);
  assert.throws(()=>frame('ch.data',{seq:0,payload:NaN}),/JSON/);
  const reader=channel[Symbol.asyncIterator](),next=reader.next();
  frame('ch.data',{seq:0,payload:'valid'});assert.deepEqual(await next,{done:false,value:'valid'});
  frame('ch.close',{error:{code:'E_NOT_FOUND',message:'gone',reason:'tabAlreadyOpen'}});channel.close();
  const {error}=await channel.closed;
  assert.deepEqual([error.code,error.message,error.reason],['E_NOT_FOUND','gone','tabAlreadyOpen']);
  assert.throws(()=>frame('ch.close',{error:'gone'}),/VIEW_CHANNEL: frame takes/);
  // A close in failure rejects the loop, and keeps rejecting.
  await assert.rejects(reader.next(),{code:'E_NOT_FOUND'});
  await assert.rejects(reader.next(),{code:'E_NOT_FOUND'});
});
test('a failure Logic closes with reaches the loop after the messages before it',async()=>{
  const {promise,frame}=start();frame('ch.ack',{ok:true});const channel=await promise;
  const reader=channel[Symbol.asyncIterator]();
  frame('ch.data',{seq:0,payload:'last'});frame('ch.close',{error:{code:'lowercase',message:'odd'}});
  assert.deepEqual(await reader.next(),{done:false,value:'last'});
  // A code outside the grammar arrives as E_INTERNAL, with what was sent in `data`.
  await assert.rejects(reader.next(),{code:'E_INTERNAL',data:{code:'lowercase',message:'odd'}});
});
test('rejected opens and resets settle pending promises and invalidate old handles',async()=>{
  let {promise,frame,view}=start();
  frame('ch.ack',{ok:false,error:{code:'BRIDGE_TOPIC_NOT_FOUND',message:'missing'}});
  await assert.rejects(promise,{code:'BRIDGE_TOPIC_NOT_FOUND'});
  const old=view.channels;
  ({promise}=start());reset();await assert.rejects(promise,{code:'E_ABORT'});
  assert.throws(()=>old.open('ticker'),{code:'E_ABORT'});
  ({promise,frame}=start());frame('ch.ack',{ok:true});const channel=await promise;
  const reader=channel[Symbol.asyncIterator](),next=reader.next();reset();
  await assert.rejects(next,{code:'E_ABORT'});
  assert.throws(()=>channel.send({}),{code:'BRIDGE_STREAM_CLOSED'});
});
test('channel creation/send/close are forbidden during render and topics stay page-scoped',async()=>{
  const {view,promise,frame}=start();
  assert.throws(()=>view.channels.open('host.terminal'),/page channel/);
  assert.throws(()=>view.channels.open('missing'),/page channel/);
  assert.throws(()=>describe(()=>{view.channels.open('ticker');return h('text',{},'bad')},{}),/during render/);
  frame('ch.ack',{ok:true});const channel=await promise;
  for(const effect of [()=>channel.send({}),()=>channel.close()])
    assert.throws(()=>describe(()=>{effect();return h('text',{},'bad')},{}),/during render/);
  channel.close();
});
test('initial-message and iterator backlogs are bounded and close the producer',async()=>{
  for(const iterate of [false,true]){
    const {promise,frame}=start();frame('ch.ack',{ok:true});const channel=await promise;
    const reader=iterate?channel[Symbol.asyncIterator]():null;
    for(let i=0;i<257;i++)frame('ch.data',{seq:i,payload:i});
    const {error}=await channel.closed;
    assert.equal(error.code,'E_QUOTA');assert.equal(error.reason,'messageBacklogFull');
    // A framework code reaches Logic as it is.
    assert.deepEqual(takeActionRequests().map(JSON.parse)[0].error,{code:'E_QUOTA',message:'The page read the channel too slowly: 256 messages or 1 MiB were waiting',reason:'messageBacklogFull'});
    if(reader)await assert.rejects(reader.next(),{code:'E_QUOTA'});
  }
});
test('a failed send does not consume sequence and iterator return closes once',async()=>{
  const {promise,frame}=start();frame('ch.ack',{ok:true});const channel=await promise;
  assert.throws(()=>channel.send('x'.repeat(70000)),/payload too large/);
  assert.throws(()=>channel.send(NaN),/JSON/);
  channel.send('valid');assert.equal(JSON.parse(takeActionRequests()[0]).seq,0);
  const reader=channel[Symbol.asyncIterator]();await reader.return();await reader.return();
  assert.equal(takeActionRequests().length,1);
});
test('remote close preserves already accepted iterator messages before EOF',async()=>{
  const {promise,frame}=start();frame('ch.ack',{ok:true});const channel=await promise;
  const reader=channel[Symbol.asyncIterator]();
  frame('ch.data',{seq:0,payload:'last'});frame('ch.close',{});
  assert.deepEqual(await reader.next(),{done:false,value:'last'});
  assert.deepEqual(await reader.next(),{done:true,value:undefined});
});
test('admission reserves enough close frames even when the data outbox is full',async()=>{
  configureActions(catalog);const view=createView({},{});
  const pending=Array.from({length:256},()=>view.channels.open('ticker'));
  const opens=takeActionRequests().map(JSON.parse);
  assert.throws(()=>view.channels.open('ticker'),/too many pending/);
  assert.throws(()=>view.actions.ticker({}),/too many pending/);
  for(const request of opens)receiveActionResponse({v:2,kind:'ch.ack',id:request.id,ok:true});
  const handles=await Promise.all(pending);
  for(const channel of handles)channel.send('data');
  assert.throws(()=>handles[0].send('overflow'),/too many pending/);
  for(const channel of handles)channel.close();
  const frames=takeActionRequests().map(JSON.parse);
  assert.equal(frames.filter(x=>x.kind==='ch.data').length,256);
  assert.equal(frames.filter(x=>x.kind==='ch.close').length,256);
  const reopened=view.channels.open('ticker');reset();
  await assert.rejects(reopened,{code:'E_ABORT'});
});
test('byte limits close a slow consumer and listener failures do not stop delivery',async()=>{
  let {promise,frame}=start();frame('ch.ack',{ok:true});
  let channel=await promise,seen=[];
  channel.onData(()=>{throw Error('listener failed')});
  channel.onData(value=>seen.push(value));
  frame('ch.data',{seq:0,payload:'first'});
  assert.deepEqual(seen,['first']);assert.match(takeActionErrors()[0],/listener failed/);
  channel.close();takeActionRequests();
  ({promise,frame}=start());frame('ch.ack',{ok:true});channel=await promise;
  const reader=channel[Symbol.asyncIterator]();
  for(let i=0;i<9;i++)frame('ch.data',{seq:i,payload:'x'.repeat(65530)});
  await assert.rejects(reader.next(),{code:'E_QUOTA'});
  assert.equal(JSON.parse(takeActionRequests()[0]).kind,'ch.close');
});
test('a signal removes a channel handler, and one already aborted adds none',async()=>{
  const {promise,frame}=start();frame('ch.ack',{ok:true});const channel=await promise;
  const seen=[],controller=new AbortController();
  channel.onData(v=>seen.push(v),{signal:controller.signal});
  frame('ch.data',{seq:0,payload:'kept'});controller.abort();frame('ch.data',{seq:1,payload:'dropped'});
  channel.onData(v=>seen.push(v),{signal:AbortSignal.abort()});frame('ch.data',{seq:2,payload:'unheard'});
  assert.deepEqual(seen,['kept']);
  assert.throws(()=>channel.onData(1),/VIEW_CHANNEL: invalid listener/);
  // The close removes what a signal would have.
  const added=[],removed=[];
  const signal={aborted:false,addEventListener:(_,fn)=>added.push(fn),removeEventListener:(_,fn)=>removed.push(fn)};
  channel.onData(()=>{},{signal});
  channel.close();
  assert.deepEqual(removed,added);
});

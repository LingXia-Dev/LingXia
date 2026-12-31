import {test} from 'node:test';
import assert from 'node:assert/strict';
import {configureActions, createView, takeActionRequests, receiveActionResponse, reset, describe, prepare, commit, h, dispatch, takeActionErrors, takeHandlerFailure, setLoudFailures} from '../src/internal.js';
import {tree} from './support/wire.mjs';
const catalog={__names:['increment'],__modes:{increment:'call'}};
test('actions preserve LegacyV2 payloads and settle responses exactly once', async()=>{
  configureActions(catalog);
  const {actions}=createView({},{}), payload={step:1};
  const promise=actions.increment(payload);payload.step=9;
  const frame=JSON.parse(takeActionRequests()[0]);
  assert.deepEqual(frame,{v:2,kind:'req',id:frame.id,method:'increment',cap:'page',params:{step:1}});
  assert.deepEqual(takeActionRequests(),[]);
  assert.equal(receiveActionResponse({v:2,kind:'res',id:frame.id,ok:true,result:{count:1}}),true);
  assert.deepEqual(await promise,{count:1});
  assert.equal(receiveActionResponse({v:2,kind:'res',id:frame.id,ok:true,result:2}),false);
  const failed=actions.increment();const req=JSON.parse(takeActionRequests()[0]);
  receiveActionResponse({v:2,kind:'res',id:req.id,ok:false,error:{code:'E_PERMISSION_DENIED',message:'denied',data:{route:'increment'}}});
  await assert.rejects(failed,{name:'LxError',code:'E_PERMISSION_DENIED',message:'denied',data:{route:'increment'}});
  // A business failure keeps its E_ code and names its case.
  const closed=actions.increment();const again=JSON.parse(takeActionRequests()[0]);
  receiveActionResponse({v:2,kind:'res',id:again.id,ok:false,error:{code:'E_CONFLICT',message:'order closed',reason:'orderClosed'}});
  await assert.rejects(closed,{code:'E_CONFLICT',reason:'orderClosed'});
  const { resourceError } = await import('../src/runtime/errors.js');
  const shown=resourceError(await closed.catch(error=>error));
  assert.deepEqual(shown,{name:'LxError',code:'E_CONFLICT',message:'order closed',reason:'orderClosed'});
});
test('reset cancels pending work and stale closures cannot target the replacement',async()=>{
  configureActions(catalog);const old=createView({},{}).actions;
  const pending=old.increment();const frame=JSON.parse(takeActionRequests()[0]);
  reset();await assert.rejects(pending,{code:'E_ABORT'});
  configureActions(catalog);assert.throws(()=>old.increment(),/Stale/);
  const next=createView({},{}).actions.increment();const replacement=JSON.parse(takeActionRequests()[0]);
  assert.notEqual(frame.id,replacement.id);
  assert.equal(receiveActionResponse({v:2,kind:'res',id:frame.id,ok:true}),false);
  receiveActionResponse({v:2,kind:'res',id:replacement.id,ok:true});await next;
});
test('catalog and render validation reject invalid modes, payloads and side effects',()=>{
  configureActions(catalog);const {actions}=createView({},{});
  assert.throws(()=>configureActions({__names:['watch'],__modes:{watch:'channel'}}),/catalog/);
  assert.throws(()=>actions.increment(()=>{}),/JSON/);
  assert.throws(()=>actions.increment({n:NaN}),/JSON/);
  assert.throws(()=>actions.increment(1,2),/VIEW_ACTION: call options are/);
  assert.throws(()=>actions.increment(1,{},3),/VIEW_ACTION: expected \(payload\?, \{ signal\? \}\)/);
  assert.throws(()=>actions.increment('x'.repeat(70000)),/payload too large/);
  assert.throws(()=>describe(()=>{actions.increment();return h('text',{},'bad');},{}),/during render/);
  assert.deepEqual(takeActionRequests(),[]);reset();
});
test('async event failures are reported without poisoning subsequent events',async()=>{
  configureActions(catalog);
  const buffer=describe(()=>h('button',{'data-testid':'go',onClick:async()=>{throw Error('failed click');}},'go'),{});
  const handle=tree(buffer).props.onClick;
  const flush=async()=>{for(let i=0;i<4;i++) await Promise.resolve();};
  assert.equal(dispatch(handle),true);assert.equal(dispatch(handle),true);await flush();
  // Once, as a sync throw would have failed the page once.
  assert.equal(takeHandlerFailure(),'VIEW_HANDLER: onClick of <button data-testid="go"> rejected: failed click');
  assert.equal(takeHandlerFailure(),'');assert.deepEqual(takeActionErrors(),[]);
  assert.equal(dispatch(handle),true);reset();await flush();
  assert.equal(takeHandlerFailure(),'');
});
test('a handler that rejects with E_ABORT was canceled, not failed',async()=>{
  configureActions(catalog);
  const abort=Object.assign(Error('The component is no longer mounted'),{name:'AbortError',code:'E_ABORT'});
  const buffer=describe(()=>h('button',{'data-testid':'go',onClick:async()=>{throw abort;}},'go'),{});
  const flush=async()=>{for(let i=0;i<4;i++) await Promise.resolve();};
  assert.equal(dispatch(tree(buffer).props.onClick),true);await flush();
  assert.equal(takeHandlerFailure(),'');assert.deepEqual(takeActionErrors(),[]);assert.deepEqual(takeActionRequests(),[]);
  reset();
});
test('pending action limits and malformed replies cannot lose a live request',async()=>{
  configureActions(catalog);const {actions}=createView({},{});
  const promises=Array.from({length:256},()=>actions.increment());
  assert.throws(()=>actions.increment(),/too many pending/);
  const frames=takeActionRequests().map(JSON.parse);
  assert.throws(()=>configureActions({__names:['a'],__modes:{}}),/VIEW_ACTION: action catalog takes \{ __names: 0\.\.256 unique non-empty strings.*?; got \{"__names":\["a"\],"__modes":\{\}\}/);
  assert.throws(()=>receiveActionResponse({v:3,kind:'res',id:frames[0].id,ok:true}),/VIEW_ACTION: response takes \{ v: 2, kind: 'res'\|'event'.*?; got \{"v":3/);
  assert.throws(()=>receiveActionResponse({v:2,kind:'res',id:frames[0].id,ok:true,result:NaN}),/JSON/);
  for(const frame of frames) receiveActionResponse({v:2,kind:'res',id:frame.id,ok:true,result:42});
  assert.deepEqual(await Promise.all(promises),Array(256).fill(42));
  reset();
});
test('an action rejection nobody observes reaches the page log once',async()=>{
  configureActions(catalog);const {actions}=createView({},{});
  const flush=async()=>{for(let i=0;i<4;i++) await Promise.resolve();};
  actions.increment();
  const caught=actions.increment();caught.catch(()=>{});
  const [ignored,observed]=takeActionRequests().map(JSON.parse);
  receiveActionResponse({v:2,kind:'res',id:ignored.id,ok:false,error:{code:'E_IO',message:'disk full'}});
  receiveActionResponse({v:2,kind:'res',id:observed.id,ok:false,error:{code:'E_IO',message:'seen'}});
  await flush();
  assert.deepEqual(takeActionErrors(),["Unhandled rejection of action 'increment': disk full"]);
  const pending=actions.increment();takeActionRequests();
  reset();await flush();
  assert.deepEqual(takeActionErrors(),[],'a reset cancels quietly');
  void pending;
});
test('an action payload follows JSON for undefined and names what is not JSON',()=>{
  configureActions({__names:['reserve','ticker'],__modes:{reserve:'call',ticker:'call'}});const {actions,channels}=createView({},{});
  actions.reserve({replaces:undefined,slot:{from:1,to:undefined},seats:[1,undefined,{note:undefined}]}).catch(()=>{});
  assert.deepEqual(JSON.parse(takeActionRequests()[0]).params,{slot:{from:1},seats:[1,null,{}]});
  actions.reserve(undefined).catch(()=>{});
  assert.equal(JSON.parse(takeActionRequests()[0]).params,undefined);
  assert.throws(()=>actions.reserve({slot:{at:new Date(0)}}),{message:'VIEW_ACTION: reserve payload field slot.at is not JSON (Date)'});
  assert.throws(()=>actions.reserve({seats:[1,()=>{}]}),{message:'VIEW_ACTION: reserve payload field seats[1] is not JSON (function)'});
  assert.throws(()=>actions.reserve({n:NaN}),{message:'VIEW_ACTION: reserve payload field n is not JSON (NaN)'});
  assert.throws(()=>actions.reserve(new Map()),{message:'VIEW_ACTION: reserve payload value is not JSON (Map)'});
  channels.open('ticker',{symbol:'MSFT',since:undefined}).catch?.(()=>{});
  assert.deepEqual(JSON.parse(takeActionRequests()[0]).params,{symbol:'MSFT'});
  assert.throws(()=>channels.open('ticker',{at:1n}),{message:'VIEW_CHANNEL: ticker payload field at is not JSON (bigint)'});
  class Custom {}
  assert.throws(()=>actions.reserve({s:Symbol('x')}),{message:'VIEW_ACTION: reserve payload field s is not JSON (symbol)'});
  assert.throws(()=>actions.reserve({s:new Set()}),{message:'VIEW_ACTION: reserve payload field s is not JSON (Set)'});
  assert.throws(()=>actions.reserve({n:Infinity}),{message:'VIEW_ACTION: reserve payload field n is not JSON (Infinity)'});
  assert.throws(()=>actions.reserve({c:new Custom()}),{message:'VIEW_ACTION: reserve payload field c is not JSON (Custom)'});
  const shared={a:1};
  actions.reserve({first:shared,second:shared}).catch(()=>{});
  assert.deepEqual(JSON.parse(takeActionRequests()[0]).params,{first:{a:1},second:{a:1}});
  const cyclic={node:{}};cyclic.node.parent=cyclic;
  assert.throws(()=>actions.reserve(cyclic),{message:'VIEW_ACTION: reserve payload field argument.node.parent refers back to argument; send a value without cycles'});
  assert.throws(()=>channels.open('ticker',cyclic),{message:'VIEW_CHANNEL: ticker payload field argument.node.parent refers back to argument; send a value without cycles'});
  const cyclicArr=[];cyclicArr.push(cyclicArr);
  assert.throws(()=>actions.reserve(cyclicArr),{message:'VIEW_ACTION: reserve payload field argument[0] refers back to argument; send a value without cycles'});
  assert.throws(()=>channels.open('ticker',cyclicArr),{message:'VIEW_CHANNEL: ticker payload field argument[0] refers back to argument; send a value without cycles'});
  const spaced={};spaced['a b']=spaced;
  assert.throws(()=>actions.reserve(spaced),{message:'VIEW_ACTION: reserve payload field argument["a b"] refers back to argument; send a value without cycles'});
  let deep={};for(let i=0;i<70;i++) deep={next:deep};
  assert.throws(()=>actions.reserve(deep),{message:'VIEW_LOCAL: value too deep'});
  const bare=Object.assign(Object.create(null),{seat:3,note:undefined});
  actions.reserve(bare).catch(()=>{});
  assert.deepEqual(JSON.parse(takeActionRequests()[0]).params,{seat:3});
  // Multi-byte UTF-8 and JSON-escaped characters count by serialized UTF-8 bytes, not UTF-16 length.
  actions.reserve(Array(9000).fill(0)).catch(()=>{});
  assert.equal(JSON.parse(takeActionRequests()[0]).params.length,9000);
  assert.throws(()=>actions.reserve(Array(7000).fill(1.234567890123456)),/payload too large/);
  assert.throws(()=>channels.open('ticker',Array(16000).fill(undefined)),/payload too large/);
  assert.throws(()=>actions.reserve('中'.repeat(25000)),/payload too large/);
  assert.throws(()=>actions.reserve('\x00'.repeat(12000)),/payload too large/);
  assert.deepEqual(takeActionRequests(),[]);reset();
});
test('an async handler whose action payload is refused surfaces VIEW_ACTION',async()=>{
  configureActions({__names:['reserve'],__modes:{reserve:'call'}});setLoudFailures(false);
  const flush=async()=>{for(let i=0;i<4;i++) await Promise.resolve();};
  try {
    const {actions}=createView({},{});
    const node=describe(()=>h('button',{'data-testid':'go',onClick:async()=>{await actions.reserve({when:new Date(0)});}},'go'),{});
    assert.equal(dispatch(tree(node).props.onClick),true);await flush();
    assert.deepEqual(takeActionErrors(),['VIEW_HANDLER: onClick of <button data-testid="go"> rejected: VIEW_ACTION: reserve payload field when is not JSON (Date)']);
  } finally { setLoudFailures(true);reset(); }
});
test('quiet, a failed handler is logged with its site and the page carries on',async()=>{
  configureActions(catalog);setLoudFailures(false);
  const flush=async()=>{for(let i=0;i<4;i++) await Promise.resolve();};
  try {
    const later=describe(()=>h('button',{'data-testid':'go',onClick:async()=>{throw Error('offline');}},'go'),{});
    assert.equal(dispatch(tree(later).props.onClick),true);await flush();
    assert.equal(takeHandlerFailure(),'');
    assert.deepEqual(takeActionErrors(),['VIEW_HANDLER: onClick of <button data-testid="go"> rejected: offline']);
    const now=describe(()=>h('button',{'data-testid':'go',onClick:()=>{throw Error('offline');}},'go'),{});
    assert.equal(dispatch(tree(now).props.onClick),true);
    const [logged]=takeActionErrors();
    assert.ok(logged.startsWith('VIEW_HANDLER: onClick of <button data-testid="go"> threw: offline'),logged);
  } finally { setLoudFailures(true);reset(); }
});

test('an action the catalog does not hold names itself and the page; probes and symbols read as absent', async()=>{
  const {setActionPage}=await import('../src/runtime/actions.js');
  setActionPage('pages/home/index');
  configureActions(catalog);
  const {actions}=createView({},{});
  assert.throws(()=>actions.holdPage({}),{message:'VIEW_ACTION: `holdPage` is not an action of pages/home/index: the build did not see it'});
  assert.equal(actions.then,undefined);
  assert.equal(actions[Symbol.iterator],undefined);
  assert.equal(await Promise.resolve(actions),actions);
  assert.equal(JSON.stringify(actions),'{}');
  assert.equal('holdPage' in actions,false);
  assert.deepEqual(Object.keys(actions),['increment']);
});

test('a read before the catalog arrives waits as undefined; the same read after it names the missing action', async()=>{
  const {setActionPage,resetActions,currentActions}=await import('../src/runtime/actions.js');
  resetActions();setActionPage('pages/home/index');
  assert.equal(currentActions().actions.holdPage,undefined);
  configureActions(catalog);
  assert.throws(()=>currentActions().actions.holdPage,{message:'VIEW_ACTION: `holdPage` is not an action of pages/home/index: the build did not see it'});
});
test('a failed handler is sent to Logic for App.onError, with the action it called',async()=>{
  configureActions(catalog);setLoudFailures(false);
  const flush=async()=>{for(let i=0;i<6;i++) await Promise.resolve();};
  try {
    const {actions}=createView({},{});
    const node=describe(()=>h('button',{'data-testid':'go',onClick:async()=>{await actions.increment();}},'go'),{});
    assert.equal(dispatch(tree(node).props.onClick),true);
    const [call]=takeActionRequests().map(JSON.parse);
    receiveActionResponse({v:2,kind:'res',id:call.id,ok:false,error:{code:'E_CONFLICT',message:'sold out'}});
    await flush();
    assert.deepEqual(takeActionRequests().map(JSON.parse),[{v:2,kind:'failure',prop:'onClick',testId:'go',action:'increment',name:'LxError',message:'sold out'}]);
    const now=describe(()=>h('button',{onClick:()=>{throw TypeError('bad');}},'go'),{});
    assert.equal(dispatch(tree(now).props.onClick),true);
    const [thrown]=takeActionRequests().map(JSON.parse);
    assert.deepEqual({...thrown,message:thrown.message.split('\n')[0]},{v:2,kind:'failure',prop:'onClick',testId:null,action:null,name:'TypeError',message:'bad'});
    takeActionErrors();
  } finally { setLoudFailures(true);reset(); }
});
test('a page title goes to the host once per change, and its reply asks for no frame',()=>{
  reset();configureActions(catalog);
  const titled=title=>{prepare(()=>h('page',{title}),createView({},{}));commit();return takeActionRequests().map(JSON.parse);};
  const [sent]=titled('Inbox');
  assert.deepEqual([sent.method,sent.params],['host.navigation.setTitle',{title:'Inbox'}]);
  assert.deepEqual(titled('Inbox'),[]);
  assert.equal(receiveActionResponse({v:2,kind:'res',id:sent.id,ok:true,result:null}),false);
  reset();
});

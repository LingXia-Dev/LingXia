import {test} from 'node:test';
import assert from 'node:assert/strict';
import {h, listTag, List, prepare, prepareWindows, takeMovedAnchors, takeThrown, commit, discard, dispatch, useLocal, reset} from '../src/internal.js';
import {decode} from './support/wire.mjs';
const records=buffer=>decode(buffer).map(node=>({tag:node.tag,id:node.testId,text:node.text,fields:new Map(Object.entries(node.props))}));
function window(start,end) { return {root:{start,end,leading:start*100,trailing:(1000-end)*100}}; }
function row(i) { const value=useLocal(0);return h('button',{'data-testid':`row-${i}`,onClick:()=>value.set(value.value+1)},`${i}:${value.value}`); }

test('keyed factory hooks require identity before execution and retain it across reorder',()=>{
 reset();let items=['a','b'],keyed=false;
 const page=()=>h(listTag,{count:items.length,itemKeys:keyed?items:undefined,row:i=>{
  const n=useLocal(0);return h('button',{key:items[i],'data-testid':items[i],onClick:()=>n.set(n.value+1)},`${items[i]}:${n.value}`);
 }});
 assert.throws(()=>prepare(page,{}, {root:{start:0,end:items.length,leading:0,trailing:0}}),/VIEW_LIST: keyed row factory hooks require itemKeys/);
 keyed=true;
 let output=records(prepare(page,{}, {root:{start:0,end:items.length,leading:0,trailing:0}}));commit();
 dispatch(output.find(r=>r.id==='a').fields.get('onClick'));
 prepare(page,{}, {root:{start:0,end:items.length,leading:0,trailing:0}});commit();
 items=['b','a'];output=records(prepare(page,{}, {root:{start:0,end:items.length,leading:0,trailing:0}}));commit();
 assert.deepEqual(output.filter(r=>r.tag==='button').map(r=>r.text),['b:0','a:1']);
 items=['b'];prepare(page,{}, {root:{start:0,end:items.length,leading:0,trailing:0}});discard();
 items=['b','a'];output=records(prepare(page,{}, {root:{start:0,end:items.length,leading:0,trailing:0}}));commit();
 assert.equal(output.find(r=>r.id==='a').text,'a:1');
 items=['b'];prepare(page,{}, {root:{start:0,end:items.length,leading:0,trailing:0}});commit();
 items=['b','a'];output=records(prepare(page,{}, {root:{start:0,end:items.length,leading:0,trailing:0}}));commit();
 assert.equal(output.find(r=>r.id==='a').text,'a:0');
});

test('cross-window anchors reuse old geometry until native refines the destination',()=>{
 reset();let anchor,visited=[];
 const page=()=>h(listTag,{count:1000,anchor,row:i=>{visited.push(i);return row(i);}});
 let output=records(prepare(page,{},window(0,3)));commit();
 const original=output.find(r=>r.id==='row-1').fields.get('onClick');
 anchor={index:999,align:'end',seq:1};visited=[];
 output=records(prepare(page,{},window(0,3)));
 assert.deepEqual(visited,[]);
 assert.deepEqual(output.filter(r=>r.id).map(r=>r.id),['row-0','row-1','row-2']);
 discard();assert.equal(dispatch(original),true);
 prepare(page,{},window(0,3));
 output=records(prepareWindows(window(997,1000)));commit();
 assert.deepEqual(visited,[997,998,999]);
 assert.equal(output.find(r=>r.id==='row-999').text,'999:0');
 assert.equal(dispatch(original),false);
 visited=[];
 prepare(page,{},window(997,1000));commit();
 assert.deepEqual(visited,[997,998,999],'unchanged anchor keeps ordinary rendering');
 anchor={index:998,align:'end',seq:2};visited=[];
 prepare(page,{},window(997,1000));commit();
 assert.deepEqual(visited,[997,998,999],'an in-window anchor needs no deferred rows');
 anchor={index:0,align:'start',seq:3};visited=[];
 prepare(page,{},window(997,1000));
 output=records(prepareWindows(window(0,3)));commit();
 assert.deepEqual(visited,[0,1,2]);
 assert.equal(output.find(r=>r.id==='row-1').text,'1:1','offscreen row locals survive the jump');
});

test('a deferred render reports moved anchors and encodes once into their windows',()=>{
 reset();let anchor,visited=[],renders=0;
 const page=()=>{renders++;return h(listTag,{count:1000,anchor,row:i=>{visited.push(i);return row(i);}});};
 prepare(page,{},window(0,3),true);commit();
 assert.equal(takeMovedAnchors(),'','a first render moves nothing');
 anchor={index:500,align:'start',seq:1};visited=[];renders=0;
 assert.deepEqual(prepare(page,{},window(0,3),true),[]);
 assert.deepEqual(JSON.parse(takeMovedAnchors()),{root:JSON.stringify(anchor)});
 const output=records(prepareWindows(window(500,503)));commit();
 assert.equal(renders,1);
 assert.deepEqual(visited,[500,501,502],'no row of the old window is rendered');
 assert.ok(output.find(r=>r.id==='row-500'));
 visited=[];
 assert.notDeepEqual(prepare(page,{},window(500,503),true),[],'an unchanged anchor encodes at once');
 discard();
 anchor={index:600,align:'start',durationMs:300};
 assert.notDeepEqual(prepare(page,{},window(500,503),true),[],'a gliding anchor is not deferred');
 discard();
});

test('a pure row is reused while its items and environment are unchanged',()=>{
 reset();let built=[],env={appearance:'light'},extra=0;
 const items=Object.freeze(['a','b','c','d','e']);
 const renderItem=Object.assign(item=>{built.push(item);return h('text',{'data-testid':item},item);},{__lxRow:'site'});
 const page=()=>h('view',{},h('text',{},String(extra)),h(List,{items,getKey:String,renderItem}));
 const view=()=>({data:{},env});
 const id=records(prepare(page,view())).find(r=>r.tag==='list').fields.get('listId');commit();
 const win=(s,e)=>({[id]:{start:s,end:e,leading:0,trailing:0}});
 prepare(page,view(),win(0,3));commit();
 built=[];extra=1;const again=records(prepare(page,view(),win(0,3)));commit();
 assert.deepEqual(built,[],'same items, same rows');
 assert.deepEqual(again.filter(r=>r.id).map(r=>r.text),['a','b','c']);
 built=[];prepare(page,view(),win(1,4));commit();
 assert.deepEqual(built,['d'],'only the row entering the window renders');
 built=[];env={appearance:'dark'};prepare(page,view(),win(1,4));commit();
 assert.deepEqual(built,['b','c','d'],'a new environment renders them again');
});

test('a filtered array of frozen items reuses the rows whose item stands at the same index',()=>{
 reset();let built=[],query='',extra=0;
 const rows=Object.freeze(['apple','avocado','banana','cherry'].map(name=>Object.freeze({name})));
 const renderItem=item=>{built.push(item.name);return h('text',{},item.name);};
 const page=()=>h('view',{},h('text',{},String(extra)),h(List,{items:rows.filter(r=>r.name.includes(query)),getKey:r=>r.name,renderItem}));
 const id=records(prepare(page,{})).find(r=>r.tag==='list').fields.get('listId');commit();
 const win=n=>({[id]:{start:0,end:n,leading:0,trailing:0}});
 prepare(page,{},win(4));commit();
 built=[];extra=1;prepare(page,{},win(4));commit();
 assert.deepEqual(built,[],'a new filtered array over the same items keeps every row');
 built=[];query='a';prepare(page,{},win(3));commit();
 assert.deepEqual(built,['banana'],'apple and avocado stand; banana is now last, so it renders again');
});

test('an unfrozen array changed in place renders the changed row again',()=>{
 reset();let built=[],extra=0;
 const items=[Object.freeze({n:'a'}),Object.freeze({n:'b'})];
 const renderItem=item=>{built.push(item.n);return h('text',{},item.n);};
 const page=()=>h('view',{},h('text',{},String(extra)),h(List,{items,getKey:(r,i)=>String(i),renderItem}));
 const id=records(prepare(page,{})).find(r=>r.tag==='list').fields.get('listId');commit();
 const win={[id]:{start:0,end:2,leading:0,trailing:0}};
 prepare(page,{},win);commit();
 built=[];items[0]=Object.freeze({n:'z'});extra=1;prepare(page,{},win);commit();
 assert.deepEqual(built,['z']);
});

test('a grown frozen array keeps its rows but renders the old and new last rows again',()=>{
 reset();let built=[];
 let items=Object.freeze(['a','b','c'].map(n=>Object.freeze({n})));
 const renderItem=item=>{built.push(item.n);return h('text',{},item.n);};
 const page=()=>h(List,{items,getKey:r=>r.n,renderItem});
 const id=records(prepare(page,{})).find(r=>r.tag==='list').fields.get('listId');commit();
 prepare(page,{},{[id]:{start:0,end:3,leading:0,trailing:0}});commit();
 built=[];items=Object.freeze([...items,Object.freeze({n:'d'})]);
 prepare(page,{},{[id]:{start:0,end:4,leading:0,trailing:0}});commit();
 assert.deepEqual(built,['c','d']);
});

test('a recalled List keeps the rows its window pass built',()=>{
 reset();let built=[],extra=0;
 const rows=Object.freeze(Array.from({length:6},(_,i)=>Object.freeze({n:'r'+i})));
 const renderItem=item=>{built.push(item.n);return h('text',{},item.n);},getKey=item=>item.n;
 const page=()=>h('view',{},h('text',{},String(extra)),h(List,{items:rows,getKey,renderItem}));
 const id=records(prepare(page,{})).find(r=>r.tag==='list').fields.get('listId');
 prepareWindows({[id]:{start:0,end:6,leading:0,trailing:0}});commit();
 assert.deepEqual(built,['r0','r1','r2','r3','r4','r5']);
 built=[];extra=1;
 const output=records(prepare(page,{},{[id]:{start:0,end:6,leading:0,trailing:0}}));commit();
 assert.deepEqual(built,[],'every row the window pass built stands');
 assert.deepEqual(output.filter(r=>r.tag==='text').map(r=>r.text),['1','r0','r1','r2','r3','r4','r5']);
});

test('rows with getItemHeight are reused while the height function is the same',()=>{
 reset();let built=[],extra=0;
 const items=Object.freeze(['a','b','c']);
 const renderItem=Object.assign(item=>{built.push(item);return h('text',{'data-testid':item},item);},{__lxRow:'site'});
 const tall=()=>48,short=()=>32;let getItemHeight=tall;
 // A new testid re-runs List itself, so the rows come from the committed cache or not at all.
 const page=()=>h(List,{items,getKey:String,renderItem,getItemHeight,'data-testid':`list-${extra}`});
 const id=records(prepare(page,{})).find(r=>r.tag==='list').fields.get('listId');commit();
 const win={[id]:{start:0,end:3,leading:0,trailing:0}};
 prepare(page,{},win);commit();
 built=[];extra=1;prepare(page,{},win);commit();
 assert.deepEqual(built,[],'same items and height function, same rows');
 built=[];getItemHeight=short;const heights=records(prepare(page,{},win)).map(r=>r.fields.get('height')).filter(Boolean);commit();
 assert.deepEqual(built,['a','b','c'],'a new height function renders them again');
 assert.deepEqual(heights,[32,32,32]);
});

test('rows with state or callbacks render on every full render',()=>{
 reset();let built=[];
 const items=Object.freeze(['x','y']);
 const renderItem=Object.assign(item=>{built.push(item);return h('button',{onClick(){}},item);},{__lxRow:'site'});
 const page=()=>h(List,{items,getKey:String,renderItem});
 const id=records(prepare(page,{})).find(r=>r.tag==='list').fields.get('listId');commit();
 const win={[id]:{start:0,end:2,leading:0,trailing:0}};
 prepare(page,{},win);commit();
 built=[];prepare(page,{},win);commit();
 assert.deepEqual(built,['x','y']);
});

test('a gliding anchor keeps rendering the window it is in',()=>{
 reset();let anchor,visited=[];
 const page=()=>h(listTag,{count:1000,anchor,row:i=>{visited.push(i);return row(i);}});
 prepare(page,{},window(0,3));commit();
 anchor={index:999,align:'end',durationMs:500};visited=[];
 const output=records(prepare(page,{},window(0,3)));commit();
 assert.deepEqual(visited,[0,1,2],'native scrolls there; the window follows');
 assert.deepEqual(output.find(r=>r.tag==='list').fields.get('listAnchor'),anchor);
});

test('anchor refinement reevaluates overlapping rows with the new render props',()=>{
 reset();let anchor,version='old',visited=[];
 const page=()=>h(listTag,{count:1000,anchor,row:i=>{visited.push(i);return h('text',{'data-testid':`row-${i}`},`${version}:${i}`);}});
 prepare(page,{},window(0,3));commit();
 version='new';anchor={index:3,align:'start'};visited=[];
 prepare(page,{},window(0,3));
 assert.deepEqual(visited,[]);
 const output=records(prepareWindows(window(1,5)));commit();
 assert.deepEqual(visited,[1,2,3,4]);
 assert.deepEqual(output.filter(r=>r.id).map(r=>r.text),['new:1','new:2','new:3','new:4']);
});

test('window shifts only construct entering rows and retain row local state',()=>{
 reset();let roots=0,rows=0;
 function Item({i}) {return row(i);}
 const page=()=>{roots++;return h(listTag,{count:1000,height:()=>100,row:i=>{rows++;return h(Item,{key:String(i),i});}});};
 let output=records(prepare(page,{},window(0,3)));commit();
 assert.equal(roots,1);assert.equal(rows,3);assert.equal(output.filter(x=>x.tag==='button').length,3);
 dispatch(output.find(x=>x.id==='row-1').fields.get('onClick'));
 output=records(prepare(page,{},window(0,3)));commit();
 assert.equal(output.find(x=>x.id==='row-1').text,'1:1');
 const before=rows;
 output=records(prepareWindows(window(2,5)));commit();
 assert.equal(roots,2);assert.equal(rows,before+2);
 assert.equal(output.find(x=>x.id==='row-1'),undefined);
 output=records(prepareWindows(window(0,3)));commit();
 assert.equal(output.find(x=>x.id==='row-1').text,'1:1');
 assert.equal(roots,2);
});

test('failed row candidates preserve the old window and callbacks',()=>{
 reset();let fail=false;
 const page=()=>h(listTag,{count:1000,row:i=>{if(fail&&i===4)throw Error('row failed');return h('button',{onClick(){}},String(i));}});
 const first=records(prepare(page,{},window(0,3)));commit();
 const old=first.find(x=>x.tag==='button').fields.get('onClick');
 fail=true;assert.throws(()=>prepareWindows(window(2,5)),/row failed/);
 assert.equal(dispatch(old),true);
 fail=false;prepareWindows(window(2,5));discard();assert.equal(dispatch(old),true);
 prepareWindows(window(2,5));commit();assert.equal(dispatch(old),false);
});

test('first-window refinement does not rerender the page and shrinking releases removed row state',()=>{
 reset();let roots=0,count=1000;
 function Item({i}){return row(i);}
 const page=()=>{roots++;return h(listTag,{count,row:i=>h(Item,{key:String(i),i})});};
 prepare(page,{});let output=records(prepareWindows(window(7,9)));commit();assert.equal(roots,1);
 dispatch(output.find(x=>x.id==='row-8').fields.get('onClick'));prepare(page,{},window(7,9));commit();
 count=2;prepare(page,{}, {root:{start:0,end:2,leading:0,trailing:0}});commit();
 count=1000;output=records(prepare(page,{},window(7,9)));commit();
 assert.equal(output.find(x=>x.id==='row-8').text,'8:0');
 assert.equal(output[0].fields.get('listCount'),1000);
});

test('invalid descriptions and windows cannot replace a committed list',()=>{
 reset();
 const page=()=>h(listTag,{count:1000,row:i=>h('button',{onClick(){}},String(i))});
 const first=records(prepare(page,{},window(0,2)));commit();
 const handle=first.find(x=>x.tag==='button').fields.get('onClick');
 for(const props of [
  {count:-1,row:()=>h('text')}, {count:100001,row:()=>h('text')},
  {count:1,row:42}, {count:1,row:()=>h('text'),height:()=>NaN},
  {count:1,row:()=>h('text'),anchor:{index:0,align:'center'}},
  {count:1,row:()=>h('text'),anchor:{index:0,align:'start',durationMs:-1}},
  {count:1,row:()=>h('text'),anchor:{index:0,align:'start',durationMs:60001}},
 ]) {
  assert.throws(()=>prepare(()=>h(listTag,props),{}),/VIEW_LIST/);
  assert.equal(dispatch(handle),true);
 }
 assert.throws(()=>prepareWindows({root:{start:2,end:1,leading:0,trailing:0}}),/VIEW_LIST/);
 assert.equal(dispatch(handle),true);
 assert.throws(()=>prepare(()=>h(listTag,{count:2,row:()=>h('text',{key:'duplicate'},'x')}),{},window(0,2)),/VIEW_KEY/);
 assert.equal(dispatch(handle),true);
});

test('a render that throws leaves its own error for native once, and the next render clears it',()=>{
 reset();
 const duplicate=()=>h(listTag,{count:2,row:()=>h('text',{key:'duplicate'},'x')});
 assert.throws(()=>prepare(duplicate,{},window(0,2)),/VIEW_KEY/);
 assert.match(takeThrown(),/^VIEW_KEY: duplicate list row/);
 assert.equal(takeThrown(),'');
 assert.throws(()=>prepare(duplicate,{},window(0,2)),/VIEW_KEY/);
 prepare(()=>h('view',{},h('text',{},'ok')),{});
 discard();
 assert.equal(takeThrown(),'');
});

test('scrollEdgeAction hands a scroll or list the edge it reached or left',()=>{
 reset();const seen=[];
 for(const tag of ['scroll',listTag]){
  const props=tag==='scroll'?{scrollEdgeAction:e=>seen.push(e)}:{count:3,scrollEdgeAction:e=>seen.push(e),row:i=>h('text',{},String(i))};
  const output=records(prepare(()=>h(tag,props),{},tag==='scroll'?undefined:window(0,3)));commit();
  const edge=output[0].fields.get('scrollEdgeAction');
  assert.equal(dispatch(edge,'{"edge":"end","at":false,"reason":"layout"}',9),true);
  dispatch(edge,'{"edge":"middle","at":true}');
 }
 assert.deepEqual(seen,[{edge:'end',at:false,reason:'layout',timeStamp:9},{edge:'end',at:false,reason:'layout',timeStamp:9}],'an unknown edge is dropped');
 assert.ok(Object.isFrozen(seen[0]));
 assert.throws(()=>prepare(()=>h('scroll',{scrollEdgeAction:1}),{}),/VIEW_PROP: scrollEdgeAction takes a function/);
});

test('scroll edge callbacks are retained handles and never run during candidate preparation',()=>{
 reset();const edges=[];
 const page=()=>h(listTag,{count:1000,scrollEdgeAction:event=>edges.push(`${event.edge}:${event.at}`),row:i=>h('text',{},String(i))});
 let output=records(prepare(page,{},window(0,2)));commit();
 const edge=output[0].fields.get('scrollEdgeAction');
 assert.deepEqual(edges,[]);
 output=records(prepareWindows(window(5,7)));commit();
 assert.equal(output[0].fields.get('scrollEdgeAction'),edge);
 assert.equal(dispatch(edge,JSON.stringify({edge:'start',at:true})),true);assert.equal(dispatch(edge,JSON.stringify({edge:'end',at:false})),true);
 assert.deepEqual(edges,['start:true','end:false']);
 prepare(page,{},window(5,7));discard();assert.equal(dispatch(edge,JSON.stringify({edge:'end',at:true})),true);
 prepare(page,{},window(5,7));commit();assert.equal(dispatch(edge,JSON.stringify({edge:'end',at:true})),false);
 assert.throws(()=>prepare(()=>h('scroll',{onReachEnd(){}}),{}),/VIEW_PROP: onReachEnd is not a property of <scroll>/);
});


test('shrinking a list accepts the previous native window before refinement',()=>{
 reset();let count=1000;
 const page=()=>h(listTag,{count,row:i=>h('text',{},String(i))});
 prepare(page,{},window(997,1000));commit();
 count=1;
 let output=records(prepare(page,{},window(997,1000)));commit();
 assert.equal(output[0].fields.get('listCount'),1);
 assert.deepEqual(output.filter(x=>x.tag==='text').map(x=>x.text),['0']);
 count=0;output=records(prepare(page,{},window(0,1)));commit();
 assert.equal(output.length,1);assert.equal(output[0].fields.get('listLeading'),0);assert.equal(output[0].fields.get('listTrailing'),0);
 count=1000;prepare(page,{}, {root:{start:0,end:0,leading:0,trailing:0}});
 output=records(prepareWindows(window(0,3)));commit();assert.equal(output.filter(x=>x.tag==='text').length,3);
 assert.throws(()=>prepareWindows(window(0,1001)),/VIEW_LIST/);
});


test('nested list refinement isolates discarded windows and retains ordinary callbacks',()=>{
 reset();let calls=0,fail=false;
 const page=()=>h('view',{},
  h('button',{'data-testid':'ordinary',onClick:()=>calls++},'Ordinary'),
  h(listTag,{count:1,row:()=>h('view',{},h(listTag,{count:10,row:i=>{
   if(fail&&i===4)throw Error('nested row failed');
   return h('button',{'data-testid':`nested-${i}`,onClick:()=>calls++},String(i));
  }}))}));
 const first=records(prepare(page,{}));commit();
 const nestedId=first.filter(r=>r.tag==='list').at(-1).fields.get('listId');
 const ordinary=first.find(r=>r.id==='ordinary').fields.get('onClick');
 const original=first.find(r=>r.id==='nested-0').fields.get('onClick');
 const shift={ [nestedId]:{start:3,end:5,leading:300,trailing:500} };
 fail=true;assert.throws(()=>prepareWindows(shift),/nested row failed/);
 fail=false;
 let output=records(prepareWindows({}));
 assert.deepEqual(output.filter(r=>r.id.startsWith('nested-')).map(r=>r.id),['nested-0']);
 discard();assert.equal(dispatch(original),true);
 prepareWindows(shift);discard();
 output=records(prepareWindows({}));commit();
 assert.equal(output.find(r=>r.id==='nested-0').fields.get('onClick'),original);
 output=records(prepareWindows(shift));commit();
 assert.deepEqual(output.filter(r=>r.id.startsWith('nested-')).map(r=>r.id),['nested-3','nested-4']);
 assert.equal(dispatch(original),false);
 assert.equal(output.find(r=>r.id==='ordinary').fields.get('onClick'),ordinary);
 assert.equal(dispatch(ordinary),true);assert.equal(calls,2);
});

test('complete item keys describe offscreen lifetime without constructing offscreen rows',()=>{
 reset();let keys=['alpha','beta','gamma','delta'],visited=[];
 const page=()=>h(listTag,{count:keys.length,itemKeys:keys,row:i=>{
  visited.push(i);const value=useLocal(0);
  return h('button',{'data-testid':keys[i],onClick:()=>value.set(value.value+1)},`${keys[i]}:${value.value}`);
 }});
 let output=records(prepare(page,{},window(1,2)));commit();
 assert.deepEqual(visited,[1]);
 assert.deepEqual(output[0].fields.get('listItemKeys'),keys);
 dispatch(output.find(r=>r.id==='beta').fields.get('onClick'));
 keys=['beta','alpha','delta'];visited=[];
 output=records(prepare(page,{},window(0,1)));commit();
 assert.deepEqual(visited,[0]);
 assert.equal(output.find(r=>r.id==='beta').text,'beta:1','local identity follows key across row reorder');
 assert.deepEqual(output[0].fields.get('listItemKeys'),['beta','alpha','delta'],'offscreen removal reaches native');
 keys[2]='mutated';
 output=records(prepareWindows(window(0,1)));discard();
 assert.deepEqual(output[0].fields.get('listItemKeys'),['beta','alpha','delta'],'candidate snapshots the roster');
});

test('item key validation and failed anchor candidates preserve committed rows',()=>{
 reset();let keys=['alpha','beta'],anchor;
 const page=()=>h(listTag,{count:keys.length,itemKeys:keys,anchor,row:i=>h('button',{key:keys[i],'data-testid':keys[i],onClick(){}},keys[i])});
 let output=records(prepare(page,{},window(0,1)));commit();
 const original=output.find(r=>r.id==='alpha').fields.get('onClick');
 keys=['replacement','beta'];anchor={index:1,align:'end',seq:1};
 output=records(prepare(page,{},window(0,1)));
 assert.equal(output.find(r=>r.id==='replacement').text,'replacement','anchor seed cannot emit an old row under a new key');
 discard();assert.equal(dispatch(original),true);
 for(const itemKeys of [['same','same'],['only-one'],['ok',null],new Array(2),['ok','图'.repeat(100)],['ok','\ud800']]) {
  assert.throws(()=>prepare(()=>h(listTag,{count:2,itemKeys,row:i=>h('text',{},String(i))}),{}),/VIEW_LIST/);
 }
 assert.throws(()=>prepare(()=>h(listTag,{count:1,itemKeys:['declared'],row:()=>h('text',{key:'different'},'x')}),{}),/row key does not match/);
 assert.equal(dispatch(original),true);
});

test('item keys enforce a page-wide UTF-8 budget before lazy row construction',()=>{
 reset();const itemKeys=Array.from({length:1200},(_,i)=>String(i).padEnd(200,'x'));
 const list=()=>h(listTag,{count:itemKeys.length,itemKeys,row:i=>h('text',{},String(i))});
 assert.doesNotThrow(()=>prepare(list,{}));discard();
 assert.throws(()=>prepare(()=>h('view',{},list(),list()),{}),/itemKeys page budget/);
 const oversized=[...itemKeys,...itemKeys.map(key=>'y'+key)];
 assert.throws(()=>prepare(()=>h(listTag,{count:oversized.length,itemKeys:oversized,row:i=>h('text',{},String(i))}),{}),/itemKeys budget/);
});

test('offscreen keyed row state survives reorder but is released on semantic removal',()=>{
 reset();let keys=['alpha','beta','gamma'];
 const page=()=>h(listTag,{count:keys.length,itemKeys:keys,row:i=>{
  const value=useLocal(0);
  return h('button',{'data-testid':keys[i],onClick:()=>value.set(value.value+1)},`${keys[i]}:${value.value}`);
 }});
 let output=records(prepare(page,{},window(1,2)));commit();
 dispatch(output.find(r=>r.id==='beta').fields.get('onClick'));
 prepare(page,{},window(0,1));commit();
 keys=['alpha','gamma','beta'];prepare(page,{},window(0,1));commit();
 output=records(prepareWindows(window(2,3)));commit();
 assert.equal(output.find(r=>r.id==='beta').text,'beta:1');
 prepareWindows(window(0,1));commit();
 keys=['alpha','gamma'];prepare(page,{},window(0,1));commit();
 keys=['alpha','gamma','beta'];output=records(prepare(page,{},window(2,3)));commit();
 assert.equal(output.find(r=>r.id==='beta').text,'beta:0','removed identity cannot resurrect its old local state');
});

test('a List given the same frozen items keys them once, however many rows and renders',()=>{
 reset();const items=Object.freeze(Array.from({length:20000},(_,i)=>i));let keyed=0,tick=0;
 const page=()=>h(List,{items,getKey:i=>{keyed++;return String(i);},renderItem:i=>h('text',{'data-testid':`row-${i}`},`${i}:${tick}`)});
 prepare(page,{},{root:{start:0,end:3,leading:0,trailing:0}});commit();
 assert.equal(keyed,20000);
 const started=performance.now();
 for(tick=1;tick<=20;tick++){prepare(page,{},{root:{start:0,end:3,leading:0,trailing:0}});commit();}
 assert.equal(keyed,20000,'later renders reuse the keys');
 assert.ok(performance.now()-started<1000,`20 renders took ${performance.now()-started} ms`);
 const fresh=[...items];keyed=0;
 const unfrozen=()=>h(List,{items:fresh,getKey:i=>{keyed++;return String(i);},renderItem:i=>h('text',{},String(i))});
 prepare(unfrozen,{},{root:{start:0,end:3,leading:0,trailing:0}});commit();
 prepare(unfrozen,{},{root:{start:0,end:3,leading:0,trailing:0}});commit();
 assert.equal(keyed,40000,'an array that may change is keyed on every render');
});

test('a List whose frozen items extend the last ones keys only the new items',()=>{
 reset();let items=Object.freeze(Array.from({length:20000},(_,i)=>String(i))),keyed=0;
 const page=()=>h(List,{items,getKey:item=>{keyed++;return item;},renderItem:item=>h('text',{},item)});
 prepare(page,{},{root:{start:0,end:3,leading:0,trailing:0}});commit();
 items=Object.freeze([...items,...Array.from({length:2000},(_,i)=>String(20000+i))]);keyed=0;
 prepare(page,{},{root:{start:0,end:3,leading:0,trailing:0}});commit();
 assert.equal(keyed,2000);
 items=Object.freeze([...items.slice(0,21999),'0']);
 assert.throws(()=>prepare(page,{},{root:{start:0,end:3,leading:0,trailing:0}}),/duplicate itemKey/,'a duplicate in the new part is still refused');
});

test('over new items, a pure row stands while its frozen item is the same object',()=>{
 reset();let built=[];
 const item=n=>Object.freeze({id:n,count:0});
 let items=Object.freeze([item(0),item(1),item(2),item(3)]);
 const renderItem=Object.assign(row=>{built.push(row.id);return h('text',{'data-testid':`r${row.id}`},`${row.id}:${row.count}`);},{__lxRow:'site'});
 const getKey=row=>String(row.id);
 const page=()=>h(List,{items,getKey,renderItem});
 const id=records(prepare(page,{data:{},env:{}})).find(r=>r.tag==='list').fields.get('listId');commit();
 const win={[id]:{start:0,end:3,leading:0,trailing:0}};
 prepare(page,{data:{},env:{}},win);commit();
 built=[];items=Object.freeze([items[0],Object.freeze({id:1,count:5}),items[2],items[3]]);
 const out=records(prepare(page,{data:{},env:{}},win));commit();
 assert.deepEqual(built,[1],'only the changed record renders');
 assert.deepEqual(out.filter(r=>r.id).map(r=>r.text),['0:0','1:5','2:0']);
});

test('a patched frozen array under the same keys reuses the earlier keys',()=>{
 reset();let keyed=0;
 let items=Object.freeze(Array.from({length:5000},(_,i)=>Object.freeze({id:i})));
 const getKey=row=>{keyed++;return String(row.id);};
 const page=()=>h(List,{items,getKey,renderItem:row=>h('text',{},String(row.id))});
 prepare(page,{},{root:{start:0,end:3,leading:0,trailing:0}});commit();
 keyed=0;items=Object.freeze(items.map((row,i)=>i===7?Object.freeze({id:7,more:1}):row));
 prepare(page,{},{root:{start:0,end:3,leading:0,trailing:0}});commit();
 assert.equal(keyed,1,'only the replaced item is keyed');
 keyed=0;items=Object.freeze(items.map((row,i)=>i===0?Object.freeze({id:7}):row));
 assert.throws(()=>prepare(page,{},{root:{start:0,end:3,leading:0,trailing:0}}),/duplicate itemKey/,'a changed key is checked again');
});

test('a dev session hears once per List that mutable items re-render every row',()=>{
 reset();const warnings=[];globalThis.__lingxiaWarn=message=>warnings.push(message);
 try {
  let items=[{id:'a'},{id:'b'}];const frozen=Object.freeze(['x','y']);
  const page=()=>h('page',{},
   h(List,{'data-testid':'mutable',items,getKey:item=>item.id,renderItem:item=>h('text',{},item.id)}),
   h(List,{'data-testid':'frozen',items:frozen,getKey:item=>item,renderItem:item=>h('text',{},item)}));
  prepare(page,{},window(0,2));commit();
  items=[...items,{id:'c'}];prepare(page,{},window(0,3));commit();
  assert.equal(warnings.length,1,warnings.join('\n'));
  assert.match(warnings[0],/^VIEW_LIST: <List> "mutable" got items that are not frozen/);
  assert.match(warnings[0],/Object\.freeze each item/);
 } finally { delete globalThis.__lingxiaWarn; }
});

test('outside a dev session a mutable items array says nothing',()=>{
 reset();assert.equal(globalThis.__lingxiaWarn,undefined);
 const page=()=>h(List,{items:['a'],getKey:item=>item,renderItem:item=>h('text',{},item)});
 prepare(page,{},window(0,1));commit();
});

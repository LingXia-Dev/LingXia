import { useMotion, useCompass, cx, List, useEnv, useLocal, useRead, useAction, useChannel, useConfirmLeave, useElement, useEditor, useCanvas, useView, type Channel, type PageChannel, type Stream, type Props, type ViewProps, type VectorProps, type ButtonProps, type View, type PageView, type Local, type JSX, type TextChangeEvent, type TextBindingProps, type BindingProps, type RangeBindingProps, type OpenProps, type CallAction, type StreamAction, type ViewActions } from '../../src/index.js';

// A role is typed per element, so a component forwarding to a <view> takes ViewProps.
function Card(props: ViewProps) { return <view {...props}/>; }
// @ts-expect-error Props carries every role, and a <view> takes only its own.
function Loose(props: Props) { return <view {...props}/>; }
// A wrapper that fixes some props forwards the rest, whatever companion rules they carry.
function Icon({ name, ...props }: Omit<VectorProps, 'paths'> & { name: string }) { return <vector {...props} paths={[{ d: name }]}/>; }
function Shell({ className, ...props }: ViewProps) { return <view {...props} className={cx('p-2', className)}/>; }
function Press({ className, ...props }: ButtonProps) { return <button {...props} className={cx('p-2', className)}/>; }
export function render(view: View<{ save(value: string): Promise<void> }, { title: string; rows: { text: string }[]; pair: [string, number] }>) {
  const draft = useLocal('');
  const checked = useLocal(false);
  const volume = useLocal(1);
  const nested = useLocal({items: [{title: 'one'}], pair: ['one', 1] as [string, number]});
  nested.set(nested.value);
  nested.set({...nested.value, items: [...nested.value.items, {title: 'two'}]});
  volume.set(level => level + 0.1);
  nested.set(latest => ({...latest, items: [...latest.items, {title: 'three'}]}));
  // @ts-expect-error an updater returns the cell's type
  volume.set(level => String(level));
  // @ts-expect-error the latest value an updater gets is immutable
  nested.set(latest => { latest.items.push({title: 'four'}); return latest; });
  // @ts-expect-error local snapshots are recursively immutable
  nested.value.items.push({title: 'two'});
  // @ts-expect-error nested local records are immutable
  nested.value.items[0].title = 'two';
  // @ts-expect-error local tuples preserve readonly positions
  nested.value.pair[1] = 2;
  view.actions.save(view.data.title);
  // @ts-expect-error data is the page contract, not an untyped dictionary
  view.data.missing;
  // @ts-expect-error page data is immutable
  view.data.title = 'replacement';
  // @ts-expect-error nested records are frozen by the runtime too
  view.data.rows[0].text = 'replacement';
  // @ts-expect-error replicated arrays cannot be mutated in View code
  view.data.rows.push({ text: 'new' });
  // @ts-expect-error tuples retain both their positions and readonly contract
  view.data.pair[1] = 2;
  const pairValue: number = view.data.pair[1];
  // @ts-expect-error action payload type comes from the contract
  view.actions.save(3);
  // @ts-expect-error bound editors cannot also be controlled
  const input = <input bind={draft} value="conflict"/>;
  // @ts-expect-error textarea preserves the binding union
  const textarea = <textarea bind={draft} value="conflict"/>;
  // Beside bind, onChange hears each change, typed as the cell's value.
  const heard = <textarea bind={draft} onChange={(value, event) => {
    const change: TextChangeEvent = event;
    if (!change.composing) void value.length;
    // @ts-expect-error the editor owns the event
    event.composing = true;
  }}/>;
  const type = view.data.title ? 'number' : 'text';
  <input type={type} onChange={(value, event) => { draft.set(value); void event.timeStamp.toFixed(); }}/>;
  const binding: TextBindingProps = { bind: draft, onChange: (_, event) => void event.composing };
  <textarea {...binding}/>;
  <textarea value={draft.value} onChange={draft.set}/>;
  // @ts-expect-error a select reports only the value
  <select options={[]} onChange={(value: string, event: TextChangeEvent) => {}}/>;
  <input type="date" {...binding}/>;
  <input type="time" onChange={(value, event) => { void value.length; void event.composing; }}/>;
  // @ts-expect-error Omit must not erase the search binding union
  const search = <input type="search" bind={draft} value="conflict"/>;
  // @ts-expect-error style properties are checked per element
  const misplaced = <text style={{alignItems: 'center'}}/>;
  // @ts-expect-error grid columns are a style, not a prop
  const columns = <view className="grid" columns={2}/>;
  const grid = <view className="grid" style={{gridTemplateColumns: 2}}><text style={{lineClamp: 2}}>Card</text></view>;
  const disabled = <button disabled onClick={() => {}}>Save</button>;
  // @ts-expect-error controls are disabled, not enabled
  const enabled = <button enabled={false}/>;
  const composed = <button onClick={() => {}}><vector paths={[{d: 'M0 0'}]}/><text>Inbox</text></button>;
  const named = <switch bind={checked} aria-label="Sync"/>;
  // @ts-expect-error boolean binding has one owner
  const toggle = <switch bind={checked} value={false}/>;
  const toggleHeard = <switch bind={checked} onChange={on => void (on === true)}/>;
  // @ts-expect-error checkbox preserves the binding union
  const checkbox = <checkbox bind={checked} value={false}/>;
  // @ts-expect-error numeric binding has one owner
  const slider = <slider bind={volume} value={1} aria-label="Volume"/>;
  // @ts-expect-error objects are not renderable children
  const child = <Card>{{ arbitrary: true }}</Card>;
  // @ts-expect-error native text accepts text and runs, not objects
  const nestedText = <text>{{ arbitrary: true }}</text>;
  const rich = <text>Read <span className="font-bold">this</span> or <link onClick={() => {}}>that</link></text>;
  // @ts-expect-error an editor's children are text runs, not objects
  const inputChildren = <input value="x">{{ arbitrary: true }}</input>;
  const inputRuns = <textarea value="a b"><span className="font-bold">a</span> b</textarea>;
  // @ts-expect-error the list element is reached only through <List>
  const rawList = <list count={0} row={() => <text/>}/>;
  const layout = <view className="flex flex-col md:flex-row" style={{flexDirection:'row-reverse'}}/>;
  const meaningfulImage = <image src="photo.png" alt="A mountain lake"/>;
  const recoverableImage = <image src="photo.png" retryKey="1" onLoad={()=>{}} onError={()=>{}}/>;
  const namedInput = <input aria-label="Name" bind={draft}/>;
  const decorativeImage = <image src="texture.png" alt=""/>;
  // @ts-expect-error alternative text must be text
  const invalidAlt = <image src="photo.png" alt={3}/>;
  const sheet = <popover id="s" mode="manual" role="dialog" aria-modal aria-label="Sheet"/>;
  // @ts-expect-error roles are a closed set.
  const banner = <view role="banner"/>;
  const composite = [<button role="tab" onClick={() => {}}>A</button>, <view role="tablist"/>, <input role="combobox" aria-label="City"/>,
    <dialog open role="alertdialog" aria-label="Delete"/>, <text role="img" aria-label="4 of 5">★★★★☆</text>];
  // @ts-expect-error role="tab" belongs on a <button>.
  const tabOnView = <view role="tab"/>;
  // @ts-expect-error role="tablist" belongs on a <view>.
  const tablistOnButton = <button role="tablist" onClick={() => {}}>x</button>;
  // @ts-expect-error role="spinbutton" belongs on an <input>.
  const spinOnText = <text role="spinbutton">1</text>;
  const menuLink = <button role="menuitem" to={{ page: 'settings' }}><text>Settings</text></button>;
  // @ts-expect-error a <button to> takes only role="menuitem".
  const tabLink = <button role="tab" to={{ page: 'settings' }}><text>Settings</text></button>;
  // @ts-expect-error a <button to> follows its link and has no action of its own.
  const clickLink = <button to={{ page: 'settings' }} onClick={() => {}}>Settings</button>;
  const run = <text>A <span className="font-bold" data-testid="b">b</span></text>;
  // @ts-expect-error a <span> is a run of its <text>; the id goes on the <text>.
  const runId = <text><span id="x">b</span></text>;
  // @ts-expect-error a run carries no role of its own.
  const runRole = <text><span role="heading">b</span></text>;
  const menu = <popover id="m" open onOpenChange={(open: boolean) => {}} anchor="b" onCloseRequest={event => { if (event.reason === 'outside') event.preventDefault(); }}/>;
  // A popover with neither open nor bind is its invokers'; onOpenChange still follows it.
  const invoked = <popover id="i" onOpenChange={(open: boolean) => {}}/>;
  // A component forwards the binding forms whole.
  const Field = (props: BindingProps<string> & { label: string }) => <input aria-label={props.label} {...props}/>;
  const Sheet = (props: OpenProps & { label: string }) => <dialog aria-label={props.label} {...props}/>;
  const forwarded = [<Field label="Name" bind={draft}/>, <Sheet label="Sheet" open/>, ((range: RangeBindingProps) => <slider aria-label="Range" {...range}/>)];
  const boundMenu = <popover id="b" bind={checked}/>;
  const boundSheet = <dialog bind={checked} aria-label="Sheet" onCloseRequest={event => void event.defaultPrevented}/>;
  // @ts-expect-error a dialog takes open or bind: nothing else opens it.
  const unopened = <dialog aria-label="Sheet"/>;
  // @ts-expect-error open and bind are two ways to say the same thing.
  const twice = <dialog open bind={checked} aria-label="Sheet"/>;
  // @ts-expect-error bind on an overlay takes a boolean local.
  const wrongBind = <popover id="w" bind={draft}/>;
  // @ts-expect-error a close reason is one the engine sends.
  const badReason = <popover id="r" onCloseRequest={event => event.reason === 'tap'}/>;
  const note = <popover id="n" mode="manual" open closeAfterMs={3000}/>;
  // @ts-expect-error open and onOpenChange belong on overlays, not <view>.
  const unpopped = <view open onOpenChange={(open: boolean) => {}}/>;
  const sheet2 = <view drag="y" dragSnapPoints={[0, '50%']} aria-label="Sheet" aria-actions="close" onDragEnd={({ index }) => {}}/>;
  const swipeCard = <view aria-label="Card" aria-actions="next" onPointer={() => {}}/>;
  // @ts-expect-error dragSnapPoints needs drag.
  const undragged = <view aria-label="Sheet" dragSnapPoints={[0, 100]}/>;
  const pager = (at: number, go: (index: number) => void) => <scroll snapIndex={at} onSnapIndexChange={go}/>;
  const detent = (at: number, go: (index: number) => void) => <view drag="y" dragSnapPoints={[0, 200]} snapIndex={at} onSnapIndexChange={go} aria-label="Sheet"/>;
  // @ts-expect-error snapIndex needs onSnapIndexChange.
  const unheard = <scroll snapIndex={0}/>;
  // @ts-expect-error snapBind and snapIndex both set the snap index.
  const both = (cell: Local<number>) => <scroll snapBind={cell} snapIndex={0}/>;
  // @ts-expect-error onSnapIndexChange comes with snapIndex.
  const deaf = <scroll onSnapIndexChange={() => {}}/>;
  // @ts-expect-error a <text> takes no container role.
  const textRole = <text role="tablist">x</text>;
  // @ts-expect-error an <image> keeps its own role.
  const imageRole = <image src="a.png" alt="" role="img"/>;
  // @ts-expect-error a <scroll> takes container roles only.
  const scrollRole = <scroll role="tab"/>;
  // @ts-expect-error a heading's aria-level is 1..6.
  const deepHeading = <text role="heading" aria-level={7}>Go</text>;
  // @ts-expect-error a <dialog> keeps its own role.
  const dialogRole = <dialog open role="group" aria-label="x"/>;
  // @ts-expect-error aria states are booleans.
  const state = <button aria-pressed="yes">Go</button>;
  // @ts-expect-error unknown style keys are refused.
  const unknownStyle = <view style={{ float: 'left' }}/>;
  // @ts-expect-error sizeClass is compact or regular.
  const wide = useEnv().sizeClass === 'wide';
  return <Card>
    <text>{view.data.title}{false}{null}{['hello', 1]}</text>
    <input bind={draft}/><textarea bind={draft}/><input type="search" bind={draft}/>
    <checkbox bind={checked}/><switch bind={checked}/>
    <slider bind={volume} aria-label="Volume"/>
    <input value={draft.value} onChange={draft.set}/>
  </Card>;
}

declare const actions: {
  load: CallAction<[{ id: number }], { title: string }>;
  watch: StreamAction<[{ count: number }], { token: string }, number>;
  invalid(first: number, second: number): Promise<void>;
};
export function resources() {
  const request = useRead(actions.load, { params: {id:1} });
  request.value?.title.toUpperCase();
  if (request.status === 'done') request.value.title.toUpperCase();
  if (request.status === 'failed') request.error.code.toUpperCase();
  // @ts-expect-error value may be null before the load is done
  request.value.title;
  useRead(actions.load, { params: {id:1}, enabled: false });
  useRead(actions.load, { enabled: false });
  // @ts-expect-error an enabled read needs the action payload
  useRead(actions.load, { enabled: true });
  // @ts-expect-error only a page action can be read
  useRead(async () => 1);
  // @ts-expect-error a wrapper has no action identity
  useRead(() => actions.load({ id: 1 }));
  // @ts-expect-error only a page action can be run
  useAction(async () => 1);
  // @ts-expect-error unary payload is inferred from the action
  useRead(actions.load, { params: {id:'one'} });
  // @ts-expect-error a required payload cannot be omitted
  useRead(actions.load);
  const stream = useAction(actions.watch, {onData(value) {
    value.token.toUpperCase();
    // @ts-expect-error chunk type is inferred from the action
    value.missing;
  }});
  stream.result?.toFixed();
  if (stream.status === 'done') stream.result.toFixed();
  // @ts-expect-error a stream whose items go to onData has no value
  stream.value;
  stream.run({count:2});
  // @ts-expect-error stream start payload follows the action
  stream.run({count:'two'});
  // @ts-expect-error stream payload is required
  stream.run();
  // @ts-expect-error unary actions cannot become streams
  useAction(actions.load, {onData() {}});
  // @ts-expect-error page actions accept at most one JSON payload
  useRead(actions.invalid, { params: 1 });
}

export function localDomain() {
  interface Draft { title: string; note?: string; nested?: { count: number } }
  const draft = useLocal<Draft>({title:'', note:undefined});
  draft.set({title:'two', nested:undefined});
  useLocal({note:undefined, nested:{note:undefined}});
  useLocal<{ q: string | undefined }>({ q: undefined });
  const query = useView<{ search(payload: { q: string | undefined }): Promise<void> }>();
  void query.actions.search({ q: undefined });
  // @ts-expect-error required in the input even when its value can be omitted on the wire
  void query.actions.search({});
  interface Doc { blocks: { id: string; attrs?: Record<string, unknown> }[]; meta: Record<string, unknown> }
  const doc = useLocal<Doc>({blocks:[{id:'a', attrs:{level:2}}], meta:{}});
  doc.set(latest => ({...latest, meta:{...latest.meta, title:'x'}}));
  // @ts-expect-error Date is not JSON-shaped local state
  useLocal(new Date());
  // @ts-expect-error functions cannot be local state
  useLocal(() => 1);
  // @ts-expect-error nested functions cannot be local state
  useLocal({callback: () => 1});
  // @ts-expect-error undefined is not an array element
  useLocal([undefined]);
  // @ts-expect-error undefined is not a root value
  useLocal(undefined);
}
interface Payload { items: { title: string }[] }
declare const load: CallAction<[], Payload>;
declare const watch: StreamAction<[], Payload, Payload>;
declare const channel: Channel<Payload>;
declare const updates: ViewActions<{ updates: (params: { room: string }, channel: PageChannel<Payload, string>) => void }>['updates'];
export async function readonlyResources() {
  const request = useRead(load);
  // @ts-expect-error request snapshots are frozen
  request.value?.items.push({title:'new'});
  const stream = useAction(watch, {onData(value) {
    // @ts-expect-error resource chunks are frozen
    value.items[0].title = 'new';
  }});
  // @ts-expect-error stream results are frozen
  stream.result?.items.pop();
  useChannel(updates, {params: {room: 'a'}, onData(message) {
    // @ts-expect-error channel messages are frozen
    message.items.pop();
  }});
  // @ts-expect-error channel params follow the handler
  useChannel(updates, {params: {room: 1}});
  const quiet = useAction(watch);
  quiet.error?.code.toUpperCase();
  if (quiet.status === 'streaming') quiet.value.items.length;
  const field = useElement(), pad = useCanvas();
  <view ref={field}/>;
  <canvas ref={pad} aria-label="Pad"/>;
  // @ts-expect-error a canvas handle attaches to a <canvas>
  <view ref={pad}/>;
  // @ts-expect-error a <canvas> takes a useCanvas handle
  <canvas ref={field} aria-label="Pad"/>;
  const guard = useConfirmLeave({enabled: true});
  guard.leave();
  guard.stay();
  useEnv().pointer satisfies 'fine' | 'coarse';
  // Handlers hear named events with the web's field names.
  <button onClick={event => { event.detail satisfies number; event.shiftKey satisfies boolean; event.source satisfies 'touch' | 'mouse' | 'pen' | 'keyboard' | 'assistive'; }}/>;
  <input aria-label="Title" value="" heldKeys={{ Space: event => {
    event.key satisfies 'Space'; event.held satisfies boolean; event.timeStamp satisfies number;
  } }} />;
  <view middleButton onPointer={event => { event.button satisfies 'primary' | 'middle'; event.pointerType satisfies 'touch' | 'mouse' | 'pen'; event.metaKey satisfies boolean; }}
    onWheel={event => event.deltaY satisfies number} onPinch={event => event.panX satisfies number} aria-label="Map"
    onLayout={event => event.maxContentWidth satisfies number} onContextMenu={event => event.source satisfies 'touch' | 'mouse' | 'keyboard'}/>;
  <image src="a.png" alt="" onError={event => event.error.code satisfies string}/>;
  // @ts-expect-error a pointer handler never hears a keyboard step; that is onAdjust's
  <view onPointer={event => event.phase === 'increment'}/>;
  const typedView = useView<{ save(name: string): Promise<boolean>; bad(a: string, b: number): Promise<void>; watch(): AsyncGenerator<number, string, void>; feed: typeof updates }, { count: number }>();
  typedView.data.count satisfies number;
  // A branded string stays a string. Only read-only projections widen.
  const preference: string = useView<{}, { language: 'auto' | (string & {}) }>().data.language;
  const narrow = useLocal<'a' | 'b'>('a');
  const readable: Pick<Local<string>, 'value'> = narrow;
  // @ts-expect-error a wider cell could write an arbitrary string
  const wide: Local<string> = narrow;
  // @ts-expect-error a nullable alias could write null
  const nullable: Local<number | null> = useLocal(1);
  void [readable, wide, nullable];
  // @ts-expect-error typed data refuses unknown fields
  typedView.data.missing;
  typedView.actions.save('ok') satisfies Promise<boolean>;
  // A union payload stays one parameter: the action takes the union and hands off as a change handler.
  const modes = useView<{ pick(mode: 'light' | 'dark' | 'auto'): Promise<void> }>().actions;
  const chosen = 'dark' as 'light' | 'dark' | 'auto';
  modes.pick(chosen);
  const onModeChange: (value: 'light' | 'dark' | 'auto') => void = modes.pick;
  // @ts-expect-error a value outside the union is refused
  modes.pick('dim');
  typedView.actions.watch() satisfies Stream<number, string>;
  useChannel(typedView.actions.feed, {params: {room: 'a'}});
  // @ts-expect-error actions with more than one argument are not callable from the View
  typedView.actions.bad('a', 1);
  // @ts-expect-error a typed View refuses an action name its Logic lacks
  typedView.actions.sav('ok');
  // @ts-expect-error a required payload is required
  typedView.actions.save();
  // Untyped, the View has no actions: a misspelling fails here, not at run time.
  // @ts-expect-error an untyped useView() has no actions
  useView().actions.misspelled({ wrong: 1 });
  // @ts-expect-error an untyped View has no actions
  ((view: View) => view.actions.save);
  // @ts-expect-error an untyped PageView has no actions
  ((view: PageView) => view.actions.save);
  const textCell = useLocal('hello');
  // @ts-expect-error a cell holds state; focus is on an element or editor handle
  textCell.focus();
  const editor = useEditor();
  editor.setSelection(0, 1);
  editor.replaceRange(0, 1, 'x');
  editor.focus();
  <input aria-label="Note" bind={textCell} ref={editor}/>;
  // @ts-expect-error only an input or textarea takes an editor handle
  <view ref={editor}/>;
  request.stale satisfies boolean;
  const direct = watch();
  // @ts-expect-error direct stream promise results are frozen
  (await direct.result).items.pop();
  // @ts-expect-error a page reads a stream by iterator and result, not by listener
  direct.on('data', () => {});
  channel.onData(value => {
    // @ts-expect-error channel handlers receive snapshots
    value.items.pop();
  }, { signal: AbortSignal.timeout(1000) });
  for await (const value of direct) {
    // @ts-expect-error async stream iteration receives snapshots
    value.items.pop();
  }
  for await (const value of channel) {
    // @ts-expect-error async channel iteration receives snapshots
    value.items.pop();
  }
}
function Forward({children}: {children: JSX.Element}) { return children; }
function Optional(): JSX.Element | null { return null; }
export function composition() { return <view><Forward><text>One</text></Forward><Optional/></view>; }
function Empty() { return false; }
export function listComposition() {
  return <view><Empty/><List items={[{id:'one', title:'One'}]} getKey={item => item.id} renderItem={item => <text>{item.title}</text>}/></view>;
}
declare const readonlyView: View<{load(): Promise<Payload>}>;
export async function readonlyAction() {
  // @ts-expect-error direct action results are frozen on the View side
  (await readonlyView.actions.load()).items.pop();
}

export function Joined({ on, size }: { on: boolean; size: 'sm' | 'md' }) {
  const sizes = { sm: 'p-1', md: 'p-2' } as const;
  return <text className={cx('text-sm', sizes[size], on && 'font-bold', { 'opacity-50': !on }, ['grow', null])}>x</text>;
}
// @ts-expect-error cx takes class text, maps and arrays, not functions
cx(() => 'p-1');

// `View<typeof page>`: a `definePage` type supplies data and actions.
type CounterPage = {
  readonly data: { count: number };
  readonly actions: { inc(by: number): Promise<void> };
  readonly __lxPage: { readonly params: {}; readonly result: never; readonly messages: never };
};
export function counter({ data, actions }: View<CounterPage>) {
  const count: number = data.count;
  actions.inc(count);
  // @ts-expect-error action payloads come from the page
  actions.inc('one');
  // @ts-expect-error page data is immutable
  data.count = 2;
  return <text>{String(count)}</text>;
}

// data-* props are typed, so a component's props object can carry one and its value is checked.
const marked: ViewProps = { 'data-state': 'open', 'data-index': 2, 'data-active': true };
const markedView = <view {...marked} data-side="start"/>;
// @ts-expect-error a data-* value is text, a number or a flag
const objectData: ViewProps = { 'data-meta': { a: 1 } };

// Actions as a page's Logic declares them, as `./$types` hands them over.
type LogicActions = {
  pick(): Promise<{ path: string }>;
  open(input: { path: string }): Promise<void>;
  progress(input: { url: string }): AsyncGenerator<{ fraction: number }, { path: string }>;
};
export function handlers({ actions }: View<LogicActions>) {
  const handed = <button onClick={actions.pick}/>;
  // @ts-expect-error a handler gets no payload; wrap an action that takes one
  const missing = <button onClick={actions.open}/>;
  const wrapped = <button onClick={() => actions.open({ path: 'a.pdf' })}/>;
  const stream = useAction(actions.progress, { onData: step => { const fraction: number = step.fraction; } });
  const path: string | undefined = stream.result?.path;
  return <view>{handed}{missing}{wrapped}<Icon name="M0 0L1 1" onPointer={() => {}} pointerAxis="x"/><Shell/><Press drag="x" dragSnapPoints={[0, 40]}/></view>;
}

function SensorBadge() {
  const compass = useCompass();
  // @ts-expect-error Only frame mode has current.
  void compass.current;
  const motion = useMotion({ mode: 'frame' });
  // Options kept in a variable pick the same reading.
  const options = { mode: 'frame' as const, smoothingMs: 45 };
  void useCompass(options).current?.headingDeg;
  // @ts-expect-error Frame mode has no value.
  void useMotion(options).value;
  const inspect = () => {
    const sample = motion.current;
    if (sample) {
      // @ts-expect-error A device without three-axis tracking has no attitude.
      void sample.attitude.w;
      if (sample.attitude) void (sample.attitude.w + sample.tilt.pitchDeg);
    }
  };
  return <button onClick={inspect}>{String(compass.value?.headingDeg ?? 0)}</button>;
}

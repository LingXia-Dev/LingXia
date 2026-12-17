import type { LxChannel, LxStream } from "@lingxia/webview/bridge";
import type { PageChannel } from "@lingxia/logic/page";
import type { PageActions } from "../../dist/runtime/index.js";
import {
  useAction,
  useBackHandler,
  useChannel,
  useConfirmLeave,
  useRead,
  isLxError,
  useView,
  type ActionOutcome,
  type LeaveReason,
  type LxError,
} from "../../dist/react/index.js";
import * as LxReact from "../../dist/react/index.js";

type Chunk = { n: number };
declare const none: () => LxStream<Chunk, "done">;
declare const required: (params: { query: string }) => LxStream<Chunk, "done">;
declare const load: (params: { id: string }) => Promise<{ title: string }>;
declare const list: () => Promise<string[]>;
declare const save: (params: { title: string }) => Promise<void>;
declare const channel: (params: { room: string }) => Promise<LxChannel<{ text: string }, { text: string }>>;
type LogicEnd<Send, Receive> = PageChannel<Send, Receive>;
declare const tickerAction: (params: undefined, ch: LogicEnd<{ price: number }, { symbol: string }>) => Promise<void>;
declare const roomAction: (params: { room: string }, ch: LogicEnd<{ text: string }, never>) => Promise<void>;

export function Requests() {
  // A request loads after commit and when `params` change; `enabled: false` holds it off.
  const item = useRead(load, { params: { id: "1" } });
  const loading: boolean = item.pending;
  if (item.status === "done") {
    const title: string = item.value.title;
    void title;
  }
  if (item.status === "failed") {
    const error: LxError = item.error;
    const stale: boolean = item.stale;
    void error; void stale;
  }
  // @ts-expect-error `value` may be null until a load is done
  void item.value.title;
  void item.reload();
  useRead(load, { params: { id: "1" }, enabled: false });
  const all = useRead(list);
  if (all.status === "done") void all.value.length;
  useRead(list, { enabled: false });
  // @ts-expect-error the payload has its action's type
  useRead(load, { params: { id: 1 } });
  // @ts-expect-error a required payload must be passed
  useRead(load);
  // @ts-expect-error an action without a payload takes none
  useRead(list, { params: 1 });

  // A streaming request: `value` is the latest item, `result` the return once done.
  const feed = useRead(required, { params: { query: "x" } });
  if (feed.status === "streaming") void (feed.value.n satisfies number);
  if (feed.status === "done") void (feed.result satisfies "done");
  const statuses: "idle" | "pending" | "streaming" | "done" | "failed" = feed.status;
  void loading; void statuses;
  return null;
}

export function Actions() {
  // A unary action's `run` never rejects: it resolves an outcome.
  const saving = useAction(save);
  const outcome: Promise<ActionOutcome<void>> = saving.run({ title: "a" });
  void outcome.then((done) => (done.ok ? done.value satisfies null : done.error.code));
  // @ts-expect-error the payload has its action's type
  void saving.run({ title: 1 });
  const loading = useAction(load);
  if (loading.status === "done") void (loading.value.title satisfies string);
  if (loading.status === "failed") void (loading.error satisfies LxError);
  // A unary action cancels as a stream does, and `run` takes a signal after the payload.
  loading.cancel();
  if (loading.status === "canceled") void (loading.error satisfies null);
  void loading.run({ id: "1" }, { signal: AbortSignal.timeout(1000) });
  // @ts-expect-error no payload means an explicit undefined before options
  void useAction(list).run({ signal: new AbortController().signal });
  void useAction(list).run(undefined, { signal: new AbortController().signal });
  // @ts-expect-error call options take only `signal`
  void loading.run({ id: "1" }, { timeout: 1 });

  // A streaming action starts on `run`, with its payload there.
  const a = useAction(none);
  void a.run();
  a.cancel();
  if (a.status === "streaming") void (a.value.n satisfies number);
  if (a.status === "done") void (a.result satisfies "done");
  const status: "idle" | "pending" | "streaming" | "done" | "failed" | "canceled" = a.status;
  const b = useAction(required);
  void b.run({ query: "x" }).then((done) => (done.ok ? (done.value satisfies "done") : done.error.code));
  // @ts-expect-error the payload has its method's type
  void b.run({ query: 1 });

  // With `onData` the items go to the callback, not to `value`.
  const c = useAction(none, { onData: (chunk) => void (chunk.n satisfies number) });
  if (c.status === "done") void c.result;
  // @ts-expect-error no `value` with `onData`
  void c.value;
  void status;
  return null;
}

export function Channels() {
  const session = useChannel(channel, { params: { room: "a" }, onData: (message) => void message.text });
  session.send({ text: "hi" });
  // @ts-expect-error no `value` with `onData`
  void session.value;
  if (session.status === "failed") void (session.error satisfies LxError);
  const state: "closed" | "connecting" | "connected" | "failed" = session.status;
  // @ts-expect-error the channel needs its payload
  useChannel(channel);
  const room = useChannel(channel, { params: { room: "a" } });
  const last: string | undefined = room.value?.text;
  const connecting: boolean = room.pending;

  // A page action that takes a channel opens as one, typed from its Logic signature.
  const ticker = useChannel(tickerAction, { onData: (tick) => void tick.price });
  ticker.send({ symbol: "AAPL" });
  // @ts-expect-error the View sends what Logic receives
  ticker.send({ price: 1 });
  const quotes = useChannel(tickerAction);
  void (quotes.value?.price satisfies number | undefined);
  useChannel(roomAction, { params: { room: "a" } });
  // @ts-expect-error the channel action needs its params
  useChannel(roomAction);
  void state; void last; void connecting;
  return null;
}

export function Leaving() {
  const guard = useConfirmLeave();
  const leaving: LeaveReason | null = guard.leaving;
  guard.stay();
  guard.leave();
  useConfirmLeave({ enabled: false });
  useBackHandler(() => undefined);
  useBackHandler(() => undefined, { enabled: false });
  // @ts-expect-error the handler comes first
  useBackHandler(true, () => undefined);
  void leaving;
  return null;
}

// @ts-expect-error folded into useAction
void LxReact.useStream;
// @ts-expect-error renamed useConfirmLeave
void LxReact.useLeaveGuard;

// Untyped actions take one optional payload.
export function Untyped() {
  const { actions } = useView();
  void actions.save();
  void actions.save({ id: "a" });
  return null;
}

// The View side of a page contract.
type Actions = PageActions<{
  save(value: { id: string }): Promise<void>;
  move(from: string, to: string): void;
  feed(): AsyncGenerator<Chunk, "end", unknown>;
}>;
declare const actions: Actions;
void actions.save({ id: "a" });
// @ts-expect-error a page action takes at most one JSON payload
actions.move("a", "b");
const feed: LxStream<Chunk, "end"> = actions.feed();
void feed;

// A rejected action call narrows by code, as a hook's `error` does.
export async function catchAction() {
  try {
    await actions.save({ id: "a" });
  } catch (e) {
    if (isLxError(e, "E_NOT_FOUND")) {
      const code: "E_NOT_FOUND" = e.code;
      const message: string = e.message;
      void code; void message;
    }
  }
}

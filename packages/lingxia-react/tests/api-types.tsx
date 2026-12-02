import type { LxChannel, LxStream } from "@lingxia/bridge";
import type { PageChannel } from "@lingxia/logic/page";
import type { PageActions } from "@lingxia/page-runtime";
import {
  useAction,
  useChannel,
  useLeaveGuard,
  useRequest,
  useStream,
  useView,
  type ActionOutcome,
  type LeaveReason,
} from "../dist/index.js";

type Chunk = { n: number };
declare const none: () => LxStream<Chunk, "done">;
declare const required: (params: { query: string }) => LxStream<Chunk, "done">;
declare const load: (params: { id: string }) => Promise<{ title: string }>;
declare const save: (params: { title: string }) => Promise<void>;
declare const channel: (params: { room: string }) => Promise<LxChannel<{ text: string }, { text: string }>>;
type LogicEnd<Send, Receive> = PageChannel<Send, Receive>;
declare const tickerAction: (params: undefined, ch: LogicEnd<{ price: number }, { symbol: string }>) => Promise<void>;
declare const roomAction: (params: { room: string }, ch: LogicEnd<{ text: string }, never>) => Promise<void>;

export function Hooks() {
  // A stream starts on `start`, with its payload there.
  const a = useStream(none, { onData: (chunk) => void chunk.n });
  const latest: { readonly n: number } | null = a.data;
  const result: "done" | null = a.result;
  const status: "idle" | "streaming" | "completed" | "canceled" | "failed" = a.status;
  a.start();
  const b = useStream(required);
  b.start({ query: "x" });
  // @ts-expect-error the payload has its method's type
  b.start({ query: 1 });

  // A request loads on mount and when its payload changes; null pauses it.
  const item = useRequest(load, { id: "1" });
  const title: string | undefined = item.value?.title;
  const stale: boolean = item.stale;
  useRequest(null);
  // @ts-expect-error the payload has its action's type
  useRequest(load, { id: 1 });

  // An action's `run` never rejects: it resolves an outcome.
  const saving = useAction(save);
  const outcome: Promise<ActionOutcome<void>> = saving.run({ title: "a" });
  void outcome.then((done) => (done.ok ? done.value satisfies null : done.error.code));

  const session = useChannel(channel, { params: { room: "a" }, onData: (message) => void message.text });
  session.send({ text: "hi" });
  // @ts-expect-error the channel needs its payload
  useChannel(channel);

  // A page action that takes a channel opens as one, typed from its Logic signature.
  const ticker = useChannel(tickerAction, { onData: (tick) => void tick.price });
  ticker.send({ symbol: "AAPL" });
  // @ts-expect-error the View sends what Logic receives
  ticker.send({ price: 1 });
  useChannel(roomAction, { params: { room: "a" } });
  // @ts-expect-error the channel action needs its params
  useChannel(roomAction);

  const guard = useLeaveGuard(true);
  const pending: LeaveReason | null = guard.pending;
  guard.answer(false);
  useLeaveGuard({ enabled: false });
  void latest; void result; void status; void title; void stale; void pending;
  return null;
}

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

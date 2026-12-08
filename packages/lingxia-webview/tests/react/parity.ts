// The same-name resource types of `@lingxia/view` and `@lingxia/webview/react` are one contract:
// each pair is assignable both ways, so page code moves between the two kinds of page unchanged.
import type * as Gpu from "@lingxia/view";
import type * as Web from "../../dist/react/index.js";

type Same<A, B> = [A] extends [B] ? ([B] extends [A] ? true : false) : false;
const same = <T extends true>(..._: T[]) => {};

type Item = { title: string; tags: string[] };
type Payload = [params: { id: string }];

same<Same<Gpu.ReadResource<Item>, Web.ReadResource<Item>>>();
same<Same<Gpu.StreamReadResource<Item, number>, Web.StreamReadResource<Item, number>>>();
same<Same<Gpu.ActionResource<Payload, Item>, Web.ActionResource<Payload, Item>>>();
same<Same<Gpu.ActionResource<[], void>, Web.ActionResource<[], void>>>();
same<Same<Gpu.StreamActionResource<Payload, Item, number>, Web.StreamActionResource<Payload, Item, number>>>();
same<Same<Gpu.ActionOutcome<Item>, Web.ActionOutcome<Item>>>();
same<Same<Gpu.ChannelResource<Item, string>, Web.ChannelResource<Item, string>>>();
same<Same<Gpu.LeaveGuard, Web.LeaveGuard>>();
same<Same<Gpu.LeaveReason, Web.LeaveReason>>();
// The WebView adds `runner`; the GPU host adds `renderer`, its fallback renderer.
same<Same<Omit<Gpu.Env, "renderer">, Omit<Web.Env, "runner">>>();

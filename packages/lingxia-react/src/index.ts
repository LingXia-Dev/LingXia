export {
  useLxPage,
  type LxPage,
  useLxHost,
  useText,
  useLxLeaveGuard,
  useLxStream,
  useLxChannel,
  type LxStreamOptions,
  type LxReducedStreamOptions,
  type LxStreamState,
  type LxChannelOptions,
  type LxChannelState,
} from "./hook.js";
export type { LxHost, LxLeaveHandler, LxLeaveReason, LxLeaveRequest, MessageKey } from "@lingxia/bridge";
export type { DeepReadonly } from "@lingxia/page-runtime";
export {
  SizeClassScope,
  useLxViewEnvironment,
  useBackHandler,
  type SizeClass,
  type Edges,
  type HingeRect,
  type LxViewEnv,
} from "./adaptive.js";

import * as React from "react";
import * as LxReact from "../../dist/react/index.js";
import { useEnv, useView, type Env } from "../../dist/react/index.js";

type PageData = { title: string; items: { id: string }[]; profile: { name: string } };
type PageActions = { save: (value: string) => Promise<void> };

// The page mounts once its first state arrived: `data` is whole, no gate.
function Page() {
  // As the GPU View: actions first, then data.
  const { data, actions } = useView<PageActions, PageData>();
  const title: string = data.title;
  void actions.save(title);
  const syncActions = useView<{ count(): number; update(): void }, PageData>().actions;
  const completion: Promise<number> = syncActions.count();
  const updated: Promise<void> = syncActions.update();
  void completion; void updated;
  // @ts-expect-error A bridge call never returns its Logic value synchronously.
  const immediate: number = syncActions.count();
  void immediate;
  // @ts-expect-error the page's data is its own type, nothing more
  void data.missing;
  // Logic owns the data; the View reads it at every depth.
  const first: string | undefined = data.items[0]?.id;
  void first;
  // @ts-expect-error readonly: change it through an action
  data.title = "draft";
  // @ts-expect-error readonly arrays
  data.items.push({ id: "x" });
  // @ts-expect-error readonly nested objects
  data.profile.name = "draft";
  // A draft is View state, sent with an action.
  const [draft, setDraft] = React.useState(data.title);
  void setDraft;
  void actions.save(draft);

  const env: Env = useEnv();
  const workspace = env.sizeClass === "regular";
  const language: string = env.language;
  const appearance: "light" | "dark" = env.appearance;
  const cycle: "h12" | "h23" = env.hourCycle;
  // @ts-expect-error the size class is `compact` or `regular`, nothing wider
  const wide = env.sizeClass === "wide";
  // @ts-expect-error the machine is Logic's: lx.host.info.formFactor
  void env.formFactor;
  // @ts-expect-error `appearance`, as the GPU View names it
  void env.theme;
  return <div data-workspace={workspace} data-lang={language} data-theme={appearance} data-cycle={cycle} data-wide={wide} />;
}
void Page;

// The page-level hooks are named as the GPU View's; the old ones are gone.
// @ts-expect-error renamed useView
void LxReact.useLxPage;
// @ts-expect-error folded into useEnv
void LxReact.useLxHost;
// @ts-expect-error folded into useEnv
void LxReact.useLxViewEnvironment;
// @ts-expect-error folded into useAction
void LxReact.useLxStream;
// @ts-expect-error renamed useChannel
void LxReact.useLxChannel;
// @ts-expect-error renamed useConfirmLeave
void LxReact.useLxLeaveGuard;
void React;

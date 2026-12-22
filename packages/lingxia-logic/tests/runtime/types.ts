import { definePage, isLxError, lx, type LxError, type TabTarget } from "@lingxia/logic";
import { setLx } from "@lingxia/logic/testing";

// One import line brings the runtime and the page API.
export default definePage({
  actions: {
    async open(target: TabTarget) {
      try {
        await lx.nav.go(target);
      } catch (e) {
        if (isLxError(e) && e.code === "E_NOT_FOUND") return;
        throw e;
      }
    },
  },
});
const failure: LxError | undefined = undefined;
void failure;
setLx(undefined);
import { packageText, type PackageWords } from "@lingxia/logic";
declare const jinshuWords: PackageWords;
const summary: string = packageText(jinshuWords, "@jinshu.agent.edit", { title: "W3" }, "zh-CN");
const implicitLang: string = packageText(jinshuWords, "@jinshu.agent.edit", { title: "W3" });
const noArgs: string = packageText(jinshuWords, "@jinshu.agent.edit");
void summary;
void implicitLang;
void noArgs;
// @ts-expect-error language tag must be a string when provided.
packageText(jinshuWords, "@jinshu.agent.edit", { title: "W3" }, 123);

import { defineStore } from "@lingxia/logic";
const primitiveStore = defineStore(0);
// @ts-expect-error store.update requires an object or array store.
primitiveStore.update(() => {});

import { mount } from "@lingxia/logic/testing";
// A test's `page.update` and `page.set` reach the page's own data, never a key `follow` owns.
const session = defineStore({ plan: "free" });
const followed = definePage({
  data: { count: 0 },
  follow: { plan: session.pick((s) => s.plan) },
});
export async function followedKeysAreReadOnly() {
  const mounted = await mount(followed);
  void (mounted.data.plan satisfies string);
  mounted.page.update((d) => { d.count += 1; });
  // @ts-expect-error a followed key changes only through its source
  mounted.page.update((d) => { d.plan = "pro"; });
  // @ts-expect-error as above
  mounted.page.set({ plan: "pro" });
  void (mounted.page.data.plan satisfies string);
}

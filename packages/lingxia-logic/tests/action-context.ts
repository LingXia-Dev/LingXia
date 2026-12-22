import { definePage, type ActionContext, type PageChannel } from "../src/page.js";

// An action takes `ActionContext` after its payload; the View calls it with the payload alone.
const page = definePage({
  actions: {
    async search(query: string, { signal }: ActionContext) {
      return signal.aborted ? [] : [query];
    },
    async refresh(_: void, { signal }: ActionContext) {
      void signal;
    },
    async maybe(_options: { force?: boolean } | undefined, { signal }: ActionContext) {
      void signal;
    },
    async *feed(topic: string, { signal }: ActionContext) {
      while (!signal.aborted) yield topic;
    },
    async room(_params: unknown, channel: PageChannel<string, string>) {
      channel.send("hi");
    },
    async plain(id: number) {
      return id;
    },
  },
});

const view = page.actions;
void view.search("tea");
void view.refresh();
void view.maybe();
void view.maybe({ force: true });
void view.feed("news");
void view.plain(1);
// @ts-expect-error the View never passes the context
void view.search("tea", { signal: new AbortController().signal });
// @ts-expect-error the payload is still required
void view.search();
// A channel keeps its (params, channel) shape.
void (view.room satisfies (params: unknown, channel: PageChannel<string, string>) => Promise<void>);

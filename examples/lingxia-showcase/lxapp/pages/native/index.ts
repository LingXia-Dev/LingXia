import { definePage } from '@lingxia/logic';
import { isLxError, native } from '@lingxia/native';

type Status = { kind: 'ready' | 'emptyTitle' | 'exported' } | { kind: 'added' | 'notFound'; id: number };

// Each action calls a `#[lingxia::native]` route in native/src/notes.rs.
export default definePage({
  data: {
    notes: [] as { id: number; title: string }[],
    exported: '',
    echoed: '',
    status: { kind: 'ready' } as Status,
  },
  actions: page => ({
    async add({ title }: { title: string }) {
      try {
        // A sync route answers in place, before the async one is called.
        const note = await native.notes.add({ title: native.notes.cleanTitle(title) });
        page.update(d => {
          d.notes.push(note);
          d.status = { kind: 'added', id: note.id };
        });
      } catch (error) {
        if (!isLxError(error, 'EMPTY_TITLE')) throw error;
        page.set({ status: { kind: 'emptyTitle' } });
      }
    },
    async findMissing() {
      try {
        // Notes outlive this page while their ids start at 1: 0 is never a note.
        await native.notes.get(0);
      } catch (error) {
        if (!isLxError(error, 'NOT_FOUND')) throw error;
        page.set({ status: { kind: 'notFound', id: error.data.id } });
      }
    },
    // A native extension's route: the host links crates/echo, and lxapp.json requires it.
    async echo() {
      const reply = await native.echo.say({ text: 'hello from Logic' });
      const said = await native.echo.said();
      page.set({ echoed: `${reply.text} (${said})` });
    },
    // The route's progress events stream to the View; its return value is the exported text.
    async *export() {
      const task = native.notes.export();
      for await (const step of task) yield step;
      const exported = await task.result;
      page.set({ exported, status: { kind: 'exported' } });
    },
  }),
});

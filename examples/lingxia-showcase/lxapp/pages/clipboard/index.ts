import { definePage, lx } from '@lingxia/logic';

const SAMPLE_PNG = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';

/** What the last call did; the View words it as `clipboard.state.<name>`. */
type Status =
  | 'ready' | 'wroteText' | 'wroteEmptyString' | 'readCanceled' | 'noTextOnClipboard' | 'foundEmptyString' | 'readText'
  | 'wroteTypedTextItem' | 'wroteSamplePng' | 'imagePickerCanceled' | 'wroteChosenImage' | 'clipboardEmpty' | 'readTypes'
  | 'peekedTypes' | 'cleared';

export default definePage({
  data: {
    status: 'ready' as Status,
    /** The item types of a full read, for the `readTypes` status. */
    readTypes: '',
    /** What `types` last reported; `null` until the first peek. */
    types: null as string[] | null,
    readTextValue: '',
    imagePath: '',
  },
  setup(page) {
    const peek = async () => {
      const types = await lx.clipboard.kinds();
      page.set({ types });
    };
    // After a read that got nothing (dismissed, empty or denied), `types` never prompts, so it
    // tells "the person said no" apart from "nothing to paste"; failing it changes nothing shown.
    const peekAfterEmptyRead = () => peek().catch(() => {});
    const peekAfterFailedRead = async (error: unknown): Promise<never> => {
      await peekAfterEmptyRead();
      throw error;
    };

    return {
      actions: {
        async writeText({ text }: { text: string }) {
          await lx.clipboard.writeText(text);
          await peek();
          page.set({ status: text === '' ? 'wroteEmptyString' : 'wroteText' });
        },
        async readText() {
          const result = await lx.clipboard.readText().catch(peekAfterFailedRead);
          if (result.status === 'canceled' || result.text === undefined) {
            page.set({ status: result.status === 'canceled' ? 'readCanceled' : 'noTextOnClipboard', readTextValue: '' });
            await peekAfterEmptyRead();
            return;
          }
          page.set({ status: result.text === '' ? 'foundEmptyString' : 'readText', readTextValue: result.text });
          await peek();
        },
        async writeTypedText({ text }: { text: string }) {
          await lx.clipboard.write({ kind: 'text', text });
          await peek();
          page.set({ status: 'wroteTypedTextItem' });
        },
        async writeSampleImage() {
          const root = `${lx.fs.userCache}/clipboard-demo`;
          const fixture = `${root}/sample.png`;
          await lx.fs.mkdir(root, { recursive: true });
          await lx.fs.write(fixture, { data: SAMPLE_PNG, encoding: 'base64', overwrite: true });
          await lx.clipboard.write({ kind: 'image', path: fixture });
          await peek();
          page.set({ status: 'wroteSamplePng' });
        },
        async chooseAndWriteImage() {
          const picked = await lx.pick.media({ limit: 1, kinds: ['image'] });
          if (picked.status === 'canceled') {
            page.set({ status: 'imagePickerCanceled' });
            return;
          }
          await lx.clipboard.write({ kind: 'image', path: picked.files[0].path });
          await peek();
          page.set({ status: 'wroteChosenImage' });
        },
        async readAll() {
          const result = await lx.clipboard.read().catch(peekAfterFailedRead);
          if (result.status === 'canceled' || result.items.length === 0) {
            page.set(result.status === 'canceled'
              ? { status: 'readCanceled' }
              : { status: 'clipboardEmpty', readTextValue: '', imagePath: '' });
            await peekAfterEmptyRead();
            return;
          }
          const text = result.items.find(item => item.kind === 'text');
          const image = result.items.find(item => item.kind === 'image');
          page.set({
            status: 'readTypes',
            readTypes: result.items.map(item => item.kind).join(', '),
            readTextValue: text?.kind === 'text' ? text.text : '',
            imagePath: image?.kind === 'image' ? image.path : '',
          });
          await peek();
        },
        async peekTypes() {
          await peek();
          page.set({ status: 'peekedTypes' });
        },
        async clearClipboard() {
          await lx.clipboard.clear();
          await peek();
          page.set({ status: 'cleared', readTextValue: '', imagePath: '' });
        },
      },
    };
  },
});

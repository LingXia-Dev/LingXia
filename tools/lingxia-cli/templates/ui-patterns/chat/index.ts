import { definePage, LxError } from '@lingxia/logic';

export interface Message {
  id: string;
  mine: boolean;
  text: string;
  /** Sent, in ms since the epoch. */
  at: number;
}

// How long the sample contact takes to answer; replace the reply with your service's.
const REPLY_DELAY = 900;

export default definePage({
  data: {
    contact: 'Kai Chen',
    messages: [
      { id: 'm1', mine: false, text: 'Are we still on for Saturday?', at: Date.UTC(2026, 10, 30, 8, 41) },
      { id: 'm2', mine: true, text: 'Yes! Leaving at eight from the east gate.', at: Date.UTC(2026, 10, 30, 8, 44) },
    ] as Message[],
    typing: false,
  },
  setup(page) {
    let next = 3;
    const add = (mine: boolean, text: string) => {
      const message: Message = { id: `m${next++}`, mine, text, at: Date.now() };
      page.update(d => { d.messages.push(message); });
    };
    return {
      actions: {
        send({ text }: { text: string }) {
          const trimmed = text.trim();
          if (!trimmed) throw new LxError('empty message', { code: 'E_INVALID_ARGUMENT' });
          add(true, trimmed);
          page.update(d => { d.typing = true; });
          // A page timer ends with the page, so a reply never lands on a closed conversation.
          page.after(REPLY_DELAY, () => {
            page.update(d => { d.typing = false; });
            add(false, `Got it: “${trimmed}”`);
          });
        },
      },
    };
  },
});

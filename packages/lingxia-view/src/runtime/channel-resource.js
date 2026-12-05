import { resourceError } from './errors.js';

// A committed local cell owns the connection; abandoned candidates never open it.
export function channelResource(state, report) {
  let definition, channel, ticket = 0, mounted = false;
  let snapshot = state.value;
  const update = patch => { snapshot = { ...snapshot, ...patch }; state.set(snapshot); };
  const close = () => {
    ticket++;
    const old = channel; channel = undefined;
    if (old || snapshot.status === 'connecting') update({ status: 'closed' });
    old?.close();
  };
  const connect = async () => {
    if (!mounted || !definition.topic || snapshot.status === 'connecting' || snapshot.status === 'connected') return;
    const current = ++ticket;
    update({ status: 'connecting', error: null });
    try {
      const opened = await definition.channels.open(definition.topic, definition.params);
      if (!mounted || current !== ticket) { opened.close(); return; }
      channel = opened;
      update({ status: 'connected' });
      // With `onData` the messages go there, and `value` never renders the page per message.
      opened.on('data', value => {
        if (!mounted || current !== ticket) return;
        if (definition.onData) definition.onData(value);
        else update({ value: value ?? null });
      });
      opened.on('error', error => {
        if (mounted && current === ticket) update({ status: 'failed', error: resourceError(error, report) });
      });
      opened.on('close', ({ error }) => {
        if (mounted && current === ticket) {
          channel = undefined;
          if (error) update({ status: 'failed', error: resourceError(error, report) });
          else if (snapshot.status !== 'failed') update({ status: 'closed' });
        }
      });
    } catch (error) {
      if (mounted && current === ticket) {
        update({ status: 'failed', error: resourceError(error, report) });
      }
    }
  };
  return {
    get state() { return snapshot; },
    connect,
    close,
    send(value) {
      if (!mounted || !channel) throw Error('VIEW_CHANNEL: resource is disconnected');
      channel.send(value);
    },
    commit(next) {
      const changed = !definition || definition.topic !== next.topic ||
        definition.key !== next.key || definition.channels !== next.channels;
      definition = next;
      if (changed) {
        try { close(); } catch (error) { report(error); }
        mounted = true;
        connect().catch(report);
      }
    },
    dispose() {
      mounted = false;
      try { close(); } catch (error) { report(error); }
    },
  };
}

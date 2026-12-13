import { bridgeError, resourceError } from './errors.js';
import { render } from './state.js';

// A committed local cell owns the connection; abandoned candidates never open it.
// A session is a topic and its params: a new one starts with no value and no error, and a render
// that names one before its commit already reads it so, never the last session's message.
export function channelResource(state, report) {
  let definition, channel, ticket = 0, mounted = false, rendered;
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
      opened.onData(value => {
        if (!mounted || current !== ticket) return;
        if (definition.onData) definition.onData(value);
        else update({ value: value ?? null });
      });
      opened.closed.then(({ error }) => {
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
  const fresh = { status: 'connecting', value: null, error: null };
  return {
    get state() {
      const ahead = render.active && rendered !== undefined && definition && rendered !== sessionOf(definition);
      return ahead ? fresh : snapshot;
    },
    render(next) {
      rendered = sessionOf(next);
      return Boolean(definition && rendered !== sessionOf(definition));
    },
    connect,
    close,
    send(value) {
      if (!mounted || !channel) throw bridgeError('BRIDGE_STREAM_CLOSED', 'Channel is closed');
      channel.send(value);
    },
    commit(next) {
      const changed = !definition || definition.topic !== next.topic ||
        definition.key !== next.key || definition.channels !== next.channels;
      const newSession = !definition || sessionOf(definition) !== sessionOf(next);
      definition = next;
      rendered = undefined;
      if (changed) {
        try { close(); } catch (error) { report(error); }
        if (newSession && (snapshot.value !== null || snapshot.error !== null)) update({ value: null, error: null });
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

const sessionOf = ({ topic, key }) => `${topic}\u0000${key}`;

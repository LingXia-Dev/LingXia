import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { once } from 'node:events';
import { inputServer } from './ios-device-fixture.mjs';

async function fixture(t, send) {
  const server = inputServer(send, 'cap');
  t.after(() => server.close());
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  return async (path, body, method = 'POST') => {
    const response = await fetch('http://127.0.0.1:' + server.address().port + path, { method, body });
    await response.text();
    return response.status;
  };
}

test('only the selected Showcase controls and rotations reach XCUITest', async t => {
  const commands = [];
  const send = await fixture(t, cmd => commands.push(cmd));
  assert.equal(await send('/missing/home'), 404);
  assert.equal(await send('/cap/api', undefined, 'GET'), 404);
  assert.equal(await send('/cap/end'), 400);
  assert.equal(await send('/cap/rotate', 'not json'), 400);
  assert.equal(await send('/cap/rotate', 'null'), 400);
  assert.equal(await send('/cap/rotate', '{"orientation":"home"}'), 400);
  for (const name of ['home', 'api', 'pull']) assert.equal(await send('/cap/' + name), 204);
  for (const orientation of ['portrait', 'landscape', 'restore']) {
    assert.equal(await send('/cap/rotate', JSON.stringify({ orientation })), 204);
  }
  assert.deepEqual(commands, ['home', 'api', 'pull', 'portrait', 'landscape', 'restore']);
});

test('a second press cannot overwrite an unacknowledged command', async t => {
  const started = Promise.withResolvers();
  const complete = Promise.withResolvers();
  const send = await fixture(t, () => {
    started.resolve();
    return complete.promise;
  });
  const first = send('/cap/pull');
  await started.promise;
  assert.equal(await send('/cap/api'), 409);
  complete.resolve();
  assert.equal(await first, 204);
});

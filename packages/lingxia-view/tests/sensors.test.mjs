import { test, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, discard, commit, reset, runTimers, useMotion, useCompass, hasLocalUpdates } from '../src/internal.js';
import { animationFrame } from '../src/runtime/animation-frame.js';

afterEach(() => { reset(); delete globalThis.__lingxiaSensor; });
function fixture() {
  reset();
  const calls = [];
  let timeStamp = 0;
  globalThis.__lingxiaSensor = op => {
    calls.push(op);
    return JSON.stringify(op === 'open' ? { key: 42, pending: true } : { samples: [{ timeStamp: ++timeStamp }], pending: false });
  };
  return calls;
}
test('commit owns sampling, frame values do not invalidate the render', () => {
  const calls = fixture();
  let motion;
  const view = () => {
    motion = useMotion({ mode: 'frame' });
    return h('page', {});
  };
  prepare(view, { env: {} }); discard(); animationFrame();
  assert.deepEqual(calls, []);
  prepare(view, { env: {} }); commit(); animationFrame();
  const captured = motion;
  prepare(view, { env: {} }); commit();
  assert.equal(captured, motion);
  assert.deepEqual([motion.status, motion.pending, motion.current], ['pending', true, null]);
  animationFrame();
  assert.deepEqual([motion.status, motion.pending], ['active', false]);
  prepare(view, { env: {} }); commit();
  const first = motion.current;
  animationFrame();
  assert.equal(first.timeStamp, 1);
  assert.equal(motion.current.timeStamp, 2);
  assert.equal(hasLocalUpdates(), false);
  reset();
  assert.equal(motion.current, null);
  assert.deepEqual(calls, ['open', 'poll', 'poll', 'close']);
});
test('UI receives new readings and disabled hooks drop stale values', () => {
  const calls = fixture();
  let enabled = true, compass;
  const view = () => { compass = useCompass({ enabled }); return h('page', {}); };
  prepare(view, { env: {} }); commit(); animationFrame(); runTimers(100);
  prepare(view, { env: {} }); commit();
  assert.equal(compass.value.timeStamp, 1);
  enabled = false;
  prepare(view, { env: {} }); commit();
  assert.equal(compass.status, 'idle');
  assert.equal(compass.value, null);
  assert.equal(calls.at(-1), 'close');
});

test('an unsupported device fails once', () => {
  reset();
  let calls = 0, compass;
  globalThis.__lingxiaSensor = () => { calls++; return '{"error":"E_NOT_SUPPORTED"}'; };
  const view = () => {
    compass = useCompass();
    return h('page', {});
  };
  prepare(view, { env: {} }); commit(); animationFrame(); animationFrame();
  assert.equal(compass.error.code, 'E_NOT_SUPPORTED');
  assert.equal(compass.value, null);
  assert.equal(calls, 1);
});

test('a bad option throws an error that names it', () => {
  for (const [options, named] of [
    [{ intervalMs: 5 }, /VIEW_SENSOR: useMotion intervalMs must be a whole number from 10 to 1000/],
    [{ mode: 'ui' }, /mode must be 'frame'/],
    [{ frame: 'screen' }, /has no option 'frame'; it takes enabled, axes/],
    [null, /takes an options object/],
  ]) {
    reset();
    assert.throws(() => prepare(() => { useMotion(options); return h('page', {}); }, { env: {} }), named);
  }
});

test('desktop without a sensor port settles both hooks and disabled stays idle', () => {
  reset();
  let handles;
  const view = () => {
    handles = [useMotion(), useCompass(), useMotion({ enabled: false })];
    return h('page', {});
  };
  prepare(view, { env: {} }); commit(); animationFrame();
  assert.deepEqual(handles.map(h => h.status), ['failed', 'failed', 'idle']);
  for (const handle of handles.slice(0, 2)) {
    assert.equal(handle.error.code, 'E_NOT_SUPPORTED');
    assert.equal(handle.value, null);
  }
});

test('permission loss and device failure clear readings until explicitly retried', () => {
  reset();
  let enabled = true, motion, compass, fault = false;
  globalThis.__lingxiaSensor = (op, key, request) => {
    const kind = JSON.parse(request).kind;
    if (op === 'open') return JSON.stringify({ key: kind === 'motion' ? 1 : 2, pending: true });
    if (op === 'close') return 'null';
    if (fault) return JSON.stringify({ error: key === 1 ? 'E_PERMISSION_DENIED' : 'E_IO' });
    return JSON.stringify({ samples: [{ timeStamp: 1 }], pending: false });
  };
  const view = () => {
    motion = useMotion({ enabled, mode: 'frame' });
    compass = useCompass({ enabled });
    return h('page', {});
  };
  const draw = () => { prepare(view, { env: {} }); commit(); animationFrame(); };
  draw(); animationFrame(); runTimers(100);
  assert.equal(motion.current.timeStamp, 1);
  assert.equal(compass.value.timeStamp, 1);
  fault = true;
  animationFrame(); runTimers(200);
  assert.equal(motion.error.code, 'E_PERMISSION_DENIED');
  assert.equal(compass.error.code, 'E_IO');
  assert.equal(motion.current, null);
  assert.equal(compass.value, null);
  enabled = false;
  draw();
  assert.equal(motion.status, 'idle');
  enabled = true;
  fault = false;
  draw();
  assert.equal(motion.status, 'pending');
  animationFrame(); runTimers(400);
  assert.equal(motion.status, 'active');
  assert.equal(compass.status, 'active');
});

test('a permanent page refusal stops both UI and frame acquisition', () => {
  reset();
  let opens = 0, compass, motion;
  globalThis.__lingxiaSensor = () => {
    opens++;
    return '{"error":"E_PERMISSION_DENIED"}';
  };
  const view = () => {
    compass = useCompass();
    motion = useMotion({ mode: 'frame' });
    return h('page', {});
  };
  prepare(view, { env: {} }); commit();
  assert.equal(animationFrame(), 0);
  animationFrame(); runTimers(1000);
  assert.equal(opens, 2);
  assert.equal(compass.error.code, 'E_PERMISSION_DENIED');
  assert.equal(motion.error.code, 'E_PERMISSION_DENIED');
});

test('a source that falls silent takes its value along until it speaks again', () => {
  reset();
  const heading = headingDeg => ({ samples: [{ headingDeg }], pending: false });
  const replies = [heading(30), { samples: [], pending: false }, { samples: [], pending: true }, heading(31)];
  globalThis.__lingxiaSensor = op => JSON.stringify(op === 'open' ? { key: 42, pending: true } : replies.shift());
  let compass;
  const view = () => { compass = useCompass(); return h('page', {}); };
  const seen = [];
  prepare(view, { env: {} }); commit(); animationFrame();
  for (let time = 100; replies.length; time += 100) {
    runTimers(time);
    prepare(view, { env: {} }); commit();
    seen.push(compass.pending ? compass.status : compass.value.headingDeg);
  }
  assert.deepEqual(seen, [30, 30, 'pending', 31]);
});

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { World } from '../../components/marble/world.ts';

test('cancelled drag restores the launcher and keeps all three balls', () => {
  const w = new World();
  w.press(170, 390);
  w.aim(210, 460);
  assert.ok(w.y > 449);
  w.cancel();
  w.release(210, 460);
  assert.deepEqual([w.x, w.y, w.shots, w.phase], [180, 449, 3, 'ready']);
});

test('taps during flight only flip a paddle and three drains end the game', () => {
  const w = new World();
  for (const shots of [2, 1, 0]) {
    w.press(110, 400);
    w.release(110, 400);
    w.press(270, 400);
    w.release(270, 400);
    assert.equal(w.shots, shots);
    assert.ok(w.right > 0 && w.left === 0);
    w.y = 551; w.vy = 200;
    for (let i = 0; i < 110; i++) w.tick();
    assert.equal(w.phase, shots ? 'ready' : 'over');
  }
});

test('lighting every bell awards one domino bonus and clears the lights', () => {
  const w = new World();
  w.phase = 'flying';
  for (const b of w.bumpers) {
    w.x = b.x;
    w.y = b.y + b.r + w.radius;
    w.vy = -400;
    w.tick();
    assert.ok(w.vy > 0);
  }
  assert.equal(w.score, 750);
  assert.ok(w.finale > 0);
  assert.ok(w.bumpers.every(b => !b.lit));
});

test('a descending marble at the left paddle can be saved', () => {
  const w = new World();
  w.phase = 'flying';
  w.x = 130;
  w.y = 402;
  w.vy = 260;
  w.press(100, 420);
  for (let i = 0; i < 12; i++) w.tick();
  assert.ok(w.vy < 0);
});

test('the preview matches both taps and pulled shots', () => {
  for (const [x,y] of [[88,400],[91,401],[34,491]]) {
    const w = new World();
    w.press(88,400);
    w.aim(x,y);
    const preview = [w.x,w.y,w.vx,w.vy];
    w.release(x,y);
    assert.deepEqual([w.x,w.y,w.vx,w.vy],preview);
  }
});

test('flippers move immediately even while the ball is leaving the launcher', () => {
  const w = new World();
  w.press(180,400); w.release(180,400);
  w.press(40,420);
  const start = w.flipper(1);
  w.tick();
  assert.ok(w.flipper(1)[3] < start[3]);
});

test('the underside of a rising flipper cannot drive the ball down', () => {
  const w = new World();
  w.phase = 'flying';
  const [, , tipX, tipY] = w.flipper(-1);
  w.x = tipX - 16;
  w.y = tipY + 4;
  w.vx = 480;
  w.vy = 395;
  const passive = Object.assign(new World(), w);
  passive.tick();
  w.press(300,400);
  w.tick();
  assert.ok(w.vx < 480, 'ball made contact with the tip');
  assert.equal(w.vy, passive.vy);
});

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { MAX_FOOD, MAX_STREAK, ROUND, SINK, World, type PondEvents } from '../../components/pond/world.ts';

function pond() {
  const heard: string[] = [];
  const events: PondEvents = {
    drop: () => heard.push('drop'),
    eat: (_food, streak) => heard.push(`eat ${streak}`),
    sink: () => heard.push('sink'),
    startle: () => heard.push('startle'),
    change: () => {},
  };
  const world = new World(events);
  world.resize(400, 800);
  return { world, heard };
}

/** Runs `seconds` of pond time in 1/60 s steps. */
function run(world: World, seconds: number) {
  for (let k = 0; k < seconds * 60; k++) world.step(1 / 60);
}

test('the first drop starts a round, and a pellet beside a koi is eaten for a point', () => {
  const { world, heard } = pond();
  assert.equal(world.phase, 'ready');
  const koi = world.fish[0];
  world.drop(koi.x + Math.cos(koi.heading) * 20, koi.y + Math.sin(koi.heading) * 20);
  assert.equal(world.phase, 'playing');
  run(world, 2);
  assert.equal(world.eaten, 1);
  assert.equal(world.score, 1);
  assert.deepEqual(heard, ['drop', 'eat 1']);
});

test('pellets eaten in a row score the streak, capped; one that sinks breaks it', () => {
  const { world, heard } = pond();
  world.start();
  for (let k = 0; k < MAX_STREAK + 1; k++) {
    const koi = world.fish[0];
    world.drop(koi.x + Math.cos(koi.heading) * 15, koi.y + Math.sin(koi.heading) * 15);
    run(world, 1.5);
  }
  assert.equal(world.eaten, MAX_STREAK + 1);
  // 1 + 2 + … + MAX_STREAK, then MAX_STREAK again at the cap.
  assert.equal(world.score, (MAX_STREAK * (MAX_STREAK + 1)) / 2 + MAX_STREAK);
  // Far from every koi, in a corner they steer away from: it sinks.
  for (const fish of world.fish) fish.spooked = SINK + 1;
  world.drop(2, 2);
  run(world, SINK + 0.1);
  assert.equal(world.streak, 0);
  assert.equal(heard[heard.length - 1], 'sink');
});

test('the water takes at most MAX_FOOD pellets', () => {
  const { world } = pond();
  for (let k = 0; k < MAX_FOOD + 3; k++) world.drop(10 + k, 10);
  assert.equal(world.food.length, MAX_FOOD);
});

test('a startled koi darts away and ignores food for a while', () => {
  const { world } = pond();
  world.start();
  const koi = world.fish[0];
  const [x, y] = [koi.x - 5, koi.y];
  world.startle(koi, x, y);
  assert.equal(world.startled, 1);
  assert.ok(Math.abs(koi.heading) < 1e-9, 'it heads straight away from the tap');
  world.drop(koi.x + 15, koi.y);
  run(world, 0.5);
  assert.equal(world.eaten, 0);
});

test('the round ends after ROUND seconds and clears the water; start plays again', () => {
  const { world } = pond();
  world.drop(100, 100);
  run(world, ROUND + 0.5);
  assert.equal(world.phase, 'over');
  assert.equal(world.secondsLeft, 0);
  assert.equal(world.food.length, 0);
  world.drop(100, 100);
  assert.equal(world.food.length, 0, 'no food once the round is over');
  world.start();
  assert.equal(world.phase, 'playing');
  assert.equal(world.score, 0);
  assert.equal(world.secondsLeft, ROUND);
});

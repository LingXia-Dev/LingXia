import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Planet } from '../../components/planet/world.ts';

function advance(planet: Planet, seconds: number) {
  for (let i=0; i<seconds*60; i++) planet.tick(1/60);
}

test('a tap plants on visible grass and a drag spins that same tree out of view', () => {
  const p = new Planet();
  p.press(0,0);
  p.release(0,0);
  assert.equal(p.trees.length,1);
  p.plant(0,0);
  assert.equal(p.trees.length,1);
  p.press(-0.75,0);
  p.move(0.75,0);
  p.release(0.75,0);
  assert.equal(p.trees.length,1);
  assert.ok(p.trees[0].normal.clone().applyQuaternion(p.rotation).z < 0);
  p.water();
  advance(p,1);
  assert.equal(p.grown,1);
});

test('dragging the cloud grows nearby trees and saves the first rabbit', () => {
  const p = new Planet();
  let persisted = '';
  p.save = value => { persisted = value; };
  p.sow(); p.sow(); p.sow();
  p.press(p.cloud.x,p.cloud.y);
  p.move(0,0.37);
  p.release(0,0.37);
  advance(p,1);
  assert.equal(p.grown,3);
  assert.equal(p.animals,1);
  assert.equal(p.rotation.w,1);
  const restored = new Planet(persisted);
  assert.equal(restored.animals,1);
  assert.equal(restored.trees.length,3);
  advance(p,3);
  assert.equal(p.rain,0);
  assert.ok(p.cloud.y > 1);
});

test('unwatered saplings mature slowly and invalid saves stay playable', () => {
  const p = new Planet('{');
  p.sow();
  advance(p,2);
  assert.equal(p.grown,0);
  advance(p,23);
  assert.equal(p.grown,1);
  assert.equal(new Planet('[[0,0,0,1,0]]').trees.length,0);
});

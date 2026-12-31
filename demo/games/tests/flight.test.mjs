// Run with Node 22+ via node --test demo/games/tests/flight.test.mjs.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { FlightModel, fly } from '../flight.js';
import { Practice } from '../skyline-practice.js';

const trace = JSON.parse(
  readFileSync(new URL('../../handler/tests/skyline-trace.json', import.meta.url)),
);
function spawn(slot = 0) {
  return {
    slot,
    x: 0,
    y: 480,
    z: 510,
    q: [0, 0, 0, 1],
    speed: 84,
    throttle: 0.6,
    vs: 0,
    load: 1,
    elevator: 0,
    aileron: 0,
    rudder: 0,
    grounded: false,
    stall: false,
    hp: 100,
    wait: 0,
  };
}
function near(value, expected, tolerance = 1e-5) {
  assert.ok(Math.abs(value - expected) < tolerance, value + ' not near ' + expected);
}
function frame(p, tick = 0) {
  return { p, tick, reset: 0, winner: null };
}

test('predictor and resident follow the same reference flight', () => {
  const aircraft = spawn();
  for (const target of trace) {
    for (let i = 0; i < target.ticks * 5; i++) fly(aircraft, target.keys);
    for (const key of ['x', 'y', 'z', 'vs', 'speed', 'throttle']) near(aircraft[key], target[key]);
    aircraft.q.forEach((v, i) => near(v, target.q[i], 1e-6));
  }
});

test('local controls move before the next packet, without mutating snapshots', () => {
  const model = new FlightModel(),
    p = spawn();
  model.receive(frame([p]), 0, 0);
  model.input(8, 0);
  assert.ok(model.sample(18)[0].q[2] < 0);
  assert.deepEqual(p, spawn());
  const frozen = model.sample(300);
  assert.deepEqual(model.sample(2000), frozen);
});
test('residual error decays across frames, respawns never interpolate from wreckage', () => {
  const model = new FlightModel();
  model.receive(frame([spawn()]), 0, 0);
  const correction = { ...spawn(), z: 501.6, x: 5, hp: 80 };
  model.receive(frame([correction], 1), 0, 100);
  const first = model.sample(100)[0];
  near(first.x, 0);
  assert.equal(first.hp, 80);
  const halfway = model.sample(180)[0];
  assert.ok(halfway.x > 1 && halfway.x < 4);
  near(model.sample(400)[0].x, 5, 0.4);
  const down = { ...spawn(), x: 500, hp: 0, wait: 25 };
  model.receive(frame([down], 4), 0, 400);
  near(model.sample(440)[0].x, 500);
  model.receive(frame([spawn()], 5), 0, 500);
  near(model.sample(500)[0].x, 0);
});
test('remote packets interpolate across network jitter and opposite quaternion signs', () => {
  const model = new FlightModel();
  const other = { ...spawn(1), q: [0, 0, 0, -1], x: 10 };
  model.receive(frame([spawn(), spawn(1)]), 0, 0);
  model.receive(frame([spawn(), other], 1), 0, 138);
  const [, remote] = model.sample(160);
  near(remote.x, 5, 0.1);
  near(Math.abs(remote.q[3]), 1);
  model.receive(frame([spawn(), { ...other, x: 20 }], 2), 0, 201);
  const [, next] = model.sample(260);
  near(next.x, 15, 0.2);
  model.receive(frame([spawn()], 3), 0, 303);
  assert.equal(model.sample(310).length, 1);
});
test('fixed steps keep prediction independent of draw rate', () => {
  const run = (hz) => {
    const model = new FlightModel(),
      p = spawn();
    model.receive(frame([p]), 0, 0);
    model.input(10, 0);
    for (let i = 1; i <= 20; i++) {
      for (let t = 0; t < 100; t += 1000 / hz) model.sample((i - 1) * 100 + t);
      for (let j = 0; j < 5; j++) fly(p, 10);
      model.receive(frame([{ ...p }], i), 0, i * 100);
    }
    const result = model.sample(2000)[0];
    for (const key of ['x', 'y', 'z', 'speed', 'vs']) near(result[key], p[key]);
    return result;
  };
  const fast = run(120),
    slow = run(24);
  fast.q.forEach((v, i) => near(v, slow.q[i]));
});
test('practice rotation clears the runway and the landing lesson reaches a full stop', () => {
  for (const mode of ['takeoff', 'approach']) {
    const sim = new Practice(mode),
      p = sim.state,
      start = sim.last;
    for (let i = 1; i <= 3000; i++) {
      sim.mask = mode === 'takeoff' ? (p.speed > 43 ? 34 : 32) : p.grounded ? 64 : 0;
      sim.step(start + i * 20);
      assert.ok(!sim.failure, sim.failure);
      if (mode === 'takeoff' ? p.y > 12 : p.speed === 0) break;
    }
    if (mode === 'takeoff') assert.ok(!p.grounded && p.y > 12);
    else assert.ok(p.grounded && p.speed === 0 && Math.abs(p.z) < 800);
  }
});

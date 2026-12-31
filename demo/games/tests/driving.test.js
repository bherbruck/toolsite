// Run with Node 22+ via node --test demo/games/tests/driving.test.js.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { RoomClock, Inputs, Motion, angle, course } from '../driving.js';

const row = (x = 0, z = 0, yaw = 0, speed = 0, keys = 0, ack = 0) => [
  0,
  x,
  z,
  yaw,
  speed,
  0,
  100,
  0,
  0,
  keys,
  ack,
  0,
];
const at = (tick) => ({ tick, stamp: tick * 100, offset: 0 });

test('local and remote motion stay continuous under jitter, bursts and a short outage', () => {
  const clock = new RoomClock(),
    inputs = new Inputs(),
    local = new Motion(false, inputs),
    remote = new Motion(false);
  const packets = [];
  let last = -1;
  for (let n = 0; n < 27; n++) {
    const jitter = [0, 6, 85, 0, 148, 3, 4, 45, 2, 5, 18][n % 11];
    last = Math.max(n * 100 + jitter, last);
    packets.push([n, last]);
  }
  let prevLocal, prevRemote;
  for (let ms = 0; ms < 2490; ms += 1000 / 120) {
    while (packets.length && packets[0][1] <= ms) {
      const [n, t] = packets.shift();
      assert(clock.accept(n, t));
      assert(!clock.accept(n, t));
      const pos = row(0, 18 - n * 1.4, 0, 14, 1);
      local.receive(pos, clock, t, false);
      remote.receive(pos, clock, t, false);
    }
    const lp = local.pose(ms),
      rp = remote.pose(ms);
    if (ms > 220) {
      // At 14 m/s expect 0.117 m per frame at 120 Hz, with no duplicate poses.
      for (const delta of [prevLocal - lp.z, prevRemote - rp.z])
        assert(delta > 0.09 && delta < 0.14, String(delta));
    }
    prevLocal = lp.z;
    prevRemote = rp.z;
  }
  assert(Math.abs(remote.pose(5000).z - remote.pose(6000).z) < 0.0001);
  assert(Math.abs(local.pose(5000).z - local.pose(6000).z) < 0.0001);
});

test('remote heading interpolates across north without a full spin', () => {
  const heading = new Motion(false);
  heading.receive(row(0, 0, 2 * Math.PI - 0.05), at(0), 0, false);
  heading.receive(row(0, 0, 0.05), at(1), 100, false);
  assert(Math.abs(angle(heading.pose(205).yaw)) < 0.0001);
});

for (const race of [true, false])
  test(
    (race ? 'Car' : 'Boat') +
      ' inputs take effect immediately, reconcile without jumping and stop on a round reset',
    () => {
      const q = new Inputs(),
        drive = new Motion(race, q);
      const a = race ? [-1, 14.5, Math.PI / 2] : [0, 8, 0];
      drive.receive(row(...a), at(0), 0, false);
      q.sent(9, 12);
      const p = drive.pose(62);
      assert(p.speed > 0 && p.yaw > a[2]);
      const moving = drive.pose(300),
        moving2 = drive.pose(400);
      assert(moving2.speed > moving.speed);
      assert.deepEqual(moving, drive.pose(300));
      drive.receive(row(...a, 1.36, 9, 1), at(1), 100, false);
      assert(!q.queue.length);
      const old = drive.pose(195);
      drive.receive(row(...a, 2.72, 9, 1), at(2), 195, false);
      const current = drive.pose(195);
      assert(Math.abs(old.x - current.x) < 0.00001 && Math.abs(old.z - current.z) < 0.00001);
      drive.receive(row(...a), at(3), 300, true);
      assert(drive.pose(600).speed === 0);
    },
  );

test('the rendered track uses the same radial limits as the resident', () => {
  for (let i = 0; i < 256; i++) {
    const a = (i * Math.PI) / 128;
    const [x, z] = course(a);
    const [u, v] = course(a, 3.65);
    assert(Math.abs(angle(a - Math.atan2(u / 24, v / 16))) < 1e-6);
    assert(Math.abs(Math.hypot(x - u, z - v) - 3.65) < 1e-6);
  }
});

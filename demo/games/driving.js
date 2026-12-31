// Presentation only. The resident advances every car and boat four 25 ms
// steps per tick. It alone owns collisions, scores, lap counts and pickups.
const STEP = 25,
  TICK = 100,
  MAX_PREDICTION = 550,
  BUFFER = 155,
  MAX_COAST = 135;
const { sin, cos, hypot, atan2 } = Math;
const clamp = (n, min, max) => Math.max(min, Math.min(max, n));
export const angle = (n) => atan2(sin(n), cos(n));
const mix = (a, b, f) => a + (b - a) * f;

export function course(a, w = 0) {
  const x = 24 * sin(a),
    z = 16 * cos(a);
  const offset = 3.2 * sin(2 * a) ** 2 - 1.8 * (1 - cos(3 * a));
  const scale = 1 + (offset + w) / hypot(x, z);
  return [x * scale, z * scale];
}

function deflect(p, nx, nz) {
  const dir = Math.sign(p.speed);
  const into = dir * (nx * sin(p.yaw) - nz * cos(p.yaw));
  if (into <= 0) return;
  const side = dir * (nx * cos(p.yaw) + nz * sin(p.yaw));
  p.yaw -= (side < 0 ? -1 : 1) * Math.min(0.14, Math.asin(Math.min(1, into)) + 0.12);
  p.speed *= 0.88 - 0.18 * into;
}

function step(p, race) {
  const turn = Number(!!(p.keys & 8)) - Number(!!(p.keys & 4));
  if (!turn) p.age = 0;
  if (p.age % 4 === 0) {
    const ramp = Math.min(1, p.age / (race ? 12 : 8));
    const high = clamp((Math.abs(p.speed) - 12) / 7, 0, 1);
    p.turn = turn * mix(0.068, (race ? 0.158 : 0.201) * (1 - 0.1 * high), ramp);
  }
  if (turn) p.age++;
  const turbo = (p.keys & 17) === 17 && p.boost >= 1.25;
  if (turbo) p.boost -= 1.25;
  else if (!(p.keys & 16)) p.boost = Math.min(100, p.boost + 0.5);
  const power = (p.keys & 1) - Number(!!(p.keys & 2));
  const target = power < 0 ? -6 : power * (turbo ? 19 : race ? 12 : 14);
  p.yaw += p.turn / 4;
  p.speed += clamp(target - p.speed, -0.55, turbo ? 0.65 : 0.34);
  p.x += sin(p.yaw) * p.speed * 0.025;
  p.z -= cos(p.yaw) * p.speed * 0.025;

  // Mirror the track edge so the view doesn't travel through the wall
  // while the next authoritative snapshot is in flight.
  if (race) {
    const a = atan2(p.x / 24, p.z / 16);
    const [cx, cz] = course(a);
    const dx = p.x - cx,
      dz = p.z - cz,
      dist = hypot(dx, dz);
    if (dist > 3.1 && p.speed > 6) p.speed = Math.max(6, p.speed - 0.65);
    if (dist > 3.65) {
      p.x -= (dx * (dist - 3.65)) / dist;
      p.z -= (dz * (dist - 3.65)) / dist;
      const [bx, bz] = course(a - 0.001),
        [ax, az] = course(a + 0.001);
      const nx = bz - az,
        nz = ax - bx,
        len = hypot(nx, nz) * (nx * dx + nz * dz < 0 ? -1 : 1);
      deflect(p, nx / len, nz / len);
    }
  } else {
    const r = hypot(p.x, p.z);
    if (r > 28) {
      p.x *= 28 / r;
      p.z *= 28 / r;
      deflect(p, p.x / 28, p.z / 28);
    }
  }
}

// Map server ticks onto a steady playback clock. Follow the earliest
// arrivals, slowly accommodating drift rather than replaying arrival jitter.
export class RoomClock {
  tick = -1;
  offset = 0;
  accept(tick, now) {
    if (tick <= this.tick) return false;
    const delta = now - tick * TICK - this.offset;
    this.offset += this.tick < 0 || delta > 1200 ? delta : Math.min(delta, 1);
    this.tick = tick;
    return true;
  }
  get stamp() {
    return this.tick * TICK + this.offset;
  }
}

function unpack(row, stamp) {
  const [, x, z, yaw, speed, , boost, turn = 0, age = 0, keys = 0, ack = 0] = row;
  return { stamp, x, z, yaw, speed, boost, turn, age: age * 4, keys, ack };
}

// Bound the input queue even when the socket is still open but the server
// stops sending frames. Every accepted mask gets an implicit sequence number.
export class Inputs {
  seq = 0;
  queue = [];
  lag = 0;
  sent(keys, at) {
    this.queue.push({ seq: ++this.seq, keys, at });
    if (this.queue.length > 64) this.queue.shift();
  }
  acknowledge(seq, now) {
    while (this.queue.length && this.queue[0].seq <= seq) {
      const event = this.queue.shift();
      // An acknowledgement waits, on average, half a tick for a room update.
      if (event.seq === seq)
        this.lag = mix(this.lag, clamp(now - event.at - TICK / 2, 0, 200), 0.16);
    }
  }
}

// Replaying from the last known state is cheap (typically 2–6 steps, at
// most 22). No dependency on the number of animation frames between packets.
function predict(base, inputs, now, race) {
  const p = { ...base };
  const elapsed = clamp(now - base.stamp, 0, MAX_PREDICTION);
  let i = 0;
  for (let t = 0; t < elapsed; t += STEP) {
    let taps = 0;
    while (i < inputs.length && inputs[i].at <= Math.min(now, base.stamp + t + STEP)) {
      const { keys } = inputs[i++];
      if ((keys ^ p.keys) & 12) p.age = 0;
      for (const mask of [3, 12, 16]) {
        if (keys & mask && (keys ^ p.keys) & mask) taps = (taps & ~mask) | (keys & mask);
      }
      p.keys = keys;
    }
    const held = p.keys;
    p.keys |= taps;
    if (t + STEP <= elapsed) {
      step(p, race);
    } else {
      // Render between fixed physics steps. Never round the display to a tick.
      const { x, z, yaw, speed } = p;
      const fraction = (elapsed - t) / STEP;
      step(p, race);
      p.x = mix(x, p.x, fraction);
      p.z = mix(z, p.z, fraction);
      p.yaw = mix(yaw, p.yaw, fraction);
      p.speed = mix(speed, p.speed, fraction);
    }
    p.keys = held;
  }
  return p;
}

function remote(history, at) {
  let prev = history[0];
  for (let i = 1; i < history.length; i++) {
    const next = history[i];
    if (at <= next.stamp) {
      const f = clamp((at - prev.stamp) / (next.stamp - prev.stamp), 0, 1);
      return {
        x: mix(prev.x, next.x, f),
        z: mix(prev.z, next.z, f),
        yaw: prev.yaw + angle(next.yaw - prev.yaw) * f,
        speed: mix(prev.speed, next.speed, f),
        turn: mix(prev.turn, next.turn, f),
      };
    }
    prev = next;
  }
  const ms = clamp(at - prev.stamp, 0, MAX_COAST);
  const turn = (prev.turn * ms) / TICK,
    d = (prev.speed * ms) / 1000;
  return {
    ...prev,
    x: prev.x + sin(prev.yaw + turn / 2) * d,
    z: prev.z - cos(prev.yaw + turn / 2) * d,
    yaw: prev.yaw + turn,
  };
}

export class Motion {
  history = [];
  frozen = false;
  error = null;
  constructor(race, inputs = null) {
    this.race = race;
    this.inputs = inputs;
  }
  get latest() {
    return this.history.at(-1);
  }
  receive(row, clock, now, frozen) {
    const previous = this.latest;
    // Keep remote samples exactly one tick apart even when several arrive
    // together. Adjust the playback clock instead of stretching an interval.
    const sample = unpack(row, this.inputs ? clock.stamp : clock.tick * TICK);
    const reset = previous && (this.frozen !== frozen || sample.stamp - previous.stamp > 1000);
    const old = previous && !reset ? this.pose(now) : null;
    this.frozen = frozen;
    this.offset = clock.offset;
    if (this.inputs) {
      this.inputs.acknowledge(sample.ack, now);
      sample.stamp -= this.inputs.lag;
    }
    if (reset || this.inputs || frozen) this.history.length = 0;
    this.history.push(sample);
    if (this.history.length > 8) this.history.shift();
    this.error = null;
    if (!old) return;
    const next = this.pose(now);
    const x = old.x - next.x,
      z = old.z - next.z,
      yaw = angle(old.yaw - next.yaw);
    // Small server corrections decay in display space, never in the simulation.
    // A respawn or a jump across the level is a cut, not a high-speed slide.
    if (hypot(x, z) < 8 && Math.abs(yaw) < 1.6 && (x || z || yaw))
      this.error = { x, z, yaw, at: now };
  }
  pose(now) {
    if (this.frozen) return { ...this.latest, speed: 0, turn: 0 };
    const p = this.inputs
      ? predict(this.latest, this.inputs.queue, now, this.race)
      : remote(this.history, now - this.offset - BUFFER);
    if (this.error) {
      const e = this.error;
      const weight = Math.exp(-Math.max(0, now - e.at) / 90);
      p.x += e.x * weight;
      p.z += e.z * weight;
      p.yaw += e.yaw * weight;
    }
    return p;
  }
}

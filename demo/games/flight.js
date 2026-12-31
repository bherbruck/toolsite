// Prediction only. The resident in handler/examples/skyline.rs simulates
// movement, validates landings, and resolves collisions and hits.
export const RANGE = 620,
  RADIUS = 3200,
  STALL = 37;
const DT = 0.02,
  GEAR = 1.8,
  G = 9.81;
const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
const normalize = (q) => {
  const len = Math.hypot(...q);
  return q.map((v) => v / len);
};
function rotate([x, y, z, w], pitch, yaw, roll, dt) {
  const a = (pitch * dt) / 2,
    b = (-yaw * dt) / 2,
    c = (-roll * dt) / 2;
  return normalize([
    x + w * a + y * c - z * b,
    y + w * b + z * a - x * c,
    z + w * c + x * b - y * a,
    w - x * a - y * b - z * c,
  ]);
}
function forward([x, y, z, w]) {
  return [-2 * (x * z + w * y), 2 * (w * x - y * z), 2 * (x * x + y * y) - 1];
}
const upright = ([x, , z]) => 1 - 2 * (x * x + z * z);
const onStrip = (p) => Math.abs(p.x) <= 35 && Math.abs(p.z) <= 800;

// Mirror the server flight substep, without predicting damage or respawns.
// dt is normally 20 ms. Render-time partial substeps never advance the clock.
export function fly(p, mask, dt = DT) {
  const axis = (a, b) => Number(!!(mask & a)) - Number(!!(mask & b));
  const side = axis(8, 4),
    elevator = axis(2, 1);
  p.throttle = clamp(p.throttle + axis(32, 64) * 0.42 * dt, 0, 1);
  if (p.grounded) {
    const rate = Math.min(0.09 * p.speed, 0.65, 8 / Math.max(1, p.speed));
    p.q = rotate(p.q, 0, side * rate, 0, dt);
    const brakes = p.throttle < 0.03 ? 6 : 0;
    p.speed = Math.max(0, p.speed + (18 * p.throttle - 1.6 - 0.0013 * p.speed * p.speed - brakes) * dt);
    const [x, , z] = forward(p.q);
    p.x += x * p.speed * dt;
    p.z += z * p.speed * dt;
    if (onStrip(p) && elevator > 0 && p.speed >= 43) {
      p.grounded = false;
      p.elevator = 0.4;
      p.q = rotate(p.q, 1.1, 0, 0, dt);
      p.vs = p.speed * forward(p.q)[1];
      p.y += p.vs * dt;
    }
    return;
  }
  const gain = (k) => (dt === DT ? k : 1 - Math.pow(1 - k, dt / DT));
  p.elevator += (elevator - p.elevator) * gain(0.14);
  p.aileron += ((mask & 128 ? 0 : side) - p.aileron) * gain(0.19);
  p.rudder += ((mask & 128 ? side : 0) - p.rudder) * gain(0.14);
  const [x, y, z, w] = p.q;
  const rightY = 2 * (x * y + w * z),
    upY = upright(p.q),
    forwardY = 2 * (w * x - y * z);
  const rho = Math.max(0.35, 1 - Math.max(0, p.y - 500) / 12500);
  const dynamic = rho * p.speed * p.speed;
  const capacity = dynamic / (STALL * STALL),
    authority = Math.min(1, capacity);
  const trim = Math.sqrt(Math.max(0, 1 - forwardY * forwardY));
  const demand = trim + (p.elevator > 0 ? 7 : 4.5) * p.elevator;
  p.stall = capacity < 1 || (capacity < 1.9 && Math.abs(demand) > 1.3 * capacity);
  p.load = clamp(demand, -capacity, capacity) * authority;
  const pitch = (G * (p.load - upY)) / p.speed - (1 - authority) * 0.75 * Math.max(0, forwardY);
  const yaw = (p.rudder * 21 * authority - G * rightY) / p.speed;
  p.q = rotate(p.q, pitch, yaw, p.aileron * 2.35 * authority, dt);
  const drag = 1.3 + 0.0013 * dynamic + (0.3272 * p.load * p.load * 7056) / Math.max(dynamic, 1369);
  const [nx, ny, nz] = forward(p.q);
  const accel = 18 * p.throttle * rho - drag - G * (forwardY + ny) * 0.5;
  p.speed = Math.max(9, p.speed + accel * dt);
  p.vs = ny * p.speed;
  p.x += nx * p.speed * dt;
  p.y += p.vs * dt;
  p.z += nz * p.speed * dt;
  if (p.y <= GEAR) {
    p.y = GEAR;
    if (
      onStrip(p) &&
      p.vs >= -6 &&
      p.speed <= 70 &&
      upright(p.q) >= 0.94 &&
      Math.abs(nx) < 0.35 &&
      ny >= -0.22
    ) {
      p.grounded = true;
      p.vs = 0;
      p.load = 1;
      p.stall = false;
      const half = -Math.atan2(nx, -nz) / 2;
      p.q = [0, Math.sin(half), 0, Math.cos(half)];
      p.elevator = p.aileron = p.rudder = 0;
    }
  }
}
const continuous = ['x', 'y', 'z', 'speed', 'vs', 'throttle', 'load', 'elevator', 'aileron', 'rudder'];
function blend(a, b, t) {
  for (const k of continuous) a[k] += (b[k] - a[k]) * t;
  // Opposite quaternion signs describe the same orientation. Choose the short arc.
  const sign = a.q.reduce((sum, v, i) => sum + v * b.q[i], 0) < 0 ? -1 : 1;
  a.q = normalize(a.q.map((v, i) => v + (b.q[i] * sign - v) * t));
}
function discontinuity(a, b) {
  return (
    !a ||
    !b ||
    !!a.wait !== !!b.wait ||
    a.grounded !== b.grounded ||
    Math.hypot(a.x - b.x, a.y - b.y, a.z - b.z) > 70
  );
}

export class FlightModel {
  constructor() {
    this.mask = 0;
    this.last = 0;
    this.packets = [];
    this.reset = false;
    this.me = null;
    this.local = null;
    this.ghost = null;
  }
  input(mask, nowMs = performance.now()) {
    if (mask === this.mask) return;
    this.advance(nowMs, true);
    this.mask = mask;
  }
  receive(frame, me, nowMs = performance.now()) {
    this.advance(nowMs, true);
    const reset = !!frame.reset;
    const fresh =
      me !== this.me || this.reset !== reset || !this.packets.length || nowMs - this.received > 550;
    if (fresh) this.packets = [];
    // Space delayed packets by simulation time rather than arrival time.
    // Ease the offset slowly as latency changes; never replay an old frame.
    let stamp = nowMs;
    if (!fresh && Number.isSafeInteger(frame.tick) && Number.isSafeInteger(this.tick)) {
      if (frame.tick <= this.tick) return;
      const expected = this.stamp + (frame.tick - this.tick) * 100;
      stamp -= clamp((nowMs - expected) * 0.96, 0, 220);
    }
    this.tick = frame.tick;
    this.stamp = stamp;
    this.me = me;
    this.reset = reset;
    this.received = this.last = nowMs;
    this.packets.push({ time: stamp, p: frame.p });
    if (this.packets.length > 6) this.packets.shift();
    const own = frame.p.find((p) => p.slot === me);
    if (!own) {
      this.ghost = this.local = null;
      return;
    }
    this.ghost = { ...own, q: normalize(own.q) };
    if (!own.wait && !reset) {
      for (let late = nowMs - stamp; late > 0; late -= 20)
        fly(this.ghost, this.mask, Math.min(late / 1000, DT));
    }
    if (fresh || reset || own.wait || discontinuity(this.local, own)) {
      this.local = { ...this.ghost };
    } else {
      // Leave pose continuous. Damage, cooldowns, and scores follow the server immediately.
      const rendered = this.local;
      this.local = { ...own, q: rendered.q };
      for (const k of continuous) this.local[k] = rendered[k];
    }
  }
  advance(nowMs, flush = false) {
    if (!this.local || this.local.wait || this.reset) return;
    // Never fly ahead indefinitely on network loss. Both the predicted pose
    // and the last authoritative pose integrate the same controls, so easing
    // out residual position error doesn't delay a new input by a network tick.
    const until = Math.min(nowMs, this.received + 300);
    while (this.last < until) {
      const remaining = (until - this.last) / 1000;
      if (!flush && remaining < DT) break;
      const dt = Math.min(DT, remaining);
      fly(this.local, this.mask, dt);
      fly(this.ghost, this.mask, dt);
      blend(this.local, this.ghost, 1 - Math.exp(-dt * 9));
      this.last = dt === DT ? this.last + 20 : until;
    }
  }
  sample(nowMs = performance.now()) {
    const history = this.packets;
    if (!history.length) return [];
    this.advance(nowMs);
    // Interpolate opponents one tick behind, including across inverted flight.
    const time = nowMs - 110;
    let i = history.length - 1;
    while (i > 0 && history[i].time > time) i--;
    const a = history[i],
      b = history[i + 1] || a;
    const t = clamp((time - a.time) / Math.max(1, b.time - a.time), 0, 1);
    return history[history.length - 1].p.map((latest) => {
      if (latest.slot === this.me && this.local) {
        const p = { ...this.local };
        const dt = (Math.min(nowMs, this.received + 300) - this.last) / 1000;
        if (dt > 0 && !p.wait && !this.reset) fly(p, this.mask, dt);
        return p;
      }
      const left = a.p.find((p) => p.slot === latest.slot);
      const right = b.p.find((p) => p.slot === latest.slot);
      if (discontinuity(left, right)) return { ...(left || latest) };
      const p = { ...left };
      blend(p, right, t);
      return p;
    });
  }
}

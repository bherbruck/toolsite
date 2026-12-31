import { fly, RADIUS } from './flight.js';
// Practice is entirely local. It never grants a score in an online room.
export class Practice {
  constructor(mode) {
    this.mode = mode;
    const parked = mode === 'takeoff',
      landing = mode === 'approach',
      pitch = landing ? -0.052 : 0;
    this.state = {
      slot: 0,
      x: 0,
      y: parked ? 1.8 : landing ? 98 : 520,
      z: parked ? 716 : landing ? 2350 : 1760,
      speed: parked ? 0 : landing ? 54 : 84,
      throttle: parked ? 0 : landing ? 0.3 : 0.6,
      q: [Math.sin(pitch / 2), 0, 0, Math.cos(pitch / 2)],
      grounded: parked,
      vs: landing ? -2.8 : 0,
      load: 1,
      elevator: 0,
      aileron: 0,
      rudder: 0,
      hp: 100,
      wait: 0,
      score: 0,
      shield: 0,
    };
    this.last = performance.now();
    this.mask = 0;
    this.airborne = !parked;
    this.paused = false;
  }
  input(mask, now) {
    this.step(now);
    this.mask = mask;
  }
  step(now) {
    const p = this.state;
    if (this.paused || this.failure) {
      this.last = now;
      return;
    }
    this.last = Math.max(this.last, now - 180);
    while (this.last + 20 <= now) {
      fly(p, this.mask);
      this.last += 20;
      if (!p.grounded) this.airborne = true;
      if (!p.grounded && p.y <= 1.8) this.failure = 'Impact. Try a shallower approach.';
      if (p.grounded && (Math.abs(p.x) > 35 || Math.abs(p.z) > 800)) this.failure = 'Off runway';
      if (Math.hypot(p.x, p.z) > RADIUS + 720) this.failure = 'Outside the flight area';
      if (this.failure) break;
    }
  }
  sample(now) {
    this.step(now);
    const p = { ...this.state };
    if (!this.paused && !this.failure && now > this.last) fly(p, this.mask, (now - this.last) / 1000);
    return [p];
  }
  hint(p) {
    if (this.paused) return 'Flight paused';
    if (this.failure) return this.failure + '  ·  Restart flight';
    if (Math.hypot(p.x, p.z) > RADIUS) return 'Turn back toward the airfield';
    if (p.grounded) {
      if (this.airborne) return p.speed > 1 ? 'Touchdown  ·  Throttle to idle to brake' : 'Landing complete';
      return p.speed >= 43 ? 'Rotate  ·  Pull back gently' : 'Hold throttle up to accelerate to 84 kt';
    }
    if (this.mode === 'approach' && p.z > 800)
      return (
        'RWY 36  ·  ' +
        Math.round(p.z - 800) +
        ' m to threshold  ·  ' +
        (Math.abs(p.x) < 10 ? 'Aligned' : p.x > 0 ? 'Steer left' : 'Steer right')
      );
    return '';
  }
}

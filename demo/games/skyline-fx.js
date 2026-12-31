// What a dogfight looks and sounds like. Reads states, never changes them.
import * as T from './three.module.min.js';
import { Particles } from './particles.js';
import * as sound from './sound.js';
const v = new T.Vector3(),
  q = new T.Quaternion();
export class Effects {
  seen = new Map();
  shot = 0;
  credit = 0;
  constructor(scene) {
    this.particles = new Particles(scene, 900);
    this.particles.points.renderOrder = 4;
  }
  clear() {
    this.seen.clear();
  }
  // Point in the aircraft's own axes, in world metres.
  at(p, x, y, z) {
    return v
      .set(x, y, z)
      .applyQuaternion(q.fromArray(p.q))
      .add(new T.Vector3(p.x, p.y, p.z));
  }
  explode(p) {
    const { particles } = this;
    for (let i = 0; i < 90; i++) {
      const hot = i < 50;
      particles.emit(p.x, p.y, p.z, [0, hot ? 0 : 6, 0], {
        color: hot ? [0xfff0b0, 0xffa030, 0xff5a1c][i % 3] : 0x30343a,
        life: hot ? 0.5 + Math.random() * 0.7 : 1.5 + Math.random() * 2,
        size: hot ? 5 : 8,
        grow: hot ? 9 : 22,
        alpha: hot ? 0.95 : 0.6,
        spread: hot ? 38 : 20,
        drag: 1.6,
      });
    }
    for (let i = 0; i < 30; i++)
      particles.emit(p.x, p.y, p.z, [0, 15, 0], {
        color: 0xffd070,
        life: 1.4,
        size: 1.3,
        spread: 70,
        gravity: 25,
        drag: 0.5,
      });
  }
  // Compare each aircraft with how it was at the last paint.
  update(states, me, dt, now) {
    let hit = null;
    const own = states.find((p) => p.slot === me);
    for (const p of states) {
      const was = this.seen.get(p.slot);
      this.seen.set(p.slot, {
        hp: p.hp,
        wait: p.wait,
        x: p.x,
        y: p.y,
        z: p.z,
        q: p.q,
        score: p.score,
      });
      if (was && p.wait && !was.wait) {
        this.explode(was);
        const range = own ? Math.hypot(was.x - own.x, was.y - own.y, was.z - own.z) : 0;
        if (range < 2500) sound.play('explosion');
      } else if (was && p.hp < was.hp && !p.wait) {
        for (let i = 0; i < 16; i++)
          this.particles.emit(p.x, p.y, p.z, [0, 0, 0], {
            color: i % 2 ? 0xffe08a : 0xff8a30,
            life: 0.45,
            size: 2,
            spread: 30,
            drag: 2,
          });
        if (p.slot === me) {
          hit = 'taken';
          sound.play('hurt');
        } else if (own?.firing) {
          hit = 'landed';
          sound.play('hit');
        }
      }
      if (was && p.slot === me && p.score > was.score) {
        hit = 'takedown';
        sound.play('lap');
      }
      if (p.wait) continue;
      this.trail(p, p.slot === me, dt);
      if (p.firing) {
        this.muzzle(p);
        if (p.slot === me && now - this.shot > 85) {
          this.shot = now;
          sound.play('shot');
        }
      }
    }
    this.particles.update(dt);
    return hit;
  }
  muzzle(p) {
    const at = this.at(p, 0.8, 0, -8.4);
    this.particles.emit(at.x, at.y, at.z, [0, 0, 0], { color: 0xffe9a0, life: 0.05, size: 1.6 });
  }
  trail(p, own, dt) {
    if (p.grounded) return;
    // Damaged aircraft smoke. Hard turns pull vapor from the wing tips.
    if (p.hp <= 60 && Math.random() < dt * 60) {
      const at = this.at(p, 0, 0, 7);
      this.particles.emit(at.x, at.y, at.z, [0, 3, 0], {
        color: p.hp <= 20 ? 0x24272c : 0x7b8188,
        life: 2.2,
        size: 2.2,
        grow: 8,
        alpha: 0.6,
        spread: 1.5,
      });
      if (p.hp <= 20)
        this.particles.emit(at.x, at.y, at.z, [0, 0, 0], {
          color: 0xff8a2a,
          life: 0.25,
          size: 2.4,
        });
    }
    if (Math.abs(p.load) > 3.2 || (!own && p.speed > 70))
      for (const s of [-1, 1]) {
        if (Math.random() > dt * 70) continue;
        const at = this.at(p, s * 5.6, 0.1, 3.6);
        this.particles.emit(at.x, at.y, at.z, [0, 0, 0], {
          color: 0xffffff,
          life: 1.1,
          size: 0.7,
          grow: 1.6,
          alpha: 0.42,
        });
      }
  }
}

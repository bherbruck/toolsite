import * as T from './three.module.min.js';
// One draw call for all dust, spray, sparks and confetti. The oldest particle
// is recycled when the pool is full.
export class Particles {
  constructor(scene, count = 420) {
    this.count = count;
    this.next = 0;
    this.items = Array.from({ length: count }, () => ({ life: 0 }));
    const geo = new T.BufferGeometry();
    this.position = new T.BufferAttribute(new Float32Array(count * 3), 3);
    this.color = new T.BufferAttribute(new Float32Array(count * 4), 4);
    this.size = new T.BufferAttribute(new Float32Array(count), 1);
    geo.setAttribute('position', this.position);
    geo.setAttribute('color', this.color);
    geo.setAttribute('size', this.size);
    this.material = new T.ShaderMaterial({
      transparent: true,
      depthWrite: false,
      uniforms: { scale: { value: 500 } },
      vertexShader: `attribute float size; attribute vec4 color; varying vec4 tint; uniform float scale;
        void main() { tint = color; vec4 p = modelViewMatrix * vec4(position, 1.);
          gl_Position = projectionMatrix * p; gl_PointSize = min(size * scale / max(.5, -p.z), 220.); }`,
      fragmentShader: `varying vec4 tint;
        void main() { float d = length(gl_PointCoord - .5) * 2.; if (d > 1.) discard;
          gl_FragColor = vec4(tint.rgb, tint.a * smoothstep(1., .35, d));
          #include <colorspace_fragment>
        }`,
    });
    this.points = new T.Points(geo, this.material);
    this.points.frustumCulled = false;
    this.points.renderOrder = 5;
    scene.add(this.points);
  }
  resize(height, fov) {
    this.material.uniforms.scale.value = height / (2 * Math.tan((fov * Math.PI) / 360));
  }
  // velocity is [x, y, z] with spread added at random on each axis.
  emit(
    x,
    y,
    z,
    velocity,
    {
      life = 0.6,
      size = 0.6,
      grow = 0,
      color = 0xffffff,
      alpha = 1,
      gravity = 0,
      drag = 1,
      spread = 0,
    } = {},
  ) {
    const p = this.items[this.next];
    this.next = (this.next + 1) % this.count;
    const jitter = () => (Math.random() - 0.5) * 2 * spread;
    Object.assign(p, { x, y, z, life, span: life, size, grow, alpha, gravity, drag });
    p.vx = velocity[0] + jitter();
    p.vy = velocity[1] + jitter() * 0.6;
    p.vz = velocity[2] + jitter();
    p.tint = (p.tint ||= new T.Color()).set(color);
  }
  update(dt) {
    let last = 0;
    this.items.forEach((p, i) => {
      if (p.life <= 0) {
        if (this.size.array[i]) this.size.setX(i, 0);
        return;
      }
      last = i + 1;
      p.life -= dt;
      const slow = Math.exp(-p.drag * dt);
      p.vx *= slow;
      p.vz *= slow;
      p.vy = p.vy * slow - p.gravity * dt;
      p.x += p.vx * dt;
      p.y = Math.max(0.02, p.y + p.vy * dt);
      p.z += p.vz * dt;
      const left = Math.max(0, p.life / p.span);
      this.position.setXYZ(i, p.x, p.y, p.z);
      this.color.setXYZW(i, p.tint.r, p.tint.g, p.tint.b, p.alpha * left);
      this.size.setX(i, p.life > 0 ? p.size + p.grow * (1 - left) : 0);
    });
    this.points.visible = last > 0;
    this.position.needsUpdate = this.color.needsUpdate = this.size.needsUpdate = true;
  }
}

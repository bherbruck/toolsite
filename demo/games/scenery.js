import * as T from './three.module.min.js';
import { course, polar, EDGE, BAY, ISLANDS } from './driving.js';
const { sin, cos, PI, hypot, atan2 } = Math,
  TAU = 2 * PI;
// A fixed seed gives every player the same landscape.
let seed = 71;
const rnd = () => (seed = (Math.imul(1664525, seed) + 1013904223) >>> 0) / 4294967296;
const between = (a, b) => a + (b - a) * rnd();
const pick = (list) => list[Math.floor(rnd() * list.length)];

// Smooth value noise for terrain and color variation.
const hash = (x, z) => {
  const n = sin(x * 127.1 + z * 311.7) * 43758.5453;
  return n - Math.floor(n);
};
function noise(x, z) {
  const i = Math.floor(x),
    j = Math.floor(z),
    u = x - i,
    v = z - j,
    s = u * u * (3 - 2 * u),
    t = v * v * (3 - 2 * v);
  return (
    (hash(i, j) * (1 - s) + hash(i + 1, j) * s) * (1 - t) +
    (hash(i, j + 1) * (1 - s) + hash(i + 1, j + 1) * s) * t
  );
}

// Everything that shares a geometry is one instanced draw call.
class Batches {
  sets = new Map();
  constructor(scene) {
    this.scene = scene;
  }
  add(geo, color, x, y, z, w, h, d, ry = 0, rx = 0, rz = 0) {
    if (!this.sets.has(geo)) this.sets.set(geo, []);
    const o = new T.Object3D();
    o.position.set(x, y, z);
    o.scale.set(w, h, d);
    o.rotation.set(rx, ry, rz, 'YXZ');
    o.updateMatrix();
    this.sets.get(geo).push([o.matrix, new T.Color(color)]);
  }
  finish(shadows = true) {
    for (const [geo, items] of this.sets) {
      const mesh = new T.InstancedMesh(
        geo,
        new T.MeshLambertMaterial({ flatShading: true }),
        items.length,
      );
      items.forEach(([matrix, color], i) => {
        mesh.setMatrixAt(i, matrix);
        mesh.setColorAt(i, color);
      });
      mesh.castShadow = shadows;
      mesh.receiveShadow = true;
      this.scene.add(mesh);
    }
    this.sets.clear();
  }
}
const cube = new T.BoxGeometry(),
  tube = new T.CylinderGeometry(0.5, 0.5, 1, 9),
  cone = new T.ConeGeometry(0.5, 1, 8),
  ball = new T.IcosahedronGeometry(0.5, 1);
// Rocks are lumpy spheres, wider at the base.
const rock = new T.IcosahedronGeometry(0.5, 1);
{
  const p = rock.attributes.position;
  for (let i = 0; i < p.count; i++) {
    const [x, y, z] = [p.getX(i), p.getY(i), p.getZ(i)];
    const k = 0.78 + 0.5 * noise(x * 5 + 9, z * 5 + y * 4 + 3);
    p.setXYZ(i, x * k, y * k, z * k);
  }
  rock.computeVertexNormals();
}

function skyDome(scene, top, middle, horizon, sunColor, sunAt) {
  const dome = new T.Mesh(
    new T.SphereGeometry(420, 32, 16),
    new T.ShaderMaterial({
      side: T.BackSide,
      depthWrite: false,
      fog: false,
      uniforms: {
        top: { value: new T.Color(top) },
        middle: { value: new T.Color(middle) },
        horizon: { value: new T.Color(horizon) },
        glow: { value: new T.Color(sunColor) },
        sun: { value: sunAt.clone().normalize() },
      },
      vertexShader: `varying vec3 ray; void main() { ray = position; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.); }`,
      fragmentShader: `varying vec3 ray; uniform vec3 top, middle, horizon, glow, sun;
        void main() { vec3 d = normalize(ray); float h = max(d.y, 0.);
          vec3 c = mix(horizon, middle, smoothstep(0., .22, h)); c = mix(c, top, smoothstep(.16, .8, h));
          float s = max(dot(d, sun), 0.); c += glow * (pow(s, 900.) * 4. + pow(s, 18.) * .35);
          gl_FragColor = vec4(c, 1.);
          #include <tonemapping_fragment>
          #include <colorspace_fragment>
        }`,
    }),
  );
  dome.renderOrder = -1;
  scene.add(dome);
  return dome;
}
function clouds(scene, count, color, height) {
  const mesh = new T.InstancedMesh(
    ball,
    new T.MeshLambertMaterial({ color, emissive: color, emissiveIntensity: 0.35, fog: false }),
    count * 5,
  );
  const o = new T.Object3D();
  for (let i = 0; i < count; i++) {
    const a = (TAU * i) / count + rnd(),
      r = between(220, 320),
      y = height + between(-12, 34);
    for (let k = 0; k < 5; k++) {
      o.position.set(
        r * sin(a) + (k - 2) * 13 * cos(a),
        y + between(-1, 5),
        r * cos(a) - (k - 2) * 13 * sin(a),
      );
      o.scale.set(between(18, 32), between(6, 12), between(14, 22));
      o.updateMatrix();
      mesh.setMatrixAt(i * 5 + k, o.matrix);
    }
  }
  scene.add(mesh);
  return mesh;
}
// A flat ribbon that follows the course between two offsets from its center line.
function strip(scene, inner, outer, y, shade, steps = 520, only = () => true) {
  const coords = [],
    rgb = [],
    c = new T.Color();
  for (let i = 0; i < steps; i++) {
    if (!only(i / steps)) continue;
    const a = (TAU * i) / steps,
      b = (TAU * (i + 1)) / steps;
    c.set(shade(i));
    for (const [u, v] of [
      [a, inner],
      [a, outer],
      [b, outer],
      [a, inner],
      [b, outer],
      [b, inner],
    ]) {
      const [x, z] = course(u, v);
      coords.push(x, y, z);
      rgb.push(c.r, c.g, c.b);
    }
  }
  const geo = new T.BufferGeometry();
  geo.setAttribute('position', new T.Float32BufferAttribute(coords, 3));
  geo.setAttribute('color', new T.Float32BufferAttribute(rgb, 3));
  geo.computeVertexNormals();
  const mesh = new T.Mesh(
    geo,
    new T.MeshLambertMaterial({ vertexColors: true, side: T.DoubleSide }),
  );
  mesh.receiveShadow = true;
  scene.add(mesh);
}
function sign(text, width, height, background, ink) {
  const canvas = document.createElement('canvas');
  canvas.width = 1024;
  canvas.height = Math.round((1024 * height) / width);
  const g = canvas.getContext('2d');
  g.fillStyle = background;
  g.fillRect(0, 0, canvas.width, canvas.height);
  g.fillStyle = ink;
  g.font = `900 italic ${canvas.height * 0.74}px Inter, system-ui, sans-serif`;
  g.textAlign = 'center';
  g.textBaseline = 'middle';
  g.fillText(text, 512, canvas.height * 0.54, 980);
  const map = new T.CanvasTexture(canvas);
  map.colorSpace = T.SRGBColorSpace;
  return new T.Mesh(
    new T.PlaneGeometry(width, height),
    new T.MeshBasicMaterial({ map, side: T.DoubleSide }),
  );
}
const heading = (a) => {
  const [x, z] = course(a),
    [u, v] = course(a + 0.004);
  return atan2(u - x, z - v);
};
export const gateAngles = Array.from({ length: 8 }, (_, i) => (((i + 1) % 8) * TAU) / 8);

function rally(scene) {
  const sun = new T.Vector3(-70, 46, -38);
  const dome = skyDome(scene, 0x3f74c4, 0xf2b98c, 0xffdca8, 0xffb35c, sun);
  scene.fog = new T.Fog(0xf6c99b, 90, 330);
  const sky = clouds(scene, 9, 0xffe3c8, 62);
  // Dunes rise away from the road and stay flat under it.
  const away = (x, z) => {
    const [cx, cz] = course(polar(x, z));
    return hypot(x - cx, z - cz);
  };
  const height = (x, z) => {
    const d = Math.max(0, away(x, z) - 11),
      rise = Math.min(1, d / 34);
    return rise * rise * (noise(x * 0.035, z * 0.035) * 9 + noise(x * 0.11, z * 0.11) * 2.2) - 0.06;
  };
  const ground = new T.PlaneGeometry(460, 460, 130, 130);
  ground.rotateX(-PI / 2);
  const p = ground.attributes.position,
    colors = [],
    sand = [new T.Color(0xd98d55), new T.Color(0xe9ad6e), new T.Color(0xb9663f)],
    c = new T.Color();
  for (let i = 0; i < p.count; i++) {
    const x = p.getX(i),
      z = p.getZ(i);
    p.setY(i, height(x, z));
    c.copy(sand[0])
      .lerp(sand[1], noise(x * 0.09, z * 0.09))
      .lerp(sand[2], 0.55 * noise(x * 0.03 + 40, z * 0.03));
    colors.push(c.r, c.g, c.b);
  }
  ground.setAttribute('color', new T.Float32BufferAttribute(colors, 3));
  ground.computeVertexNormals();
  const land = new T.Mesh(ground, new T.MeshLambertMaterial({ vertexColors: true }));
  land.receiveShadow = true;
  scene.add(land);

  // Road, worn shoulders, edge lines and kerbs through the corners.
  const bend = (f) => {
    const a = f * TAU;
    let d = heading(a + 0.06) - heading(a - 0.06);
    d = atan2(sin(d), cos(d));
    return Math.abs(d) > 0.17;
  };
  strip(scene, -EDGE - 2.2, EDGE + 2.2, 0, (i) => (i % 2 ? 0xc27f4d : 0xc88553));
  strip(scene, -EDGE - 0.4, EDGE + 0.4, 0.02, (i) =>
    new T.Color(0x3d4350).lerp(new T.Color(0x4a505c), noise(i * 0.4, 3)),
  );
  strip(scene, -EDGE + 0.35, -EDGE + 0.55, 0.03, () => 0xf6ecd9);
  strip(scene, EDGE - 0.55, EDGE - 0.35, 0.03, () => 0xf6ecd9);
  for (const side of [-1, 1])
    strip(
      scene,
      side * (EDGE - 0.3),
      side * (EDGE + 0.75),
      0.045,
      (i) => (i % 6 < 3 ? 0xdc3b26 : 0xfdf7e9),
      520,
      bend,
    );
  const set = new Batches(scene);
  for (let i = 0; i < 180; i += 2) {
    const a = (TAU * i) / 180,
      [x, z] = course(a);
    set.add(cube, 0xf0cf83, x, 0.03, z, 0.14, 0.012, 1.5, -heading(a));
  }
  // Starting line and grid boxes.
  const line = -heading(0);
  const across = (a, side, ahead = 0) => {
    const [x, z] = course(a),
      h = heading(a);
    return [x + side * cos(h) + ahead * sin(h), z + side * sin(h) - ahead * cos(h)];
  };
  for (let i = -5; i < 5; i++)
    for (let j = 0; j < 3; j++) {
      const [x, z] = across(0, (i + 0.5) * 1.04, j * 1.04);
      set.add(cube, (i + j) % 2 ? 0x172131 : 0xffffff, x, 0.04, z, 1.04, 0.012, 1.04, line);
    }
  for (let slot = 0; slot < 6; slot++) {
    const a = -0.045 - 0.075 * Math.floor(slot / 2);
    const [x, z] = across(a, slot % 2 ? 2.1 : -2.1, 1.9);
    set.add(cube, 0xffffff, x, 0.04, z, 2.3, 0.012, 0.14, -heading(a));
  }
  // The first gate in the list belongs to angle TAU / 8, the last to the line.
  const gates = gateAngles.map((a, i) => {
    const arch = new T.Group(),
      finish = i === 7,
      wide = EDGE + 1.6,
      high = finish ? 7 : 5.2;
    const [x, z] = course(a);
    arch.position.set(x, 0, z);
    arch.rotation.y = -heading(a);
    scene.add(arch);
    for (const s of [-1, 1]) {
      const [u, v] = across(a, s * wide);
      set.add(cube, 0x24303f, u, high / 2, v, 0.42, high, 0.42, -heading(a));
      for (let k = 0; k < 3; k++)
        set.add(
          cube,
          k % 2 ? 0xfff5db : 0xf15938,
          u,
          0.5 + k * 0.6,
          v,
          0.56,
          0.6,
          0.56,
          -heading(a),
        );
    }
    const beam = new T.Mesh(cube, new T.MeshLambertMaterial({ color: 0x24303f }));
    beam.scale.set(wide * 2 + 0.4, finish ? 1.7 : 0.7, 0.5);
    beam.position.y = high;
    beam.castShadow = true;
    arch.add(beam);
    const face = finish
      ? sign('RIDGE RALLY', wide * 2, 1.5, '#f15938', '#fff6dd')
      : sign('▲  ' + (i + 1) + '  ▲', wide * 2, 0.62, '#24303f', '#ffda63');
    face.position.set(0, high, 0.27);
    arch.add(face);
    const curtain = new T.Mesh(
      new T.PlaneGeometry(wide * 2 - 0.4, high - 0.4),
      new T.MeshBasicMaterial({
        color: 0xffd84a,
        transparent: true,
        opacity: 0.2,
        side: T.DoubleSide,
        depthWrite: false,
      }),
    );
    curtain.position.y = high / 2 - 0.2;
    arch.add(curtain);
    return { arch, curtain, beam, face, x, z };
  });
  // Grandstands with a crowd on the outside of the starting straight.
  for (const [a, flip] of [
    [0.11, 1],
    [-0.17, 1],
  ]) {
    const h = heading(a);
    for (let row = 0; row < 5; row++) {
      const [x, z] = across(a, flip * (EDGE + 5 + row * 1.35));
      set.add(
        cube,
        row % 2 ? 0x55667a : 0x46566a,
        x,
        0.4 + row * 0.42,
        z,
        1.35,
        0.9 + row * 0.85,
        13,
        -h,
      );
      for (let n = 0; n < 15; n++) {
        if (rnd() < 0.14) continue;
        const [u, v] = across(a, flip * (EDGE + 5 + row * 1.35), (n - 7) * 0.82),
          y = 0.86 + row * 0.85;
        set.add(
          cube,
          pick([0xf15938, 0xffcb33, 0x2f9df0, 0xf5f0e3, 0x12b886, 0x9a5cf0]),
          u,
          y + 0.35,
          v,
          0.42,
          0.62,
          0.42,
          -h,
        );
        set.add(ball, pick([0xf0c39c, 0xb9805a, 0x70452e]), u, y + 0.85, v, 0.36, 0.38, 0.36);
      }
    }
    const [x, z] = across(a, flip * (EDGE + 7.8));
    set.add(cube, 0xf5f0e3, x, 7.4, z, 8.4, 0.2, 14, -h, 0, flip * 0.1);
    for (const end of [-6.6, 6.6]) {
      const [u, v] = across(a, flip * (EDGE + 11), end);
      set.add(tube, 0x24303f, u, 3.6, v, 0.3, 7.2, 0.3);
    }
  }
  // Tire stacks and chevron boards guard the outside of each bend.
  for (let i = 0; i < 150; i++) {
    const a = (TAU * i) / 150;
    if (!bend(i / 150)) continue;
    const turn = heading(a + 0.05) - heading(a - 0.05);
    const side = atan2(sin(turn), cos(turn)) > 0 ? -1 : 1;
    const [x, z] = across(a, side * (EDGE + 1.75));
    for (let k = 0; k < 2; k++)
      set.add(tube, (i + k) % 2 ? 0x20242b : 0xe9e4d8, x, 0.22 + k * 0.42, z, 1.05, 0.4, 1.05);
    if (i % 4 === 0) {
      const [u, v] = across(a, side * (EDGE + 3));
      set.add(cube, 0x172536, u, 1.35, v, 0.14, 1.3, 2.2, -heading(a));
      for (const s of [-1, 1])
        set.add(cube, 0xffd84a, u, 1.35 + s * 0.25, v, 0.2, 0.24, 1.0, -heading(a), s * 0.75);
    }
  }
  // Desert plants and boulders, kept clear of the road.
  for (let i = 0; i < 420; i++) {
    const a = rnd() * TAU,
      r = between(6, 165),
      x = r * sin(a) * 1.1,
      z = r * cos(a);
    if (away(x, z) < EDGE + 5 || (z > 30 && z < 72 && Math.abs(x) < 26)) continue;
    const y = height(x, z);
    const kind = rnd();
    if (kind < 0.22) {
      const h = between(2.2, 5);
      set.add(tube, 0x3f7f56, x, y + h / 2, z, 0.62, h, 0.62);
      set.add(ball, 0x3f7f56, x, y + h, z, 0.64, 0.6, 0.64);
      for (const s of rnd() < 0.6 ? [-1, 1] : [1]) {
        const at = h * between(0.42, 0.62);
        set.add(tube, 0x4a8f61, x + s * 0.5, y + at, z, 0.36, 0.9, 0.36, 0, 0, PI / 2);
        set.add(tube, 0x4a8f61, x + s * 0.88, y + at + 0.6, z, 0.38, 1.3, 0.38);
        set.add(ball, 0x4a8f61, x + s * 0.88, y + at + 1.25, z, 0.4, 0.4, 0.4);
      }
    } else if (kind < 0.62) {
      const s = between(0.35, 1.1);
      for (let k = 0; k < 4; k++)
        set.add(
          cone,
          pick([0x8c8f4d, 0xa89a55, 0x76834a]),
          x + between(-0.4, 0.4),
          y + s * 0.4,
          z + between(-0.4, 0.4),
          s * 0.7,
          s,
          s * 0.7,
          0,
          between(-0.5, 0.5),
          between(-0.5, 0.5),
        );
    } else {
      const s = between(0.7, 3.4);
      set.add(
        rock,
        pick([0xa9583a, 0xc0714a, 0x8f4a35]),
        x,
        y + s * 0.18,
        z,
        s * 1.3,
        s,
        s,
        rnd() * TAU,
      );
    }
  }
  // Layered mesas on the horizon, and a rock garden inside the circuit.
  const layers = [0x9c4a34, 0xc26a42, 0xa85238, 0xd98a58, 0xb8603f];
  function mesa(x, z, r, h) {
    let y = -2,
      width = r;
    for (let k = 0; k < 5; k++) {
      const step = (h * [0.34, 0.2, 0.2, 0.16, 0.1][k]) | 0 || 1;
      set.add(
        butte,
        layers[k],
        x,
        y + step / 2,
        z,
        width * 2,
        step + 0.2,
        width * between(1.7, 2.1),
        rnd() * TAU,
      );
      y += step;
      width *= k === 0 ? 0.74 : 0.93;
    }
  }
  const butte = new T.CylinderGeometry(0.46, 0.5, 1, 11);
  for (let i = 0; i < 26; i++) {
    const a = (TAU * i) / 26 + between(-0.06, 0.06),
      r = between(150, 215);
    mesa(r * sin(a), r * cos(a), between(12, 30), between(20, 62));
  }
  mesa(-10, -4, 9, 15);
  mesa(9, 4, 6, 9);
  set.finish();
  // Hot-air balloons drift over the canyon.
  const balloons = [
    [-52, 40, -70, 0xf15938],
    [66, 52, -40, 0x2f9df0],
    [18, 60, 96, 0xffcb33],
  ].map(([x, y, z, color], i) => {
    const o = new T.Group();
    const skin = new T.SphereGeometry(6, 16, 12);
    const tint = [];
    const alt = [new T.Color(color), new T.Color(0xfff3dd)];
    for (let k = 0; k < skin.attributes.position.count; k++) {
      const c = alt[(k % 17) % 2 ? 1 : 0];
      tint.push(c.r, c.g, c.b);
    }
    skin.setAttribute('color', new T.Float32BufferAttribute(tint, 3));
    const bag = new T.Mesh(skin, new T.MeshLambertMaterial({ vertexColors: true }));
    bag.scale.y = 1.15;
    const basket = new T.Mesh(cube, new T.MeshLambertMaterial({ color: 0x7a4a2c }));
    basket.scale.set(1.8, 1.5, 1.8);
    basket.position.y = -10.5;
    o.add(bag, basket);
    for (const s of [-1, 1]) {
      const rope = new T.Mesh(tube, basket.material);
      rope.scale.set(0.12, 4.4, 0.12);
      rope.position.set(s * 1.2, -7.8, 0);
      o.add(rope);
    }
    o.position.set(x, y, z);
    scene.add(o);
    return { o, x, y, z, i };
  });
  return {
    sun,
    gates,
    light: { sky: 0xdfe6ff, ground: 0xc9834f, ambient: 1.5, sun: 0xffd9a8, power: 3 },
    update(ms, x, z) {
      dome.position.set(x, 0, z);
      sky.rotation.y = ms * 0.000004;
      for (const b of balloons)
        b.o.position.set(
          b.x + 9 * sin(ms * 0.00006 + b.i),
          b.y + 1.6 * sin(ms * 0.0005 + b.i * 2),
          b.z,
        );
    },
  };
}

function bay(scene) {
  const sun = new T.Vector3(58, 62, -46);
  const dome = skyDome(scene, 0x1f7fd6, 0x86d1f7, 0xd9f3fb, 0xfff0c0, sun);
  scene.fog = new T.Fog(0xc4ebf7, 110, 380);
  const sky = clouds(scene, 13, 0xffffff, 58);
  // Extra islands frame the bay. The first five are solid in the simulation.
  const isles = [...ISLANDS.map(([x, z, r]) => [x, z, r])];
  for (let i = 0; i < 15; i++) {
    const a = (TAU * i) / 15 + between(-0.1, 0.1),
      r = between(72, 118);
    isles.push([r * sin(a), r * cos(a), between(8, 17)]);
  }
  const shore = isles.slice(0, 20).map(([x, z, r]) => new T.Vector3(x, z, r));
  const water = new T.ShaderMaterial({
    uniforms: {
      time: { value: 0 },
      sun: { value: sun.clone().normalize() },
      eye: { value: new T.Vector3() },
      isles: { value: shore },
    },
    vertexShader: `varying vec3 at; void main() { vec4 p = modelMatrix * vec4(position, 1.); at = p.xyz; gl_Position = projectionMatrix * viewMatrix * p; }`,
    fragmentShader: `varying vec3 at; uniform float time; uniform vec3 sun, eye; uniform vec3 isles[20];
      vec2 wave(vec2 p, vec2 d, float f, float s) { return d * cos(dot(p, d) * f + time * s) * f; }
      float hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
      float noise(vec2 p) { vec2 i = floor(p), f = fract(p); f = f * f * (3. - 2. * f);
        return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + vec2(1, 1)), f.x), f.y); }
      void main() {
        vec2 p = at.xz; float away = distance(eye, at), calm = 1. / (1. + away * .018);
        p += vec2(noise(p * .3 + time * .1), noise(p * .3 + 9.)) * 1.6;
        vec2 g = wave(p, vec2(.8, .6), .5, 1.1) * .20 + wave(p, vec2(-.5, .86), .9, 1.6) * .11
          + wave(p, vec2(.2, -.98), 1.7, 2.1) * .055 + wave(p, vec2(-.95, -.3), 2.9, 2.9) * .028;
        vec3 n = normalize(vec3(-g.x * calm, 1., -g.y * calm));
        float land = 60.; for (int i = 0; i < 20; i++) land = min(land, distance(at.xz, isles[i].xy) - isles[i].z);
        vec3 view = normalize(eye - at);
        vec3 deep = vec3(.004, .15, .27), mid = vec3(.0, .33, .42), shoal = vec3(.10, .62, .58);
        vec3 c = mix(mid, deep, smoothstep(6., 34., land)); c = mix(shoal, c, smoothstep(0., 8., land));
        c *= .82 + .5 * dot(n, sun);
        float fresnel = pow(1. - max(dot(n, view), 0.), 4.);
        c = mix(c, vec3(.55, .82, .95), clamp(fresnel * .75, 0., .7));
        float glint = pow(max(dot(reflect(-sun, n), view), 0.), 130.);
        c += vec3(1., .95, .8) * glint * smoothstep(8., 50., away);
        float ripple = noise(p * 1.4 + vec2(time * .5, -time * .3));
        float ring = sin(land * 2.4 - time * 1.4 + ripple * 4.);
        float foam = smoothstep(3.2, .1, land) * smoothstep(.1, .8, ring) + smoothstep(.9, .0, land);
        foam += smoothstep(.86, .93, noise(p * vec2(.5, .9) + time * .12)) * .25 * calm;
        c = mix(c, vec3(.94, .99, 1.), clamp(foam, 0., .9));
        c = mix(c, vec3(.56, .83, .93), smoothstep(110., 380., away));
        gl_FragColor = vec4(c, 1.);
        #include <colorspace_fragment>
      }`,
  });
  const sea = new T.Mesh(new T.PlaneGeometry(900, 900), water);
  sea.rotation.x = -PI / 2;
  scene.add(sea);
  const set = new Batches(scene);
  const palmLeaf = new T.ConeGeometry(0.5, 1, 4);
  function palm(x, y, z, h) {
    const lean = between(-0.16, 0.16),
      turn = rnd() * TAU;
    let [u, v] = [x, z];
    for (let k = 0; k < 5; k++) {
      set.add(
        tube,
        k % 2 ? 0x9a6b45 : 0x865a39,
        u,
        y + (k + 0.5) * (h / 5),
        v,
        0.46 - k * 0.045,
        h / 5 + 0.12,
        0.46 - k * 0.045,
        turn,
        lean * k * 0.4,
      );
      u += sin(turn) * lean * k * 0.32;
      v += cos(turn) * lean * k * 0.32;
    }
    for (let k = 0; k < 8; k++) {
      const b = (k * TAU) / 8 + rnd() * 0.3,
        droop = between(1.75, 2.15);
      set.add(
        palmLeaf,
        k % 2 ? 0x2f9e58 : 0x4bbd62,
        u + 1.35 * sin(b),
        y + h - 0.35,
        v + 1.35 * cos(b),
        0.95,
        3.1,
        0.24,
        b,
        droop,
      );
    }
    for (let k = 0; k < 3; k++)
      set.add(
        ball,
        0x6b432a,
        u + between(-0.3, 0.3),
        y + h - 0.35,
        v + between(-0.3, 0.3),
        0.4,
        0.4,
        0.4,
      );
  }
  const mound = new T.CylinderGeometry(0.4, 0.5, 1, 22);
  isles.forEach(([x, z, r], i) => {
    const big = i >= ISLANDS.length;
    set.add(mound, 0xf3dba0, x, 0.1, z, r * 2, 0.9, r * 2, rnd() * TAU);
    set.add(mound, 0x74bd5d, x, 0.75, z, r * 1.35, 0.7, r * 1.35, rnd() * TAU);
    if (big) {
      const h = between(5, 15);
      set.add(rock, 0x4f9a58, x, 1, z, r * 1.35, h, r * 1.2, rnd() * TAU);
      set.add(
        rock,
        0x63ad5e,
        x + r * 0.25,
        0.8,
        z - r * 0.2,
        r * 0.9,
        h * 0.6,
        r * 0.9,
        rnd() * TAU,
      );
    }
    for (let k = 0; k < (big ? 7 : 4); k++) {
      const a = rnd() * TAU,
        d = r * between(big ? 0.62 : 0.15, big ? 0.84 : 0.55);
      palm(x + d * sin(a), 0.6, z + d * cos(a), between(4.2, 6.8));
    }
    for (let k = 0; k < (big ? 8 : 5); k++) {
      const a = rnd() * TAU,
        s = between(0.6, 1.7);
      set.add(
        rock,
        pick([0x8d99a0, 0x74828b, 0xa7afb0]),
        x + r * 0.9 * sin(a),
        0.3,
        z + r * 0.9 * cos(a),
        s * 1.3,
        s,
        s,
        rnd() * TAU,
      );
    }
  });
  // A lighthouse and beach huts make each direction easy to recognize.
  for (const [i, tint] of [
    [7, 0xe4503c],
    [12, 0x2f7fd0],
    [17, 0xf0a51e],
  ]) {
    const [x, z, r] = isles[i],
      k = 1 - r / hypot(x, z);
    const [u, v] = [x * k * 1.05, z * k * 1.05];
    for (let n = 0; n < 7; n++) {
      const w = 3.6 - 0.26 * n;
      set.add(tube, n % 2 ? tint : 0xfff8ea, u, 1.6 + n * 1.7, v, w, 1.72, w);
    }
    set.add(tube, 0x24384a, u, 13.2, v, 3, 0.4, 3);
    set.add(tube, 0xffe27a, u, 14.2, v, 1.5, 1.6, 1.5);
    set.add(cone, tint, u, 15.7, v, 2.6, 1.6, 2.6);
  }
  set.finish();
  // Buoys mark the edge of the match area.
  const count = 60,
    buoys = new T.InstancedMesh(tube, new T.MeshLambertMaterial(), count * 2),
    o = new T.Object3D(),
    tints = [new T.Color(0xff6a3c), new T.Color(0xfff8ea)];
  for (let i = 0; i < count * 2; i++) buoys.setColorAt(i, tints[(i + Math.floor(i / 2)) % 2]);
  scene.add(buoys);
  const sails = Array.from({ length: 5 }, (_, i) => {
    const g = new T.Group(),
      white = new T.MeshLambertMaterial({ color: 0xffffff, side: T.DoubleSide }),
      hull = new T.Mesh(
        cube,
        new T.MeshLambertMaterial({ color: [0x2f7fd0, 0xe4503c, 0x24384a][i % 3] }),
      );
    hull.scale.set(1.7, 0.8, 5.5);
    hull.position.y = 0.4;
    const main = new T.Mesh(new T.BufferGeometry(), white);
    main.geometry.setAttribute(
      'position',
      new T.Float32BufferAttribute(
        [0, 1, 2.4, 0, 1, -0.2, 0, 9, -0.2, 0, 1, -0.6, 0, 1, -2.6, 0, 7, -0.6],
        3,
      ),
    );
    main.geometry.computeVertexNormals();
    g.add(hull, main);
    scene.add(g);
    return { g, a: (i * TAU) / 5, r: 60 + i * 2.2 };
  });
  return {
    sun,
    light: { sky: 0xffffff, ground: 0x4fb3bf, ambient: 1.7, sun: 0xfff3da, power: 2.7 },
    update(ms, x, z, camera) {
      dome.position.set(x, 0, z);
      sky.rotation.y = ms * 0.000006;
      water.uniforms.time.value = ms / 1000;
      water.uniforms.eye.value.copy(camera.position);
      for (let i = 0; i < count; i++) {
        const a = (TAU * i) / count,
          y = 0.12 * sin(ms * 0.0018 + i * 1.7);
        o.position.set((BAY + 1.6) * sin(a), 0.28 + y, (BAY + 1.6) * cos(a));
        o.rotation.set(0.12 * sin(ms * 0.0013 + i), 0, 0.12 * cos(ms * 0.0016 + i));
        o.scale.set(1.15, 0.8, 1.15);
        o.updateMatrix();
        buoys.setMatrixAt(i * 2, o.matrix);
        o.position.y += 0.62;
        o.scale.set(0.6, 0.6, 0.6);
        o.updateMatrix();
        buoys.setMatrixAt(i * 2 + 1, o.matrix);
      }
      buoys.instanceMatrix.needsUpdate = true;
      for (const s of sails) {
        const a = s.a + ms * 0.000012;
        s.g.position.set(s.r * sin(a), 0.08 * sin(ms * 0.001 + s.a), s.r * cos(a));
        s.g.rotation.set(0, a - PI / 2, 0.09 + 0.03 * sin(ms * 0.0009 + s.a * 3));
      }
    },
  };
}
export const buildWorld = (scene, race) => (race ? rally(scene) : bay(scene));

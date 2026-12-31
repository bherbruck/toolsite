import { course, angle, RoomClock, Inputs, Motion } from './driving.js';
import { roomMenu } from './rooms.js';
import * as T from './three.module.min.js';
const $ = (id) => document.getElementById(id);
const race = document.body.classList.contains('rally');
const palette = ['#ff6442', '#5bceff', '#ffcb33', '#c786ff', '#24e5a6', '#ff8dbd'];
const names = ['Fox', 'Ray', 'Gold', 'Lilac', 'Mint', 'Rose'];
const { sin, cos, PI, hypot, atan2 } = Math,
  TAU = 2 * PI;
const scene = new T.Scene(),
  cam = new T.PerspectiveCamera(53, 1, 0.12, 210);
let renderer;
try {
  renderer = new T.WebGLRenderer({
    canvas: $('world'),
    antialias: devicePixelRatio < 1.5,
    powerPreference: 'high-performance',
  });
} catch (e) {
  $('result').textContent = 'Enable WebGL 2 in your browser to play.';
  throw e;
}
// A compact canvas texture keeps the sky gradient out of the animation loop.
const gradient = document.createElement('canvas');
gradient.width = 2;
gradient.height = 128;
const paint = gradient.getContext('2d'),
  wash = paint.createLinearGradient(0, 0, 0, 128);
wash.addColorStop(0, race ? '#598ed4' : '#3396de');
wash.addColorStop(0.2, race ? '#ffc190' : '#7ad8fe');
wash.addColorStop(0.41, race ? '#ffdda9' : '#ade6ff');
paint.fillStyle = wash;
paint.fillRect(0, 0, 2, 128);

const sky = race ? 0xffdda9 : 0xade6ff;
scene.background = new T.CanvasTexture(gradient);
scene.background.colorSpace = T.SRGBColorSpace;
scene.fog = new T.Fog(sky, 29, 98);
scene.add(new T.HemisphereLight(0xfffff7, race ? 0xe8a479 : 0x8ec2da, 2.1));
const sun = new T.DirectionalLight(0xfff1db, 2.2);
sun.position.set(-10, 19, 8);
scene.add(sun);
let quality = 1,
  samples = 0,
  since = 0;
function size() {
  const w = $('world').clientWidth,
    h = $('world').clientHeight;
  if (!w || !h) return;
  const density = Math.min(devicePixelRatio, 1.6, Math.sqrt(1_450_000 / (w * h)));
  renderer.setDrawingBufferSize(
    w,
    h,
    Math.max(density * quality, Math.min(1, 270 / Math.min(w, h))),
  );

  cam.aspect = w / h;
  cam.fov = w < h ? 69 : 53;
  cam.updateProjectionMatrix();
}
new ResizeObserver(size).observe($('world'));
size();
const materials = new Map();
function mat(color) {
  if (!materials.has(color)) materials.set(color, new T.MeshLambertMaterial({ color }));
  return materials.get(color);
}
const cube = new T.BoxGeometry(),
  stone = new T.DodecahedronGeometry(1);
function part(parent, geo, color, x, y, z, w, h, d) {
  const m = new T.Mesh(geo, mat(color));
  m.scale.set(w, h, d);
  m.position.set(x, y, z);
  parent.add(m);
  return m;
}
const box = (p, c, ...xyz) => part(p, cube, c, ...xyz);
const group = (p) => {
  const o = new T.Group();
  p.add(o);
  return o;
};
let seed = 333;
const rnd = () => (seed = (Math.imul(1664525, seed) + 1013904223) >>> 0) / 4294967296;
const batches = new Map();
function prop(geo, color, x, y, z, w, h, d, ry = 0, rz = 0) {
  const key = geo;
  if (!batches.has(key)) batches.set(key, { geo, transforms: [] });
  const tr = new T.Object3D();
  tr.position.set(x, y, z);
  tr.scale.set(w, h, d);
  tr.rotation.set(0, ry, rz, 'YXZ');
  tr.updateMatrix();
  batches.get(key).transforms.push({ matrix: tr.matrix, color: new T.Color(color) });
}
// All static boxes and all rocks are two draw calls, independent of color.
// Rigid vehicle panels use the same technique in the vehicle's local space.
function instance(parent, geo, items) {
  if (!items.length) return;
  const mesh = new T.InstancedMesh(geo, mat(0xffffff), items.length);
  items.forEach(({ matrix, color }, i) => {
    mesh.setMatrixAt(i, matrix);
    mesh.setColorAt(i, color);
  });
  parent.add(mesh);
}
function fill() {
  for (const { geo, transforms } of batches.values()) instance(scene, geo, transforms);
  batches.clear();
}
function panels(parent) {
  const parts = parent.children.filter((m) => m.geometry === cube);
  parts.forEach((m) => {
    m.updateMatrix();
    parent.remove(m);
  });
  instance(
    parent,
    cube,
    parts.map((m) => ({ matrix: m.matrix, color: m.material.color })),
  );
}
function ridge(x, z, h) {
  const c = race ? 0xad4932 : 0x456b82;
  prop(stone, c, x, h * 0.11, z, h * 0.8, h * 0.8, h * 0.7, rnd() * 5);
  prop(stone, race ? 0xd17043 : 0x599788, x, h * 0.52, z, h * 0.65, h * 0.5, h * 0.6, rnd() * 5);
  prop(stone, race ? 0xe59754 : 0x84b973, x, h * 0.84, z, h * 0.42, h * 0.24, h * 0.4, rnd() * 5);
}
for (let i = 0; i < 46; i++) {
  const a = (TAU * i) / 46,
    r = 51 + rnd() * 29;
  ridge(r * sin(a), r * cos(a), 6 + rnd() * 20);
  if (i % 3 === 0) prop(stone, 0xfff7ed, 64 * sin(a), 11 + rnd() * 10, 64 * cos(a), 9, 1.1, 3, a);
}
function strip(inner, outer, y, colors) {
  const coords = [],
    rgb = [];
  for (let i = 0; i < 128; i++) {
    const a = (TAU * i) / 128,
      b = (TAU * (i + 1)) / 128;
    const c = new T.Color(colors[i % colors.length]);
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
  scene.add(new T.Mesh(geo, new T.MeshLambertMaterial({ vertexColors: true })));
}
const targets = [];
if (race) {
  box(scene, 0xd59056, 0, -0.22, 0, 220, 0.4, 220);
  strip(-4.5, 4.5, 0, [0x384655]);
  strip(-4.5, -4, 0.01, [0xe85937, 0xfdf7e9]);
  strip(4, 4.5, 0.01, [0xe85937, 0xfdf7e9]);
  for (let i = 0; i < 128; i += 3) {
    const a = (TAU * i) / 128,
      [x, z] = course(a);
    const [u, v] = course(a + 0.01);
    prop(cube, 0xffde8d, x, 0.015, z, 1.1, 0.016, 0.1, atan2(z - v, u - x));
  }
  for (let i = 0; i < 16; i++)
    for (let j = 0; j < 2; j++)
      prop(
        cube,
        (i + j) % 2 ? 0x142234 : 0xffffff,
        j * 0.48,
        0.02,
        12.25 + i * 0.5,
        0.48,
        0.02,
        0.5,
      );
  for (let i = 0; i < 8; i++) {
    const a = (TAU * (i + 1)) / 8,
      [x, z] = course(a);
    const gate = group(scene);
    gate.position.set(x, 0, z);
    gate.rotation.y = atan2(x, z);
    for (const s of [-1, 1]) {
      const [u, v] = course(a, s * 4.45);
      prop(cube, 0x203242, u, 1.8, v, 0.27, 3.6, 0.28, gate.rotation.y);
      for (let band = 0; band < 3; band++)
        prop(
          cube,
          band === 1 ? 0xf15938 : 0xfff5db,
          u,
          0.65 + band * 0.54,
          v,
          0.34,
          0.54,
          0.34,
          gate.rotation.y,
        );
    }
    targets.push(box(gate, 0xfd6441, 0, 3.78, 0, 0.5, 0.52, 9.25));
  }
  for (let i = 0; i < 52; i++) {
    const a = (TAU * i) / 52,
      [x, z] = course(a, i % 3 === 0 ? -7 - rnd() * 3 : 7 + rnd() * 8);
    const h = 0.6 + rnd() * 2;
    if (i % 3) {
      prop(cube, 0x366e57, x, h * 0.5, z, 0.36, h, 0.36);
      prop(cube, 0x46926b, x + 0.32, h * 0.58, z, 0.5, 0.25, 0.25);
      prop(cube, 0x46926b, x + 0.55, h * 0.72, z, 0.23, 0.55, 0.24);
    } else prop(stone, 0x9f4a33, x, 0, z, h, h * 0.77, h);
  }
  // Painted directional chevrons and race flags along the outer shoulder.
  for (let i = 0; i < 64; i++) {
    const a = (TAU * i) / 64;
    const [x, z] = course(a, 5.1),
      [u, v] = course(a + 0.01, 5.1);
    const tangent = atan2(z - v, u - x);
    if (i % 8 === 0) {
      prop(cube, 0x152637, x, 2.6, z, 0.12, 5.2, 0.12);
      prop(
        cube,
        i % 16 ? 0xffc928 : 0x1a9bb3,
        x + 0.62 * cos(tangent),
        4.65,
        z - 0.62 * sin(tangent),
        1.36,
        0.96,
        0.1,
        tangent,
      );
    } else if (i % 8 > 4) {
      prop(cube, 0x172536, x, 0.88, z, 1.45, 1.2, 0.12, tangent);
      for (const side of [-1, 1])
        prop(cube, 0xffdd51, x, 0.88 + side * 0.21, z, 0.75, 0.22, 0.16, tangent, -side * 0.64);
    }
  }
  ridge(-7, 0, 10);
  ridge(2, -4, 7);
  ridge(10, 1, 5);
} else {
  box(scene, 0x129eae, 0, -0.26, 0, 240, 0.45, 240);
  // Shoreline landmarks help orient the player after a tight turn.
  for (const a of [0.85, 3.5, 5.5]) {
    const x = 36 * sin(a),
      z = 36 * cos(a);
    prop(stone, 0xffdf89, x, 0, z, 4.5, 1.5, 4.5);
    for (let i = 0; i < 7; i++) {
      const r = 2.6 - 0.14 * i;
      prop(cube, i % 2 ? 0xe4503c : 0xfff5e0, x, 2 + i * 1.08, z, r, 1.1, r, a);
    }
    prop(cube, 0x1d3e56, x, 9.24, z, 2.7, 0.42, 2.7, a);
    prop(cube, 0xffd53a, x, 10, z, 1.65, 1.2, 1.65, a);
    prop(stone, 0xd24137, x, 10.78, z, 1.65, 0.78, 1.65, a);
  }
  for (let i = 0; i < 360; i++)
    prop(
      cube,
      i % 2 ? 0x37b3bc : 0x72d4d4,
      (rnd() - 0.5) * 84,
      -0.026,
      (rnd() - 0.5) * 84,
      0.2 + rnd() * 1.6,
      0.01,
      0.055,
      rnd() * 0.3,
    );
  for (let i = 0; i < 72; i++) {
    const a = (TAU * i) / 72,
      x = 29 * sin(a),
      z = 29 * cos(a);
    prop(cube, 0xffcf61, x, 0.17, z, 0.43, 0.5, 0.43, a);
    prop(cube, 0xffffff, x, 0.27, z, 0.45, 0.14, 0.45, a);
  }
  for (let i = 0; i < 13; i++) {
    const a = (TAU * i) / 13,
      x = 38 * sin(a),
      z = 38 * cos(a);
    prop(stone, 0xffd590, x, -0.65, z, 6, 2.2, 6);
    for (let j = 0; j < 2; j++) {
      const u = x + rnd() * 4 - 2,
        v = z + rnd() * 4 - 2,
        h = 4 + rnd() * 3;
      prop(cube, 0x845743, u, h / 2, v, 0.4, h, 0.38);
      for (let k = 0; k < 6; k++) {
        const b = (k * TAU) / 6;
        prop(
          stone,
          k % 2 ? 0x258768 : 0x68be50,
          u + 1.4 * cos(b),
          h,
          v - 1.4 * sin(b),
          2,
          0.25,
          0.6,
          b,
          -0.28,
        );
      }
    }
  }
}
fill();
const shadowMat = new T.MeshBasicMaterial({ color: 0x0a1728, transparent: true, opacity: 0.27 });
const glass = 0x14293e;
function vehicle(slot) {
  const obj = group(scene),
    c = palette[slot],
    hull = group(obj),
    wheels = [];
  const shadow = new T.Mesh(new T.CircleGeometry(1, 18), shadowMat);
  shadow.rotation.x = -PI / 2;
  shadow.position.y = 0.033;
  shadow.scale.set(0.98, 1.55, 1);
  obj.add(shadow);
  if (race) {
    box(hull, c, 0, 0.53, 0, 1.56, 0.52, 2.63);
    box(hull, glass, 0, 0.99, 0.19, 1.34, 0.56, 1.38);
    box(hull, c, 0, 1.29, 0.23, 1.42, 0.12, 1.42);
    box(hull, 0xfff6dd, 0, 1.36, 0.23, 0.26, 0.04, 1.42);
    box(hull, 0xfff6dd, 0, 0.81, -0.93, 0.26, 0.04, 0.77);
    box(hull, glass, 0, 0.38, 1.34, 1.64, 0.23, 0.14);
    box(hull, glass, 0, 0.96, 1.29, 1.72, 0.1, 0.32);
    for (const s of [-1, 1]) {
      box(hull, glass, s * 0.49, 0.8, 1.26, 0.12, 0.36, 0.13);
      box(hull, 0xff351d, s * 0.53, 0.61, 1.33, 0.4, 0.19, 0.09);
      for (const z of [-0.86, 0.86]) {
        const tire = part(
          hull,
          new T.CylinderGeometry(0.345, 0.345, 0.29, 12),
          0x172330,
          s * 0.79,
          0.347,
          z,
          1,
          1,
          1,
        );
        tire.rotation.z = Math.PI / 2;
        part(tire, new T.CylinderGeometry(0.18, 0.18, 0.31, 8), 0xc2d0de, 0, 0, 0, 1, 1, 1);
        wheels.push(tire);
      }
    }
  } else {
    part(hull, stone, c, 0, 0.28, 0, 1.1, 0.65, 2);
    box(hull, 0xfaffef, 0, 0.6, 0.25, 1.58, 0.25, 1.95);
    box(hull, glass, 0, 0.88, 0, 1.21, 0.6, 1.15);
    box(hull, c, 0, 1.2, 0.04, 1.28, 0.16, 1.22);
    box(hull, glass, 0, 0.38, 1.61, 0.62, 0.72, 0.62);
    for (const s of [-1, 1]) box(hull, c, s * 0.67, 0.93, 1, 0.14, 0.86, 0.32);
  }
  const trail = group(hull);
  for (const s of [-1, 1])
    box(trail, race ? 0xfece55 : 0xcdffff, s * 0.6, 0.16, 2.1, 0.22, 0.1, 1.65).rotation.y =
      0.2 * s;
  if (race) {
    for (const side of [-1, 1]) {
      box(hull, 0xfff6dd, side * 0.79, 0.65, 0, 0.035, 0.12, 2.55);
      box(hull, 0xfff5ca, side * 0.54, 0.55, -1.33, 0.34, 0.15, 0.08);
      box(hull, glass, side * 0.7, 1.0, 0.08, 0.05, 0.54, 0.1);
      box(hull, c, side * 0.86, 1.0, 1.29, 0.07, 0.22, 0.38);
      box(hull, 0xfff6dd, side * 0.19, 1.36, 0.23, 0.04, 0.04, 1.42);
    }
    box(hull, 0xfff6dd, 0, 0.58, 1.335, 0.4, 0.15, 0.04);
    box(hull, 0xfff6dd, 0, 1.02, 1.29, 0.24, 0.02, 0.32);
  } else {
    for (const side of [-1, 1]) {
      box(hull, glass, side * 0.42, 0.27, 1.47, 0.35, 0.45, 0.74);
      box(hull, c, side * 0.42, 0.47, 1.47, 0.39, 0.12, 0.76);
      box(hull, 0xfff6dd, side * 0.34, 1.295, 0.04, 0.12, 0.04, 1.22);
    }
  }
  panels(hull);
  panels(trail);
  for (const wheel of wheels) wheel.rotation.order = 'YXZ';
  return { obj, hull, wheels, trail };
}
const actors = new Map(),
  pool = new Map();
const map = $('map').getContext('2d');
const route = new Path2D();
if (race) {
  for (let n = 0; n <= 160; n++) {
    const [x, z] = course((n / 160) * TAU);
    route.lineTo(150 + x * 4.55, 150 + z * 4.55);
  }
  route.closePath();
} else route.arc(150, 150, 29 * 4.55, 0, TAU);
function dot(x, z, r, c) {
  map.fillStyle = c;
  map.beginPath();
  map.arc(150 + x * 4.55, 150 + z * 4.55, r, 0, TAU);
  map.fill();
}
const gates = Array.from({ length: 8 }, (_, i) => course(((i + 1) * TAU) / 8));
const newGold = new T.MeshBasicMaterial({ color: 0xffdb45 });
const crystalGeo = new T.OctahedronGeometry(0.82);
const ringGeo = new T.TorusGeometry(1.25, 0.08, 5, 20);
function gems() {
  if (race || targets.length) return;
  for (const [x, z] of points) {
    const t = group(scene);
    t.position.set(x, 0, z);
    const crystal = part(t, crystalGeo, 0xffc319, 0, 1.5, 0, 1, 1.55, 1);
    crystal.material.emissive.setHex(0x864200);
    const ring = new T.Mesh(ringGeo, newGold);
    ring.rotation.x = PI / 2;
    ring.position.y = 0.12;
    t.add(ring);
    targets.push(t);
  }
}
let self = null,
  frame = null,
  points = [],
  active = false,
  code = '',
  socket,
  keys = 0,
  cameraYaw,
  objective,
  clock,
  inputs,
  last = 0,
  lastHUD = 0,
  rankKey = '',
  arrival = 0,
  personalBest = 0,
  previousScore = 0,
  displayed = null;
const touch = matchMedia('(pointer: coarse)');
const idleMessage = touch.matches
  ? 'Hold ↑ to drive · Slide to steer'
  : 'Hold ↑ or W · Tap to steer';
function setText(id, value) {
  const el = $(id);
  const str = String(value);
  if (el.textContent === str) return;
  if (str && el.firstChild) el.firstChild.data = str;
  else el.textContent = str;
}
function stopwatch(ticks) {
  const secs = Math.floor(ticks / 10);
  return Math.floor(secs / 60) + ':' + String(secs % 60).padStart(2, '0') + '.' + (ticks % 10);
}
// Only replace the leaderboard when the roster or an actual score changes.
function scores() {
  const fingerprint = frame.p.map((p) => p[0] + ':' + p[5]).join(',');
  if (rankKey === fingerprint) return;
  rankKey = fingerprint;
  const leaders = [...frame.p].sort((a, b) => b[5] - a[5] || a[0] - b[0]);
  $('rank').replaceChildren(
    ...leaders.map(([n, , , , , score]) => {
      const row = document.createElement('li');
      const dot = document.createElement('i');
      dot.style.background = palette[n];
      const points = document.createElement('b');
      points.textContent = score;
      row.append(dot, names[n] + (n === self ? ' · You' : ''), points);
      return row;
    }),
  );
  setText('online', (code ? 'Room ' + code : 'Public match') + ' · ' + frame.p.length + '/6');
}

function snapshot(data, now) {
  if (!clock.accept(data.t ?? clock.tick + 1, now)) return;
  const own = data.p.find((p) => p[0] === self);
  if (!own) return;
  const restarted = frame?.reset && !data.reset;
  frame = data;
  arrival = now;
  for (const row of frame.p) {
    const n = row[0];
    let actor = actors.get(n);
    if (!actor) {
      actor = pool.get(n) ?? vehicle(n);
      pool.set(n, actor);
      actor.obj.visible = true;
      actor.motion = new Motion(race, n === self ? inputs : null);
      actors.set(n, actor);
    }
    actor.motion.receive(row, clock, now, !!frame.reset);
  }
  for (const [n, a] of actors) {
    if (!frame.p.some((p) => p[0] === n)) {
      a.obj.visible = false;
      actors.delete(n);
    }
  }
  if (restarted) {
    cameraYaw = undefined;
    path = [];
    if (keys) send();
  }
}
function updatePanel() {
  const own = frame.p.find((p) => p[0] === self);
  scores();
  const score = own[5],
    i = score % 8;
  const elapsed = own[11] ?? 0;
  if (frame.winner === self && elapsed > 0)
    personalBest = Math.min(elapsed, personalBest || Infinity);
  if (score !== previousScore) {
    const meter = $('progress');
    meter.style.transform = 'scaleX(' + score / (race ? 24 : 10) + ')';
    if (score > previousScore)
      $('score').animate(
        [
          { color: '#ffe573', transform: 'scale(1.12)' },
          { color: 'white', transform: 'scale(1)' },
        ],
        { duration: 350 },
      );
    previousScore = score;
  }
  setText('timer', stopwatch(elapsed) + (personalBest ? ' · Best ' + stopwatch(personalBest) : ''));
  setText(
    'score',
    race ? 'Lap ' + Math.min(3, 1 + Math.floor(score / 8)) + ' / 3' : score + ' / 10 crystals',
  );
  if (race) {
    objective = gates[i];
    setText('guide', score === 24 ? 'Finished' : 'Gate ' + (i + 1) + ' / 8');
    for (let j = 0; j < targets.length; j++)
      targets[j].material = j === i ? newGold : mat(0x253348);
  } else {
    let nearest = Infinity;
    objective = null;
    for (let j = 0; j < targets.length; j++) {
      const item = targets[j];
      item.visible = frame.g.includes(j);
      if (!item.visible) continue;
      const [x, z] = points[j];
      const distance = (x - own[1]) ** 2 + (z - own[2]) ** 2;
      if (distance < nearest) {
        objective = points[j];
        nearest = distance;
      }
    }
    setText('guide', objective ? 'Nearest crystal' : 'Waiting for crystals');
  }
  if ($('bearing').hidden !== !objective) $('bearing').hidden = !objective;
  setText(
    'result',
    frame.reset
      ? (frame.winner === self ? 'You win!' : names[frame.winner] + ' wins!') +
          ' Next round in ' +
          Math.ceil(frame.reset / 10)
      : active
        ? ''
        : idleMessage,
  );
}
function hud(player) {
  if (!player || !frame) return;
  const speed = Math.round(Math.abs(player.speed) * 3.6);
  if ($('speed').textContent !== String(speed)) {
    setText('speed', speed);
    $('dial').style.strokeDashoffset = 100 - Math.min(100, speed / 0.7);
  }
  const pct = frame.p.find((p) => p[0] === self)[6];
  const fill = $('tank').firstElementChild;
  const scale = 'scaleX(' + pct / 100 + ')';
  if (fill.style.transform !== scale) fill.style.transform = scale;
  if (objective) {
    const bearing = atan2(objective[0] - player.x, player.z - objective[1]) - player.yaw;
    const rotation = 'rotate(' + Math.round((bearing * 180) / PI) + 'deg)';
    if ($('bearing').style.transform !== rotation) $('bearing').style.transform = rotation;
  }
  map.clearRect(0, 0, 300, 300);
  map.strokeStyle = '#ffffff40';
  map.lineWidth = race ? 32 : 4;
  map.stroke(route);
  if (race) dot(...objective, 11, '#ffdf50');
  else for (const j of frame.g) dot(...points[j], 6, '#ffdf50');
  for (const [n, a] of actors) {
    if (n !== self) dot(a.obj.position.x, a.obj.position.z, 9, palette[n]);
  }
  map.save();
  map.translate(150 + player.x * 4.55, 150 + player.z * 4.55);
  map.rotate(player.yaw);
  map.beginPath();
  map.moveTo(0, -21);
  map.lineTo(13, 12);
  map.lineTo(0, 6);
  map.lineTo(-13, 12);
  map.closePath();
  map.fillStyle = palette[self];
  map.fill();
  map.lineWidth = 4;
  map.strokeStyle = '#ffffff';
  map.stroke();
  map.restore();
}

// A fixed pool of thin, fading ribbons bends with the player's actual path.
// On water the foam fans outward. On tarmac it marks hard turns and braking.
const trailLength = 20;
const ribbons = new T.BufferGeometry();
const trailPosition = new T.BufferAttribute(new Float32Array(trailLength * 4 * 3), 3);
const trailColor = new T.BufferAttribute(new Float32Array(trailLength * 4 * 4), 4);
const trailIndices = [];
for (let i = 1; i < trailLength; i++) {
  for (const k of [0, 2]) {
    const n = i * 4 + k;
    trailIndices.push(n - 4, n - 3, n, n - 3, n + 1, n);
  }
}
ribbons.setIndex(trailIndices);
ribbons.setAttribute('position', trailPosition);
ribbons.setAttribute('color', trailColor);
const marks = new T.Mesh(
  ribbons,
  new T.MeshBasicMaterial({
    vertexColors: true,
    transparent: true,
    side: T.DoubleSide,
    depthWrite: false,
  }),
);
marks.material.forceSinglePass = true;
marks.frustumCulled = false;
marks.visible = false;
scene.add(marks);
let path = [];
function tracks(p, now) {
  if (!path.length || now - path[0].time > 30) {
    const strength = race ? (Math.abs(p.turn) > 0.1 || keys & 2 ? 0.54 : 0) : 0.82;
    path.unshift({
      x: p.x,
      z: p.z,
      sin: sin(p.yaw),
      cos: cos(p.yaw),
      time: now,
      alpha: p.speed > 3 ? strength : 0,
    });
    if (path.length > trailLength) path.pop();
  }
  marks.visible = path.length > 1;
  if (!marks.visible) return;
  for (let i = 0; i < path.length; i++) {
    const sample = path[i],
      age = Math.min(1, (now - sample.time) / 610);
    const spread = race ? 0.76 : 0.48 + age * 1.15;
    const width = race ? 0.09 : 0.12 + age * 0.27;
    const rear = race ? 0.84 : 1.54;
    for (let j = 0; j < 4; j++) {
      const side = (j < 2 ? -1 : 1) * (spread + (j % 2 ? width : -width));
      trailPosition.setXYZ(
        i * 4 + j,
        sample.x - rear * sample.sin + side * sample.cos,
        0.026,
        sample.z + rear * sample.cos + side * sample.sin,
      );
      const alpha = sample.alpha * (1 - age);
      if (race) trailColor.setXYZW(i * 4 + j, 0.012, 0.016, 0.025, alpha);
      else trailColor.setXYZW(i * 4 + j, 0.78, 1, 1, alpha);
    }
  }
  ribbons.setDrawRange(0, (path.length - 1) * 12);
  trailPosition.needsUpdate = trailColor.needsUpdate = true;
}
function animateActor(a, p, dt, ms, n) {
  const { x, z, yaw, speed, turn } = p;
  a.obj.position.set(x, 0, z);
  a.obj.rotation.y = -yaw;
  const k = 1 - Math.exp(-dt * 18);
  a.hull.rotation.z +=
    (turn * Math.min(1, Math.abs(speed) / 9) * (race ? 0.23 : -0.65) - a.hull.rotation.z) * k;
  for (const t of a.wheels) {
    t.rotation.x -= (speed * dt) / 0.35;
    if (t.position.z < 0) t.rotation.y += (-turn * 1.75 - t.rotation.y) * k;
  }
  a.trail.visible = speed > (race ? 12 : 14);
  a.trail.scale.z = 0.9 + 0.08 * sin(ms * 0.035);
  if (!race) a.hull.position.y = 0.08 * sin(ms * 0.004 + n);
}
function chase(player, dt) {
  const { x, z, yaw } = player;
  const lag = angle((cameraYaw ?? yaw) - yaw) * Math.exp(-dt * 14);
  cameraYaw = yaw + Math.max(-0.12, Math.min(0.12, lag));
  cam.position.set(x - 9.2 * sin(cameraYaw), 5.0, z + 9.2 * cos(cameraYaw));
  cam.lookAt(x + 2.2 * sin(yaw), 0.86, z - 2.2 * cos(yaw));
  if (race) {
    // Hide crossbars between the camera and driver as the car passes under.
    for (const gate of targets) {
      const point = gate.parent.position;
      gate.visible = (point.x - x) * sin(yaw) - (point.z - z) * cos(yaw) > 1.8;
    }
  }
}
function draw() {
  const ms = performance.now();
  // Coalesce WebSocket bursts. At most one set of HUD writes per paint.
  if (frame && displayed !== frame && socket.readyState === WebSocket.OPEN) {
    displayed = frame;
    updatePanel();
  }
  // Lower the backing resolution on slower GPUs without changing the
  // game's update rate or CSS dimensions. Avoid reacting to isolated hitches.
  if (document.hidden || !since || ms - last > 650) {
    samples = 0;
    since = ms;
  }
  samples++;
  if (ms - since > 850) {
    const interval = (ms - since) / samples;
    const next =
      interval > 35
        ? Math.max(0.55, quality - (interval > 45 ? 0.25 : 0.12))
        : interval < 18
          ? Math.min(1, quality + 0.05)
          : quality;
    if (Math.abs(next - quality) > 0.01) {
      quality = next;
      size();
    }
    samples = 0;
    since = ms;
  }
  const dt = Math.min(0.1, Math.max(0, (ms - last) / 1000));
  last = ms;
  let player;
  for (const [n, a] of actors) {
    const p = a.motion.pose(ms);
    if (n === self) player = p;
    animateActor(a, p, dt, ms, n);
  }
  if (!race)
    for (let i = 0; i < targets.length; i++) {
      const t = targets[i];
      if (!t.visible) continue;
      t.rotation.y = ms * 0.0015;
      t.children[0].position.y = 1.6 + sin(ms * 0.004 + i) * 0.18;
    }
  if (player) {
    chase(player, dt);
    tracks(player, ms);
    if (ms - lastHUD >= 50 && displayed) {
      hud(player);
      lastHUD = ms;
      if (ms - arrival > 800 && socket.readyState === WebSocket.OPEN)
        setText('result', 'Waiting for the match…');
    }
  }
  renderer.render(scene, cam);
  requestAnimationFrame(draw);
}
requestAnimationFrame(draw);
addEventListener('hashchange', connect);
function connect() {
  if (socket) {
    socket.onclose = null;
    socket.onmessage = null;
    socket.close();
  }
  releaseAll();
  active = false;
  inputs = new Inputs();
  clock = new RoomClock();
  for (const a of actors.values()) a.obj.visible = false;
  actors.clear();
  path = [];
  marks.visible = false;
  rankKey = '';
  displayed = null;
  arrival = previousScore = 0;
  $('progress').style.transform = 'scaleX(0)';
  $('rank').replaceChildren();
  frame = null;
  cameraYaw = undefined;
  objective = undefined;
  self = null;
  const match = location.hash.match(/^#([a-f0-9]{8})$/i);
  code = match ? match[1].toLowerCase() : '';
  const url = new URL('./live/ws', location.href);
  url.protocol = location.protocol === 'https:' ? 'wss:' : 'ws:';
  if (code) url.searchParams.set('room', code);
  $('online').textContent = 'Connecting…';
  $('result').textContent = 'Joining match…';
  socket = new WebSocket(url);
  socket.onmessage = (e) => {
    const data = JSON.parse(e.data);
    if (data.me !== undefined) {
      self = data.me;
      points = data.points;
      gems();
      if (keys) send();
    } else {
      snapshot(data, performance.now());
    }
  };
  socket.onclose = () => {
    releaseAll();
    $('online').textContent = 'Disconnected';
    $('result').textContent = 'Reconnecting… Check your sign-in or try another room.';
    setTimeout(() => {
      if (socket.readyState === WebSocket.CLOSED) connect();
    }, 3600);
  };
}
function send() {
  if (socket?.readyState === WebSocket.OPEN && self !== null) {
    socket.send(String(keys));
    inputs.sent(keys, performance.now());
  }
}
// Keep each physical source distinct. Letting go of A must not cancel a
// finger or a second arrow key still steering left.
const sources = new Map();
const controls = [...document.querySelectorAll('[data-key]')];
const dialog = document.querySelector('dialog');
const keymap = {
  ArrowUp: 1,
  KeyW: 1,
  ArrowDown: 2,
  KeyS: 2,
  ArrowLeft: 4,
  KeyA: 4,
  ArrowRight: 8,
  KeyD: 8,
  Space: 16,
};
function syncKeys() {
  let next = 0;
  for (const mask of sources.values()) next |= mask;
  if (keys === next) return;
  if (next) {
    active = true;
    if (frame && !frame.reset) setText('result', '');
  }
  keys = next;
  send();
  for (const el of controls) {
    const active = !!(+el.dataset.key & keys);
    el.classList.toggle('active', active);
    el.setAttribute('aria-pressed', String(active));
  }
}
function releaseAll() {
  sources.clear();
  syncKeys();
}
addEventListener('keydown', (e) => {
  if (!keymap[e.code] || dialog.open || e.ctrlKey || e.metaKey || e.altKey) return;
  e.preventDefault();
  if (e.repeat) return;
  sources.set(e.code, keymap[e.code]);
  syncKeys();
});
addEventListener('keyup', (e) => {
  if (sources.delete(e.code)) syncKeys();
});
// Capture each thumb independently. Sliding between neighboring controls
// changes direction without requiring a lift, even over the narrow gaps.
for (const el of controls) {
  const pad = [...el.parentElement.querySelectorAll('[data-key]')];
  const slide = (e) => {
    if (!sources.has(e.pointerId)) return;
    let nearest = Infinity,
      mask = 0;
    for (const button of pad) {
      const rect = button.getBoundingClientRect();
      const distance = Math.abs(e.clientX - (rect.left + rect.width / 2));
      if (
        distance < nearest &&
        distance <= rect.width / 2 + 16 &&
        e.clientY > rect.top - 35 &&
        e.clientY < rect.bottom + 24
      ) {
        nearest = distance;
        mask = +button.dataset.key;
      }
    }
    // The boost button also provides throttle, so two thumbs can boost and turn.
    sources.set(e.pointerId, mask === 16 ? 17 : mask);
    syncKeys();
  };
  el.onpointerdown = (e) => {
    if (e.button !== 0 || dialog.open) return;
    e.preventDefault();
    el.setPointerCapture(e.pointerId);
    sources.set(e.pointerId, 0);
    slide(e);
  };
  el.onpointermove = slide;
  el.onpointerup =
    el.onpointercancel =
    el.onlostpointercapture =
      (e) => {
        if (sources.delete(e.pointerId)) syncKeys();
      };
  el.oncontextmenu = (e) => e.preventDefault();
}
addEventListener('blur', releaseAll);
addEventListener('pagehide', releaseAll);
document.addEventListener('visibilitychange', releaseAll);
setInterval(() => {
  if (keys) send();
}, 480);
const full = $('fullscreen');
if (document.fullscreenEnabled) {
  full.hidden = false;
  full.onclick = async () => {
    try {
      if (document.fullscreenElement) await document.exitFullscreen();
      else await document.documentElement.requestFullscreen();
    } catch {
      full.hidden = true;
    }
  };
  document.addEventListener('fullscreenchange', () => {
    full.title = document.fullscreenElement ? 'Exit full screen' : 'Enter full screen';
    full.setAttribute('aria-label', full.title);
  });
}
roomMenu(dialog, releaseAll, connect, () => code);
connect();

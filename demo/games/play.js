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
    antialias: true,
    powerPreference: 'high-performance',
  });
} catch (e) {
  $('result').textContent = 'Enable WebGL 2 in your browser to play.';
  throw e;
}
renderer.setPixelRatio(Math.min(devicePixelRatio, 1.65));
const sky = race ? 0xffdda9 : 0xade6ff;
scene.background = new T.Color(sky);
scene.fog = new T.Fog(sky, 29, 98);
scene.add(new T.HemisphereLight(0xfffff7, race ? 0xe8a479 : 0x8ec2da, 2.1));
const sun = new T.DirectionalLight(0xfff1db, 2.2);
sun.position.set(-10, 19, 8);
scene.add(sun);
function size() {
  const w = $('world').clientWidth,
    h = $('world').clientHeight;
  renderer.setSize(w, h, false);
  cam.aspect = w / h;
  cam.fov = w < h ? 69 : 53;
  cam.updateProjectionMatrix();
}
new ResizeObserver(size).observe($('world'));
size();
const materials = new Map();
function mat(color) {
  if (!materials.has(color))
    materials.set(color, new T.MeshStandardMaterial({ color, flatShading: true, roughness: 0.85 }));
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
  const key = geo.uuid + color;
  if (!batches.has(key)) batches.set(key, { geo, color, transforms: [] });
  const tr = new T.Object3D();
  tr.position.set(x, y, z);
  tr.scale.set(w, h, d);
  tr.rotation.set(0, ry, rz, 'YXZ');
  tr.updateMatrix();
  batches.get(key).transforms.push(tr.matrix);
}
function fill() {
  for (const { geo, color, transforms } of batches.values()) {
    const m = new T.InstancedMesh(geo, mat(color), transforms.length);
    transforms.forEach((tr, i) => m.setMatrixAt(i, tr));
    scene.add(m);
  }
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
function course(a, w = 0) {
  return [(24 + w) * sin(a), (16 + w) * cos(a)];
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
  scene.add(
    new T.Mesh(geo, new T.MeshStandardMaterial({ vertexColors: true, side: T.DoubleSide })),
  );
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
    prop(cube, 0xffde8d, x, 0.015, z, 1.1, 0.016, 0.1, atan2(16 * sin(a), 24 * cos(a)));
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
    gate.rotation.y = a;
    for (const s of [-1, 1]) {
      box(gate, 0x203242, 0, 1.8, s * 4.45, 0.27, 3.6, 0.28);
      box(gate, 0xf9f1df, 0, 1.8, s * 4.45, 0.3, 1, 0.31);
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
  ridge(-7, 0, 10);
  ridge(2, -4, 7);
  ridge(10, 1, 5);
} else {
  box(scene, 0x129eae, 0, -0.26, 0, 240, 0.45, 240);
  for (let i = 0; i < 460; i++)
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
  return { obj, hull, wheels, trail };
}
const actors = new Map(),
  map = $('map').getContext('2d');
function dot(x, z, r, c) {
  map.fillStyle = c;
  map.beginPath();
  map.arc(150 + x * 4.55, 150 + z * 4.55, r, 0, TAU);
  map.fill();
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
  received = 0,
  last = 0;
function update() {
  const d = frame?.p.find((p) => p[0] === self);
  if (!d) return;
  const i = d[5] % 8;
  const distance = ([x, z]) => hypot(x - d[1], z - d[2]);
  objective = race
    ? course(((i + 1) * TAU) / 8)
    : frame.g.map((j) => points[j]).sort((a, b) => distance(a) - distance(b))[0];
  $('bearing').hidden = !objective;

  $('score').textContent = race
    ? 'Lap ' + Math.min(3, 1 + Math.floor(d[5] / 8)) + ' / 3'
    : d[5] + ' / 10 crystals';
  $('guide').textContent = race
    ? 'Gold gate ' + (i + 1) + ' of 8'
    : objective
      ? 'Nearest crystal'
      : 'Waiting for crystals';
  $('speed').textContent = Math.round(Math.abs(d[4]) * 3.6);
  $('tank').firstElementChild.style.width = d[6] + '%';
  $('rank').innerHTML = [...frame.p]
    .sort((a, b) => b[5] - a[5])
    .map(
      ([n, , , , , score]) =>
        '<li><i style="background:' +
        palette[n] +
        '"></i>' +
        names[n] +
        (n === self ? ' · You' : '') +
        '<b>' +
        score +
        '</b></li>',
    )
    .join('');
  $('online').textContent =
    (code ? 'Room ' + code : 'Public match') + ' · ' + frame.p.length + '/6';
  $('result').textContent = frame.reset
    ? (frame.winner === self ? 'You win!' : names[frame.winner] + ' wins!') +
      ' Next round in ' +
      Math.ceil(frame.reset / 10)
    : active
      ? ''
      : matchMedia('(pointer: coarse)').matches
        ? 'Hold ↑ to drive · Slide to steer'
        : 'Hold ↑ or W · Tap to steer';
  map.clearRect(0, 0, 300, 300);
  map.strokeStyle = '#ffffff40';
  map.lineWidth = race ? 32 : 3;
  map.beginPath();
  map.ellipse(150, 150, (race ? 24 : 29) * 4.55, (race ? 16 : 29) * 4.55, 0, 0, TAU);
  map.stroke();
  if (race) {
    dot(...objective, 10, '#ffdf50');
    targets.forEach((o, j) => {
      o.material = j === i ? newGold : mat(0x3b4a5b);
      const { x, z } = o.parent.position;
      o.visible = (x - d[1]) * sin(d[3]) - (z - d[2]) * cos(d[3]) > 1.8;
    });
  } else {
    targets.forEach((o, j) => {
      o.visible = frame.g.includes(j);
      if (o.visible) dot(...points[j], 5, '#ffdf50');
    });
  }
  for (const [n, x, z, yaw, v] of frame.p) {
    if (!actors.has(n)) {
      const a = vehicle(n);
      a.obj.position.set(x, 0, z);
      a.obj.rotation.y = -yaw;
      actors.set(n, a);
    }
    if (n === self) dot(x, z, 11, 'white');
    dot(x, z, 8, palette[n]);
    if (n === self) {
      map.beginPath();
      map.moveTo(150 + x * 4.55, 150 + z * 4.55);
      map.lineTo(150 + x * 4.55 + sin(yaw) * 21, 150 + z * 4.55 - cos(yaw) * 21);
      map.strokeStyle = 'white';
      map.lineWidth = 4;
      map.stroke();
    }
  }
  for (const [n, a] of actors)
    if (!frame.p.some((p) => p[0] === n)) {
      a.obj.traverse((o) => {
        if (o.geometry && o.geometry !== cube && o.geometry !== stone) o.geometry.dispose();
      });
      scene.remove(a.obj);
      actors.delete(n);
    }
}
const newGold = new T.MeshBasicMaterial({ color: 0xffde42 });
function gems() {
  if (race || targets.length) return;
  for (const [x, z] of points) {
    const t = group(scene);
    t.position.set(x, 0, z);
    const crystal = part(t, new T.OctahedronGeometry(0.82), 0xffc319, 0, 1.5, 0, 1, 1.55, 1);
    crystal.material.emissive.setHex(0x864200);
    const ring = new T.Mesh(new T.TorusGeometry(1.25, 0.08, 6, 30), newGold);
    ring.rotation.x = PI / 2;
    ring.position.y = 0.12;
    t.add(ring);
    targets.push(t);
  }
}
const angle = (n) => atan2(sin(n), cos(n));
// Extrapolate at most one 100 ms tick between authoritative room snapshots.
// No predicted pose is used for scores, collisions, or sent to the server.
function draw(ms) {
  const dt = Math.min(0.1, (ms - last) / 1000);
  last = ms;
  const lead = frame?.reset ? 0 : Math.min(0.1, Math.max(0, (ms - received) / 1000));
  for (const [n, x, z, yaw, v, , , turn = 0] of frame?.p || []) {
    const a = actors.get(n);
    if (!a) continue;
    const local = n === self;
    const steer = Number(!!(keys & 8)) - Number(!!(keys & 4));
    const preview = local && steer !== Math.sign(turn) ? steer * 0.068 : turn;
    // Integrate the currently held direction over the unconfirmed part of
    // this frame, so releasing mid-tick doesn't pull the camera backward.
    if (a.sample !== received) {
      a.sample = received;
      a.lead = 0;
      a.delta = 0;
    }
    a.delta += preview * (lead - a.lead) * 10;
    a.lead = lead;
    const heading = yaw + a.delta;
    const dx = x + sin(yaw) * v * lead - a.obj.position.x;
    const dz = z - cos(yaw) * v * lead - a.obj.position.z;
    const snap = hypot(dx, dz) > 4;
    if (snap && local) cameraYaw = undefined;
    const k = snap ? 1 : 1 - Math.exp(-dt * (local ? 25 : 15));
    a.obj.position.x += dx * k;
    a.obj.position.z += dz * k;
    a.obj.rotation.y += angle(-heading - a.obj.rotation.y) * k;
    // Lean the hull and steer the front axle toward the intended direction.
    const kWheel = 1 - Math.exp(-dt * 18);
    a.hull.rotation.z +=
      (preview * Math.min(1, Math.abs(v) / 9) * (race ? 0.23 : 0.65) - a.hull.rotation.z) * kWheel;
    for (const t of a.wheels) {
      t.rotation.x -= (v * dt) / 0.35;
      if (t.position.z < 0) {
        t.rotation.order = 'YXZ';
        t.rotation.y += (-preview * 1.75 - t.rotation.y) * kWheel;
      }
    }
    a.trail.visible = Math.abs(v) > (race ? 12 : 4);
    if (!race) a.hull.position.y = 0.09 * sin(ms * 0.004 + n);
  }
  if (!race)
    for (const [j, t] of targets.entries()) {
      t.rotation.y = ms * 0.0015;
      t.children[0].position.y = 1.6 + sin(ms * 0.004 + j) * 0.18;
    }
  const player = actors.get(self)?.obj;
  if (player) {
    const { x, z } = player.position,
      yaw = -player.rotation.y;
    // Let the player see the vehicle start its turn before the chase
    // camera follows. Limit lag around walls and wrap cleanly past north.
    const lag = angle((cameraYaw ?? yaw) - yaw) * Math.exp(-dt * 14);
    cameraYaw = yaw + Math.max(-0.12, Math.min(0.12, lag));
    cam.position.set(x - 8 * sin(cameraYaw), 4.75, z + 8 * cos(cameraYaw));
    cam.lookAt(x + 3 * sin(yaw), 1.05, z - 3 * cos(yaw));
    if (objective) {
      const bearing = atan2(objective[0] - x, z - objective[1]) - yaw;
      $('bearing').style.transform = 'rotate(' + bearing + 'rad)';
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
      received = performance.now();
      frame = data;
      update();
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
  if (socket?.readyState === WebSocket.OPEN) socket.send(String(keys));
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
  if (next) active = true;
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
$('room').onclick = () => {
  releaseAll();
  $('roomName').textContent = code
    ? 'Room code · ' + code
    : 'You’re in a public match. Start a room to invite friends.';
  $('copy').hidden = !code;
  $('public').hidden = !code;
  $('copy').textContent = 'Copy invite link';
  dialog.showModal();
};
function change(value) {
  history.replaceState(null, '', location.pathname + (value ? '#' + value : ''));
  dialog.close();
  connect();
}
$('create').onclick = () => {
  change(crypto.randomUUID().slice(0, 8));
  $('room').click();
};
$('public').onclick = () => change('');
$('join').onsubmit = (e) => {
  e.preventDefault();
  change($('code').value.toLowerCase());
};
$('copy').onclick = async () => {
  try {
    await navigator.clipboard.writeText(location.href);
    $('copy').textContent = 'Link copied';
  } catch {
    $('roomName').textContent = location.href;
  }
};
connect();

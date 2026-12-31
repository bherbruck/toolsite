import { roomMenu } from './rooms.js';
import * as T from './three.module.min.js';
const $ = (id) => document.getElementById(id);
const names = ['Kestrel', 'Gannet', 'Osprey', 'Falcon', 'Swift', 'Merlin', 'Drone'];
const colors = [0xf45236, 0x3581ff, 0xfaae16, 0x9f68ff, 0x0dd892, 0xff679a, 0xee3030];
const { PI, sin, cos, atan2, hypot } = Math;
const scene = new T.Scene(),
  cam = new T.PerspectiveCamera(62, 1, 0.2, 2200);
let renderer;
try {
  renderer = new T.WebGLRenderer({ canvas: $('world'), antialias: true });
} catch (e) {
  $('prompt').textContent = 'This game requires WebGL 2.';
  throw e;
}
const hud = $('overlay').getContext('2d');
let w, h;
function resize() {
  w = $('world').clientWidth;
  h = $('world').clientHeight;
  const ratio = Math.min(devicePixelRatio, 1.5);
  renderer.setPixelRatio(ratio);
  renderer.setSize(w, h, false);
  hud.canvas.width = w * ratio;
  hud.canvas.height = h * ratio;
  hud.setTransform(ratio, 0, 0, ratio, 0, 0);
  cam.aspect = w / h;
  cam.fov = w < h ? 76 : 61;
  cam.updateProjectionMatrix();
}
new ResizeObserver(resize).observe($('world'));
resize();
scene.background = new T.Color(0x83ccf1);
scene.fog = new T.FogExp2(0xc9edff, 0.0024);
scene.add(new T.HemisphereLight(0xfffaff, 0xa0cdd4, 2.05));
const sun = new T.DirectionalLight(0xffe1aa, 2.2);
sun.position.set(-80, 120, 50);
scene.add(sun);
const box = new T.BoxGeometry(),
  rock = new T.DodecahedronGeometry(1),
  materials = new Map();
function part(parent, geo, color, x, y, z, sx, sy, sz) {
  if (!materials.has(color))
    materials.set(color, new T.MeshStandardMaterial({ color, flatShading: true, roughness: 0.75 }));
  const piece = new T.Mesh(geo, materials.get(color));
  piece.position.set(x, y, z);
  piece.scale.set(sx, sy, sz);
  parent.add(piece);
  return piece;
}
let seed = 812;
const rand = () => (seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 4294967296;
const ocean = new T.PlaneGeometry(2200, 2200, 130, 130);
ocean.rotateX(-PI / 2);
const pos = ocean.attributes.position;
for (let i = 0; i < pos.count; i++) pos.setY(i, rand() * 1.5 - 1.6);
ocean.computeVertexNormals();
part(scene, ocean, 0x087fa5, 0, 0, 0, 1, 1, 1);
for (let i = 0; i < 46; i++) {
  const a = rand() * 2 * PI,
    r = 60 + rand() * 470,
    x = sin(a) * r,
    z = cos(a) * r,
    s = 8 + rand() * 25;
  const peak = r > 405 ? 36 + rand() * 82 : 3 + rand() * 3;
  part(scene, rock, 0x39c3bb, x, -2, z, s * 1.6, 3, s * 1.38);
  part(scene, rock, 0xf4d591, x, -2, z, s * 1.25, 4, s);
  part(scene, rock, 0x46996d, x, 0, z, s, peak, s * 0.8);
  if (r > 405) part(scene, rock, 0x52717b, x, 1, z, s * 0.85, peak * 1.3, s * 0.6);
}
for (let i = 0; i < 40; i++) {
  const a = rand() * PI * 2,
    r = 260 + rand() * 400;
  for (let j = -1; j <= 1; j++)
    part(
      scene,
      rock,
      0xffffff,
      r * sin(a) + j * 22,
      188 + 7 * (1 - Math.abs(j)) + (i % 7),
      r * cos(a),
      34,
      12 + rand() * 12,
      19,
    );
}
const buoys = new T.InstancedMesh(box, new T.MeshBasicMaterial({ color: 0xffad3a }), 72);
for (let i = 0; i < 72; i++)
  buoys.setMatrixAt(
    i,
    new T.Matrix4().makeScale(2, 7, 2).setPosition(285 * sin((i * PI) / 36), 1, 285 * cos((i * PI) / 36)),
  );
scene.add(buoys);
const jets = new Map(),
  metal = 0x243953;
const nose = new T.ConeGeometry(0.73, 2.3, 8);
nose.rotateX(-PI / 2);
function makeJet(n) {
  const obj = new T.Group(),
    c = colors[n];
  scene.add(obj);
  part(obj, rock, 0xf5f6f4, 0, 0, 0, 0.97, 0.82, 4.6);
  part(obj, nose, c, 0, 0, -3.55, 1, 1, 1);
  part(obj, rock, 0x183d5b, 0, 0.52, -0.85, 0.64, 0.68, 1.76);
  for (const sign of [-1, 1]) {
    const wing = part(obj, box, c, sign * 2.3, 0, 0.55, 4.3, 0.19, 1.68);
    wing.rotation.y = -sign * 0.33;
    part(wing, box, 0xffedce, sign * 0.32, 0, 0, 0.075, 1.04, 1.02);
    part(obj, box, metal, sign * 1.22, 0.2, 3.16, 2.35, 0.16, 0.94).rotation.y = -sign * 0.24;
    part(obj, box, c, sign * 0.51, 0.9, 2.96, 0.16, 1.7, 1.1).rotation.set(0.28, 0, -sign * 0.24);
    part(obj, box, metal, sign * 0.42, -0.12, 2.2, 0.73, 0.8, 2.86);
    part(obj, rock, 0xff7711, sign * 0.42, -0.12, 3.77, 0.29, 0.29, 0.68);
  }
  const trail = new T.Group();
  obj.add(trail);
  for (const s of [-1, 1]) part(trail, box, 0xffda2d, s * 1.3, 0, -25, 0.09, 0.09, 41);
  const jet = { obj, trail, init: false };
  jets.set(n, jet);
  return jet;
}
let frame,
  me,
  ws,
  previous = 0,
  received = 0,
  code = '',
  active = false;
const wrap = (x) => atan2(sin(x), cos(x));
function update(data) {
  frame = data;
  received = performance.now();
  const p = data.p.find((p) => p[0] === me);
  if (!p) return;
  for (const [n, jet] of jets)
    if (!data.p.some((q) => q[0] === n)) {
      scene.remove(jet.obj);
      jets.delete(n);
    }
  const solo = data.p.some((q) => q[0] === 6);
  $('online').textContent =
    (code ? 'Room ' + code : solo ? 'Training' : 'Open skies') +
    ' · ' +
    (solo ? 'Solo' : data.p.length + '/6');
  $('rankings').innerHTML = [...data.p]
    .sort((a, b) => b[9] - a[9])
    .map(
      (q) =>
        '<div><span>' +
        names[q[0]] +
        (q === p ? ' · You' : '') +
        '</span><strong>' +
        q[9] +
        ' / 5</strong></div>',
    )
    .join('');
  $('instruments').textContent = Math.round(p[7] * 3.6) + ' km/h · ' + Math.round(p[2]) + ' m';
  $('hp').textContent = p[11] ? 'Shield' : p[8] + '%';
  $('hp').style.color = p[8] < 50 ? '#ff9466' : '#77feca';
  $('prompt').textContent = data.reset
    ? (data.winner === me ? 'You win!' : names[data.winner] + ' wins!') +
      ' Next round in ' +
      Math.ceil(data.reset / 10)
    : p[10]
      ? 'Shot down · Returning in ' + Math.ceil(p[10] / 10)
      : hypot(p[1], p[3]) > 285
        ? 'Boundary · Turning back'
        : !active
          ? (solo ? 'Practice on the drone' : 'First to five') +
            ' · ' +
            (matchMedia('(pointer:coarse)').matches
              ? 'Drag to steer, hold Fire'
              : 'Fly with WASD, hold Space to fire')
          : '';
}
function draw(ms) {
  requestAnimationFrame(draw);
  const dt = Math.min(0.1, (ms - previous) / 1000);
  previous = ms;
  if (!frame) return;
  const age = Math.min(0.11, Math.max(0, (ms - received) * 0.001));
  for (const [n, x, y, z, yaw, pitch, bank, speed, hp, score, wait, shield, firing] of frame.p) {
    const a = jets.get(n) || makeJet(n),
      o = a.obj;
    o.visible = !wait;
    const dest = new T.Vector3(x, y, z).addScaledVector(
      new T.Vector3(sin(yaw) * cos(pitch), sin(pitch), -cos(yaw) * cos(pitch)),
      speed * age,
    );
    const k = !a.init || dest.distanceTo(o.position) > 12 ? 1 : 1 - Math.exp(-dt * (n === me ? 24 : 14));
    o.position.lerp(dest, k);
    o.rotation.set(
      o.rotation.x + (pitch - o.rotation.x) * k,
      o.rotation.y + wrap(-yaw - o.rotation.y) * k,
      o.rotation.z + (-bank - o.rotation.z) * k,
      'YXZ',
    );
    a.init = true;
    a.trail.visible = firing;
  }
  const player = jets.get(me)?.obj;
  if (!player) return;
  const forward = player.getWorldDirection(new T.Vector3()).negate();
  const aim = player.position.clone().addScaledVector(forward, 100);
  cam.position.copy(player.position).addScaledVector(forward, w < h ? -20 : -14);
  cam.position.y += 4.1;
  cam.lookAt(aim);
  renderer.render(scene, cam);
  instruments(player, forward);
}
requestAnimationFrame(draw);
function ring(x, y, r, color, fill = false) {
  hud.beginPath();
  hud.arc(x, y, r, 0, PI * 2);
  if (fill) {
    hud.fillStyle = color;
    hud.fill();
  } else {
    hud.strokeStyle = color;
    hud.stroke();
  }
}
function instruments(player, dir) {
  hud.clearRect(0, 0, w, h);
  const cx = w / 2,
    cy = h / 2,
    rx = w - 59,
    ry = 59;
  hud.lineWidth = 1.5;
  ring(rx, ry, 46, '#082439b0', true);
  ring(rx, ry, 46, '#d9ffffaa');
  ring(rx, ry, 23, '#d9ffff55');
  ring(rx, ry, 3, '#91ffff', true);
  const yaw = -player.rotation.y;
  hud.fillStyle = 'white';
  hud.font = 'bold 12px system-ui';
  hud.textAlign = 'center';
  hud.shadowColor = '#0d2636';
  hud.shadowBlur = 3;
  let onTarget = false;
  for (const q of frame.p) {
    const n = q[0],
      o = jets.get(n).obj;
    if (n === me) {
      if (q[13]) {
        hud.strokeStyle = '#ff3823b0';
        hud.lineWidth = 18;
        hud.strokeRect(0, 0, w, h);
        hud.lineWidth = 1.5;
      }
      continue;
    }
    if (!o.visible) continue;
    const delta = o.position.clone().sub(player.position),
      distance = delta.length();
    const bearing = atan2(delta.x, -delta.z) - yaw;
    const rad = Math.min(42, distance * 0.22);
    const color = q[11] ? '#81ecff' : '#ff6442';
    ring(rx + sin(bearing) * rad, ry - cos(bearing) * rad, 3.5, color, true);
    const ndc = o.position.clone().project(cam);
    if (ndc.z > 1 || Math.abs(ndc.x) > 0.92 || Math.abs(ndc.y) > 0.9) {
      const a = ndc.z > 1 ? atan2(-delta.y, (Math.sign(sin(bearing)) || 1) * distance) : atan2(-ndc.y, ndc.x);
      hud.save();
      hud.translate(cx + cos(a) * w * 0.4, cy + sin(a) * h * 0.36);
      hud.rotate(a);
      hud.beginPath();
      hud.moveTo(9, 0);
      hud.lineTo(-6, -7);
      hud.lineTo(-6, 7);
      hud.closePath();
      hud.fillStyle = color;
      hud.fill();
      hud.restore();
      continue;
    }
    const x = (1 + ndc.x) * cx,
      y = (1 - ndc.y) * cy;
    const depth = delta.dot(dir);
    if (
      !q[11] &&
      depth > 0 &&
      depth < 185 &&
      distance * distance - depth * depth < (4.5 + 0.043 * depth) ** 2
    )
      onTarget = true;
    hud.fillStyle = 'white';
    hud.fillText(names[n] + ' · ' + Math.round(distance) + ' m', x, y - 29);
    hud.fillStyle = '#172838';
    hud.fillRect(x - 24, y - 23, 48, 5);
    hud.fillStyle = color;
    hud.fillRect(x - 24, y - 23, 0.48 * q[8], 5);
    ring(x, y, 15, q[13] ? 'white' : color);
  }
  const reticle = onTarget ? '#baff47' : '#fff';
  ring(cx, cy, 18, reticle);
  ring(cx, cy, 2, reticle, true);
  hud.fillStyle = reticle;
  for (const n of [-1, 1]) hud.fillRect(cx + 24 * n - 5, cy - 1, 10, 2);
  hud.shadowBlur = 0;
}
const sources = new Map(),
  dialog = document.querySelector('dialog'),
  stick = $('stick');
const keymap = {
  KeyW: 1,
  ArrowUp: 1,
  KeyS: 2,
  ArrowDown: 2,
  KeyA: 4,
  ArrowLeft: 4,
  KeyD: 8,
  ArrowRight: 8,
  Space: 16,
  ShiftLeft: 32,
  ShiftRight: 32,
  KeyB: 64,
};
let keys = 0,
  steering = null;
function send() {
  if (ws?.readyState === WebSocket.OPEN) ws.send(String(keys));
}
function syncKeys() {
  let mask = 0;
  for (const value of sources.values()) mask |= value;
  if (keys === mask) return;
  keys = mask;
  if (keys) active = true;
  for (const el of document.querySelectorAll('[data-bit]'))
    el.setAttribute('aria-pressed', String(!!(keys & +el.dataset.bit)));
  send();
}
function releaseAll() {
  sources.clear();
  steering = null;
  stick.firstElementChild.style.transform = '';
  syncKeys();
}
for (const type of ['keydown', 'keyup'])
  addEventListener(type, (e) => {
    if (!keymap[e.code] || dialog.open || e.metaKey || e.ctrlKey || e.altKey) return;
    e.preventDefault();
    if (type === 'keydown') sources.set(e.code, keymap[e.code]);
    else sources.delete(e.code);
    syncKeys();
  });
function move(e) {
  if (steering !== e.pointerId) return;
  const rect = stick.getBoundingClientRect(),
    x = e.clientX - rect.left - rect.width / 2,
    y = e.clientY - rect.top - rect.height / 2;
  const limit = Math.max(1, hypot(x, y) / (rect.width * 0.31));
  stick.firstElementChild.style.transform = 'translate(' + x / limit + 'px,' + y / limit + 'px)';
  const dead = Math.max(8, hypot(x, y) * 0.35);
  sources.set(e.pointerId, (x > dead ? 8 : x < -dead ? 4 : 0) | (y > dead ? 2 : y < -dead ? 1 : 0));
  syncKeys();
}
stick.onpointermove = move;
for (const el of document.querySelectorAll('[data-bit],#stick')) {
  el.onpointerdown = (e) => {
    if (dialog.open || e.button !== 0) return;
    e.preventDefault();
    el.setPointerCapture(e.pointerId);
    if (el === stick) {
      steering = e.pointerId;
      move(e);
    } else {
      sources.set(e.pointerId, +el.dataset.bit);
      syncKeys();
    }
  };
  el.onpointerup =
    el.onpointercancel =
    el.onlostpointercapture =
      (e) => {
        if (e.pointerId === steering) {
          steering = null;
          stick.firstElementChild.style.transform = '';
        }
        sources.delete(e.pointerId);
        syncKeys();
      };
  el.oncontextmenu = (e) => e.preventDefault();
}
addEventListener('blur', releaseAll);
document.addEventListener('visibilitychange', releaseAll);
addEventListener('pagehide', releaseAll);
setInterval(() => {
  if (keys) send();
}, 400);
function connect() {
  if (ws) {
    ws.onmessage = ws.onclose = null;
    ws.close();
  }
  releaseAll();
  frame = null;
  active = false;
  code = /^#[a-f0-9]{8}$/i.test(location.hash) ? location.hash.slice(1).toLowerCase() : '';
  const url = new URL('./live/ws', location.href);
  url.protocol = location.protocol === 'https:' ? 'wss:' : 'ws:';
  if (code) url.searchParams.set('room', code);
  $('online').textContent = 'Connecting…';
  ws = new WebSocket(url);
  ws.onmessage = (e) => {
    const data = JSON.parse(e.data);
    if (data.me !== undefined) {
      me = data.me;
      send();
    } else update(data);
  };
  ws.onclose = () => {
    releaseAll();
    frame = null;
    $('online').textContent = 'Offline';
    $('prompt').textContent = 'Reconnecting… Check your sign-in or try another room.';
    setTimeout(() => {
      if (ws.readyState === WebSocket.CLOSED) connect();
    }, 3200);
  };
}
addEventListener('hashchange', connect);
roomMenu(dialog, releaseAll, connect, () => code);
connect();

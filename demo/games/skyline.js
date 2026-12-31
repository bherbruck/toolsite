import * as T from './three.module.min.js';
import { roomMenu } from './rooms.js';
import { FlightModel, RADIUS } from './flight.js';
import { Practice } from './skyline-practice.js';
import { buildWorld, makePlane } from './skyline-world.js';
import { instruments } from './skyline-hud.js';
import { Effects } from './skyline-fx.js';
import * as sound from './sound.js';
const $ = (id) => document.getElementById(id);
const names = ['Kestrel', 'Gannet', 'Osprey', 'Falcon', 'Swift', 'Merlin', 'Drone'];
const scene = new T.Scene(),
  cam = new T.PerspectiveCamera(62, 1, 0.35, 32000);
const panel = instruments($('overlay')),
  world = buildWorld(scene),
  effects = new Effects(scene),
  planes = new Map();
let renderer;
try {
  renderer = new T.WebGLRenderer({
    canvas: $('world'),
    powerPreference: 'high-performance',
    antialias: true,
  });
} catch (e) {
  $('prompt').textContent = 'WebGL 2 is required to fly.';
  throw e;
}
let view = 0,
  w,
  h,
  resolution = 1,
  previous = 0,
  frames = 0,
  time = 0;
function setResolution() {
  renderer.setDrawingBufferSize(
    w,
    h,
    Math.min(devicePixelRatio, 1.4, Math.sqrt(1750000 / (w * h))) * resolution,
  );
  effects.particles.resize(renderer.domElement.height, cam.fov);
}
function resize() {
  w = Math.max(1, $('world').clientWidth);
  h = Math.max(1, $('world').clientHeight);
  setResolution();
  cam.aspect = w / h;
  cam.fov = w < h ? 76 : 61;
  cam.updateProjectionMatrix();
  effects.particles.resize(renderer.domElement.height, cam.fov);
  panel.resize(w, h, Math.min(devicePixelRatio, 1.5));
}
new ResizeObserver(resize).observe($('world'));
resize();
const views = ['Cockpit', 'Chase', 'HUD'];
$('view').onclick = () => {
  view = (view + 1) % views.length;
  $('view').textContent = views[view];
};
let model,
  frame,
  me,
  ws,
  code = '',
  practice = null,
  active = false,
  retry,
  received = 0;
function text(id, value) {
  const el = $(id);
  if (el.textContent !== value) el.textContent = value;
}
function update(frame) {
  const solo = frame.p.some((p) => p.slot === 6);
  text('online', code ? 'Room ' + code : solo ? 'Drone training' : 'Public room');
  const rows = [...frame.p]
    .sort((a, b) => b.score - a.score)
    .map(
      (p) =>
        '<div><span>' +
        names[p.slot] +
        (p.slot === me ? ' · You' : '') +
        '</span><b>' +
        p.score +
        ' / 5</b></div>',
    )
    .join('');
  if (rows !== lastRows) {
    $('rankings').innerHTML = rows;
    lastRows = rows;
  }
}
let lastRows = '',
  lastUI = 0;
function readout(p, now) {
  const label = practice
    ? { free: 'Free flight', takeoff: 'Takeoff', approach: 'Landing' }[practice.mode]
    : names[p.slot];
  text('callsign', label);
  text(
    'mode',
    p.grounded ? 'ON GROUND' : p.shield ? 'PROTECTED' : practice ? 'RWY 36 / 18' : 'HULL ' + p.hp + '%',
  );
  const hint = practice?.hint(p);
  const warn =
    !practice && now - received > 880
      ? 'Connection interrupted'
      : frame?.reset
        ? names[frame.winner] + ' wins · Next flight in ' + Math.ceil(frame.reset / 10)
        : p.wait
          ? 'Aircraft lost · Returning in ' + Math.ceil(p.wait / 10)
          : p.outside
            ? 'Turn back · ' + Math.ceil((100 - p.outside) / 10) + ' s'
            : practice?.paused || practice?.failure
              ? hint
              : p.stall
                ? 'STALL · Lower nose and increase power'
                : p.y < 95 && p.vs < -6
                  ? 'PULL UP'
                  : Math.hypot(p.x, p.z) > RADIUS * 0.9
                    ? 'Approaching boundary · Turn back'
                    : hint ||
                      (!active && !practice
                        ? matchMedia('(pointer:coarse)').matches
                          ? 'Pull stick back to climb'
                          : 'S to pull up · W to dive · A/D to roll'
                        : '');
  text('prompt', warn);
}
const offset = new T.Vector3(),
  calm = matchMedia('(prefers-reduced-motion: reduce)');
let rattle = 0;
// Confirm hits at the gunsight and tint the edges when we take one.
function mark(hit) {
  if (!hit) return;
  const el = $(hit === 'taken' ? 'damage' : 'hit');
  if (hit === 'taken') rattle = performance.now() + 260;
  else el.className = hit;
  el.animate([{ opacity: 1 }, { opacity: 1, offset: 0.3 }, { opacity: 0 }], {
    duration: hit === 'takedown' ? 1500 : 420,
  });
}
function draw(ms) {
  requestAnimationFrame(draw);
  if (!model) return;
  const now = performance.now(),
    states = model.sample(now),
    p = states.find((p) => p.slot === me);
  if (!p) return;
  // Limit GPU cost on mobile and integrated graphics without changing the flight clock.
  if (previous && ms - previous < 300) {
    time += ms - previous;
    frames++;
    if (frames >= 48 || time > 810) {
      const next =
        time / frames > 43
          ? Math.max(0.55, resolution - 0.25)
          : time / frames > 26
            ? Math.max(0.55, resolution - 0.12)
            : time / frames < 17.4
              ? Math.min(1, resolution + 0.06)
              : resolution;
      if (Math.abs(next - resolution) > 0.01) {
        resolution = next;
        setResolution();
      }
      time = frames = 0;
    }
  }
  const dt = Math.min(0.1, Math.max(0, (ms - previous) / 1000));
  previous = ms;
  for (const [slot, a] of planes)
    if (!states.some((j) => j.slot === slot)) {
      a.group.visible = a.shadow.visible = false;
    }
  for (const j of states) {
    if (!planes.has(j.slot)) planes.set(j.slot, makePlane(scene, j.slot));
    const a = planes.get(j.slot);
    a.group.position.set(j.x, j.y, j.z);
    a.group.quaternion.fromArray(j.q);
    a.group.visible = !j.wait;
    a.group.children[0].visible = j !== p || view === 1;
    a.wheels.visible = (j !== p || view === 1) && j.y < 36 && j.speed < 86;
    a.tracer.visible = !!j.firing;
    a.tracer.position.z = -61 - ((ms * 0.9) % 40);
    a.flames.visible = j.throttle > 0.05;
    a.flames.scale.z = (0.25 + 0.95 * j.throttle ** 2) * (0.92 + 0.08 * Math.sin(ms * 0.09 + j.slot));
    a.shadow.visible = j.y < 45 && !j.wait;
    if (a.shadow.visible) {
      a.shadow.position.set(j.x + j.y * 0.5, 0.19, j.z + j.y * 0.7);
      a.shadow.material.opacity = Math.max(0, 1 - j.y / 45);
    }
  }
  const player = planes.get(me).group;
  cam.position.copy(player.position);
  cam.quaternion.copy(player.quaternion);
  if (view === 1) {
    offset.set(0, 5, w < h ? 37 : 25).applyQuaternion(cam.quaternion);
    cam.position.add(offset);
    cam.position.y = Math.max(1, cam.position.y);
    cam.rotateX(-0.045);
  } else {
    offset.set(0, 1.32, -2.7).applyQuaternion(cam.quaternion);
    cam.position.add(offset);
  }
  mark(effects.update(states, me, dt, now));
  if (now < rattle && !calm.matches) {
    cam.rotateX((Math.random() - 0.5) * 0.012);
    cam.rotateZ((Math.random() - 0.5) * 0.02);
  }
  world(cam, ms * 0.001);
  renderer.render(scene, cam);
  panel.draw(p, states, cam, view, names, now);
  if (now - lastUI > 85) {
    readout(p, now);
    engine(p);
    lastUI = now;
  }
}
requestAnimationFrame(draw);
function engine(p) {
  if (practice?.paused || practice?.failure || p.wait || document.hidden || !ready) sound.idle();
  else sound.drive('jet', Math.min(1, p.speed / 160), p.throttle, p.throttle > 0.95);
}
let ready = false;
for (const type of ['keydown', 'pointerdown'])
  addEventListener(type, () => {
    ready = true;
    sound.unlock();
  });
sound.soundButton($('audio'));
const sources = new Map(),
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
  KeyQ: 132,
  KeyE: 136,
};
let keys = 0,
  steering = null;
function send() {
  if (ws?.readyState === WebSocket.OPEN) ws.send(String(keys));
}
function syncKeys() {
  let mask = 0,
    rudder = 0;
  for (const v of sources.values())
    if (v & 128) rudder |= v;
    else mask |= v;
  if (rudder) mask = (mask & ~12) | rudder;
  if (keys === mask) return;
  keys = mask;
  if (keys) active = true;
  model?.input(keys, performance.now());
  for (const el of document.querySelectorAll('[data-bit]')) {
    const bit = +el.dataset.bit;
    const pressed = (keys & bit) === bit;
    if (pressed !== el.matches('[aria-pressed=true]')) el.setAttribute('aria-pressed', String(pressed));
  }
  send();
}
function releaseAll() {
  sources.clear();
  steering = null;
  stick.firstElementChild.style.transform = '';
  syncKeys();
}
function pause(value) {
  if (!practice) return;
  releaseAll();
  practice.paused = value;
  practice.last = performance.now();
  text('pause', value ? 'Resume' : 'Pause');
}
for (const type of ['keydown', 'keyup'])
  addEventListener(type, (e) => {
    if (type === 'keyup') {
      if (sources.delete(e.code)) syncKeys();
      return;
    }
    if (document.querySelector('dialog[open]') || e.metaKey || e.ctrlKey || e.altKey) return;
    if (!e.repeat) {
      if (e.code === 'KeyC') $('view').click();
      if (e.code === 'KeyP' && practice) $('pause').click();
      if (e.code === 'KeyR' && practice) $('restart').click();
      if (e.key === '?') $('help').click();
    }
    if (!keymap[e.code] || practice?.paused) return;
    e.preventDefault();
    if (!e.repeat) {
      sources.set(e.code, keymap[e.code]);
      syncKeys();
    }
  });
function move(e) {
  if (steering !== e.pointerId) return;
  const rect = stick.getBoundingClientRect(),
    x = e.clientX - rect.left - rect.width / 2,
    y = e.clientY - rect.top - rect.height / 2;
  const limit = Math.max(1, Math.hypot(x, y) / (rect.width * 0.31));
  stick.firstElementChild.style.transform = 'translate(' + x / limit + 'px,' + y / limit + 'px)';
  const dead = Math.max(8, Math.hypot(x, y) * 0.35);
  sources.set(e.pointerId, (x > dead ? 8 : x < -dead ? 4 : 0) | (y > dead ? 2 : y < -dead ? 1 : 0));
  syncKeys();
}
stick.onpointermove = move;
for (const el of document.querySelectorAll('[data-bit],#stick')) {
  el.onpointerdown = (e) => {
    if (practice?.paused || e.button !== 0 || (el === stick && steering !== null)) return;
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
addEventListener('pagehide', releaseAll);
document.addEventListener('visibilitychange', () => {
  releaseAll();
  if (document.hidden) {
    pause(true);
  }
});
setInterval(() => {
  if (keys && ws) send();
}, 400);
function connect() {
  clearTimeout(retry);
  if (ws) {
    ws.onclose = ws.onmessage = null;
    ws.close();
    ws = null;
  }
  releaseAll();
  sound.idle();
  effects.clear();
  frame = null;
  active = false;
  received = 0;
  me = 0;
  lastRows = '';
  text('rankings', '');
  const hash = location.hash.slice(1);
  practice = ['takeoff', 'approach', 'free'].includes(hash) ? new Practice(hash) : null;
  model = practice || new FlightModel();
  $('solo').hidden = !practice;
  $('fire').hidden = !!practice;
  code = /^[a-f0-9]{8}$/i.test(hash) ? hash.toLowerCase() : '';
  if (practice) {
    text('online', 'Solo practice');
    text('pause', 'Pause');
    return;
  }
  text('online', 'Connecting…');
  text('prompt', 'Connecting to flight room…');
  const url = new URL('./live/ws', location.href);
  url.protocol = location.protocol === 'https:' ? 'wss:' : 'ws:';
  if (code) url.searchParams.set('room', code);
  ws = new WebSocket(url);
  ws.onmessage = (e) => {
    const data = JSON.parse(e.data);
    if (data.me !== undefined) {
      me = data.me;
      send();
      return;
    }
    frame = data;
    received = performance.now();
    model.receive(data, me, received);
    update(data);
  };
  ws.onclose = () => {
    releaseAll();
    sound.idle();
    model = null;
    text('online', 'Offline');
    text('prompt', 'Reconnecting… Check your sign-in or try another room.');
    retry = setTimeout(connect, 3200);
  };
}
$('pause').onclick = () => pause(!practice.paused);
$('restart').onclick = () => connect();
for (const [id, modal] of [
  ['help', 'guide'],
  ['modes', 'flights'],
]) {
  $(id).onclick = () => {
    releaseAll();
    $(modal).showModal();
  };
}
for (const btn of document.querySelectorAll('[data-mode]'))
  btn.onclick = () => {
    history.replaceState(null, '', location.pathname + (btn.dataset.mode ? '#' + btn.dataset.mode : ''));
    $('flights').close();
    connect();
  };
addEventListener('hashchange', connect);
roomMenu(
  $('friends'),
  releaseAll,
  connect,
  () => code,
  () => !!practice,
);
connect();

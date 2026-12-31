import { course, angle, polar, RoomClock, Inputs, Motion, EDGE, BAY, ISLANDS } from './driving.js';
import { roomMenu } from './rooms.js';
import { buildWorld } from './scenery.js';
import { vehicle, palette } from './vehicles.js';
import { Particles } from './particles.js';
import * as sound from './sound.js';
import * as T from './three.module.min.js';
const $ = (id) => document.getElementById(id);
const race = document.body.classList.contains('rally');
const names = ['Fox', 'Ray', 'Gold', 'Lilac', 'Mint', 'Rose'];
const LAPS = 3,
  GATES = 8,
  GOAL = race ? LAPS * GATES : 10,
  WAITING = 255,
  TOP_SPEED = 30;
const { sin, cos, PI, hypot, atan2 } = Math,
  TAU = 2 * PI;
const touch = matchMedia('(pointer: coarse)');
const calm = matchMedia('(prefers-reduced-motion: reduce)');
const scene = new T.Scene(),
  cam = new T.PerspectiveCamera(56, 1, 0.3, 900);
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
renderer.toneMapping = T.NeutralToneMapping;
renderer.shadowMap.enabled = true;
renderer.shadowMap.type = T.PCFShadowMap;
const world = buildWorld(scene, race);
const { light } = world;
scene.add(new T.HemisphereLight(light.sky, light.ground, light.ambient));
const sun = new T.DirectionalLight(light.sun, light.power);
const sunward = world.sun.clone().normalize().multiplyScalar(90);
sun.castShadow = true;
sun.shadow.mapSize.setScalar(touch.matches ? 1024 : 2048);
Object.assign(sun.shadow.camera, { left: -42, right: 42, top: 42, bottom: -42, near: 5, far: 200 });
sun.shadow.bias = -0.0006;
sun.shadow.normalBias = 0.05;
scene.add(sun, sun.target);
const particles = new Particles(scene);
let quality = 1,
  samples = 0,
  since = 0,
  baseFov = 56;
function size() {
  const w = $('world').clientWidth,
    h = $('world').clientHeight;
  if (!w || !h) return;
  const density = Math.min(devicePixelRatio, 1.6, Math.sqrt(1_450_000 / (w * h)));
  const ratio = Math.max(density * quality, Math.min(1, 270 / Math.min(w, h)));
  renderer.setDrawingBufferSize(w, h, ratio);
  cam.aspect = w / h;
  baseFov = w < h ? 70 : 56;
  cam.fov = baseFov;
  cam.updateProjectionMatrix();
  particles.resize(h * ratio, baseFov);
  // Shadows are the first thing to go on a slow GPU.
  sun.castShadow = quality > 0.72;
}
new ResizeObserver(size).observe($('world'));
size();

const actors = new Map(),
  pool = new Map();
function nameTag(slot) {
  const canvas = document.createElement('canvas');
  canvas.width = 256;
  canvas.height = 64;
  const g = canvas.getContext('2d');
  g.font = '700 34px Inter, system-ui, sans-serif';
  const width = g.measureText(names[slot]).width + 66;
  g.fillStyle = '#0d1c30cc';
  g.beginPath();
  g.roundRect(128 - width / 2, 6, width, 52, 26);
  g.fill();
  g.fillStyle = palette[slot];
  g.beginPath();
  g.arc(128 - width / 2 + 26, 32, 10, 0, 7);
  g.fill();
  g.fillStyle = '#fff';
  g.fillText(names[slot], 128 - width / 2 + 44, 44);
  const map = new T.CanvasTexture(canvas);
  map.colorSpace = T.SRGBColorSpace;
  const tag = new T.Sprite(
    new T.SpriteMaterial({ map, depthWrite: false, toneMapped: false, fog: false }),
  );
  tag.scale.set(4.4, 1.1, 1);
  tag.position.y = 2.9;
  tag.renderOrder = 6;
  return tag;
}
// Skid marks on tarmac, foam on water: two ribbons that follow the real path.
const TRAIL = 26;
const trailMaterial = new T.MeshBasicMaterial({
  vertexColors: true,
  transparent: true,
  side: T.DoubleSide,
  depthWrite: false,
});
trailMaterial.forceSinglePass = true;
class Ribbon {
  path = [];
  constructor() {
    const geo = new T.BufferGeometry(),
      index = [];
    this.position = new T.BufferAttribute(new Float32Array(TRAIL * 12), 3);
    this.color = new T.BufferAttribute(new Float32Array(TRAIL * 16), 4);
    for (let i = 1; i < TRAIL; i++)
      for (const k of [0, 2]) {
        const n = i * 4 + k;
        index.push(n - 4, n - 3, n, n - 3, n + 1, n);
      }
    geo.setIndex(index);
    geo.setAttribute('position', this.position);
    geo.setAttribute('color', this.color);
    this.mesh = new T.Mesh(geo, trailMaterial);
    this.mesh.frustumCulled = false;
    this.mesh.renderOrder = 1;
    scene.add(this.mesh);
  }
  clear() {
    this.path.length = 0;
    this.mesh.visible = false;
  }
  update(p, strength, now) {
    const { path } = this,
      life = race ? 1500 : 1300;
    if (!path.length || now - path[0].time > life / TRAIL) {
      path.unshift({
        x: p.x,
        z: p.z,
        sin: sin(p.yaw),
        cos: cos(p.yaw),
        time: now,
        alpha: strength,
      });
      if (path.length > TRAIL) path.pop();
    }
    this.mesh.visible = path.length > 1 && path.some((s) => s.alpha);
    if (!this.mesh.visible) return;
    path.forEach((s, i) => {
      const age = Math.min(1, (now - s.time) / life),
        spread = race ? 0.92 : 0.5 + age * 2.6,
        width = race ? 0.14 : 0.16 + age * 0.5,
        rear = race ? 1 : 1.9;
      for (let j = 0; j < 4; j++) {
        const side = (j < 2 ? -1 : 1) * (spread + (j % 2 ? width : -width));
        this.position.setXYZ(
          i * 4 + j,
          s.x - rear * s.sin + side * s.cos,
          0.07,
          s.z + rear * s.cos + side * s.sin,
        );
        const shade = race ? 0.015 : 0.95;
        this.color.setXYZW(i * 4 + j, shade, shade, shade, s.alpha * (1 - age));
      }
    });
    this.mesh.geometry.setDrawRange(0, (path.length - 1) * 12);
    this.position.needsUpdate = this.color.needsUpdate = true;
  }
}
function actorFor(slot) {
  let actor = pool.get(slot);
  if (!actor) {
    actor = vehicle(race, slot);
    actor.tag = nameTag(slot);
    actor.obj.add(actor.tag);
    actor.ribbon = new Ribbon();
    actor.dust = 0;
    scene.add(actor.obj);
    pool.set(slot, actor);
  }
  actor.obj.visible = true;
  actor.ribbon.clear();
  return actor;
}

// The map fits whichever arena is on screen into a 300 px square.
const map = $('map').getContext('2d');
const loop = Array.from({ length: 200 }, (_, n) => course((n / 200) * TAU));
const midZ = race
    ? (Math.max(...loop.map((p) => p[1])) + Math.min(...loop.map((p) => p[1]))) / 2
    : 0,
  midX = race ? (Math.max(...loop.map((p) => p[0])) + Math.min(...loop.map((p) => p[0]))) / 2 : 0;
const zoom = race ? 128 / Math.max(...loop.map(([x, z]) => hypot(x - midX, z - midZ))) : 136 / BAY;
const mapX = (x) => 150 + (x - midX) * zoom,
  mapY = (z) => 150 + (z - midZ) * zoom;
const route = new Path2D();
if (race) {
  for (const [x, z] of loop) route.lineTo(mapX(x), mapY(z));
  route.closePath();
} else route.arc(150, 150, BAY * zoom, 0, TAU);
function dot(x, z, r, c) {
  map.fillStyle = c;
  map.beginPath();
  map.arc(mapX(x), mapY(z), r, 0, TAU);
  map.fill();
}

const crystals = [];
function gems() {
  if (race || crystals.length) return;
  const gem = new T.OctahedronGeometry(0.95),
    halo = new T.TorusGeometry(1.7, 0.09, 6, 32),
    pillar = new T.CylinderGeometry(0.75, 1.05, 16, 14, 1, true);
  const gold = new T.MeshStandardMaterial({
    color: 0xffc42a,
    emissive: 0xff8a00,
    emissiveIntensity: 0.65,
    roughness: 0.15,
    metalness: 0.2,
    flatShading: true,
  });
  const glow = new T.MeshBasicMaterial({ color: 0xffe27a }),
    beam = new T.MeshBasicMaterial({
      color: 0xffdf70,
      transparent: true,
      opacity: 0.2,
      side: T.DoubleSide,
      depthWrite: false,
      blending: T.AdditiveBlending,
    });
  for (const [x, z] of points) {
    const t = new T.Group();
    t.position.set(x, 0, z);
    const crystal = new T.Mesh(gem, gold);
    crystal.scale.y = 1.5;
    crystal.castShadow = true;
    const ring = new T.Mesh(halo, glow);
    ring.rotation.x = PI / 2;
    ring.position.y = 0.15;
    const column = new T.Mesh(pillar, beam);
    column.position.y = 8;
    t.add(crystal, ring, column);
    scene.add(t);
    crystals.push(t);
  }
}

let self = null,
  frame = null,
  points = [],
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
  displayed = null,
  previous = null,
  previousSpeed = 0,
  crashed = 0,
  shake = 0,
  lapStart = 0,
  astray = 0,
  orbit = 0,
  flashTimer;
const BEST = 'toolsite.' + (race ? 'rally' : 'beacons') + '.best';
let personalBest = 0;
try {
  personalBest = Number(localStorage.getItem(BEST)) || 0;
} catch {}
const idleMessage = touch.matches ? 'Hold ↑ to start' : 'Hold ↑ or W to start';
const ordinal = (n) => n + (['th', 'st', 'nd', 'rd'][n] ?? 'th');
function setText(id, value) {
  const el = $(id);
  const str = String(value);
  if (el.textContent === str) return;
  if (str && el.firstChild) el.firstChild.data = str;
  else el.textContent = str;
}
function flash(text, kind = '') {
  const el = $('flash');
  el.textContent = text;
  el.className = kind;
  el.hidden = false;
  if (!calm.matches)
    el.animate(
      [
        { opacity: 0, transform: 'translate(-50%, -50%) scale(1.5)' },
        { opacity: 1, transform: 'translate(-50%, -50%) scale(1)' },
      ],
      { duration: 180, easing: 'ease-out' },
    );
  clearTimeout(flashTimer);
  flashTimer = setTimeout(() => (el.hidden = true), kind === 'count' ? 950 : 1800);
}
function stopwatch(ticks) {
  const secs = Math.floor(ticks / 10);
  return Math.floor(secs / 60) + ':' + String(secs % 60).padStart(2, '0') + '.' + (ticks % 10);
}
// Rows are [slot, x, z, yaw, speed, score, boost, turn, age, keys, ack, elapsed, place, bot].
const rowOf = (n) => frame.p.find((p) => p[0] === n);
// Placed drivers first, then whoever is furthest around the course.
function standing(rows) {
  const gap = ([, x, z, , , score]) => {
    if (!race) return 0;
    const [u, v] = course(((score % GATES) + 1) * (TAU / GATES));
    return hypot(x - u, z - v);
  };
  return [...rows].sort(
    (a, b) => (a[12] || 99) - (b[12] || 99) || b[5] - a[5] || gap(a) - gap(b) || a[0] - b[0],
  );
}
function scores(order) {
  const label = (p) => {
    if (!race) return p[5];
    return p[12] ? stopwatch(p[11]) : 'Lap ' + Math.min(LAPS, 1 + Math.floor(p[5] / GATES));
  };
  const fingerprint = order.map((p) => [p[0], label(p), p[13]]).join('|');
  if (rankKey === fingerprint) return;
  rankKey = fingerprint;
  $('rank').replaceChildren(
    ...order.map((p) => {
      const row = document.createElement('li'),
        dot = document.createElement('i'),
        value = document.createElement('b');
      dot.style.background = palette[p[0]];
      value.textContent = label(p);
      row.append(dot, names[p[0]]);
      if (p[0] === self) row.classList.add('you');
      if (p[0] === self || p[13]) {
        const note = document.createElement('em');
        note.textContent = p[13] ? 'CPU' : 'You';
        row.append(note);
      }
      row.append(value);
      return row;
    }),
  );
  const people = order.filter((p) => !p[13]).length;
  setText(
    'online',
    (code ? 'Room ' + code : 'Public match') +
      ' · ' +
      people +
      (people === 1 ? ' player' : ' players'),
  );
}
function podium(order) {
  const box = $('podium');
  box.hidden = !frame.reset;
  if (!frame.reset) {
    box.replaceChildren();
    return;
  }
  const wait = 'Next round in ' + Math.ceil(frame.reset / 10);
  if (box.childElementCount) {
    setText('nextRound', wait);
    return;
  }
  const title = document.createElement('h2'),
    list = document.createElement('ol'),
    next = document.createElement('p');
  const mine = 1 + order.findIndex((p) => p[0] === self);
  title.textContent =
    mine === 1 ? 'You win!' : names[frame.winner] + ' wins. You placed ' + ordinal(mine) + '.';
  next.id = 'nextRound';
  next.textContent = wait;
  list.append(
    ...order.map((p, i) => {
      const row = document.createElement('li'),
        place = document.createElement('strong'),
        dot = document.createElement('i'),
        value = document.createElement('b');
      place.textContent = i + 1;
      place.className = 'medal m' + (i + 1);
      dot.style.background = palette[p[0]];
      value.textContent = race
        ? p[12]
          ? stopwatch(p[11])
          : p[5] + ' / ' + GOAL + ' gates'
        : p[5] + ' crystals';
      if (p[0] === self) row.classList.add('you');
      row.append(place, dot, names[p[0]], value);
      return row;
    }),
  );
  box.append(title, list, next);
}

function snapshot(data, now) {
  if (!clock.accept(data.t ?? clock.tick + 1, now)) return;
  const own = data.p.find((p) => p[0] === self);
  if (!own) return;
  const restarted = frame?.reset && !data.reset;
  const ended = !frame?.reset && data.reset;
  frame = data;
  arrival = now;
  const frozen = !!(frame.reset || frame.hold);
  for (const row of frame.p) {
    const n = row[0];
    let actor = actors.get(n);
    if (!actor) {
      actor = actorFor(n);
      actors.set(n, actor);
    }
    // The resident drives our car on its lap of honor, so stop predicting it.
    const predicted = n === self && !row[12];
    if (!actor.motion || actor.predicted !== predicted || actor.bot !== row[13]) {
      actor.predicted = predicted;
      actor.bot = row[13];
      actor.motion = new Motion(race, predicted ? inputs : null);
    }
    actor.motion.receive(row, clock, now, frozen);
    if (restarted) actor.ribbon.clear();
  }
  for (const [n, a] of actors) {
    if (frame.p.some((p) => p[0] === n)) continue;
    drop(a);
    actors.delete(n);
  }
  if (restarted) {
    cameraYaw = undefined;
    if (keys) send();
  }
  if (ended && frame.winner === self) confetti(own[1], own[2]);
}
function drop(a) {
  a.obj.visible = false;
  a.motion = null;
  a.ribbon.clear();
}
// Sounds and messages for whatever changed since the last displayed frame.
function announce(own, order) {
  const was = previous;
  const score = own[5];
  previous = {
    hold: frame.hold,
    reset: frame.reset,
    score,
    winner: frame.winner,
    place: own[12],
    g: frame.g,
  };
  if (!was) return;
  if (frame.hold && frame.hold < WAITING) {
    const n = Math.ceil(frame.hold / 10);
    if (was.hold === WAITING || n < Math.ceil(was.hold / 10)) {
      flash(n, 'count');
      sound.play('beep');
    }
  } else if (was.hold && was.hold < WAITING && !frame.hold) {
    flash('Go!', 'count');
    sound.play('go');
    lapStart = 0;
  }
  if (score > was.score) {
    $('score').animate(
      [
        { color: '#ffe573', transform: 'scale(1.12)' },
        { color: 'white', transform: 'scale(1)' },
      ],
      { duration: 350 },
    );
    if (race && score % GATES === 0 && score < GOAL) {
      const lap = score / GATES;
      flash(
        (lap === LAPS - 1 ? 'Final lap' : 'Lap ' + (lap + 1)) +
          ' · ' +
          stopwatch(own[11] - lapStart),
      );
      lapStart = own[11];
      sound.play('lap');
    } else if (score < GOAL) sound.play(race ? 'gate' : 'gem');
  }
  for (const j of was.g)
    if (!race && !frame.hold && !frame.g.includes(j)) sparkle(...points[j], 1.4, 0xffd75a, 22);
  if (own[12] && !was.place) {
    if (own[12] === 1 && (!personalBest || own[11] < personalBest)) {
      personalBest = own[11];
      try {
        localStorage.setItem(BEST, personalBest);
      } catch {}
    }
    if (race && !frame.reset) flash('You finished ' + ordinal(own[12]));
    sound.play(own[12] === 1 ? 'win' : 'lap');
  } else if (frame.winner !== null && was.winner === null && frame.winner !== self) {
    if (race && !frame.reset) flash(names[frame.winner] + ' wins. Keep going!');
    sound.play('lose');
  }
}
function updatePanel() {
  const own = rowOf(self),
    order = standing(frame.p),
    score = own[5],
    elapsed = own[11];
  scores(order);
  podium(order);
  announce(own, order);
  $('progress').style.transform = 'scaleX(' + Math.min(1, score / GOAL) + ')';
  setText('timer', stopwatch(elapsed) + (personalBest ? ' · Best ' + stopwatch(personalBest) : ''));
  const place = ordinal(1 + order.indexOf(own));
  setText(
    'score',
    race
      ? place + ' · Lap ' + Math.min(LAPS, 1 + Math.floor(score / GATES)) + ' / ' + LAPS
      : place + ' · ' + score + ' / ' + GOAL,
  );
  if (race) {
    const i = score % GATES,
      finished = score >= GOAL;
    objective = finished ? null : [world.gates[i].x, world.gates[i].z];
    setText('guide', finished ? 'Finished' : 'Gate ' + (i + 1) + ' / ' + GATES);
    world.gates.forEach((gate, j) => (gate.curtain.visible = j === i && !finished));
  } else {
    let nearest = Infinity;
    objective = null;
    crystals.forEach((item, j) => {
      item.visible = frame.g.includes(j);
      if (!item.visible) return;
      const distance = hypot(points[j][0] - own[1], points[j][1] - own[2]);
      if (distance < nearest) {
        objective = points[j];
        nearest = distance;
      }
    });
    setText(
      'guide',
      objective ? 'Nearest crystal · ' + Math.round(nearest) + ' m' : 'Waiting for crystals',
    );
  }
  $('bearing').hidden = !objective;
  setText('result', frame.hold === WAITING ? idleMessage : astray > 0.8 ? 'Wrong way' : '');
}
function hud(player) {
  const speed = Math.round(Math.abs(player.speed) * 3.6);
  if ($('speed').textContent !== String(speed)) {
    setText('speed', speed);
    $('dial').style.strokeDashoffset = 100 - Math.min(100, speed / (TOP_SPEED * 0.036));
  }
  $('tank').firstElementChild.style.transform = 'scaleX(' + (player.boost ?? 100) / 100 + ')';
  if (objective) {
    const bearing = atan2(objective[0] - player.x, player.z - objective[1]) - player.yaw;
    $('bearing').style.transform = 'rotate(' + Math.round((bearing * 180) / PI) + 'deg)';
  }
  map.clearRect(0, 0, 300, 300);
  map.strokeStyle = '#ffffff50';
  map.lineWidth = race ? EDGE * 2 * zoom + 4 : 4;
  map.lineJoin = 'round';
  map.stroke(route);
  if (race) {
    const [x, z] = course(0);
    map.fillStyle = '#fff';
    map.fillRect(mapX(x) - 2, mapY(z) - 14, 4, 28);
    if (objective) dot(...objective, 9, '#ffdf50');
  } else {
    for (const [x, z, r] of ISLANDS) dot(x, z, r * zoom, '#e8d9a0');
    for (const j of frame.g) dot(...points[j], 6, '#ffdf50');
  }
  for (const [n, a] of actors) {
    if (n !== self) dot(a.obj.position.x, a.obj.position.z, 9, palette[n]);
  }
  map.save();
  map.translate(mapX(player.x), mapY(player.z));
  map.rotate(player.yaw);
  map.beginPath();
  map.moveTo(0, -19);
  map.lineTo(12, 11);
  map.lineTo(0, 5);
  map.lineTo(-12, 11);
  map.closePath();
  map.fillStyle = palette[self];
  map.fill();
  map.lineWidth = 4;
  map.strokeStyle = '#ffffff';
  map.stroke();
  map.restore();
}

function sparkle(x, z, y, color, count) {
  for (let i = 0; i < count; i++) {
    const a = Math.random() * TAU,
      r = 3 + Math.random() * 6;
    particles.emit(x, y, z, [r * sin(a), 2 + Math.random() * 7, r * cos(a)], {
      color,
      life: 0.5 + Math.random() * 0.5,
      size: 0.35 + Math.random() * 0.3,
      gravity: 12,
    });
  }
}
function confetti(x, z) {
  for (let i = 0; i < 150; i++)
    particles.emit(x, 2, z, [0, 11, 0], {
      color: palette[i % 6],
      life: 1.8 + Math.random() * 1.6,
      size: 0.4,
      gravity: 6,
      drag: 0.8,
      spread: 8,
    });
}
// Dust from the shoulder, tire smoke, spray and boost flames, near the camera only.
function exhaust(a, p, boosting, dt) {
  const speed = Math.abs(p.speed);
  if (hypot(p.x - cam.position.x, p.z - cam.position.z) > 70) return;
  a.dust += dt * (race ? 34 : 14 + speed * 1.6);
  const count = Math.min(5, Math.floor(a.dust));
  a.dust -= Math.floor(a.dust);
  const s = sin(p.yaw),
    c = cos(p.yaw);
  let shoulder = false;
  if (race) {
    const [u, v] = course(polar(p.x, p.z));
    shoulder = hypot(p.x - u, p.z - v) > EDGE - 1.1;
  }
  const sliding = race && Math.abs(p.turn) > 0.125 && speed > 13;
  for (let i = 0; i < count; i++) {
    const side = i % 2 ? 0.85 : -0.85,
      rear = race ? 1.3 : 2;
    const x = p.x - rear * s + side * c,
      z = p.z + rear * c + side * s;
    if (boosting)
      particles.emit(
        p.x - (rear + 0.4) * s + side * 0.45 * c,
        race ? 0.5 : 0.7,
        p.z + (rear + 0.4) * c + side * 0.45 * s,
        [-s * 7, 0.4, c * 7],
        {
          color: i % 3 ? 0xff9b2e : 0xfff0a8,
          life: 0.28,
          size: 0.75,
          grow: -0.5,
          spread: 1,
        },
      );
    if (race && speed > 6 && (shoulder || sliding))
      particles.emit(x, 0.25, z, [-s * speed * 0.15, 1.2, c * speed * 0.15], {
        color: shoulder ? 0xd9a06c : 0xdadde2,
        alpha: 0.42,
        life: 0.9,
        size: 0.7,
        grow: 2.4,
        spread: 1,
      });
    if (!race && speed > 5)
      particles.emit(
        x,
        0.15,
        z,
        [-s * speed * 0.2 + side * 2.6 * c, 1.4 + speed * 0.13, c * speed * 0.2 + side * 2.6 * s],
        {
          color: 0xf2fdff,
          alpha: 0.75,
          life: 0.55,
          size: 0.42,
          grow: 0.7,
          gravity: 9,
          spread: 1.1,
        },
      );
  }
}
function animateActor(a, p, dt, ms, n) {
  const { x, z, yaw, speed, turn } = p,
    row = rowOf(n),
    held = n === self && !row[12] ? keys : row[9],
    pace = Math.min(1, Math.abs(speed) / TOP_SPEED);
  const boosting = (held & 17) === 17 && row[6] > 1.25 && speed > 4;
  a.obj.position.set(x, 0, z);
  // Tags keep a steady size on screen and clear the view up close.
  const away = hypot(x - cam.position.x, z - cam.position.z);
  a.tag.visible = n !== self && away > 11 && !frame.hold;
  const zoomed = Math.min(1.5, away / 30);
  a.tag.scale.set(4.4 * zoomed, 1.1 * zoomed, 1);
  a.obj.rotation.y = -yaw;
  const k = 1 - Math.exp(-dt * 12);
  const lean = turn * Math.min(1, Math.abs(speed) / 9) * (race ? 0.42 : -1.7);
  a.hull.rotation.z += (lean - a.hull.rotation.z) * k;
  // Squat under power and dive under braking. Boats plane as they speed up.
  const change = dt ? (speed - (a.speed ?? speed)) / dt : 0;
  const pitch = race ? Math.max(-0.05, Math.min(0.04, change * 0.0022)) : 0.03 + 0.1 * pace;
  a.hull.rotation.x += (pitch - a.hull.rotation.x) * k * 0.6;
  a.speed = speed;
  for (const t of a.wheels) {
    t.rotation.x -= (speed * dt) / 0.4;
    if (t.position.z < 0) t.rotation.y += (-turn * 2.4 - t.rotation.y) * k;
  }
  if (race) a.hull.position.y = 0.012 * sin(ms * 0.05 + n) * (0.3 + pace);
  else {
    a.hull.position.y =
      0.09 * sin(ms * 0.0026 + n * 2) + 0.14 * pace + 0.05 * sin(ms * 0.017 + n) * pace;
    a.hull.rotation.z += 0.0022 * sin(ms * 0.002 + n);
  }
  const drifting = Math.abs(turn) > 0.125 && Math.abs(speed) > 13,
    braking = held & 2 && speed > 5;
  a.ribbon.update(
    p,
    race ? (drifting || braking ? 0.5 : 0) : speed > 3 ? 0.35 + pace * 0.4 : 0,
    ms,
  );
  exhaust(a, p, boosting, dt);
  return boosting;
}
function chase(p, dt, ms, boosting) {
  const own = rowOf(self),
    showing = frame.reset || own[12];
  // Circle the car before the start and after the finish.
  const wanted = showing ? 1 : frame.hold === WAITING && !calm.matches ? 0.5 : 0;
  orbit += (wanted - orbit) * (1 - Math.exp(-dt * 2.6));
  const swing = orbit * (showing ? ms * 0.00035 : 0.75 * sin(ms * 0.00035));
  const lag = angle((cameraYaw ?? p.yaw) - p.yaw) * Math.exp(-dt * 7);
  cameraYaw = p.yaw + Math.max(-0.3, Math.min(0.3, lag));
  const pace = Math.min(1, Math.abs(p.speed) / TOP_SPEED);
  shake *= Math.exp(-dt * 7);
  const jolt = calm.matches ? 0 : shake;
  const far = 8.4 + pace * 1.6,
    a = cameraYaw + swing;
  cam.position.set(
    p.x - far * sin(a) + jolt * sin(ms * 0.09),
    (race ? 3.9 : 4.3) + jolt * 0.6 * sin(ms * 0.13) - orbit * 0.7,
    p.z + far * cos(a),
  );
  const look = 3 * (1 - orbit);
  cam.lookAt(p.x + look * sin(p.yaw), 0.35, p.z - look * cos(p.yaw));
  const fov = baseFov + (calm.matches ? 0 : pace * 7 + (boosting ? 8 : 0));
  cam.fov += (fov - cam.fov) * (1 - Math.exp(-dt * 5));
  cam.updateProjectionMatrix();
  sun.position.set(p.x + sunward.x, sunward.y, p.z + sunward.z);
  sun.target.position.set(p.x, 0, p.z);
  if (race) {
    // Hide a beam while it passes between the camera and the car.
    for (const gate of world.gates) {
      const ahead = (gate.x - p.x) * sin(a) - (gate.z - p.z) * cos(a);
      gate.beam.visible = gate.face.visible =
        ahead > 1.5 || ahead < -13 || hypot(gate.x - p.x, gate.z - p.z) > 16;
    }
  }
}
// Compare predicted speed from one paint to the next. No brake is this sharp.
function impacts(p, dt, ms) {
  if (
    previousSpeed - p.speed > 42 * dt + 1.1 &&
    previousSpeed > 7 &&
    ms - crashed > 420 &&
    !frame.reset
  ) {
    crashed = ms;
    shake = 0.45;
    sound.play('crash');
    sparkle(p.x + 1.4 * sin(p.yaw), p.z - 1.4 * cos(p.yaw), 0.6, race ? 0xffc05a : 0xffffff, 14);
  }
  previousSpeed = p.speed;
  if (!race) return;
  const a = polar(p.x, p.z),
    [x, z] = course(a),
    [u, v] = course(a + 0.01);
  const along = sin(p.yaw) * (u - x) - cos(p.yaw) * (v - z);
  astray = along < 0 && p.speed > 4 && !frame.hold && !frame.reset ? astray + dt : 0;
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
  let player,
    boosting = false;
  for (const [n, a] of actors) {
    const p = a.motion.pose(ms),
      boost = animateActor(a, p, dt, ms, n);
    if (n === self) {
      player = p;
      boosting = boost;
    }
  }
  crystals.forEach((t, i) => {
    t.rotation.y = ms * 0.0015;
    t.children[0].position.y = 1.7 + sin(ms * 0.004 + i) * 0.2;
  });
  if (player) {
    chase(player, dt, ms, boosting);
    impacts(player, dt, ms);
    const throttle = frame.reset ? 0 : keys & 1;
    // Let players rev on the grid while the lights count down.
    const pace = frame.hold ? throttle * 0.2 : Math.abs(player.speed) / TOP_SPEED;
    if (socket.readyState === WebSocket.OPEN)
      sound.drive(race ? 'car' : 'boat', pace, throttle, boosting);
    if (ms - lastHUD >= 50 && displayed) {
      hud(player);
      lastHUD = ms;
      if (ms - arrival > 800 && socket.readyState === WebSocket.OPEN)
        setText('result', 'Waiting for the match…');
    }
  }
  world.update(ms, player?.x ?? 0, player?.z ?? 0, cam);
  particles.update(dt);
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
  sound.idle();
  inputs = new Inputs();
  clock = new RoomClock();
  for (const a of actors.values()) drop(a);
  actors.clear();
  rankKey = '';
  displayed = null;
  arrival = previousSpeed = astray = 0;
  previous = null;
  $('podium').hidden = $('flash').hidden = true;
  $('podium').replaceChildren();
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
    sound.idle();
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
addEventListener('keydown', sound.unlock);
addEventListener('pointerdown', sound.unlock);
sound.soundButton($('sound'));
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

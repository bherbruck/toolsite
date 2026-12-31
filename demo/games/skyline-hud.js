import * as T from './three.module.min.js';
import { RADIUS, RANGE } from './flight.js';
const { PI, sin, cos, atan2, round, abs } = Math;
const deg = 180 / PI;
const font = 'ui-monospace, "SFMono-Regular", Consolas, monospace';
const mint = '#a0ffe1',
  amber = '#ffce63';
function line(c, x, y, X, Y) {
  c.beginPath();
  c.moveTo(x, y);
  c.lineTo(X, Y);
  c.stroke();
}
function disk(c, x, y, r, fill) {
  c.beginPath();
  c.arc(x, y, r, 0, 2 * PI);
  if (fill) c.fill();
  else c.stroke();
}
function polygon(c, ...pairs) {
  c.beginPath();
  c.moveTo(pairs[0], pairs[1]);
  for (let i = 2; i < pairs.length; i += 2) c.lineTo(pairs[i], pairs[i + 1]);
  c.closePath();
  c.fill();
}
function label(c, s, x, y, size, color = mint, align = 'center') {
  c.fillStyle = color;
  c.font = '600 ' + size + 'px ' + font;
  c.textAlign = align;
  c.textBaseline = 'middle';
  c.fillText(s, x, y);
}
function metal(c, start, end, colors) {
  const g = c.createLinearGradient(0, start, 0, end);
  colors.forEach((color, i) => g.addColorStop(i / (colors.length - 1), color));
  return g;
}
// Cockpit mask is drawn once at each resolution, independently of telemetry.
function fascia(w, h, depth, ratio) {
  const plate = document.createElement('canvas');
  plate.width = w * ratio;
  plate.height = h * ratio;
  const c = plate.getContext('2d');
  c.scale(ratio, ratio);
  c.translate(w / 2, h);
  for (const side of [-1, 1]) {
    c.save();
    c.scale(side, 1);
    const edge = w * 0.5;
    for (const [width, color] of [
      [21, '#091420'],
      [16, '#414c55'],
      [13, '#182531'],
      [7, '#101a23'],
    ]) {
      c.lineWidth = width;
      c.strokeStyle = color;
      c.beginPath();
      c.moveTo(edge + 16, -h * 0.89);
      c.quadraticCurveTo(edge - 37, -h * 0.41, edge * 0.72, -depth * 0.43);
      c.stroke();
    }
    c.restore();
  }
  c.scale(depth / 165, depth / 165);
  const e = (w * 82.5) / depth;
  c.fillStyle = metal(c, -166, 0, ['#566575', '#172534', '#0b121a', '#18202c']);
  polygon(
    c,
    -e,
    0,
    -e,
    -80,
    -340,
    -129,
    -212,
    -132,
    -167,
    -165,
    167,
    -165,
    212,
    -132,
    340,
    -129,
    e,
    -80,
    e,
    0,
  );
  c.fillStyle = metal(c, -159, -100, ['#0c1117', '#253444', '#101b25']);
  polygon(
    c,
    -e,
    0,
    -e,
    -64,
    -340,
    -118,
    -212,
    -122,
    -165,
    -158,
    165,
    -158,
    212,
    -122,
    340,
    -118,
    e,
    -64,
    e,
    0,
  );
  for (const side of [-1, 1]) {
    c.save();
    c.scale(side, 1);
    c.fillStyle = '#060b0e';
    c.fillRect(93, -134, 94, 140);
    c.strokeStyle = '#425463';
    c.strokeRect(92, -135, 96, 141);
    for (let i = 0; i < 5; i++) {
      const x = 214 + i * 26;
      c.fillStyle = '#0a0f15';
      c.fillRect(x, -90, 18, 26);
      c.fillStyle = metal(c, -92, -66, ['#72818a', '#253241', '#131b21']);
      c.fillRect(x + 1, -89, 16, 20);
      c.fillStyle = i === 1 ? '#f4b047' : '#7fabc2';
      c.fillRect(x + 5, -86, 8, 2);
      c.fillStyle = '#060d12';
      c.fillRect(x, -53, 18, 23);
      c.fillStyle = '#38414c';
      c.fillRect(x + 1, -51, 16, 17);
    }
    for (const [x, y] of [
      [175, -143],
      [87, -143],
      [335, -105],
      [198, -52],
      [79, -15],
      [394, -56],
    ]) {
      c.fillStyle = '#05090e';
      disk(c, x, y, 4, true);
      c.fillStyle = '#545f68';
      disk(c, x, y - 1, 3, true);
      c.lineWidth = 1;
      c.strokeStyle = '#0a1018';
      line(c, x - 2, y - 2, x + 2, y);
    }
    c.restore();
  }
  label(c, 'POWER', -274, -101, 10, '#bcc6cf');
  label(c, 'SYSTEMS', 274, -101, 10, '#bcc6cf');
  c.lineWidth = 6;
  c.strokeStyle = '#03080c';
  disk(c, 0, -73, 69);
  c.lineWidth = 2;
  c.strokeStyle = '#566675';
  disk(c, 0, -73, 73);
  return plate;
}
function attitude(c, pitch, roll) {
  c.save();
  c.translate(0, -73);
  c.beginPath();
  c.arc(0, 0, 66, 0, 2 * PI);
  c.clip();
  c.save();
  c.rotate(-roll);
  c.translate(0, pitch * 98);
  c.fillStyle = '#2774a1';
  c.fillRect(-90, -250, 180, 250);
  c.fillStyle = '#925835';
  c.fillRect(-90, 0, 180, 250);
  c.lineWidth = 1.5;
  c.strokeStyle = '#e0eaea';
  line(c, -68, 0, 68, 0);
  for (let i = -8; i <= 8; i++)
    if (i) {
      const y = 17.1 * i;
      line(c, -14, y, 14, y);
      label(c, Math.abs(i * 10), -26, y, 9, '#fff');
    }
  c.restore();
  c.strokeStyle = '#ffdc65';
  c.lineWidth = 3;
  line(c, -50, 0, -14, 0);
  line(c, 14, 0, 50, 0);
  line(c, 0, -3, 0, 5);
  c.restore();
}
function radar(c, p, others, heading, x, y, r) {
  c.save();
  c.translate(x, y);
  c.fillStyle = '#061822df';
  disk(c, 0, 0, r, true);
  c.strokeStyle = '#679690';
  c.lineWidth = 1;
  disk(c, 0, 0, r);
  disk(c, 0, 0, r * 0.5);
  line(c, -r, 0, r, 0);
  line(c, 0, -r, 0, r);
  c.fillStyle = mint;
  polygon(c, 0, -6, 4, 4, 0, 2, -4, 4);
  c.rotate(-heading);
  const unit = r / RADIUS;
  c.strokeStyle = '#93d7f2';
  c.lineWidth = 2;
  line(c, -p.x * unit, (-800 - p.z) * unit, -p.x * unit, (800 - p.z) * unit);
  for (const j of others) {
    if (j.wait || j === p) continue;
    const x = j.x - p.x,
      z = j.z - p.z;
    const k = Math.min(unit, (r - 3) / Math.max(1, Math.hypot(x, z)));
    c.fillStyle = amber;
    disk(c, x * k, z * k, 3.5, true);
  }
  c.restore();
}
function tape(c, x, cy, v, step, name, sign) {
  c.save();
  c.translate(x, cy);
  c.fillStyle = '#05242e5c';
  c.fillRect(-32, -75, 64, 150);
  c.strokeStyle = mint;
  c.lineWidth = 1;
  label(c, name, 0, -88, 11);
  for (let i = Math.max(0, Math.floor(v / step) - 4); i <= v / step + 4; i++) {
    const offset = (v / step - i) * 20;
    if (Math.abs(offset) > 73 || Math.abs(offset) < 15) continue;
    line(c, sign * 23, offset, sign * 31, offset);
    if (i % 2 === 0) label(c, i * step, -4 * sign, offset, 11);
  }
  c.fillStyle = '#07202c';
  c.fillRect(-34, -13, 68, 26);
  c.strokeRect(-34, -13, 68, 26);
  label(c, round(v), 0, 1, 16);
  c.restore();
}
function compass(c, x, y, heading) {
  c.fillStyle = '#031c2899';
  c.fillRect(x - 128, y - 15, 256, 32);
  c.strokeStyle = mint;
  c.lineWidth = 1;
  for (let n = Math.floor(heading / 5) - 6; n <= heading / 5 + 6; n++) {
    const off = (n * 5 - heading) * 4;
    if (abs(off) < 24) continue;
    line(c, x + off, y + 10, x + off, y + 14);
    if (!(n % 2)) label(c, (n * 5 + 360) % 360, x + off, y - 2, 11);
  }
  c.fillStyle = '#062027';
  c.fillRect(x - 23, y - 15, 46, 32);
  c.strokeRect(x - 23, y - 15, 46, 32);
  label(c, String((round(heading) + 360) % 360).padStart(3, '0'), x, y, 15);
}
const direction = new T.Vector3(),
  up = new T.Vector3(),
  right = new T.Vector3(),
  rel = new T.Vector3(),
  screen = new T.Vector3(),
  inv = new T.Quaternion();
export function instruments(canvas) {
  const c = canvas.getContext('2d');
  let w, h, ratio, plate, depth, compact;
  function resize(width, height, dpr) {
    w = width;
    h = height;
    ratio = dpr;
    canvas.width = w * ratio;
    canvas.height = h * ratio;
    c.setTransform(ratio, 0, 0, ratio, 0, 0);
    compact = w < 770 || h < 480;
    depth = Math.min(h * 0.25, w * 0.19, 192);
    if (!compact) plate = fascia(w, h, depth, ratio);
  }
  function draw(player, states, cam, view, names, now) {
    const cx = w / 2,
      cy = h / 2,
      p = player;
    const q = inv.fromArray(p.q);
    direction.set(0, 0, -1).applyQuaternion(q);
    up.set(0, 1, 0).applyQuaternion(q);
    right.set(1, 0, 0).applyQuaternion(q);
    const pitch = Math.asin(T.MathUtils.clamp(direction.y, -1, 1)),
      bank = atan2(-right.y, up.y);
    const heading = atan2(direction.x, -direction.z);
    const alt = round(p.y * 3.28084),
      speed = round(p.speed * 1.94384);
    c.clearRect(0, 0, w, h);
    const y = h < 460 && w >= 505 ? 23 : compact && w < 570 ? 69 : 36;
    compass(c, cx, y, heading * deg);
    const focal = cy / Math.tan(cam.fov / (2 * deg));
    c.save();
    c.translate(cx, cy);
    c.rotate(-bank);
    c.lineWidth = 1.4;
    c.strokeStyle = '#caffef';
    c.shadowColor = '#082c39';
    c.shadowBlur = 2;
    const half = compact ? 47 : 85;
    for (let i = -90; i <= 90; i += 5) {
      const offset = (pitch - i / deg) * focal;
      if (abs(offset) > Math.min(h * (h < 355 ? 0.12 : 0.18), 135)) continue;
      c.setLineDash(i < 0 ? [5, 4] : []);
      const end = i === 0 ? half + 24 : i % 10 === 0 ? half : half * 0.74;
      for (const s of [-1, 1]) {
        line(c, s * 28, offset, s * end, offset);
        if (i % 10 === 0 && !compact) label(c, i, s * (end + 18), offset, 11);
      }
    }
    c.restore();
    let locked = false;
    for (const j of states) {
      if (j === p || j.wait) continue;
      rel.set(j.x - p.x, j.y - p.y, j.z - p.z);
      const d = rel.length(),
        fwd = rel.dot(direction);
      const hit = fwd > 0 && fwd <= RANGE && d * d - fwd * fwd <= (6 + 0.032 * fwd) ** 2 && !j.shield;
      locked ||= hit;
      screen.set(j.x, j.y, j.z).project(cam);
      c.save();
      c.shadowColor = '#071422';
      c.shadowBlur = 2;
      c.lineWidth = 2;
      c.strokeStyle = c.fillStyle = j.shield ? '#9ce1ff' : amber;
      if (fwd < 0 || abs(screen.x) > 0.93 || abs(screen.y) > 0.8) {
        const a = atan2(-rel.dot(up), rel.dot(right));
        c.translate(cx + cos(a) * w * 0.33, cy + sin(a) * h * 0.26);
        c.rotate(a);
        polygon(c, 9, 0, -6, -6, -3, 0, -6, 6);
      } else {
        const x = (1 + screen.x) * cx,
          y = (1 - screen.y) * cy;
        c.strokeRect(x - 13, y - 13, 26, 26);
        label(c, names[j.slot].toUpperCase() + '  ' + round(d) + ' M', x, y - 29, 11, 'white');
        c.fillRect(x - 19, y - 21, 0.38 * j.hp, 3);
      }
      c.restore();
    }
    c.lineWidth = 1.6;
    c.strokeStyle = locked ? amber : mint;
    c.shadowColor = '#022123';
    c.shadowBlur = 2;
    disk(c, cx, cy, 18);
    disk(c, cx, cy, 2);
    for (const s of [-1, 1]) line(c, cx + s * 14, cy, cx + s * 24, cy);
    c.shadowBlur = 0;
    if (!compact) {
      const disp = Math.min(w * 0.26, 290);
      tape(c, cx - disp, cy, speed, 10, 'KTS', 1);
      tape(c, cx + disp, cy, alt, 100, 'ALT FT', -1);
    } else {
      c.fillStyle = '#031c28af';
      // Keep speeds and altitudes above the rudder buttons in short landscape views.
      const readoutY = h < 350 ? Math.max(76, h - 180) : cy;
      c.fillRect(6, readoutY - 13, 83, 26);
      c.fillRect(w - 89, readoutY - 13, 83, 26);
      label(c, speed + ' KT', 48, readoutY, 13, 'white');
      label(c, alt + ' FT', w - 48, readoutY, 13, 'white');
    }
    if (view === 0 && !compact) {
      c.drawImage(plate, 0, 0, w, h);
      c.save();
      c.translate(cx, h);
      c.scale(depth / 165, depth / 165);
      attitude(c, pitch, bank);
      radar(c, p, states, heading, 140, -74, 41);
      label(c, 'TAC', 140, -22, 10);
      for (const [i, value] of [
        'THR  ' + round(p.throttle * 100) + '%',
        'G  ' + p.load.toFixed(1),
        'VS  ' + round(p.vs * 196.85),
        'HP  ' + p.hp + '%',
      ].entries()) {
        label(c, value, -140, -111 + 24 * i, 12, i === 3 && p.hp < 50 ? amber : mint);
      }
      c.restore();
    } else {
      const short = h < 355;
      radar(c, p, states, heading, cx, h - (short ? 63 : 91), short ? 24 : compact ? 32 : 45);
      if (compact && w < 570 && view === 0 && h >= 525) {
        c.save();
        c.translate(cx, h - 137);
        c.scale(0.52, 0.52);
        attitude(c, pitch, bank);
        c.restore();
      }
      if (w < 416) {
        c.fillStyle = '#0a1c2cd9';
        c.fillRect(cx - 34, h - 49, 68, 41);
        label(c, 'THR ' + round(100 * p.throttle) + '%', cx, h - 36, 11);
        label(c, round(p.vs * 196.85) + ' FPM', cx, h - 20, 11);
      } else {
        c.fillStyle = '#0a1c2cd9';
        c.fillRect(cx - 71, h - 34, 142, 27);
        label(c, 'THR ' + round(100 * p.throttle) + '%  ' + round(p.vs * 196.85) + ' FPM', cx, h - 20, 11);
      }
    }
    if (p.hit) {
      c.lineWidth = 12;
      c.strokeStyle = '#fa512188';
      c.strokeRect(0, 0, w, h);
    }
  }
  return { draw, resize };
}

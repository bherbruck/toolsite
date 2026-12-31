import * as T from './three.module.min.js';
export const palette = ['#f4502f', '#2f9df0', '#f7b71d', '#9a5cf0', '#12b886', '#f0629c'];
const dark = 0x162230,
  cream = 0xfff6dd;
const solid = (color, roughness = 0.45, metalness = 0.05) =>
  new T.MeshStandardMaterial({ color, roughness, metalness });
const shared = {
  dark: solid(dark, 0.7),
  cream: solid(cream),
  glass: solid(0x1b3246, 0.12, 0.4),
  rubber: solid(0x1b1e24, 0.95),
  rim: solid(0xd5dde5, 0.3, 0.6),
  lamp: new T.MeshBasicMaterial({ color: 0xfff3c4 }),
  brake: new T.MeshBasicMaterial({ color: 0xff2a1a }),
  shadow: new T.MeshBasicMaterial({
    color: 0x0a1728,
    transparent: true,
    opacity: 0.25,
    depthWrite: false,
  }),
};
function add(parent, geo, material, x = 0, y = 0, z = 0) {
  const m = new T.Mesh(geo, material);
  m.position.set(x, y, z);
  m.castShadow = true;
  parent.add(m);
  return m;
}
const cube = new T.BoxGeometry();
function box(parent, material, x, y, z, w, h, d) {
  const m = add(parent, cube, material, x, y, z);
  m.scale.set(w, h, d);
  return m;
}
// Extrude a side view, given as [forward, up] points, across the vehicle's width.
function profile(points, width, bevel) {
  const shape = new T.Shape();
  points.forEach(([z, y], i) => (i ? shape.lineTo(z, y) : shape.moveTo(z, y)));
  const geo = new T.ExtrudeGeometry(shape, {
    depth: width - bevel * 2,
    bevelSize: bevel,
    bevelThickness: bevel,
    bevelSegments: 3,
  });
  geo.translate(0, 0, bevel - width / 2);
  // Shape x becomes forward (-z) and the extrusion runs across x.
  geo.rotateY(Math.PI / 2);
  return geo;
}
const bodyGeo = profile(
  [
    [-1.42, 0.38],
    [-1.46, 0.72],
    [-1.28, 0.93],
    [-0.3, 0.98],
    [0.55, 0.92],
    [1.24, 0.72],
    [1.46, 0.52],
    [1.44, 0.34],
  ],
  1.66,
  0.13,
);
const cabinGeo = profile(
  [
    [-1.12, 0.92],
    [-0.86, 1.36],
    [0.02, 1.4],
    [0.72, 0.92],
  ],
  1.36,
  0.09,
);
const roofGeo = profile(
  [
    [-0.84, 1.38],
    [-0.8, 1.47],
    [-0.02, 1.49],
    [0.08, 1.4],
  ],
  1.3,
  0.05,
);
const archGeo = new T.CylinderGeometry(0.44, 0.44, 0.16, 18);
const tireGeo = new T.CylinderGeometry(0.36, 0.36, 0.3, 20);
const rimGeo = new T.CylinderGeometry(0.21, 0.21, 0.32, 6);
for (const geo of [archGeo, tireGeo, rimGeo]) geo.rotateZ(Math.PI / 2);
const blobGeo = new T.CircleGeometry(1, 24);

function number(slot) {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 128;
  const g = canvas.getContext('2d');
  g.fillStyle = '#fff6dd';
  g.beginPath();
  g.arc(64, 64, 60, 0, 7);
  g.fill();
  g.fillStyle = '#162230';
  g.font = '900 italic 92px Inter, system-ui, sans-serif';
  g.textAlign = 'center';
  g.fillText([7, 23, 88, 42, 11, 64][slot], 60, 97, 104);
  const map = new T.CanvasTexture(canvas);
  map.colorSpace = T.SRGBColorSpace;
  return new T.MeshStandardMaterial({
    map,
    transparent: true,
    roughness: 0.5,
    polygonOffset: true,
    polygonOffsetFactor: -2,
  });
}
function car(slot) {
  const hull = new T.Group(),
    paint = solid(palette[slot], 0.28, 0.12),
    wheels = [];
  add(hull, bodyGeo, paint);
  add(hull, cabinGeo, shared.glass);
  add(hull, roofGeo, paint);
  box(hull, shared.dark, 0, 0.36, 0, 1.56, 0.2, 2.7);
  box(hull, shared.dark, 0, 0.44, -1.44, 1.3, 0.2, 0.14);
  // Racing stripe, front splitter, mirrors and a tall rear wing.
  box(hull, shared.cream, 0.32, 0.985, -0.35, 0.2, 0.03, 0.55).rotation.x = -0.07;
  box(hull, shared.cream, -0.32, 0.985, -0.35, 0.2, 0.03, 0.55).rotation.x = -0.07;
  box(hull, shared.cream, 0, 0.3, -1.5, 1.6, 0.05, 0.24);
  for (const s of [-1, 1]) {
    box(hull, shared.dark, s * 0.55, 1.12, 1.22, 0.08, 0.4, 0.24);
    box(hull, paint, s * 0.94, 1.02, -0.42, 0.2, 0.13, 0.12);
    box(hull, shared.lamp, s * 0.56, 0.63, -1.42, 0.36, 0.17, 0.12);
    box(hull, shared.brake, s * 0.56, 0.74, 1.47, 0.4, 0.13, 0.06);
    box(hull, shared.cream, s * 0.835, 0.6, 0.05, 0.03, 0.09, 1.0);
    for (const z of [-0.93, 0.93]) {
      add(hull, archGeo, shared.dark, s * 0.78, 0.42, z);
      const wheel = new T.Group();
      wheel.position.set(s * 0.82, 0.36, z);
      wheel.rotation.order = 'YXZ';
      add(wheel, tireGeo, shared.rubber);
      add(wheel, rimGeo, shared.rim);
      hull.add(wheel);
      wheels.push(wheel);
    }
  }
  box(hull, shared.dark, 0, 1.34, 1.26, 1.66, 0.06, 0.42);
  for (const s of [-1, 1]) box(hull, paint, s * 0.84, 1.34, 1.26, 0.04, 0.22, 0.46);
  const badge = number(slot);
  const top = add(hull, new T.PlaneGeometry(0.78, 0.78), badge, 0, 1.51, 0.38);
  top.rotation.x = -Math.PI / 2;
  top.castShadow = false;
  for (const s of [-1, 1]) {
    const side = add(hull, new T.PlaneGeometry(0.5, 0.5), badge, s * 0.845, 0.66, 0.05);
    side.rotation.y = (s * Math.PI) / 2;
    side.castShadow = false;
  }
  return { hull, wheels };
}

// Loft a hull through cross sections: [forward, half beam at deck, half beam at chine, keel depth, deck height].
function boatHull() {
  const sections = [
    [-1.75, 0.82, 0.72, -0.12, 0.62],
    [-0.8, 0.94, 0.78, -0.2, 0.64],
    [0.3, 0.92, 0.7, -0.22, 0.7],
    [1.2, 0.66, 0.42, -0.12, 0.8],
    [1.95, 0.28, 0.12, 0.16, 0.9],
    [2.3, 0.02, 0.01, 0.62, 0.96],
  ];
  const rings = sections.map(([f, deck, chine, keel, top]) => [
    [-deck, top, -f],
    [-chine, 0.12, -f],
    [0, keel, -f],
    [chine, 0.12, -f],
    [deck, top, -f],
  ]);
  const points = [];
  const quad = (a, b, c, d) => points.push(...a, ...b, ...c, ...a, ...c, ...d);
  for (let i = 1; i < rings.length; i++)
    for (let k = 0; k < 5; k++)
      quad(rings[i - 1][k], rings[i - 1][(k + 1) % 5], rings[i][(k + 1) % 5], rings[i][k]);
  const [a, b, c, d, e] = rings[0];
  points.push(...a, ...c, ...b, ...a, ...d, ...c, ...a, ...e, ...d);
  const geo = new T.BufferGeometry();
  geo.setAttribute('position', new T.Float32BufferAttribute(points, 3));
  geo.computeVertexNormals();
  return geo;
}
const hullGeo = boatHull();
const windshieldGeo = profile(
  [
    [0.05, 0.7],
    [-0.2, 1.22],
    [-0.14, 1.24],
    [0.62, 0.76],
  ],
  1.2,
  0.04,
);
function boat(slot) {
  const hull = new T.Group(),
    paint = solid(palette[slot], 0.25, 0.1);
  paint.side = T.DoubleSide;
  paint.flatShading = true;
  add(hull, hullGeo, paint);
  // Cockpit, seats, windshield and twin outboard motors.
  box(hull, shared.cream, 0, 0.67, 0.5, 1.36, 0.08, 2.0);
  box(hull, shared.dark, 0, 0.69, 0.55, 1.06, 0.09, 1.4);
  for (const s of [-1, 1]) {
    box(hull, shared.cream, s * 0.28, 0.84, 0.55, 0.42, 0.26, 0.42);
    box(hull, shared.cream, s * 0.28, 1.04, 0.76, 0.42, 0.5, 0.12);
    box(hull, shared.dark, s * 0.38, 0.62, 1.86, 0.36, 0.72, 0.36);
    box(hull, paint, s * 0.38, 1.02, 1.86, 0.4, 0.22, 0.44);
    box(hull, shared.cream, s * 0.8, 0.52, 0.55, 0.3, 0.07, 1.8).rotation.z = s * -0.05;
  }
  add(hull, windshieldGeo, shared.glass);
  box(hull, shared.cream, 0, 0.83, -1.1, 0.16, 0.04, 1.1).rotation.x = 0.1;
  const badge = add(hull, new T.PlaneGeometry(0.62, 0.62), number(slot), 0, 0.82, -0.95);
  badge.rotation.x = -Math.PI / 2 + 0.12;
  badge.castShadow = false;
  return { hull, wheels: [] };
}
export function vehicle(race, slot) {
  const obj = new T.Group(),
    { hull, wheels } = race ? car(slot) : boat(slot);
  obj.add(hull);
  obj.scale.setScalar(race ? 1.12 : 1.15);
  const shadow = new T.Mesh(blobGeo, shared.shadow);
  shadow.rotation.x = -Math.PI / 2;
  shadow.position.y = 0.03;
  shadow.scale.set(1.05, race ? 1.7 : 2.1, 1);
  if (race) obj.add(shadow);
  return { obj, hull, wheels };
}

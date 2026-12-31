// Right-handed world in metres. A single draw for static airfield geometry and
// one for each aircraft, irrespective of the number of individual parts.
import * as T from './three.module.min.js';
import { RADIUS } from './flight.js';
const { abs, cos, sin, PI } = Math;
let seed = 360;
function random() {
  seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
  return seed / 4294967296;
}
function mesh(parent, geometry, material) {
  const m = new T.Mesh(geometry, material);
  parent.add(m);
  return m;
}
const cube = new T.BoxGeometry();
function batch() {
  const vertices = [],
    colors = [],
    transform = new T.Matrix4(),
    point = new T.Vector3(),
    tint = new T.Color();
  function part(geo, c, x, y, z, w, h, d, rx = 0, ry = 0, rz = 0) {
    transform
      .makeRotationFromEuler(new T.Euler(rx, ry, rz))
      .scale(new T.Vector3(w, h, d))
      .setPosition(x, y, z);
    tint.set(c);
    const pos = geo.attributes.position,
      ix = geo.index;
    for (let i = 0; i < (ix?.count ?? pos.count); i++) {
      point.fromBufferAttribute(pos, ix ? ix.getX(i) : i).applyMatrix4(transform);
      vertices.push(point.x, point.y, point.z);
      colors.push(tint.r, tint.g, tint.b);
    }
  }
  return {
    part,
    box: (...args) => part(cube, ...args),
    build(parent) {
      const g = new T.BufferGeometry();
      g.setAttribute('position', new T.Float32BufferAttribute(vertices, 3));
      g.setAttribute('color', new T.Float32BufferAttribute(colors, 3));
      g.computeVertexNormals();
      return mesh(parent, g, new T.MeshLambertMaterial({ vertexColors: true, side: T.DoubleSide }));
    },
  };
}
function canvasMap(w, h, draw) {
  const c = document.createElement('canvas');
  c.width = w;
  c.height = h;
  draw(c.getContext('2d'), w, h);
  const map = new T.CanvasTexture(c);
  map.colorSpace = T.SRGBColorSpace;
  map.anisotropy = 4;
  return map;
}
function airfield(scene) {
  // North/south strip with threshold piano keys, aiming points, taxiway and edge lights.
  const pavement = canvasMap(512, 4096, (ctx, w, h) => {
    ctx.fillStyle = '#40444a';
    ctx.fillRect(0, 0, w, h);
    for (let i = 0; i < 15000; i++) {
      ctx.fillStyle = random() < 0.5 ? '#00000013' : '#ffffff0a';
      ctx.fillRect(random() * w, random() * h, 2 + random() * 8, random() * 28);
    }
    ctx.fillStyle = '#fff9e5';
    for (let end = 0; end < 2; end++) {
      ctx.save();
      if (end) {
        ctx.translate(w, h);
        ctx.rotate(PI);
      }
      for (const s of [-1, 1]) {
        ctx.fillRect(w / 2 + 234 * s, 0, 5, h / 2);
        for (let n = 0; n < 6; n++) ctx.fillRect(w / 2 + s * (38 + n * 32) - 10, 32, 20, 88);
        ctx.fillRect(w / 2 + s * 120 - 20, 740, 40, 120);
        for (const v of [470, 1090, 1440]) ctx.fillRect(w / 2 + s * 166 - 10, v, 20, 54);
      }
      ctx.save();
      ctx.scale(1, 1.5);
      ctx.font = '900 96px monospace';
      ctx.textAlign = 'center';
      ctx.fillText(end ? '18' : '36', 256, 190);
      ctx.restore();
      for (let y = 360; y < 2048; y += 146) ctx.fillRect(252, y, 8, 85);
      ctx.restore();
    }
  });
  const asphalt = mesh(scene, new T.PlaneGeometry(70, 1600), new T.MeshBasicMaterial({ map: pavement }));
  asphalt.rotation.x = -PI / 2;
  asphalt.position.y = 0.12;
  const { box, part, build } = batch();
  const green = 0x718352,
    stone = 0x949083,
    white = 0xf3f1d6;
  for (const [width, length, col, y] of [
    [365, 1900, 0x4ca499, -2.5],
    [280, 1850, 0xd4c296, -1.6],
    [233, 1800, green, -1],
  ]) {
    box(col, 52, y, 0, width, 2, length);
  }
  box(stone, 102, -0.23, 0, 26, 0.6, 1590);
  box(stone, 172, -0.23, -70, 120, 0.6, 620);
  for (let z = -780; z <= 780; z += 260) box(stone, 69, -0.33, z, 70, 0.8, 20);
  for (let z = -800; z <= 800; z += 50) {
    for (const s of [-1, 1]) box(white, s * 36, 0.26, z, 1, 0.55, 1);
  }
  for (let i = 0; i < 7; i++) {
    const z = 70 * i - 300;
    box(0xbab7ae, 196, 5, z, 56, 10, 48);
    box(0x536677, 165, 5, z, 6, 10, 43);
    box(0x334660, 164, 5, z, 7, 9, 38);
    box(0xe1e1d6, 194, 10, z, 60, 2, 50);
    box(0xe9aa44, 135, 0.25, z, 42, 0.1, 1);
  }
  const tower = new T.CylinderGeometry(0.85, 1, 1, 8);
  part(tower, 0xcfcac0, 151, 17, 203, 6, 34, 6);
  part(tower, 0x233e50, 151, 35, 203, 12, 6, 12);
  part(tower, white, 151, 39, 203, 13, 2, 13);
  box(0xd44627, 151, 45, 203, 0.6, 12, 0.6);
  build(scene);
}
function mountains(scene) {
  const N = 352,
    rings = 32,
    v = [],
    ix = [],
    c = [],
    tint = new T.Color();
  for (let j = 0; j <= rings; j++)
    for (let i = 0; i < N; i++) {
      const a = (i * PI * 2) / N,
        r = RADIUS * 1.22 + 650 * sin(a * 5) + j * 285;
      const ridge =
        0.22 * sin(5 * a + 0.2 * j) +
        0.17 * cos(13 * a - 0.32 * j) +
        0.14 * sin(21 * a - j * 0.5) +
        0.16 * sin(2 * a + 0.4) +
        0.1 * cos(42 * a + j * 0.09) +
        0.05 * sin(96 * a + j * 0.24);
      const h = Math.max(
        -120,
        (0.3 + ridge) * Math.min(1, j * 0.27) * Math.min(2800, 480 + j * 84) + random() * (105 + 4 * j) - 118,
      );
      v.push(r * sin(a), h, r * cos(a));
      tint
        .set(h > 1100 + random() * 290 ? 0xe0edf2 : h > 540 ? 0x485668 : h > 75 ? 0x28473f : 0x627855)
        .multiplyScalar(0.82 + 0.25 * random());
      c.push(...tint.toArray());
      if (j < rings) {
        const k = i + j * N,
          l = j * N + ((i + 1) % N);
        ix.push(k, k + N, l, l, k + N, l + N);
      }
    }
  const geo = new T.BufferGeometry();
  geo.setIndex(ix);
  geo.setAttribute('position', new T.Float32BufferAttribute(v, 3));
  geo.setAttribute('color', new T.Float32BufferAttribute(c, 3));
  geo.computeVertexNormals();
  mesh(
    scene,
    geo,
    new T.MeshStandardMaterial({ vertexColors: true, side: T.DoubleSide, flatShading: true, roughness: 1 }),
  );
}
// Low sand and forest islands give the water scale. Nothing here is solid, so
// they stay below the height at which an aircraft has already hit the sea.
function islands(scene) {
  const { part, box, build } = batch(),
    disc = new T.CylinderGeometry(0.92, 1, 1, 18),
    tree = new T.ConeGeometry(1, 1, 5);
  for (let i = 0; i < 26; i++) {
    const a = i * 2.4 + random(),
      r = 700 + 2350 * Math.sqrt((i + 0.5) / 26),
      x = r * sin(a),
      z = r * cos(a);
    if (abs(x) < 420 && abs(z) < 2500) continue;
    const size = 45 + 150 * random() * random();
    for (let k = 0; k < 3; k++) {
      const s = size * (1 - 0.25 * k),
        u = x + (random() - 0.5) * size * 1.3,
        w = z + (random() - 0.5) * size * 1.3,
        turn = random() * 6;
      part(disc, 0x5fb9a8, u, -0.9, w, s * 1.45, 1, s * 1.1, 0, turn);
      part(disc, 0xe3cf9c, u, -0.4, w, s * 1.12, 1, s * 0.85, 0, turn);
      part(disc, 0x5c7c48, u, 0.1, w, s * 0.9, 1, s * 0.66, 0, turn);
      for (let n = 0; n < s / 5; n++) {
        const b = random() * 7,
          d = s * 0.6 * Math.sqrt(random()),
          h = 5 + random() * 7;
        part(tree, n % 3 ? 0x2f5a3c : 0x3f6f45, u + d * sin(b), h / 2, w + d * cos(b), h * 0.42, h, h * 0.42);
      }
    }
  }
  // A few ships under way, with their wakes.
  for (const [x, z, turn, tint] of [
    [-950, 600, 0.6, 0xb8402c],
    [1250, -900, 2.2, 0x2f5d86],
    [-1500, -1500, 1.1, 0x4c5a62],
    [900, 2100, -0.5, 0xb8402c],
  ]) {
    const at = (f, y, w, h, d, c) => box(c, x - f * sin(turn), y, z - f * cos(turn), w, h, d, 0, turn);
    at(0, 3, 17, 8, 105, tint);
    at(-38, 13, 15, 14, 14, 0xf0efe6);
    for (let k = 0; k < 5; k++)
      at(-18 + k * 15, 10, 14, 7, 12, [0xd98d3a, 0x3f7f9c, 0xc9c5b5, 0x9c4438, 0x5b8a5a][k]);
    at(-120, 0.05, 13, 0.1, 140, 0xcfe6e6);
  }
  build(scene);
}
// Soft cloud banks to fly through. They fade out near the camera.
function clouds(scene) {
  const puff = canvasMap(128, 128, (c) => {
    for (let i = 0; i < 26; i++) {
      const a = random() * 7,
        d = 34 * random(),
        x = 64 + d * cos(a),
        y = 66 + d * 0.7 * sin(a),
        r = 12 + 15 * random();
      const g = c.createRadialGradient(x, y, 0, x, y, r);
      g.addColorStop(0, '#ffffff66');
      g.addColorStop(1, '#ffffff00');
      c.fillStyle = g;
      c.fillRect(0, 0, 128, 128);
    }
  });
  const count = 34 * 9,
    geo = new T.InstancedBufferGeometry(),
    spots = [],
    quad = new T.PlaneGeometry(1, 1);
  geo.index = quad.index;
  geo.attributes.position = quad.attributes.position;
  geo.attributes.uv = quad.attributes.uv;
  for (let i = 0; i < 34; i++) {
    const a = random() * 7,
      r = 600 + 4300 * Math.sqrt(random()),
      y = 640 + 620 * random();
    for (let k = 0; k < 9; k++)
      spots.push(
        r * sin(a) + (random() - 0.5) * 420,
        y + (random() - 0.4) * 70,
        r * cos(a) + (random() - 0.5) * 420,
        110 + 170 * random(),
      );
  }
  geo.setAttribute('spot', new T.InstancedBufferAttribute(new Float32Array(spots), 4));
  geo.instanceCount = count;
  const m = mesh(
    scene,
    geo,
    new T.ShaderMaterial({
      transparent: true,
      depthWrite: false,
      uniforms: { map: { value: puff } },
      vertexShader: `attribute vec4 spot; varying vec2 at; varying float fade; varying float lift;
   void main(){ at=uv; lift=uv.y; vec4 p=viewMatrix*vec4(spot.xyz,1.); float d=length(p.xyz);
     fade=smoothstep(40.,260.,d)*(1.-smoothstep(3800.,6500.,d));
     // Hold each puff level with the horizon while the aircraft rolls.
     vec3 up=normalize((viewMatrix*vec4(0.,1.,0.,0.)).xyz), side=normalize(cross(up,normalize(-p.xyz))); up=cross(normalize(-p.xyz),side);
     p.xyz+=(side*position.x*1.7+up*position.y)*spot.w; gl_Position=projectionMatrix*p; }`,
      fragmentShader: `varying vec2 at; varying float fade; varying float lift; uniform sampler2D map;
   void main(){ float a=texture2D(map,at).a*fade*.85; if(a<.01)discard;
     gl_FragColor=vec4(mix(vec3(.68,.77,.86),vec3(1.,.98,.94),smoothstep(.25,.7,lift)),a); }`,
    }),
  );
  m.frustumCulled = false;
  m.renderOrder = 3;
}
export function buildWorld(scene) {
  scene.fog = new T.FogExp2(0xc0d8e1, 0.000148);
  scene.add(new T.HemisphereLight(0xe9f2ff, 0x8aa4b1, 1.68));
  const sun = new T.DirectionalLight(0xffedd1, 2.05);
  sun.position.set(-0.58, 0.32, -0.76).normalize();
  scene.add(sun);
  const data = new Uint8Array(256 * 256 * 4);
  for (let i = 0; i < data.length; i++) data[i] = random() * 256;
  const noise = new T.DataTexture(data, 256, 256);
  noise.wrapS = noise.wrapT = T.RepeatWrapping;
  noise.magFilter = T.LinearFilter;
  noise.minFilter = T.LinearMipmapLinearFilter;
  noise.generateMipmaps = true;
  noise.needsUpdate = true;
  // One background pass. Intersect a plane in view space to avoid horizon
  // cracks and preserve the sun reflection while the aircraft rolls.
  const sky = mesh(
    scene,
    new T.SphereGeometry(24000, 24, 16),
    new T.ShaderMaterial({
      side: T.BackSide,
      depthWrite: false,
      uniforms: { lightDir: { value: sun.position }, grain: { value: noise }, clock: { value: 0 } },
      vertexShader: `varying vec3 ray;
   void main(){ ray=position; gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.); }`,
      fragmentShader: `varying vec3 ray;
   uniform vec3 lightDir;
   uniform float clock;
   uniform sampler2D grain;
   void main(){
     vec3 r=normalize(ray);
     float s=max(0.,dot(lightDir,r));
     vec3 haze=vec3(.76,.86,.9)+vec3(.29,.12,.01)*pow(s,6.);
     vec3 col=mix(haze,vec3(.08,.31,.57),pow(smoothstep(.0,.88,r.y),.39));
     if(r.y>0.){
       vec2 uv=r.xz/(r.y+.015)*.022;
       float n=texture2D(grain,uv).r*.53+texture2D(grain,uv*2.3).g*.26+texture2D(grain,uv*5.7).a*.14+texture2D(grain,uv*13.).b*.07;
       col=mix(col,vec3(1.,.975,.93),.65*smoothstep(.55,.78,n)*smoothstep(.05,.32,r.y));
       col+=vec3(1.,.83,.55)*(.25*pow(s,40.)+.52*pow(s,320.)+smoothstep(.99970,.99988,s));
     } else {
       float dist=max(1.,cameraPosition.y+1.8)/max(-r.y,.00001);
       vec2 p=(cameraPosition.xz+dist*r.xz);
       vec2 t=clock*vec2(.0008,.0017);
       vec3 wave=texture2D(grain,p*vec2(.003,.008)+t).rgb+texture2D(grain,p*vec2(.00032,.001)-t).rgb;
       vec3 normal=normalize(vec3((wave.r-1.)*.19,1.,(wave.g-1.)*.24));
       float spec=max(0.,dot(reflect(r,normal),lightDir));
       float shallow=1.-smoothstep(.0,800.,length(max(abs(p-vec2(52.,0.))-vec2(90.,870.),vec2(0.)))+wave.b*135.);
       col=mix(vec3(.028,.245,.36),vec3(.02,.67,.66),shallow);
       col+=vec3(.012,.067,.07)*(wave.b-1.);
       col=mix(col,haze,.34*pow(1.+r.y,4.));
       col+=vec3(1.,.83,.59)*(.35*pow(spec,32.)+1.4*pow(spec,320.));
       col=mix(col,haze,smoothstep(4300.,16800.,dist));
     }
     gl_FragColor=vec4(col,1.);
   }`,
    }),
  );
  sky.renderOrder = 2;
  sky.frustumCulled = false;
  mountains(scene);
  airfield(scene);
  islands(scene);
  clouds(scene);
  return (camera, seconds) => {
    sky.position.copy(camera.position);
    sky.material.uniforms.clock.value = seconds;
  };
}
function loft(rings) {
  const v = [],
    ix = [],
    n = 12;
  rings.forEach(([z, y, rx, ry], i) => {
    for (let j = 0; j < n; j++) {
      const a = (j * 2 * PI) / n;
      v.push(cos(a) * rx, y + ry * sin(a), z);
      if (i) {
        const k = i * n + j,
          l = i * n + ((j + 1) % n);
        ix.push(k, l, l - n, k, l - n, k - n);
      }
    }
  });
  const geo = new T.BufferGeometry();
  geo.setIndex(ix);
  geo.setAttribute('position', new T.Float32BufferAttribute(v, 3));
  return geo;
}
function foil(outline) {
  const shape = new T.Shape(outline.map(([x, z]) => new T.Vector2(x, -z)));
  const g = new T.ExtrudeGeometry(shape, { depth: 0.12, bevelEnabled: false });
  g.rotateX(-PI / 2);
  return g;
}
const wing = foil([
  [0.75, -3],
  [2.2, -1.65],
  [5.65, 2.05],
  [5.65, 3.14],
  [0.9, 2.14],
]);
const tail = foil([
  [0.65, 3.4],
  [2.95, 5.2],
  [2.91, 6.07],
  [0.44, 5.42],
]);
const fin = foil([
  [0, 2.1],
  [2.2, 4.18],
  [2.2, 5.23],
  [0, 5.65],
]);
const engine = new T.CylinderGeometry(0.55, 0.65, 1, 14);
engine.rotateX(PI / 2);
const body = loft([
  [-8, 0, 0.02, 0.02],
  [-6, 0.09, 0.47, 0.52],
  [-3.5, 0.19, 0.74, 0.78],
  [-0.6, 0, 1.45, 0.94],
  [2.2, 0.06, 1.44, 0.74],
  [5, 0.1, 1.16, 0.55],
]);
const glass = loft([
  [-5, 0.53, 0.18, 0.18],
  [-3.8, 0.88, 0.55, 0.59],
  [-2.75, 0.91, 0.58, 0.61],
  [-0.3, 0.64, 0.48, 0.25],
]);
const accents = [0xff6518, 0x40adff, 0xffc700, 0xe0502a, 0x24ce9f, 0x673678, 0xce2834];
const shadowMap = canvasMap(64, 64, (c) => {
  const g = c.createRadialGradient(32, 32, 0, 32, 32, 31);
  g.addColorStop(0, '#000a');
  g.addColorStop(1, '#0000');
  c.fillStyle = g;
  c.fillRect(0, 0, 64, 64);
});
export function makePlane(scene, slot) {
  const group = new T.Group(),
    { part, box, build } = batch(),
    c = accents[slot],
    dark = 0x26333d;
  scene.add(group);
  part(body, 0x83929d, 0, 0, 0, 1, 1, 1);
  part(glass, 0x193342, 0, 0, 0, 1, 1, 1);
  const gear = batch();
  for (const s of [-1, 1]) {
    part(wing, 0x8596a5, 0, 0, 0, s, 1, 1);
    part(tail, 0x626f7b, 0, 0, 0, s, 1, 1);
    part(fin, dark, s * 0.91, 0.43, 0, s, 1, 1, 0, 0, s * 1.24);
    box(c, s * 1.59, 2.37, 4.65, 0.16, 0.25, 1.02, 0, 0, -s * 0.34);
    box(dark, s * 5.62, 0.09, 2.51, 0.17, 0.18, 2.45);
    box(c, s * 5.25, 0.09, 2.4, 0.39, 0.15, 1.25);
    box(0xb2bfc5, s * 3.6, -0.25, 2, 0.18, 0.22, 3.15);
    box(dark, s * 0.81, 0.04, 2.29, 1.32, 1.26, 4.8);
    part(engine, 0x48525d, s * 0.76, 0.05, 5.16, 1, 1, 1.62);
    part(engine, 0x101921, s * 0.76, 0.05, 5.86, 0.91, 0.91, 0.36);
    part(engine, 0xd98437, s * 0.76, 0.05, 6.05, 0.61, 0.61, 0.12);
    gear.box(dark, s * 1.02, -1, 0.91, 0.16, 1.22, 0.16);
    gear.part(engine, dark, s * 1.02, -1.5, 0.91, 0.52, 0.52, 0.19, 0, PI / 2);
  }
  gear.box(dark, 0, -1, -3.8, 0.12, 1.22, 0.12);
  gear.part(engine, dark, 0, -1.56, -3.8, 0.4, 0.4, 0.16, 0, PI / 2);
  build(group);
  const wheels = gear.build(group);
  const shadow = mesh(
    scene,
    new T.PlaneGeometry(20, 17),
    new T.MeshBasicMaterial({ map: shadowMap, transparent: true, depthWrite: false }),
  );
  shadow.rotation.x = -PI / 2;
  const tracer = mesh(group, new T.BoxGeometry(0.08, 0.08, 90), new T.MeshBasicMaterial({ color: 0xffec99 }));
  tracer.position.set(0.8, 0, -61);
  // Afterburner cones, stretched with the throttle.
  const flames = new T.Group();
  flames.position.z = 6.1;
  for (const s of [-1, 1])
    for (const [radius, length, color] of [
      [0.5, 6, 0xff7a24],
      [0.28, 3.4, 0xcfe4ff],
    ]) {
      const flame = mesh(
        flames,
        new T.ConeGeometry(radius, length, 12, 1, true),
        new T.MeshBasicMaterial({
          color,
          transparent: true,
          opacity: 0.6,
          depthWrite: false,
          blending: T.AdditiveBlending,
        }),
      );
      flame.rotation.x = PI / 2;
      flame.position.set(s * 0.76, 0.05, length / 2);
    }
  group.add(flames);
  return { group, shadow, wheels, tracer, flames };
}

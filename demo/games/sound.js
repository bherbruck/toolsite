// Every sound is synthesized, so the games ship no audio files.
// Browsers only allow sound after a key press or tap: call unlock() from one.
const KEY = 'toolsite.games.muted';
let ctx, master, noise, engine;
let muted = false;
try {
  muted = localStorage.getItem(KEY) === '1';
} catch {}

export function unlock() {
  if (ctx) {
    if (ctx.state === 'suspended' && !document.hidden) ctx.resume();
    return;
  }
  const Context = window.AudioContext || window.webkitAudioContext;
  if (!Context) return;
  ctx = new Context();
  master = ctx.createGain();
  master.gain.value = muted ? 0 : 0.5;
  const limiter = ctx.createDynamicsCompressor();
  master.connect(limiter).connect(ctx.destination);
  noise = ctx.createBuffer(1, ctx.sampleRate * 2, ctx.sampleRate);
  const data = noise.getChannelData(0);
  for (let i = 0; i < data.length; i++) data[i] = Math.random() * 2 - 1;
}
document.addEventListener('visibilitychange', () => {
  if (document.hidden) ctx?.suspend();
  else ctx?.resume();
});

export function soundButton(button) {
  const show = () => {
    button.setAttribute('aria-pressed', String(!muted));
    button.setAttribute('aria-label', muted ? 'Turn sound on' : 'Turn sound off');
    button.title = (muted ? 'Sound off' : 'Sound on') + ' (M)';
    button.classList.toggle('muted', muted);
  };
  const toggle = () => {
    muted = !muted;
    unlock();
    master?.gain.setTargetAtTime(muted ? 0 : 0.5, ctx.currentTime, 0.03);
    try {
      localStorage.setItem(KEY, muted ? '1' : '0');
    } catch {}
    show();
  };
  button.onclick = () => {
    toggle();
    button.blur();
  };
  addEventListener('keydown', (e) => {
    if (e.code !== 'KeyM' || e.repeat || e.ctrlKey || e.metaKey || e.altKey) return;
    if (!e.target.matches('input,textarea')) toggle();
  });
  show();
}

function hiss(filterType, frequency, q = 0.8) {
  const source = ctx.createBufferSource();
  source.buffer = noise;
  source.loop = true;
  const filter = ctx.createBiquadFilter();
  filter.type = filterType;
  filter.frequency.value = frequency;
  filter.Q.value = q;
  const gain = ctx.createGain();
  gain.gain.value = 0;
  source.connect(filter).connect(gain).connect(master);
  source.start();
  return { filter, gain };
}
function start(kind) {
  const filter = ctx.createBiquadFilter(),
    gain = ctx.createGain();
  filter.type = 'lowpass';
  filter.Q.value = 2;
  gain.gain.value = 0;
  filter.connect(gain).connect(master);
  const tones = (kind === 'jet' ? [1, 1.503] : [1, 0.503, 2.01]).map((ratio, i) => {
    const tone = ctx.createOscillator(),
      level = ctx.createGain();
    tone.type = i === 1 && kind !== 'jet' ? 'square' : 'sawtooth';
    level.gain.value = [0.5, 0.34, 0.15][i];
    tone.connect(level).connect(filter);
    tone.start();
    return { tone, ratio };
  });
  return { kind, filter, gain, tones, rush: hiss('bandpass', 700) };
}
// Call every frame. pace runs from 0 to 1, load is how hard the engine works.
export function drive(kind, pace, load, boosting = false) {
  if (!ctx || ctx.state !== 'running') return;
  engine ??= start(kind);
  const at = ctx.currentTime;
  let pitch;
  if (kind === 'car') {
    // Four gears: the pitch climbs, then drops back as the next one engages.
    const gear = Math.min(3, Math.floor(pace * 4)),
      revs = pace * 4 - gear;
    pitch = 52 + gear * 9 + revs * (62 - gear * 7) + load * 8;
  } else pitch = kind === 'jet' ? 70 + pace * 95 : 44 + pace * 62 + load * 10;
  if (boosting) pitch *= 1.14;
  for (const { tone, ratio } of engine.tones)
    tone.frequency.setTargetAtTime(pitch * ratio, at, 0.05);
  engine.filter.frequency.setTargetAtTime(
    260 + pace * 900 + load * 500 + (boosting ? 700 : 0),
    at,
    0.08,
  );
  engine.gain.gain.setTargetAtTime(
    kind === 'jet' ? 0.05 + pace * 0.04 : 0.07 + load * 0.07,
    at,
    0.08,
  );
  const rush = { car: 0.05, boat: 0.16, jet: 0.24 }[kind] * pace + (boosting ? 0.14 : 0);
  engine.rush.gain.gain.setTargetAtTime(rush, at, 0.1);
  engine.rush.filter.frequency.setTargetAtTime(380 + pace * 1100 + (boosting ? 900 : 0), at, 0.1);
}
export function idle() {
  if (!engine) return;
  engine.gain.gain.setTargetAtTime(0, ctx.currentTime, 0.1);
  engine.rush.gain.gain.setTargetAtTime(0, ctx.currentTime, 0.1);
}

function note(frequency, delay, length, { type = 'triangle', level = 0.3, slide = 0 } = {}) {
  const at = ctx.currentTime + delay,
    tone = ctx.createOscillator(),
    gain = ctx.createGain();
  tone.type = type;
  tone.frequency.setValueAtTime(frequency, at);
  if (slide) tone.frequency.exponentialRampToValueAtTime(slide, at + length);
  gain.gain.setValueAtTime(0, at);
  gain.gain.linearRampToValueAtTime(level, at + 0.008);
  gain.gain.exponentialRampToValueAtTime(0.001, at + length);
  tone.connect(gain).connect(master);
  tone.start(at);
  tone.stop(at + length + 0.02);
}
function burst(frequency, length, level, type = 'lowpass') {
  const at = ctx.currentTime,
    source = ctx.createBufferSource(),
    filter = ctx.createBiquadFilter(),
    gain = ctx.createGain();
  source.buffer = noise;
  filter.type = type;
  filter.frequency.setValueAtTime(frequency, at);
  filter.frequency.exponentialRampToValueAtTime(Math.max(40, frequency / 8), at + length);
  gain.gain.setValueAtTime(level, at);
  gain.gain.exponentialRampToValueAtTime(0.001, at + length);
  source.connect(filter).connect(gain).connect(master);
  source.start(at, Math.random());
  source.stop(at + length);
}
const effects = {
  beep: () => note(440, 0, 0.18, { type: 'square', level: 0.14 }),
  go: () => note(880, 0, 0.5, { type: 'square', level: 0.16 }),
  gate: () => [660, 990].forEach((n, i) => note(n, i * 0.06, 0.2, { level: 0.22 })),
  lap: () => [523, 659, 784, 1047].forEach((n, i) => note(n, i * 0.08, 0.3, { level: 0.24 })),
  gem: () =>
    [988, 1319, 1760].forEach((n, i) => note(n, i * 0.05, 0.28, { type: 'sine', level: 0.3 })),
  win: () =>
    [523, 659, 784, 1047, 784, 1047].forEach((n, i) => note(n, i * 0.12, 0.45, { level: 0.28 })),
  lose: () => [392, 330, 262].forEach((n, i) => note(n, i * 0.16, 0.4, { level: 0.2 })),
  crash: () => {
    burst(1400, 0.28, 0.6);
    note(120, 0, 0.2, { type: 'sine', level: 0.5, slide: 45 });
  },
  shot: () => {
    burst(3200, 0.07, 0.2, 'bandpass');
    note(210, 0, 0.06, { type: 'square', level: 0.1, slide: 70 });
  },
  hit: () => note(1500, 0, 0.06, { type: 'square', level: 0.12 }),
  hurt: () => {
    burst(900, 0.18, 0.5);
    note(180, 0, 0.15, { type: 'sawtooth', level: 0.2, slide: 80 });
  },
  explosion: () => {
    burst(1800, 1.1, 0.9);
    note(90, 0, 0.8, { type: 'sine', level: 0.7, slide: 28 });
  },
};
export function play(name) {
  if (ctx?.state === 'running' && !muted) effects[name]();
}

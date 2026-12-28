// Shared design tokens, Fen wallpaper generator, crisp pixel-snapped SVG icons,
// Alder app icons, and shell components for Alder v4 visual polish mocks.

export const FONTS_BASE = '../../../fonts';

// ---------- Deterministic Fen Wallpaper (Dawn & Dusk) ----------
function rng(seed) {
  let s = seed >>> 0;
  return () => {
    s |= 0; s = (s + 0x6D2B79F5) | 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
const lerp = (a, b, t) => a + (b - a) * t;
const hex = c => [1, 3, 5].map(i => parseInt(c.slice(i, i + 2), 16));
const mix = (a, b, t) => {
  const [x, y] = [hex(a), hex(b)];
  return '#' + x.map((v, i) => Math.round(lerp(v, y[i], t)).toString(16).padStart(2, '0')).join('');
};

const MOODS = {
  dawn: {
    sky: [['0', '#C9D6CE'], ['0.34', '#E5E1D1'], ['0.56', '#F4DCBC'], ['0.70', '#F1BA8A']],
    sun: '#EE8346', glow: '#F7A56B', glowOpacity: 0.58,
    far: '#B4C3B3', near: '#16281E', mist: '#F3E6CF', water: ['#EFC79E', '#9BB2A3'],
    stars: false,
  },
  dusk: {
    sky: [['0', '#0B1310'], ['0.36', '#11211B'], ['0.58', '#25362C'], ['0.72', '#825235']],
    sun: '#E2723B', glow: '#D56E3B', glowOpacity: 0.50,
    far: '#2E453A', near: '#080D0B', mist: '#635340', water: ['#744E36', '#182722'],
    stars: true,
  },
};

function ridge(r, w, h, base, amp, detail) {
  const p = [r() * 6.28, r() * 6.28, r() * 6.28, r() * 6.28];
  const f = [lerp(1.1, 1.9, r()), lerp(2.6, 4.2, r()), lerp(6, 9, r()), lerp(13, 19, r())];
  const yAt = x => {
    const u = (x / w) * Math.PI * 2;
    return base - amp * (
      0.55 * Math.sin(u * f[0] / 2 + p[0]) +
      0.28 * Math.sin(u * f[1] / 2 + p[1]) +
      0.12 * Math.sin(u * f[2] / 2 + p[2]) +
      detail * 0.05 * Math.sin(u * f[3] / 2 + p[3])
    );
  };
  const pts = [];
  for (let x = -20; x <= w + 20; x += 6) pts.push(`${x.toFixed(1)},${yAt(x).toFixed(1)}`);
  return { d: `M${pts.join(' L')} L${w + 20},${h + 20} L-20,${h + 20} Z`, yAt };
}

function alderTree(r, x, y, s, fill) {
  const blobs = [];
  const n = 12;
  const lean = lerp(-0.05, 0.05, r());
  for (let i = 0; i < n; i++) {
    const t = i / (n - 1);
    const cy = y - s * (0.36 + t * 0.98);
    const profile = Math.sin(Math.PI * Math.pow(t * 0.86 + 0.07, 0.8));
    const rad = s * (0.07 + 0.125 * profile) * lerp(0.86, 1.14, r());
    const cx = x + s * (lean * t + lerp(-0.07, 0.07, r()) * profile);
    blobs.push(`<ellipse cx="${cx.toFixed(1)}" cy="${cy.toFixed(1)}" rx="${rad.toFixed(1)}" ry="${(rad * 1.25).toFixed(1)}"/>`);
  }
  return `<g fill="${fill}"><rect x="${(x - s * 0.014).toFixed(1)}" y="${(y - s * 0.5).toFixed(1)}" width="${(s * 0.028).toFixed(1)}" height="${(s * 0.56).toFixed(1)}" rx="1"/>${blobs.join('')}</g>`;
}

export function fenWallpaper(mood = 'dusk', w = 1728, h = 1080, seed = 11) {
  const m = MOODS[mood];
  const r = rng(seed);
  const id = `wp-${mood}-${seed}`;
  const horizon = h * 0.615;
  const sunX = w * 0.74, sunY = horizon - h * (mood === 'dawn' ? 0.072 : 0.012), sunR = h * 0.058;
  const layers = [];
  const defs = [];
  const N = 7;
  for (let i = 0; i < N; i++) {
    const t = i / (N - 1);
    const base = lerp(horizon + h * 0.012, h * 0.90, Math.pow(t, 1.25));
    const amp = lerp(h * 0.035, h * 0.075, t) * (i === 3 ? 0.25 : 1);
    const rd = ridge(r, w, h, base, amp, t);
    const c = mix(m.far, m.near, Math.pow(t, 0.9));
    const cb = mix(c, m.mist, lerp(0.62, 0.10, t));
    defs.push(`<linearGradient id="${id}-g${i}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${c}"/><stop offset="${lerp(0.55, 0.9, t)}" stop-color="${cb}"/></linearGradient>`);
    let trees = '';
    if (i >= 2 && i <= 5 && i !== 3) {
      const groves = i === 2 ? [[0.12, 6], [0.88, 5], [0.47, 3]] : i === 4 ? [[0.05, 4], [0.93, 5], [0.615, 2]] : [[0.985, 2], [0.012, 1]];
      for (const [gx, count] of groves) {
        for (let k = 0; k < count; k++) {
          const x = w * (gx + (k - count / 2) * lerp(0.011, 0.019, r()) * (0.6 + t));
          const s = h * lerp(0.04, 0.2, Math.pow(t, 1.6)) * lerp(0.7, 1.15, r());
          trees += alderTree(r, x, rd.yAt(x) + 3, s, mix(c, m.near, 0.22));
        }
      }
    }
    if (i === 3) {
      defs.push(`<linearGradient id="${id}-w" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${m.water[0]}"/><stop offset="1" stop-color="${m.water[1]}"/></linearGradient>`);
      let streaks = '';
      for (let k = 0; k < 24; k++) {
        const sy = base - amp * 0.2 + r() * h * 0.085, sx = r() * w, sw = lerp(60, 420, r());
        streaks += `<rect x="${sx.toFixed(0)}" y="${sy.toFixed(1)}" width="${sw.toFixed(0)}" height="${lerp(1, 2.4, r()).toFixed(1)}" rx="1.2" fill="${r() > 0.5 ? m.mist : m.near}" opacity="${lerp(0.06, 0.2, r()).toFixed(2)}"/>`;
      }
      const path = `<ellipse cx="${sunX}" cy="${base + h * 0.03}" rx="${h * 0.05}" ry="${h * 0.06}" fill="${m.glow}" opacity="0.48" filter="url(#${id}-soft)"/>`;
      layers.push(`<rect x="-20" y="${(base - amp).toFixed(1)}" width="${w + 40}" height="${h * 0.14}" fill="url(#${id}-w)"/>${path}${streaks}`);
      continue;
    }
    layers.push(`${trees}<path d="${rd.d}" fill="url(#${id}-g${i})"/>`);
    if (i < 3) layers.push(`<rect x="0" y="${(base - 4).toFixed(0)}" width="${w}" height="${h * 0.07}" fill="${m.mist}" opacity="${lerp(0.32, 0.16, t)}" filter="url(#${id}-fog)"/>`);
  }
  let stars = '';
  if (m.stars) {
    for (let k = 0; k < 95; k++) {
      stars += `<circle cx="${(r() * w).toFixed(0)}" cy="${(r() * horizon * 0.62).toFixed(0)}" r="${lerp(0.5, 1.25, r()).toFixed(1)}" fill="#F4EEDF" opacity="${lerp(0.14, 0.68, r()).toFixed(2)}"/>`;
    }
  }
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}" preserveAspectRatio="xMidYMid slice" style="position:absolute;inset:0;width:100%;height:100%;display:block">
    <defs>
      <linearGradient id="${id}-sky" x1="0" y1="0" x2="0" y2="1">${m.sky.map(([o, c]) => `<stop offset="${o}" stop-color="${c}"/>`).join('')}</linearGradient>
      <radialGradient id="${id}-glow"><stop offset="0" stop-color="${m.glow}" stop-opacity="${m.glowOpacity}"/><stop offset="0.45" stop-color="${m.glow}" stop-opacity="${m.glowOpacity * 0.30}"/><stop offset="1" stop-color="${m.glow}" stop-opacity="0"/></radialGradient>
      <filter id="${id}-fog" x="-10%" y="-200%" width="120%" height="500%"><feGaussianBlur stdDeviation="0 ${h * 0.022}"/></filter>
      <filter id="${id}-soft" x="-100%" y="-100%" width="300%" height="300%"><feGaussianBlur stdDeviation="${h * 0.02}"/></filter>
      ${defs.join('')}
    </defs>
    <rect width="${w}" height="${h}" fill="url(#${id}-sky)"/>
    ${stars}
    <circle cx="${sunX}" cy="${sunY}" r="${h * 0.42}" fill="url(#${id}-glow)"/>
    <circle cx="${sunX}" cy="${sunY}" r="${sunR}" fill="${m.sun}"/>
    ${layers.join('')}
  </svg>`;
}

// ---------- Crisp Icons ----------
const ICON_PATHS = {
  search: '<circle cx="11" cy="11" r="7.5"/><path d="m20 20-3.8-3.8"/>',
  grid: '<rect x="3.5" y="3.5" width="7" height="7" rx="1.6"/><rect x="13.5" y="3.5" width="7" height="7" rx="1.6"/><rect x="3.5" y="13.5" width="7" height="7" rx="1.6"/><rect x="13.5" y="13.5" width="7" height="7" rx="1.6"/>',
  list: '<path d="M8 6h12M8 12h12M8 18h12M4 6h.01M4 12h.01M4 18h.01"/>',
  panelRight: '<rect x="3" y="4" width="18" height="16" rx="2.5"/><path d="M15 4v16"/>',
  menu: '<path d="M4 7h16M4 12h16M4 17h16"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  chevLeft: '<path d="m15 18-6-6 6-6"/>',
  chevRight: '<path d="m9 18 6-6-6-6"/>',
  chevUp: '<path d="m18 15-6-6-6 6"/>',
  chevDown: '<path d="m6 9 6 6 6-6"/>',
  more: '<circle cx="6" cy="12" r="1.2" fill="currentColor" stroke="none"/><circle cx="12" cy="12" r="1.2" fill="currentColor" stroke="none"/><circle cx="18" cy="12" r="1.2" fill="currentColor" stroke="none"/>',
  wifi: '<path d="M5 12.6a10 10 0 0 1 14 0"/><path d="M8.5 16.1a5 5 0 0 1 7 0"/><circle cx="12" cy="19.5" r="1" fill="currentColor" stroke="none"/>',
  bluetooth: '<path d="m7 7 10 10-5 5V2l5 5L7 17"/>',
  moon: '<path d="M20.5 14.5A8.5 8.5 0 0 1 9.5 3.5a8.5 8.5 0 1 0 11 11z"/>',
  sun: '<circle cx="12" cy="12" r="4"/><path d="M12 2.5v2M12 19.5v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2.5 12h2M19.5 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/>',
  volume: '<path d="M11 5 6 9H3v6h3l5 4V5z"/><path d="M15.5 8.5a5 5 0 0 1 0 7"/><path d="M18.8 5.8a9 9 0 0 1 0 12.4"/>',
  battery: '<rect x="2.5" y="7" width="16.5" height="10" rx="2"/><path d="M21.5 10.5v3"/><rect x="4.8" y="9.2" width="10.2" height="5.6" rx="0.8" fill="currentColor" stroke="none"/>',
  gauge: '<path d="M12 14l4-4"/><path d="M3.5 14.5a8.5 8.5 0 1 1 17 0"/>',
  power: '<path d="M12 2.5v8"/><path d="M6.4 6.6a8 8 0 1 0 11.2 0"/>',
  settings: '<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.6.85 1 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/>',
  edit: '<path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4Z"/>',
  play: '<polygon points="7 4.5 19.5 12 7 19.5 7 4.5" fill="currentColor" stroke="none"/>',
  pause: '<rect x="6.5" y="5" width="3.5" height="14" rx="1" fill="currentColor" stroke="none"/><rect x="14" y="5" width="3.5" height="14" rx="1" fill="currentColor" stroke="none"/>',
  skipBack: '<path d="M18 18 9 12l9-6v12z" fill="currentColor" stroke="none"/><path d="M6 6v12"/>',
  skipFwd: '<path d="m6 6 9 6-9 6V6z" fill="currentColor" stroke="none"/><path d="M18 6v12"/>',
  terminal: '<rect x="3" y="4.5" width="18" height="15" rx="2.5"/><path d="m7.5 10 3 2.5-3 2.5M12.5 15h4"/>',
  code: '<path d="m8 8-4 4 4 4M16 8l4 4-4 4M13.5 6l-3 12"/>',
  refresh: '<path d="M20 11a8 8 0 0 0-14.9-3M4 4v4h4"/><path d="M4 13a8 8 0 0 0 14.9 3M20 20v-4h-4"/>',
  home: '<path d="M3 10.5 12 3l9 7.5"/><path d="M5.5 9.5V20h13V9.5"/>',
  clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.5 2"/>',
  star: '<polygon points="12 3 14.8 8.8 21 9.6 16.5 14 17.6 20.2 12 17.2 6.4 20.2 7.5 14 3 9.6 9.2 8.8 12 3"/>',
  folder: '<path d="M3 7a2 2 0 0 1 2-2h4.2l2 2H19a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z"/>',
  download: '<path d="M12 4v11m0 0-4-4m4 4 4-4"/><path d="M4 19h16"/>',
  image: '<rect x="3.5" y="4.5" width="17" height="15" rx="2.5"/><circle cx="8.5" cy="9.5" r="1.5"/><path d="m20.5 15.5-5-5L6 20"/>',
  laptop: '<rect x="4" y="5" width="16" height="11" rx="2"/><path d="M2 19h20"/>',
  usb: '<path d="M12 3v12m0-12-3 3m3-3 3 3"/><circle cx="12" cy="18" r="2.5"/><path d="M7 10v2a5 5 0 0 0 5 5m5-7v1a5 5 0 0 1-5 5"/>',
  server: '<rect x="3" y="4" width="18" height="6.5" rx="2"/><rect x="3" y="13.5" width="18" height="6.5" rx="2"/><circle cx="7" cy="7.25" r="1" fill="currentColor" stroke="none"/><circle cx="7" cy="16.75" r="1" fill="currentColor" stroke="none"/>',
  trash: '<path d="M4 6h16M9 6V4h6v2M6 6l1 14h10l1-14"/>',
  gitBranch: '<circle cx="6" cy="6" r="2.2"/><circle cx="18" cy="8" r="2.2"/><circle cx="6" cy="18" r="2.2"/><path d="M6 8.2v7.6M18 10.2A6 6 0 0 1 12 16H6"/>',
  share: '<circle cx="18" cy="5" r="2.5"/><circle cx="6" cy="12" r="2.5"/><circle cx="18" cy="19" r="2.5"/><path d="m8.2 13.3 7.6 4.4M15.8 6.3l-7.6 4.4"/>',
  box: '<path d="M12 3 4 7.5v9L12 21l8-4.5v-9L12 3z"/><path d="M12 12 4 7.5M12 12l8-4.5M12 12v9"/>',
  layers: '<polygon points="12 3 3 8 12 13 21 8 12 3"/><path d="m3 12.5 9 5 9-5"/><path d="m3 17 9 5 9-5"/>',
  hardDrive: '<rect x="3" y="5" width="18" height="14" rx="2.5"/><path d="M3 13h18"/><circle cx="7" cy="16" r="1" fill="currentColor" stroke="none"/>',
  palette: '<circle cx="12" cy="12" r="9"/><circle cx="8.5" cy="10" r="1.2" fill="currentColor" stroke="none"/><circle cx="12" cy="7.5" r="1.2" fill="currentColor" stroke="none"/><circle cx="15.5" cy="10" r="1.2" fill="currentColor" stroke="none"/>',
  monitor: '<rect x="3" y="4" width="18" height="12.5" rx="2"/><path d="M8 20h8M12 16.5V20"/>',
  bell: '<path d="M6 16h12l-1.5-2.5V10a4.5 4.5 0 0 0-9 0v3.5L6 16z"/><path d="M10 19a2 2 0 0 0 4 0"/>',
  keyboard: '<rect x="2.5" y="6" width="19" height="12" rx="2"/><path d="M6 10h.01M10 10h.01M14 10h.01M18 10h.01M8 14h8"/>',
  shield: '<path d="M12 3 4.5 6.5v5.5c0 4.5 3.2 7.8 7.5 9 4.3-1.2 7.5-4.5 7.5-9V6.5L12 3z"/>',
  user: '<circle cx="12" cy="8" r="4"/><path d="M4.5 20a7.5 7.5 0 0 1 15 0"/>',
  printer: '<path d="M6 9V4h12v5"/><rect x="4" y="9" width="16" height="8" rx="2"/><path d="M7 14h10v6H7v-6z"/>',
  cpu: '<rect x="6" y="6" width="12" height="12" rx="2"/><path d="M9 2v4M15 2v4M9 18v4M15 18v4M2 9h4M2 15h4M18 9h4M18 15h4"/>',
  info: '<circle cx="12" cy="12" r="9"/><path d="M12 16v-4M12 8h.01"/>',
  check: '<path d="m5 12.5 4.5 4.5L19 7.5"/>',
  fileText: '<path d="M6 3h8l4 4v14H6V3z"/><path d="M14 3v4h4M9 12h6M9 16h4"/>',
  fileCode: '<path d="M6 3h8l4 4v14H6V3z"/><path d="M14 3v4h4"/><path d="m10 13-2 2 2 2m4-4 2 2-2 2"/>',
  dock: '<rect x="3" y="4" width="18" height="16" rx="2.5"/><path d="M3 15.5h18"/>',
  mouse: '<rect x="7" y="3.5" width="10" height="17" rx="5"/><path d="M12 7v3"/>',
  archive: '<rect x="3" y="4" width="18" height="5" rx="1.5"/><path d="M5 9v10a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V9"/><path d="M10 13h4"/>',
  spark: '<path d="m12 3 1.8 5.5L19 10l-5.2 1.8L12 17.5l-1.8-5.7L5 10l5.2-1.5L12 3z"/>',
  arrowUpRight: '<path d="M7 17 17 7M9 7h8v8"/>',
  split: '<rect x="3" y="4" width="18" height="16" rx="2.5"/><path d="M12 4v16"/>',
  eye: '<path d="M2.5 12s3.5-6.5 9.5-6.5 9.5 6.5 9.5 6.5-3.5 6.5-9.5 6.5S2.5 12 2.5 12z"/><circle cx="12" cy="12" r="2.8"/>',
};

export function ico(name, size = 15, stroke = 1.65) {
  return `<svg class="i" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="${stroke}" stroke-linecap="round" stroke-linejoin="round">${ICON_PATHS[name] || ''}</svg>`;
}

// Crisp pixel-snapped 16x16 integer window controls (RFC #1542 Pillar 3!)
export function winControls() {
  return `<div class="wc">
    <span class="wcb"><svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round"><line x1="4" y1="8.5" x2="12" y2="8.5"/></svg></span>
    <span class="wcb"><svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.25"><rect x="4" y="4" width="8" height="8" rx="1.5"/></svg></span>
    <span class="wcb close"><svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round"><line x1="4.5" y1="4.5" x2="11.5" y2="11.5"/><line x1="11.5" y1="4.5" x2="4.5" y2="11.5"/></svg></span>
  </div>`;
}

// Alder Leaf Mark
export function alderMark(size = 20, color = 'currentColor', accent = 'var(--accent)') {
  return `<svg class="i" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke-linecap="round" stroke-linejoin="round">
    <path d="M12 2.6C7.2 6.6 4.9 12.6 6.3 21" stroke="${color}" stroke-width="2.2"/>
    <path d="M12 2.6c4.8 4 7.1 10 5.7 18.4" stroke="${color}" stroke-width="2.2"/>
    <path d="M7.6 14.5h8.8" stroke="${accent}" stroke-width="2.2"/>
  </svg>`;
}

// Refined Taskbar App Icons (32x32 squircles)
export function appIcon(kind, size = 30) {
  const s = size;
  const map = {
    files: `<svg width="${s}" height="${s}" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="#E6DEC9"/><rect width="32" height="32" rx="8" fill="none" stroke="#00000018"/><path d="M7 10.5c0-1.1.9-2 2-2h4.2l1.8 2H23c1.1 0 2 .9 2 2v9c0 1.1-.9 2-2 2H9c-1.1 0-2-.9-2-2v-11z" fill="#B89B74"/><path d="M7 13h18v8.5c0 1.1-.9 2-2 2H9c-1.1 0-2-.9-2-2V13z" fill="#D4BA92"/><rect x="13" y="16.5" width="6" height="1.8" rx="0.9" fill="#FFFFFFA6"/></svg>`,
    chrome: `<svg width="${s}" height="${s}" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="#F2EFE8"/><circle cx="16" cy="16" r="9" fill="none" stroke="#4F6B7A" stroke-width="1.6"/><ellipse cx="16" cy="16" rx="4.2" ry="9" fill="none" stroke="#4F6B7A" stroke-width="1.4"/><path d="M7.5 13h17M7.5 19h17" stroke="#4F6B7A" stroke-width="1.3"/></svg>`,
    terminal: `<svg width="${s}" height="${s}" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="#1D1B19"/><rect x="0.5" y="0.5" width="31" height="31" rx="7.5" fill="none" stroke="#FFFFFF1A"/><path d="m10 12.5 4.2 3.5-4.2 3.5" fill="none" stroke="#EFEBE3" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"/><path d="M16.5 19.5h5.5" stroke="#E08A52" stroke-width="2.2" stroke-linecap="round"/></svg>`,
    vscode: `<svg width="${s}" height="${s}" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="#2E6591"/><path d="M12.5 11.5c-1.4 0-2 .8-2 2.2v1.2c0 .8-.5 1.1-1.3 1.1.8 0 1.3.3 1.3 1.1v1.2c0 1.4.6 2.2 2 2.2M19.5 11.5c1.4 0 2 .8 2 2.2v1.2c0 .8.5 1.1 1.3 1.1-.8 0-1.3.3-1.3 1.1v1.2c0 1.4-.6 2.2-2 2.2" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round"/></svg>`,
    editor: `<svg width="${s}" height="${s}" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="#5D4B8C"/><rect x="9.5" y="8" width="13" height="16" rx="2" fill="#F8F5EE"/><path d="M12.5 12.5h7M12.5 16h7M12.5 19.5h4.5" stroke="#5D4B8C" stroke-width="1.6" stroke-linecap="round"/></svg>`,
    groves: `<svg width="${s}" height="${s}" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="#2C5A4C"/><rect x="8" y="9" width="16" height="14" rx="2.5" fill="#F4EFE4" fill-opacity="0.16" stroke="#D5EAE0" stroke-width="1.5"/><path d="m11.5 14 2.8 2.2-2.8 2.2M16 18.4h4" fill="none" stroke="#E8F5EE" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg>`,
    bazaar: `<svg width="${s}" height="${s}" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="#B8832E"/><path d="M10 13h12l-1 10H11l-1-10z" fill="#FDF8EE"/><path d="M13 13v-1.8a3 3 0 0 1 6 0V13" fill="none" stroke="#FDF8EE" stroke-width="1.8" stroke-linecap="round"/></svg>`,
    settings: `<svg width="${s}" height="${s}" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="#4E5552"/><path d="M9.5 12h13M9.5 20h13" stroke="#D8DFDC" stroke-width="1.8" stroke-linecap="round"/><circle cx="19" cy="12" r="2.4" fill="#F7F4ED"/><circle cx="13" cy="20" r="2.4" fill="#F7F4ED"/></svg>`,
    monitor: `<svg width="${s}" height="${s}" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="#27322D"/><path d="M6.5 18h4.5l2.5-6.5 3.5 9.5 2.5-5h6" fill="none" stroke="#6DB58C" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>`,
  };
  return map[kind] || '';
}

// Non-copper warm linen/kraft folder SVG (replaces copper-clashing orange folders in v3!)
export function linenFolder(dark = false, size = 18) {
  const back = dark ? '#5A5349' : '#B8AE9A';
  const front = dark ? '#746B5E' : '#D5CCB9';
  const stroke = dark ? '#8C827455' : '#8D836F55';
  return `<svg class="i" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none">
    <path d="M2.5 6.5A2 2 0 0 1 4.5 4.5h4.3l2 2H19.5a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2v-11z" fill="${back}"/>
    <path d="M2.5 9.5h19v8a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2v-8z" fill="${front}" stroke="${stroke}" stroke-width="0.75"/>
  </svg>`;
}

export function bigLinenFolder(dark = false, glyph = null) {
  const back = dark ? '#565046' : '#BEB4A1';
  const front = dark ? '#6F675B' : '#DCD4C4';
  const rim = dark ? '#8A817440' : '#FFFFFFAA';
  return `<svg width="64" height="54" viewBox="0 0 64 54" fill="none">
    <path d="M4 11a4 4 0 0 1 4-4h14.5l4.5 5H56a4 4 0 0 1 4 4v29a5 5 0 0 1-5 5H9a5 5 0 0 1-5-5V11z" fill="${back}"/>
    <rect x="4" y="15" width="56" height="35" rx="5" fill="${front}"/>
    <path d="M5 19.5a4 4 0 0 1 4-4h46a4 4 0 0 1 4 4" stroke="${rim}" stroke-width="1"/>
    ${glyph ? `<g transform="translate(22 24)" color="${dark ? '#2B2824' : '#736A5A'}">${glyph}</g>` : ''}
  </svg>`;
}

// Inline SVG Sparkline (Cadence-v2 editorial style)
export function sparkline(points, color, w = 84, h = 22) {
  const max = Math.max(...points, 1);
  const step = w / (points.length - 1);
  const coords = points.map((v, i) => [+(i * step).toFixed(1), +(h - 2 - (v / max) * (h - 5)).toFixed(1)]);
  const line = coords.map((p, i) => (i === 0 ? `M${p[0]},${p[1]}` : `L${p[0]},${p[1]}`)).join(' ');
  const area = `${line} L${w},${h} L0,${h} Z`;
  const id = `sp-${Math.abs(points.reduce((a, b) => a * 31 + b, 7)) % 99999}-${color.slice(1)}`;
  const last = coords[coords.length - 1];
  return `<svg width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" style="display:block;overflow:visible">
    <defs><linearGradient id="${id}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${color}" stop-opacity="0.28"/><stop offset="1" stop-color="${color}" stop-opacity="0.01"/></linearGradient></defs>
    <path d="${area}" fill="url(#${id})"/>
    <path d="${line}" fill="none" stroke="${color}" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
    <circle cx="${last[0]}" cy="${last[1]}" r="2.2" fill="${color}"/>
  </svg>`;
}

// Docked Frosted Taskbar with Active Grove Ambient Pill
export function taskbar({ dark = true, focused = 'terminal', activeGrove = { mono: 'F', name: 'rust', color: dark ? '#74A9CC' : '#316788' }, time = '20:14', date = 'Thu 10 Dec', unread = 0, qsOpen = false }) {
  const apps = [
    { id: 'files', marks: 1 },
    { id: 'chrome', marks: 1 },
    { id: 'terminal', marks: 2 },
    { id: 'vscode', marks: 0 },
    { id: 'editor', marks: 1 },
    { id: 'groves', marks: 1 },
    { id: 'bazaar', marks: 0 },
    { id: 'settings', marks: 0 },
  ];
  const appTiles = apps.map(a => {
    const isFoc = a.id === focused;
    const marksHtml = a.marks > 0
      ? `<div class="tb-marks">${Array.from({ length: a.marks }, (_, idx) => `<i class="${idx === 0 && isFoc ? 'wide' : ''}"></i>`).join('')}</div>`
      : '';
    return `<div class="tb-tile ${isFoc ? 'focused' : ''}">${appIcon(a.id, 30)}${marksHtml}</div>`;
  }).join('');

  const groveChip = activeGrove ? `
    <span class="tb-sep"></span>
    <div class="tb-grove" style="--gc:${activeGrove.color}">
      <span class="tb-gmono">${activeGrove.mono}</span>
      <span class="tb-gname">${activeGrove.name}</span>
      <span class="tb-gdot"></span>
    </div>` : '';

  return `<div class="taskbar">
    <div class="tb-left">
      <div class="tb-btn tb-mark">${alderMark(19)}</div>
      <div class="tb-btn">${ico('grid', 16, 1.65)}</div>
      <div class="tb-pager">
        <span class="pg-name">Desk</span>
        <i class="pg-dot on"></i>
        <i class="pg-dot"></i>
      </div>
      ${groveChip}
    </div>
    <div class="tb-mid">${appTiles}</div>
    <div class="tb-right">
      <div class="tb-btn tb-tray">${ico('chevUp', 14, 1.7)}</div>
      <div class="tb-status ${qsOpen ? 'on' : ''}">
        ${ico('wifi', 15, 1.7)}
        ${ico('volume', 15, 1.7)}
        ${ico('battery', 16, 1.65)}
      </div>
      <div class="tb-clock">
        <span class="t num">${time}</span>
        <span class="d num">${date}</span>
        ${unread ? `<span class="tb-unread num">${unread}</span>` : ''}
      </div>
    </div>
  </div>`;
}

// ---------- Shared Base CSS (v4 Refined Tokens & Primitives) ----------
export const SHARED_CSS = `
@font-face { font-family: Inter; src: url("${FONTS_BASE}/Inter-Variable.ttf"); font-weight: 100 900; }
@font-face { font-family: Fraunces; src: url("${FONTS_BASE}/Fraunces-Variable.ttf"); font-weight: 100 900; }
@font-face { font-family: "JetBrains Mono"; src: url("${FONTS_BASE}/JetBrainsMono-Variable.ttf"); font-weight: 100 800; }

:root, .theme-light {
  --paper: #F7F4ED;
  --paper-raised: #FDFBF6;
  --paper-sunken: #ECE7DC;
  --paper-side: #F0ECE3;
  --ink: #1D2320;
  --ink-2: #525A53;
  --ink-3: #757C74;
  --hairline: rgba(29, 35, 32, 0.095);
  --hairline-strong: rgba(29, 35, 32, 0.165);
  --fill-1: rgba(29, 35, 32, 0.042);
  --fill-2: rgba(29, 35, 32, 0.075);
  --fill-3: rgba(29, 35, 32, 0.125);
  --accent: #B85C2A;
  --accent-hover: #A45023;
  --accent-ink: #FFFFFF;
  --accent-soft: rgba(184, 92, 42, 0.095);
  --accent-border: rgba(184, 92, 42, 0.30);
  --accent-text: #9A4A1E;
  --ok: #356E50;
  --ok-soft: rgba(53, 110, 80, 0.12);
  --ok-text: #275A40;
  --warn: #9A6E18;
  --warn-soft: rgba(154, 110, 24, 0.13);
  --warn-text: #7D560D;
  --danger: #A8443C;
  --danger-soft: rgba(168, 68, 60, 0.11);
  --danger-text: #8E322B;
  --info: #316788;
  --info-soft: rgba(49, 103, 136, 0.12);
  --info-text: #255370;
  --frost-bar: rgba(247, 244, 237, 0.86);
  --frost-panel: rgba(251, 249, 243, 0.88);
  --frost-edge: rgba(255, 255, 255, 0.78);
  --frost-keyline: rgba(29, 35, 32, 0.12);
  --win-shadow: 0 0 0 1px rgba(15, 26, 20, 0.10), 0 4px 12px rgba(15, 26, 20, 0.08), 0 22px 54px -10px rgba(15, 26, 20, 0.24);
  --win-shadow-active: 0 0 0 1px rgba(15, 26, 20, 0.14), 0 6px 16px rgba(15, 26, 20, 0.10), 0 32px 84px -12px rgba(15, 26, 20, 0.34);
  --panel-shadow: 0 0 0 1px rgba(15, 26, 20, 0.11), 0 16px 46px -8px rgba(15, 26, 20, 0.28), 0 4px 12px rgba(15, 26, 20, 0.10);
  --g-ochre: #9A6E18; --g-fen: #316788; --g-moss: #356E50; --g-clay: #A8443C; --g-slate: #52606B; --g-heather: #57448A;
}

.theme-dark {
  --paper: #201E1C;
  --paper-raised: #292724;
  --paper-sunken: #141311;
  --paper-side: #171614;
  --ink: #EFEBE3;
  --ink-2: #B0A99F;
  --ink-3: #7E786F;
  --hairline: rgba(246, 238, 223, 0.085);
  --hairline-strong: rgba(246, 238, 223, 0.155);
  --fill-1: rgba(246, 238, 223, 0.065);
  --fill-2: rgba(246, 238, 223, 0.10);
  --fill-3: rgba(246, 238, 223, 0.16);
  --accent: #E08A52;
  --accent-hover: #EA9A66;
  --accent-ink: #1C120B;
  --accent-soft: rgba(224, 138, 82, 0.13);
  --accent-border: rgba(224, 138, 82, 0.34);
  --accent-text: #EDA06E;
  --ok: #6DB58C;
  --ok-soft: rgba(109, 181, 140, 0.15);
  --ok-text: #8CCBA6;
  --warn: #E0B04E;
  --warn-soft: rgba(224, 176, 78, 0.15);
  --warn-text: #E9C474;
  --danger: #E0736A;
  --danger-soft: rgba(224, 115, 106, 0.15);
  --danger-text: #EB958D;
  --info: #74A9CC;
  --info-soft: rgba(116, 169, 204, 0.15);
  --info-text: #93C0DE;
  --frost-bar: rgba(25, 23, 21, 0.88);
  --frost-panel: rgba(33, 31, 28, 0.86);
  --frost-edge: rgba(255, 255, 255, 0.085);
  --frost-keyline: rgba(0, 0, 0, 0.56);
  --win-shadow: 0 0 0 1px rgba(0, 0, 0, 0.58), 0 18px 50px -10px rgba(0, 0, 0, 0.62);
  --win-shadow-active: 0 0 0 1px rgba(0, 0, 0, 0.68), 0 30px 84px -10px rgba(0, 0, 0, 0.78);
  --panel-shadow: 0 0 0 1px rgba(0, 0, 0, 0.58), 0 22px 60px -10px rgba(0, 0, 0, 0.72), 0 4px 14px rgba(0, 0, 0, 0.36);
  --g-ochre: #E0B04E; --g-fen: #74A9CC; --g-moss: #6DB58C; --g-clay: #E0736A; --g-slate: #9AA7B2; --g-heather: #A592D8;
}

* { box-sizing: border-box; margin: 0; padding: 0; }
body {
  font: 400 13px/1.45 "Inter", system-ui, sans-serif;
  color: var(--ink);
  background: #111;
  -webkit-font-smoothing: antialiased;
  font-optical-sizing: auto;
  font-feature-settings: "cv11", "ss03", "calt";
  letter-spacing: -0.004em;
  overflow: hidden;
}
.mono { font-family: "JetBrains Mono", ui-monospace, monospace; font-feature-settings: "calt" 1; }
.num { font-variant-numeric: tabular-nums; }
.i { display: block; flex: none; }
.desk { position: relative; overflow: hidden; color: var(--ink); }

/* ---------- Window Chrome (Specular Dark Rim + Crisp Light Keyline) ---------- */
.win {
  position: absolute;
  border-radius: 14px;
  background: var(--paper);
  box-shadow: var(--win-shadow);
  display: flex;
  flex-direction: column;
  overflow: hidden;
  isolation: isolate;
}
.win.active { box-shadow: var(--win-shadow-active); }
.theme-dark .win::after {
  content: "";
  position: absolute;
  inset: 0;
  border-radius: inherit;
  box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.095), inset 0 0 0 1px rgba(255, 255, 255, 0.055);
  pointer-events: none;
  z-index: 20;
}
.theme-light .win::after {
  content: "";
  position: absolute;
  inset: 0;
  border-radius: inherit;
  box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.65);
  pointer-events: none;
  z-index: 20;
}
.head {
  height: 46px;
  flex: none;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 12px 0 14px;
}
.wc { display: flex; align-items: center; gap: 4px; margin-left: auto; }
.wcb {
  width: 26px; height: 26px; border-radius: 7px;
  display: grid; place-items: center;
  color: var(--ink-2);
}
.win:not(.active) .wcb { color: var(--ink-3); opacity: 0.72; }
.wcb.close { color: var(--ink-2); }

/* ---------- Editorial Sidebar + Strop Selection Rail ---------- */
.split { display: flex; flex: 1; min-height: 0; }
.side {
  width: 224px;
  flex: none;
  background: var(--paper-side);
  border-right: 1px solid var(--hairline);
  padding: 10px 8px;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.side-cap {
  font-size: 10.5px;
  font-weight: 640;
  letter-spacing: 0.065em;
  text-transform: uppercase;
  color: var(--ink-3);
  padding: 14px 10px 5px;
}
.side-cap:first-child { padding-top: 4px; }
.srow {
  position: relative;
  height: 32px;
  border-radius: 8px;
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 0 10px 0 12px;
  color: var(--ink-2);
  font-weight: 480;
  font-size: 13px;
}
.srow .i { color: var(--ink-3); }
.srow.on {
  background: var(--accent-soft);
  color: var(--ink);
  font-weight: 590;
}
.srow.on::before {
  content: "";
  position: absolute;
  left: 0;
  top: 6px;
  bottom: 6px;
  width: 2.5px;
  border-radius: 2px;
  background: var(--accent);
}
.srow.on .i { color: var(--accent-text); }
.srow .tail { margin-left: auto; font-size: 11.5px; color: var(--ink-3); }
.srow .pill-ct {
  margin-left: auto;
  min-width: 18px; height: 18px; padding: 0 5px;
  border-radius: 99px;
  background: var(--accent);
  color: var(--accent-ink);
  font-size: 10.5px; font-weight: 680;
  display: grid; place-items: center;
}

/* ---------- Buttons, Controls, Badges ---------- */
.btn {
  height: 32px; padding: 0 13px; border-radius: 8px;
  background: var(--fill-2);
  box-shadow: inset 0 0 0 1px var(--hairline);
  color: var(--ink); font-size: 12.5px; font-weight: 560;
  display: inline-flex; align-items: center; gap: 7px; white-space: nowrap;
}
.btn.primary {
  background: var(--accent);
  color: var(--accent-ink);
  box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.24), 0 1px 2px rgba(0, 0, 0, 0.20);
  font-weight: 610;
}
.btn.quiet { background: transparent; box-shadow: none; color: var(--ink-2); }
.tool {
  width: 30px; height: 30px; border-radius: 7px;
  display: grid; place-items: center; color: var(--ink-2); flex: none;
}
.tool.on { background: var(--fill-2); color: var(--ink); }
.gmono {
  width: 18px; height: 18px; border-radius: 5px;
  display: grid; place-items: center;
  font-size: 10px; font-weight: 720; color: #FFFFFF; flex: none;
}
.theme-dark .gmono { color: #161412; }
.gdot { width: 6px; height: 6px; border-radius: 99px; flex: none; }
.gdot.run { background: var(--ok); }
.gdot.stop { background: var(--ink-3); opacity: 0.45; }

/* Segmented Control (Cadence-grade machined pill) */
.seg {
  display: inline-flex; align-items: center; gap: 2px; padding: 3px;
  border-radius: 9px; background: var(--paper-sunken);
  box-shadow: inset 0 0 0 1px var(--hairline);
}
.seg span {
  height: 26px; padding: 0 12px; border-radius: 6px;
  display: inline-flex; align-items: center; gap: 6px;
  font-size: 12px; font-weight: 530; color: var(--ink-2);
}
.seg span.on {
  background: var(--paper-raised);
  color: var(--ink);
  font-weight: 600;
  box-shadow: 0 0 0 1px var(--hairline-strong), 0 1px 2px rgba(0, 0, 0, 0.16);
}

/* Switch */
.switch {
  width: 38px; height: 22px; border-radius: 99px;
  background: var(--fill-3); position: relative; flex: none;
  box-shadow: inset 0 0 0 1px var(--hairline);
}
.switch::after {
  content: ""; position: absolute; top: 2px; left: 2px;
  width: 18px; height: 18px; border-radius: 99px;
  background: #FFFFFF; box-shadow: 0 1px 3px rgba(0, 0, 0, 0.35);
}
.switch.on { background: var(--accent); box-shadow: none; }
.switch.on::after { left: 18px; }

/* ---------- Docked Frosted Taskbar ---------- */
.taskbar {
  position: absolute; left: 0; right: 0; bottom: 0; height: 52px;
  background: var(--frost-bar);
  backdrop-filter: blur(28px) saturate(1.35);
  -webkit-backdrop-filter: blur(28px) saturate(1.35);
  border-top: 1px solid var(--frost-keyline);
  box-shadow: inset 0 1px 0 var(--frost-edge);
  display: grid; grid-template-columns: 1fr auto 1fr; align-items: center;
  padding: 0 10px;
  z-index: 40;
}
.tb-left { display: flex; align-items: center; gap: 4px; }
.tb-mid { display: flex; align-items: center; gap: 3px; }
.tb-right { display: flex; align-items: center; justify-content: flex-end; gap: 4px; }
.tb-btn {
  width: 36px; height: 36px; border-radius: 9px;
  display: grid; place-items: center; color: var(--ink-2);
}
.tb-mark { color: var(--ink); }
.tb-pager {
  height: 32px; padding: 0 10px; border-radius: 8px;
  background: var(--fill-1); box-shadow: inset 0 0 0 1px var(--hairline);
  display: flex; align-items: center; gap: 6px; margin-left: 4px;
}
.pg-name { font-size: 12px; font-weight: 590; color: var(--ink); }
.pg-dot { width: 5px; height: 5px; border-radius: 99px; border: 1.25px solid var(--ink-3); }
.pg-dot.on { background: var(--ink-2); border-color: var(--ink-2); }
.tb-sep { width: 1px; height: 16px; background: var(--hairline-strong); margin: 0 5px; }
.tb-grove {
  height: 28px; padding: 0 9px 0 5px; border-radius: 8px;
  background: color-mix(in srgb, var(--gc) 14%, transparent);
  box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--gc) 32%, transparent);
  display: flex; align-items: center; gap: 6px;
}
.tb-gmono {
  width: 17px; height: 17px; border-radius: 4.5px;
  background: var(--gc); color: #171513;
  font-size: 9.5px; font-weight: 760; display: grid; place-items: center;
}
.theme-light .tb-gmono { color: #FFFFFF; }
.tb-gname { font-size: 12px; font-weight: 580; color: var(--ink); }
.tb-gdot { width: 5px; height: 5px; border-radius: 99px; background: var(--ok); }

.tb-tile {
  position: relative; width: 42px; height: 42px; border-radius: 10px;
  display: grid; place-items: center;
}
.tb-tile.focused {
  background: var(--fill-2);
  box-shadow: inset 0 0 0 1px var(--hairline);
}
.tb-marks {
  position: absolute; bottom: 2.5px; display: flex; gap: 3px; align-items: center;
}
.tb-marks i {
  width: 4px; height: 2.5px; border-radius: 2px; background: var(--ink-3);
}
.tb-tile.focused .tb-marks i { background: var(--accent); opacity: 0.7; }
.tb-tile.focused .tb-marks i.wide { width: 14px; opacity: 1; }

.tb-status {
  height: 36px; padding: 0 11px; border-radius: 9px;
  display: flex; align-items: center; gap: 11px; color: var(--ink);
}
.tb-status.on {
  background: var(--fill-2);
  box-shadow: inset 0 0 0 1px var(--hairline-strong);
}
.tb-clock {
  position: relative; height: 36px; padding: 0 10px; border-radius: 9px;
  display: flex; flex-direction: column; justify-content: center; align-items: flex-end; line-height: 1.15;
}
.tb-clock .t { font-size: 12.5px; font-weight: 610; color: var(--ink); }
.tb-clock .d { font-size: 10.5px; color: var(--ink-2); }
.tb-unread {
  position: absolute; top: 3px; right: 2px;
  min-width: 14px; height: 14px; padding: 0 4px; border-radius: 99px;
  background: var(--accent); color: var(--accent-ink);
  font-size: 9px; font-weight: 720; display: grid; place-items: center;
}
`;

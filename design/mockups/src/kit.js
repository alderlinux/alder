// Alder mockup kit (v3): wallpaper generator, icons, app icons and window chrome.
// The shell (taskbar, panels) is in shell.js; app windows are in apps.js, thirdparty.js and groves.js.
// Plain functions returning HTML strings; each mockup page composes a scene from them.

(function () {
  // ---------- deterministic randomness ----------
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

  // ---------- wallpaper: "Fen" ----------
  // Film grain is applied only when window.ALDER_GRAIN is set (the exported wallpaper assets); the
  // mockup renders leave it off so the PNGs stay small.
  // Layered ridges with mist between them, a low sun and a strip of still water. Two moods.
  const MOODS = {
    dawn: {
      sky: [['0', '#CFDAD3'], ['0.34', '#E6E3D3'], ['0.56', '#F4DDBD'], ['0.70', '#F3BE8E']],
      sun: '#F2874A', glow: '#F7A56B', glowOpacity: 0.62,
      far: '#B6C4B4', near: '#16291F', mist: '#F3E6CF', water: ['#F0C9A0', '#9FB5A6'],
      grain: 0.05, stars: false,
    },
    dusk: {
      sky: [['0', '#0C1512'], ['0.36', '#12241E'], ['0.58', '#27392F'], ['0.72', '#8C5A3A']],
      sun: '#E8733A', glow: '#D9703C', glowOpacity: 0.55,
      far: '#31493E', near: '#080E0B', mist: '#6B5A45', water: ['#7A5238', '#1B2B25'],
      grain: 0.07, stars: true,
    },
    night: {
      sky: [['0', '#060B10'], ['0.40', '#0B1620'], ['0.62', '#14242A'], ['0.74', '#243A3C']],
      sun: '#EDE6D2', glow: '#B9C8C8', glowOpacity: 0.30,
      far: '#22343A', near: '#05090A', mist: '#3C5258', water: ['#2E4448', '#0B1517'],
      grain: 0.07, stars: true, moon: true,
    },
  };

  function ridge(r, w, h, base, amp, detail) {
    const p = [r() * 6.28, r() * 6.28, r() * 6.28, r() * 6.28];
    const f = [lerp(1.1, 1.9, r()), lerp(2.6, 4.2, r()), lerp(6, 9, r()), lerp(13, 19, r())];
    const pts = [];
    for (let x = -20; x <= w + 20; x += 6) {
      const u = (x / w) * Math.PI * 2;
      const y = base
        - amp * (0.55 * Math.sin(u * f[0] / 2 + p[0]) + 0.28 * Math.sin(u * f[1] / 2 + p[1])
        + 0.12 * Math.sin(u * f[2] / 2 + p[2]) + detail * 0.05 * Math.sin(u * f[3] / 2 + p[3]));
      pts.push(`${x.toFixed(1)},${y.toFixed(1)}`);
    }
    return { d: `M${pts.join(' L')} L${w + 20},${h + 20} L-20,${h + 20} Z`, yAt: x => {
      const u = (x / w) * Math.PI * 2;
      return base - amp * (0.55 * Math.sin(u * f[0] / 2 + p[0]) + 0.28 * Math.sin(u * f[1] / 2 + p[1])
        + 0.12 * Math.sin(u * f[2] / 2 + p[2]) + detail * 0.05 * Math.sin(u * f[3] / 2 + p[3]));
    } };
  }

  // A stylised alder: slim trunk and a tall, narrow crown built from overlapping blobs.
  function alder(r, x, y, s, fill) {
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

  function wallpaper(mood = 'dawn', w = 1728, h = 1080, seed = 11) {
    const m = MOODS[mood];
    const r = rng(seed);
    const id = `wp-${mood}-${seed}`;
    const horizon = h * 0.615;
    const sunX = w * 0.735, sunY = m.moon ? horizon - h * 0.30 : horizon - h * (mood === 'dawn' ? 0.075 : 0.012), sunR = m.moon ? h * 0.045 : h * 0.062;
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
      defs.push(`<linearGradient id="${id}-g${i}" x1="0" y1="0" x2="0" y2="1" gradientUnits="objectBoundingBox">
        <stop offset="0" stop-color="${c}"/><stop offset="${lerp(0.55, 0.9, t)}" stop-color="${cb}"/></linearGradient>`);
      let trees = '';
      if (i >= 2 && i <= 5 && i !== 3) {
        const groves = i === 2 ? [[0.12, 6], [0.88, 5], [0.47, 3]] : i === 4 ? [[0.05, 4], [0.93, 5], [0.615, 2]] : [[0.985, 2], [0.012, 1]];
        for (const [gx, count] of groves) {
          for (let k = 0; k < count; k++) {
            const x = w * (gx + (k - count / 2) * lerp(0.011, 0.019, r()) * (0.6 + t));
            const s = h * lerp(0.04, 0.2, Math.pow(t, 1.6)) * lerp(0.7, 1.15, r());
            trees += alder(r, x, rd.yAt(x) + 3, s, mix(c, m.near, 0.22));
          }
        }
      }
      // index 3 is the water: a flat band between the middle ridges.
      if (i === 3) {
        defs.push(`<linearGradient id="${id}-w" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${m.water[0]}"/><stop offset="1" stop-color="${m.water[1]}"/></linearGradient>`);
        let streaks = '';
        for (let k = 0; k < 26; k++) {
          const sy = base - amp * 0.2 + r() * h * 0.085, sx = r() * w, sw = lerp(60, 420, r());
          streaks += `<rect x="${sx.toFixed(0)}" y="${sy.toFixed(1)}" width="${sw.toFixed(0)}" height="${lerp(1, 2.6, r()).toFixed(1)}" rx="1.3" fill="${r() > 0.5 ? m.mist : m.near}" opacity="${lerp(0.06, 0.22, r()).toFixed(2)}"/>`;
        }
        // sun path on the water
        const path = `<ellipse cx="${sunX}" cy="${base + h * 0.03}" rx="${h * (m.moon ? 0.03 : 0.05)}" ry="${h * 0.06}" fill="${m.glow}" opacity="${m.moon ? 0.35 : 0.5}" filter="url(#${id}-soft)"/>`;
        layers.push(`<rect x="-20" y="${(base - amp).toFixed(1)}" width="${w + 40}" height="${h * 0.14}" fill="url(#${id}-w)"/>${path}${streaks}`);
        continue;
      }
      layers.push(`${trees}<path d="${rd.d}" fill="url(#${id}-g${i})"/>`);
      if (i < 3) layers.push(`<rect x="0" y="${(base - 4).toFixed(0)}" width="${w}" height="${h * 0.07}" fill="${m.mist}" opacity="${lerp(0.34, 0.18, t)}" filter="url(#${id}-fog)"/>`);
    }
    let stars = '';
    if (m.stars) {
      for (let k = 0; k < (m.moon ? 160 : 90); k++) stars += `<circle cx="${(r() * w).toFixed(0)}" cy="${(r() * horizon * 0.62).toFixed(0)}" r="${lerp(0.5, 1.3, r()).toFixed(1)}" fill="#F4EEDF" opacity="${lerp(0.15, 0.7, r()).toFixed(2)}"/>`;
    }
    return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}" preserveAspectRatio="xMidYMid slice">
  <defs>
    <linearGradient id="${id}-sky" x1="0" y1="0" x2="0" y2="1">${m.sky.map(([o, c]) => `<stop offset="${o}" stop-color="${c}"/>`).join('')}</linearGradient>
    <radialGradient id="${id}-glow"><stop offset="0" stop-color="${m.glow}" stop-opacity="${m.glowOpacity}"/><stop offset="0.45" stop-color="${m.glow}" stop-opacity="${m.glowOpacity * 0.32}"/><stop offset="1" stop-color="${m.glow}" stop-opacity="0"/></radialGradient>
    <filter id="${id}-fog" x="-10%" y="-200%" width="120%" height="500%"><feGaussianBlur stdDeviation="0 ${h * 0.022}"/></filter>
    <filter id="${id}-soft" x="-100%" y="-100%" width="300%" height="300%"><feGaussianBlur stdDeviation="${h * 0.02}"/></filter>
    <filter id="${id}-grain" x="0" y="0" width="100%" height="100%"><feTurbulence type="fractalNoise" baseFrequency="0.9" numOctaves="2" seed="${seed}" result="n"/><feColorMatrix in="n" type="matrix" values="0 0 0 0 0.5  0 0 0 0 0.5  0 0 0 0 0.5  0 0 0 ${m.grain * 9} ${-m.grain * 3}"/></filter>
    ${defs.join('\n    ')}
  </defs>
  <rect width="${w}" height="${h}" fill="url(#${id}-sky)"/>
  ${stars}
  <circle cx="${sunX}" cy="${sunY}" r="${h * 0.42}" fill="url(#${id}-glow)"/>
  ${m.moon ? `<mask id="${id}-crescent"><circle cx="${sunX}" cy="${sunY}" r="${sunR}" fill="#fff"/><circle cx="${sunX + sunR * 0.42}" cy="${sunY - sunR * 0.22}" r="${sunR * 0.86}" fill="#000"/></mask><circle cx="${sunX}" cy="${sunY}" r="${sunR}" fill="${m.sun}" mask="url(#${id}-crescent)"/>` : `<circle cx="${sunX}" cy="${sunY}" r="${sunR}" fill="${m.sun}"/>`}
  ${layers.join('\n  ')}
  ${window.ALDER_GRAIN ? `<rect width="${w}" height="${h}" filter="url(#${id}-grain)" style="mix-blend-mode:overlay"/>` : ''}
</svg>`;
  }

  // ---------- symbolic icons ----------
  function icon(name, size = 16, stroke = 1.75, extra = '') {
    const body = (window.ICONS || {})[name];
    if (!body) console.error('missing icon', name);
    return `<svg class="i" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="${stroke}" stroke-linecap="round" stroke-linejoin="round" ${extra}>${body || ''}</svg>`;
  }

  // The Alder mark: two leaf-curved strokes meeting in a point, with a midrib bar. Reads as a leaf and as an A.
  function mark(size = 20, color = 'currentColor', accent = 'var(--accent)') {
    return `<svg class="i mark" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke-linecap="round" stroke-linejoin="round">
      <path d="M12 2.6C7.2 6.6 4.9 12.6 6.3 21" stroke="${color}" stroke-width="2.4"/>
      <path d="M12 2.6c4.8 4 7.1 10 5.7 18.4" stroke="${color}" stroke-width="2.4"/>
      <path d="M8.4 15.2c2.3-1.5 4.9-1.5 7.2 0" stroke="${accent}" stroke-width="2.4"/></svg>`;
  }

  // ---------- application icons ----------
  // One grid, one squircle, one light source. Glyphs are filled shapes, not outline icons.
  const APPS = {
    files:    { name: 'Files',    bg: ['#EDB57C', '#C97D43'], art: `<path d="M9 18.5a3 3 0 0 1 3-3h7.2a3 3 0 0 1 2.3 1.1l1.3 1.6a3 3 0 0 0 2.3 1.1H36a3 3 0 0 1 3 3V33a3 3 0 0 1-3 3H12a3 3 0 0 1-3-3Z" fill="#8F4E22" opacity=".55"/><path d="M9 23.3a3 3 0 0 1 3-3h24a3 3 0 0 1 3 3V33a3 3 0 0 1-3 3H12a3 3 0 0 1-3-3Z" fill="#FFF6EA"/>` },
    web:      { name: 'Web',      bg: ['#6FAFBB', '#2E6F83'], art: `<circle cx="24" cy="24" r="12.5" fill="#F4FBFB"/><path d="m29.5 18.5-3.2 7.8-7.8 3.2 3.2-7.8Z" fill="#2E6F83"/><circle cx="24" cy="24" r="1.6" fill="#F4FBFB"/>` },
    mail:     { name: 'Mail',     bg: ['#7FA0D2', '#4263A4'], art: `<rect x="10" y="14.5" width="28" height="19" rx="3.5" fill="#F7F9FE"/><path d="m11.5 17 12.5 9 12.5-9" stroke="#4263A4" stroke-width="2.4" fill="none" stroke-linecap="round" stroke-linejoin="round"/>` },
    // No day or date: an installed icon is one drawing and cannot follow today. The red band is cut to the
    // tile's own curve, for Qt, which ignores the clip.
    calendar: { name: 'Calendar', bg: ['#FDFBF6', '#EAE4D6'], art: `<g fill="#C25A36"><path d="M2.607 15C2.936 11.026 3.789 8.211 6 6C9.6 2.4 14.8 2.4 24 2.4S38.4 2.4 42 6C44.211 8.211 45.064 11.026 45.393 15Z"/><rect x="25.8" y="27" width="4.4" height="4.4" rx="1.3"/></g><g fill="#1D2320"><rect x="11" y="20" width="4.4" height="4.4" rx="1.3"/><rect x="18.4" y="20" width="4.4" height="4.4" rx="1.3"/><rect x="25.8" y="20" width="4.4" height="4.4" rx="1.3"/><rect x="33.2" y="20" width="4.4" height="4.4" rx="1.3"/><rect x="11" y="27" width="4.4" height="4.4" rx="1.3"/><rect x="18.4" y="27" width="4.4" height="4.4" rx="1.3"/><rect x="33.2" y="27" width="4.4" height="4.4" rx="1.3"/><rect x="11" y="34" width="4.4" height="4.4" rx="1.3"/><rect x="18.4" y="34" width="4.4" height="4.4" rx="1.3"/><rect x="25.8" y="34" width="4.4" height="4.4" rx="1.3"/></g>` },
    terminal: { name: 'Terminal', bg: ['#343B36', '#151916'], art: `<path d="m13 18 6.5 6-6.5 6" stroke="#EDA06E" stroke-width="3" fill="none" stroke-linecap="round" stroke-linejoin="round"/><rect x="23.5" y="28.4" width="11.5" height="3" rx="1.5" fill="#ECE8DF"/>` },
    editor:   { name: 'Editor',     bg: ['#9484C6', '#57448A'], art: `<rect x="13" y="10" width="22" height="28" rx="3.5" fill="#FBF9FF"/><rect x="17" y="16" width="14" height="2.4" rx="1.2" fill="#57448A"/><rect x="17" y="21.5" width="10" height="2.4" rx="1.2" fill="#57448A" opacity=".55"/><rect x="17" y="27" width="13" height="2.4" rx="1.2" fill="#57448A" opacity=".55"/>` },
    notes:    { name: 'Notes',    bg: ['#F3D579', '#D9A92F'], art: `<path d="M12 13a3 3 0 0 1 3-3h18a3 3 0 0 1 3 3v15l-8 8H15a3 3 0 0 1-3-3Z" fill="#FFFBEC"/><path d="M36 28h-5a3 3 0 0 0-3 3v5Z" fill="#B88A1C"/><rect x="16.5" y="16" width="15" height="2.3" rx="1.15" fill="#B88A1C" opacity=".7"/><rect x="16.5" y="21.3" width="11" height="2.3" rx="1.15" fill="#B88A1C" opacity=".45"/>` },
    music:    { name: 'Music',    bg: ['#E48470', '#B4463B'], art: `<path d="M20 31.5V15.6a1.6 1.6 0 0 1 1.25-1.56l11-2.5A1.6 1.6 0 0 1 34.2 13.1V28.5" stroke="#FFF4F0" stroke-width="2.8" fill="none" stroke-linecap="round"/><ellipse cx="16.4" cy="31.6" rx="4.1" ry="3.5" fill="#FFF4F0"/><ellipse cx="30.6" cy="28.6" rx="4.1" ry="3.5" fill="#FFF4F0"/>` },
    photos:   { name: 'Photos',   bg: ['#8FBE9C', '#3C7B58'], art: `<circle cx="31.5" cy="16.5" r="4" fill="#FFF3C9"/><path d="m8 36 10.3-13.2a2 2 0 0 1 3.1 0L28 31l3.4-4a2 2 0 0 1 3 0L41 36Z" fill="#F3FBF4"/>` },
    settings: { name: 'Settings', bg: ['#99A29A', '#5A625B'], art: `<g fill="none" stroke="#F8FAF7" stroke-width="2.8" stroke-linecap="round"><path d="M12 17h13M31 17h5M12 31h5M23 31h13"/></g><circle cx="28" cy="17" r="3.6" fill="#F8FAF7"/><circle cx="20" cy="31" r="3.6" fill="#F8FAF7"/><path d="M12 24h24" stroke="#F8FAF7" stroke-width="2.8" stroke-linecap="round" opacity=".45"/>` },
    store:    { name: 'Software', bg: ['#4C7C63', '#1F3A2E'], art: `<path d="M24 9.5C17.4 15 14.3 23 16.2 34.5" stroke="#F0F6F1" stroke-width="3.1" fill="none" stroke-linecap="round"/><path d="M24 9.5c6.6 5.5 9.7 13.5 7.8 25" stroke="#F0F6F1" stroke-width="3.1" fill="none" stroke-linecap="round"/><path d="M19.1 26.6c3.1-2 6.7-2 9.8 0" stroke="#EDA06E" stroke-width="3.1" fill="none" stroke-linecap="round"/>` },
    monitor:  { name: 'Monitor',  bg: ['#56636E', '#2A333B'], art: `<path d="M9 27h7l3.2-9.5 5.6 15L28.6 22l2 5H39" stroke="#9FE0BC" stroke-width="2.8" fill="none" stroke-linecap="round" stroke-linejoin="round"/>` },
    chat:     { name: 'Chat',     bg: ['#74BBA4', '#2D7461'], art: `<path d="M12 14.5a4 4 0 0 1 4-4h16a4 4 0 0 1 4 4v11a4 4 0 0 1-4 4h-9.4l-6 5.2a.8.8 0 0 1-1.3-.6v-4.6A4 4 0 0 1 12 25.5Z" fill="#F2FBF8"/><circle cx="18.5" cy="20" r="1.7" fill="#2D7461"/><circle cx="24" cy="20" r="1.7" fill="#2D7461"/><circle cx="29.5" cy="20" r="1.7" fill="#2D7461"/>` },
    code:     { name: 'Builder',  bg: ['#E79F5D', '#B85C2A'], art: `<g fill="none" stroke="#FFF6EC" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"><path d="m18.5 17-7 7 7 7M29.5 17l7 7-7 7"/><path d="m26.4 13.5-4.8 21" opacity=".6"/></g>` },
    calc:     { name: 'Calculator', bg: ['#6E7A72', '#39423C'], art: `<rect x="13" y="9.5" width="22" height="29" rx="4" fill="#F4F6F2"/><rect x="16.5" y="13" width="15" height="6.5" rx="1.8" fill="#39423C"/><g fill="#39423C"><circle cx="19" cy="25" r="1.8"/><circle cx="24" cy="25" r="1.8"/><circle cx="19" cy="31.5" r="1.8"/><circle cx="24" cy="31.5" r="1.8"/></g><rect x="27.2" y="23.2" width="3.6" height="10.1" rx="1.8" fill="#C97D43"/>` },
    clock:    { name: 'Clock',    bg: ['#2F3A34', '#141A17'], art: `<circle cx="24" cy="24" r="13" fill="#F6F3EC"/><path d="M24 16v8.4l5.4 3.2" stroke="#1D2320" stroke-width="2.6" fill="none" stroke-linecap="round" stroke-linejoin="round"/><circle cx="24" cy="24" r="1.7" fill="#C25A36"/>` },
    maps:     { name: 'Maps',     bg: ['#B9D7A8', '#6FA36B'], art: `<path d="M8 30c8-9 14 3 22-6 4-4.5 7-5 10-5" stroke="#F6FBF2" stroke-width="4" fill="none" stroke-linecap="round"/><path d="M27 10.5a6.2 6.2 0 0 1 6.2 6.2c0 4.6-6.2 10.3-6.2 10.3s-6.2-5.7-6.2-10.3A6.2 6.2 0 0 1 27 10.5Z" fill="#C25A36"/><circle cx="27" cy="16.7" r="2.3" fill="#FFF4EC"/>` },
    weather:  { name: 'Weather',  bg: ['#8DB7D6', '#4C7FA8'], art: `<circle cx="19" cy="18.5" r="6" fill="#FFE39A"/><path d="M17.5 35a6 6 0 0 1-.6-11.97A8 8 0 0 1 32.4 24.6 5.3 5.3 0 0 1 32 35Z" fill="#F7FBFE"/>` },
    video:    { name: 'Video',    bg: ['#4B4F63', '#252838'], art: `<rect x="9.5" y="14" width="29" height="20" rx="4" fill="#F1F2F8"/><path d="m21.5 19.4 7.6 4.6-7.6 4.6Z" fill="#252838"/>` },
    draw:     { name: 'Sketch',   bg: ['#F1B6A1', '#D0705A'], art: `<path d="M12 35c3-9 8-13 12-12s2 7 6 7 6-6 7-13" stroke="#FFF7F3" stroke-width="3.2" fill="none" stroke-linecap="round"/><circle cx="12.5" cy="34.5" r="2.6" fill="#FFF7F3"/>` },
    books:    { name: 'Books',    bg: ['#B58A62', '#7A5234'], art: `<path d="M11 14.5c4.5-1.8 8.800-1.6 13 1 4.2-2.600 8.500-2.800 13-1v19c-4.500-1.800-8.800-1.600-13 1-4.200-2.600-8.500-2.800-13-1Z" fill="#FFF8EE"/><path d="M24 15.500v19" stroke="#7A5234" stroke-width="2"/>` },
    passwords:{ name: 'Keys',     bg: ['#55616B', '#2B343C'], art: `<circle cx="18.500" cy="24" r="6.200" fill="none" stroke="#F3D579" stroke-width="3.200"/><path d="M24.700 24H38m-4.800 0v4.600" stroke="#F3D579" stroke-width="3.200" fill="none" stroke-linecap="round"/>` },
    // Alder's own app for development environments.
    groves:   { name: 'Groves',   bg: ['#5F9A94', '#245258'], art: `<rect x="17.500" y="9.500" width="21" height="21" rx="5.500" fill="#F2FAF8" opacity=".42"/><rect x="9.500" y="17.500" width="21" height="21" rx="5.500" fill="#F4FBF9"/><path d="m15.200 24.200 3.800 3.800-3.800 3.800" stroke="#B85C2A" stroke-width="2.700" fill="none" stroke-linecap="round" stroke-linejoin="round"/><rect x="21.200" y="30.600" width="5.200" height="2.600" rx="1.300" fill="#245258"/>` },
    // Third-party defaults. These are neutral placeholders, deliberately not the vendors' icons; the real icons ship with each app.
    chrome:   { name: 'Chrome',   placeholder: true, bg: ['#FDFBF6', '#E6E0D2'], art: `<circle cx="24" cy="24" r="12.500" fill="#4F79A8"/><g fill="none" stroke="#FDFBF6" stroke-width="2.200"><ellipse cx="24" cy="24" rx="5.200" ry="12.500"/><path d="M11.500 24h25"/></g>` },
    vscode:   { name: 'VS Code',  placeholder: true, bg: ['#62A0DC', '#2A62A6'], art: `<g fill="none" stroke="#F4F9FE" stroke-width="2.900" stroke-linecap="round" stroke-linejoin="round"><path d="M20.500 12.500c-3.200 0-4.500 1.500-4.500 4.200v3.200c0 2.300-1 3.700-3.200 4.100 2.200.400 3.200 1.800 3.200 4.100v3.200c0 2.700 1.300 4.200 4.500 4.200"/><path d="M27.500 12.500c3.200 0 4.500 1.500 4.500 4.200v3.200c0 2.300 1 3.700 3.200 4.100-2.200.400-3.200 1.800-3.200 4.100v3.200c0 2.700-1.300 4.200-4.500 4.200"/></g>` },
    bazaar:   { name: 'Bazaar',   placeholder: true, bg: ['#E3B85C', '#B7801B'], art: `<path d="M13.500 18.500h21l-1.600 17a3 3 0 0 1-3 2.700H18.100a3 3 0 0 1-3-2.700Z" fill="#FFF9EA"/><path d="M19 22v-5.500a5 5 0 0 1 10 0V22" stroke="#FFF9EA" stroke-width="2.700" fill="none" stroke-linecap="round"/><circle cx="19" cy="23.500" r="1.700" fill="#8A5F0F"/><circle cx="29" cy="23.500" r="1.700" fill="#8A5F0F"/>` },
  };

  // Welcome's own app icon is the mark on the paper tile, in the colours those tiles already hold. No mockup draws it:
  // provisional, the owner reviews it later.
  const ink = APPS.store.bg[1], accent = APPS.code.bg[1];
  APPS.welcome = { name: 'Welcome', bg: APPS.calendar.bg, art: `<g transform="translate(7.2 7.5) scale(1.4)" fill="none" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2.6C7.2 6.6 4.9 12.6 6.3 21" stroke="${ink}"/><path d="M12 2.6c4.8 4 7.1 10 5.7 18.4" stroke="${ink}"/><path d="M8.4 15.2c2.3-1.5 4.9-1.5 7.2 0" stroke="${accent}"/></g>` };

  // Alder's own system surfaces (Welcome, the installer, the update card) carry the Alder mark tile. It is the same
  // drawing as the earlier 'store' icon; the store itself is now Bazaar.
  APPS.system = { ...APPS.store, name: 'Alder', alias: true };

  // The rest of the system's apps that the grid lists, in the same hand: one gradient, one plain object.
  // Their colours are the ones the tiles above already hold.
  const paper = APPS.calendar.bg[0];
  APPS.disks = { name: 'Disks', bg: APPS.passwords.bg, art: `<rect x="9.5" y="15" width="29" height="18" rx="4" fill="${paper}"/><path d="M9.5 26h29" stroke="${APPS.passwords.bg[1]}" stroke-width="1.8"/><circle cx="32.5" cy="29.6" r="1.6" fill="${APPS.files.bg[1]}"/><rect x="14" y="28.5" width="10" height="2.2" rx="1.1" fill="${APPS.passwords.bg[1]}"/>` };
  APPS.documents = { name: 'Documents', bg: APPS.draw.bg, art: `<path d="M13 13.5a3.5 3.5 0 0 1 3.5-3.5H28l7 7v17.5a3.5 3.5 0 0 1-3.5 3.5h-15a3.5 3.5 0 0 1-3.5-3.5Z" fill="${paper}"/><path d="M28 10v4.5a2.5 2.5 0 0 0 2.5 2.5H35Z" fill="${APPS.draw.bg[0]}"/><g fill="${APPS.draw.bg[1]}"><rect x="17.5" y="21.5" width="13" height="2.4" rx="1.2"/><rect x="17.5" y="26.5" width="13" height="2.4" rx="1.2" opacity=".55"/><rect x="17.5" y="31.5" width="8" height="2.4" rx="1.2" opacity=".55"/></g>` };
  APPS.accounts = { name: 'Online Accounts', bg: APPS.web.bg, art: `<g fill="none" stroke="${paper}" stroke-width="3" stroke-linecap="round"><circle cx="24" cy="24" r="5.2"/><path d="M29.2 18.8v7.4a3.9 3.9 0 0 0 7.8 0V24a13 13 0 1 0-5.4 10.5"/></g>` };
  APPS.contacts = { name: 'Contacts', bg: APPS.mail.bg, art: `<rect x="11" y="10" width="23" height="28" rx="4" fill="${paper}"/><circle cx="22.5" cy="19.5" r="4.4" fill="${APPS.mail.bg[1]}"/><path d="M15.5 32.5c.6-4.200 3.3-6.3 7-6.3s6.4 2.1 7 6.3Z" fill="${APPS.mail.bg[1]}"/><g fill="${paper}"><rect x="35.5" y="14" width="3" height="5.5" rx="1.5"/><rect x="35.5" y="21.3" width="3" height="5.5" rx="1.5"/><rect x="35.5" y="28.6" width="3" height="5.5" rx="1.5"/></g>` };
  APPS.characters = { name: 'Characters', bg: APPS.editor.bg, art: `<g fill="${paper}"><circle cx="17" cy="17" r="6"/><path d="M31 10.5 37.5 22h-13Z"/><rect x="11.5" y="26.500" width="11" height="11" rx="2.5"/><path d="m31 25.5 2 4.5 4.5 2-4.5 2-2 4.5-2-4.5-4.5-2 4.5-2Z"/></g>` };
  APPS.camera = { name: 'Camera', bg: APPS.calc.bg, art: `<path d="M9.5 19a3.5 3.5 0 0 1 3.5-3.500h4.5l2.2-3.2a2 2 0 0 1 1.6-.8h5.4a2 2 0 0 1 1.6.8l2.2 3.2H35a3.5 3.500 0 0 1 3.500 3.500v13.500A3.500 3.500 0 0 1 35 36H13a3.500 3.500 0 0 1-3.500-3.500Z" fill="${paper}"/><circle cx="24" cy="25.5" r="7" fill="${APPS.calc.bg[1]}"/><circle cx="24" cy="25.5" r="3.6" fill="${APPS.web.bg[0]}"/><circle cx="33.500" cy="20" r="1.5" fill="${APPS.files.bg[1]}"/>` };
  APPS.scanner = { name: 'Scanner', bg: APPS.chat.bg, art: `<path d="m14.5 11.5 21 8.500" stroke="${paper}" stroke-width="3.200" stroke-linecap="round"/><rect x="10" y="23" width="28" height="13" rx="3.500" fill="${paper}"/><rect x="14" y="27" width="20" height="2.400" rx="1.200" fill="${APPS.chat.bg[1]}"/><circle cx="33" cy="32.500" r="1.400" fill="${APPS.files.bg[1]}"/>` };
  APPS.usage = { name: 'Disk Usage', bg: APPS.bazaar.bg, art: `<g fill="none" stroke-width="7"><circle cx="24" cy="24" r="10.500" stroke="${paper}"/><path d="M24 13.500a10.500 10.500 0 0 1 9.100 15.750" stroke="${APPS.books.bg[1]}"/></g>` };
  APPS.logs = { name: 'Logs', bg: APPS.calendar.bg, art: `<g fill="${APPS.clock.bg[1]}"><rect x="17" y="13.500" width="20" height="2.800" rx="1.400"/><rect x="17" y="20" width="15" height="2.800" rx="1.400" opacity=".55"/><rect x="17" y="26.500" width="18" height="2.800" rx="1.400"/><rect x="17" y="33" width="12" height="2.800" rx="1.400" opacity=".55"/><circle cx="12" cy="14.900" r="1.900"/><circle cx="12" cy="21.400" r="1.900" opacity=".55"/><circle cx="12" cy="34.400" r="1.900" opacity=".55"/></g><circle cx="12" cy="27.900" r="1.900" fill="${APPS.code.bg[1]}"/>` };
  APPS.remote = { name: 'Connections', bg: APPS.video.bg, art: `<rect x="9.500" y="11" width="23" height="17" rx="3.500" fill="${paper}" opacity=".45"/><rect x="15.500" y="19" width="23" height="17" rx="3.500" fill="${paper}"/><path d="m23.500 23 8 5.200-3.800.700-1.800 3.500Z" fill="${APPS.video.bg[1]}"/>` };
  // A window that is nobody's: the desk's own file picker or permission question when no app is named.
  APPS.dialog = { name: 'Dialog', bg: APPS.settings.bg, art: `<rect x="11" y="12.5" width="26" height="23" rx="4.5" fill="${paper}"/><path d="M11 19.5h26" stroke="${APPS.settings.bg[1]}" stroke-width="1.8"/><circle cx="16" cy="16.2" r="1.3" fill="${APPS.settings.bg[1]}"/><circle cx="20.5" cy="16.2" r="1.3" fill="${APPS.settings.bg[1]}"/>` };

  // The default taskbar pins since the default-apps decision: Files, Chrome, Terminal, VS Code, Editor, Groves, Bazaar, Settings.
  const PINS = ['files', 'chrome', 'terminal', 'vscode', 'editor', 'groves', 'bazaar', 'settings'];

  // ---------- distribution marks ----------
  // Distribution logos are trademarks. Groves shows a neutral monogram tile instead: one letter on a colour from
  // Alder's accent family (never copper, which is reserved for focus and the primary action).
  const DISTROS = {
    ubuntu:   { name: 'Ubuntu',   ver: '26.04 LTS',  letter: 'U', c: ['#CB9A3F', '#A8761B'], pm: 'apt',    image: 'quay.io/toolbx/ubuntu-toolbox:26.04' },
    fedora:   { name: 'Fedora',   ver: '45',         letter: 'F', c: ['#5B8CAB', '#3B6E8F'], pm: 'dnf',    image: 'registry.fedoraproject.org/fedora-toolbox:45' },
    arch:     { name: 'Arch Linux', ver: 'rolling',  letter: 'A', c: ['#73818C', '#4C5A65'], pm: 'pacman', image: 'quay.io/toolbx/arch-toolbox:latest' },
    debian:   { name: 'Debian',   ver: '13',         letter: 'D', c: ['#C7675E', '#A23F36'], pm: 'apt',    image: 'quay.io/toolbx-images/debian-toolbox:13' },
    opensuse: { name: 'openSUSE', ver: 'Tumbleweed', letter: 'S', c: ['#5F9879', '#3E7D5A'], pm: 'zypper', image: 'registry.opensuse.org/opensuse/distrobox:latest' },
    rocky:    { name: 'Rocky Linux', ver: '10',      letter: 'R', c: ['#7A68AD', '#57448A'], pm: 'dnf',    image: 'quay.io/toolbx-images/rockylinux-toolbox:10' },
  };
  function distro(key, size = 44) {
    const d = DISTROS[key];
    if (!d) { console.error('missing distro', key); return ''; }
    return `<span class="dmark" style="width:${size}px;height:${size}px;border-radius:${Math.round(size * 0.27)}px;font-size:${(size * 0.5).toFixed(1)}px;background:linear-gradient(${d.c[0]},${d.c[1]})">${d.letter}</span>`;
  }

  let uid = 0;
  function appIcon(key, size = 44) {
    const a = APPS[key];
    if (!a) { console.error('missing app', key); return ''; }
    const id = `ai${uid++}`;
    // squircle path (superellipse-ish) on a 48 grid
    const sq = 'M24 2.4c9.200 0 14.400 0 18 3.600S45.600 14.800 45.600 24s0 14.400-3.600 18-8.800 3.600-18 3.600-14.400 0-18-3.600S2.400 33.200 2.400 24s0-14.400 3.600-18 8.800-3.600 18-3.600Z';
    return `<svg class="app-icon" width="${size}" height="${size}" viewBox="0 0 48 48">
      <defs><linearGradient id="${id}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${a.bg[0]}"/><stop offset="1" stop-color="${a.bg[1]}"/></linearGradient>
      <clipPath id="${id}c"><path d="${sq}"/></clipPath>
      <linearGradient id="${id}h" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".55"/><stop offset=".5" stop-color="#fff" stop-opacity="0"/><stop offset="1" stop-color="#000" stop-opacity=".18"/></linearGradient></defs>
      <g clip-path="url(#${id}c)"><rect width="48" height="48" fill="url(#${id})"/>${a.art}</g>
      <path d="${sq}" fill="none" stroke="url(#${id}h)" stroke-width="1.100"/></svg>`;
  }

  // ---------- windows ----------
  // Window controls as libadwaita draws them (Alder's own apps are GTK 4 + libadwaita): three 24 px circles,
  // minimise, maximise, close, in the order Alder sets through gtk-decoration-layout.
  function winControls() {
    return `<div class="wc"><span>${icon('minus', 14, 2)}</span><span>${icon('square', 10, 2.4)}</span><span class="close">${icon('x', 14, 2)}</span></div>`;
  }
  function win(o, body) {
    const st = `left:${o.x}px;top:${o.y}px;width:${o.w}px;height:${o.h}px;${o.style || ''}`;
    return `<section class="win ${o.active ? 'active' : ''} ${o.cls || ''}" style="${st}">${body}</section>`;
  }

  function desk(mood, inner, cls = '') {
    return `<div class="desk theme-${mood === 'dusk' ? 'dark' : 'light'} ${cls}" data-wallpaper="${mood}"><div class="wall">${wallpaper(mood)}</div>${inner}</div>`;
  }

  window.Alder = { wallpaper, icon, mark, appIcon, APPS, PINS, DISTROS, distro, win, winControls, desk, rng, mix };
})();

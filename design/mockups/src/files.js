// Files (dev.alderlinux.Files): Alder's own file manager, GTK 4 + libadwaita, after 1.0.
// One story across the pages: Rowan's laptop. ~/Projects/alder is a git checkout with three changes; the groves are
// real folders, ~/Groves/<name>, which is each grove's home; a USB stick holds a trip's photos on their way to Pictures.
// The desk's Files window (apps.js, AlderApps.files) is this app too.
(function () {
  const { icon, appIcon, win, winControls, distro, wallpaper } = Alder, { gchip } = Shell, { miniDesk } = AlderApps;

  // Two glyphs Lucide's set here lacks, drawn on the same 24 grid.
  Object.assign(window.ICONS, {
    eject: '<path d="M12 5 4.5 14h15Z"/><path d="M5 19h14"/>',
    'git-commit': '<circle cx="12" cy="12" r="3.2"/><path d="M3 12h5.8M15.2 12H21"/>',
    'arrow-up-down': '<path d="m21 16-4 4-4-4"/><path d="M17 20V4"/><path d="m3 8 4-4 4 4"/><path d="M7 4v16"/>',
  });

  // ---------- icons and thumbnails ----------
  let uid = 0;
  // A folder: Alder's copper folder; `glyph` is a symbolic icon pressed into the front; `c` tints it (a grove's folder).
  function folder(s = 64, glyph = '', c = null) {
    const id = `ff${uid++}`, back = c ? c[1] : '#B26D36', b0 = c ? c[0] : '#C98349';
    const f0 = c ? `color-mix(in srgb, ${c[0]} 62%, #fff)` : '#F2C08A', f1 = c ? `color-mix(in srgb, ${c[0]} 86%, #fff)` : '#DF9C5E';
    const ink = c ? c[1] : '#8F4E22';
    return `<svg class="fl-folder" width="${s}" height="${s}" viewBox="0 0 64 64"><defs>
      <linearGradient id="${id}b" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${b0}"/><stop offset="1" stop-color="${back}"/></linearGradient>
      <linearGradient id="${id}f" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${f0}"/><stop offset="1" stop-color="${f1}"/></linearGradient></defs>
      <path d="M5 15a5 5 0 0 1 5-5h13.6a5 5 0 0 1 3.7 1.64l2.7 2.96A5 5 0 0 0 33.7 16.24H54a5 5 0 0 1 5 5V48a5 5 0 0 1-5 5H10a5 5 0 0 1-5-5Z" fill="url(#${id}b)"/>
      <path d="M5 25.5a5 5 0 0 1 5-5h44a5 5 0 0 1 5 5V48a5 5 0 0 1-5 5H10a5 5 0 0 1-5-5Z" fill="url(#${id}f)"/>
      <path d="M5.5 25.5A4.5 4.5 0 0 1 10 21h44a4.5 4.5 0 0 1 4.5 4.5" fill="none" stroke="#fff" stroke-opacity=".55"/>
      ${glyph ? `<g transform="translate(23.5 28.5) scale(.71)" stroke="${ink}" stroke-opacity=".62" fill="none" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round">${window.ICONS[glyph]}</g>` : ''}</svg>`;
  }
  const GC = { work: Alder.DISTROS.ubuntu.c, rust: Alder.DISTROS.fedora.c, sandbox: Alder.DISTROS.arch.c, data: Alder.DISTROS.debian.c };
  const LETTER = { work: 'U', rust: 'F', sandbox: 'A', data: 'D' }, DK = { work: 'ubuntu', rust: 'fedora', sandbox: 'arch', data: 'debian' };
  // A grove's home: its folder in the grove's colour, with the distribution's monogram on the front.
  const groveFolder = (g, s = 64) => folder(s, '', GC[g]).replace('</svg>',
    `<text x="32" y="45.5" text-anchor="middle" font-family="Inter" font-weight="700" font-size="15" fill="${GC[g][1]}" fill-opacity=".78">${LETTER[g]}</text></svg>`);

  // A photo: a framing of Fen at some hour. Each photo is a crop of the full scene (centre cx, cy as fractions, zoom),
  // so a trip's worth of photos has close-ups of trees, the sun on the water, wide views; f is a CSS filter for the light.
  function photo(w, h, [seed, mood, f, cx = .5, cy = .5, z = 1], r = 6) {
    const W = 1728, H = 1080, cw = W / z, ch = Math.min(H / z * 1.0, cw * h / w);
    const x = Math.max(0, Math.min(W - cw, cx * W - cw / 2)), y = Math.max(0, Math.min(H - ch, cy * H - ch / 2));
    return `<div class="fl-ph" style="width:${w}px;height:${h}px;border-radius:${r}px;${f ? `filter:${f}` : ''}">${wallpaper(mood, W, H, seed)
      .replace('<svg ', '<svg style="position:absolute;inset:0;width:100%;height:100%" ').replace(`viewBox="0 0 ${W} ${H}"`, `viewBox="${x.toFixed(0)} ${y.toFixed(0)} ${cw.toFixed(0)} ${ch.toFixed(0)}"`)}</div>`;
  }
  const PH = [ // seed, mood, filter, cx, cy, zoom
    [11, 'dawn', '', .72, .52, 2.4], [23, 'dawn', 'hue-rotate(-14deg) saturate(1.15)', .12, .66, 3], [7, 'dusk', '', .7, .55, 1.6], [31, 'dawn', 'saturate(.8) brightness(1.04)', .5, .5, 1],
    [42, 'dawn', 'hue-rotate(18deg)', .9, .75, 3.6], [5, 'dusk', 'hue-rotate(-10deg) brightness(1.15)', .3, .3, 2.2], [64, 'dawn', 'sepia(.25)', .45, .7, 2.6], [19, 'dawn', 'hue-rotate(-28deg) saturate(1.3)', .1, .72, 2.6],
    [77, 'dusk', 'saturate(1.3) brightness(1.25)', .6, .62, 3], [88, 'dawn', 'brightness(.96) contrast(1.05)', .2, .8, 2], [3, 'dawn', 'hue-rotate(8deg) saturate(.9)', .5, .45, 1.3], [56, 'dusk', 'brightness(1.4) saturate(.8)', .93, .72, 2.2],
    [14, 'dawn', 'hue-rotate(-40deg) saturate(1.4) brightness(1.05)', .36, .58, 2], [29, 'dawn', 'grayscale(.85) contrast(1.1)', .62, .66, 3.4], [91, 'dusk', '', .05, .7, 2.4], [47, 'dawn', 'hue-rotate(30deg) saturate(.7)', .55, .3, 1.8],
  ];
  const ph = (i, w, h, r) => photo(w, h, PH[i % PH.length], r);

  // A page with its first lines drawn small: text, markdown, code. lines: [[text, style], ...]
  const page = (lines, o = {}) => `<div class="fl-page ${o.dark ? 'code' : ''}" style="width:${o.w || 58}px;height:${o.h || 76}px">
    ${lines.map(([t, s]) => `<div style="${s || ''}">${t || '&nbsp;'}</div>`).join('')}${o.tag ? `<span class="fl-ext" style="background:${o.tag[1]}">${o.tag[0]}</span>` : ''}</div>`;
  const MD = [['# Alder', 'font-weight:800;font-size:5.4px'], [''], ['A calm desktop on Fedora'], ['bootc, with KWin and a'], ['GTK 4 shell in Rust.'], [''], ['## Status', 'font-weight:800'], ['- Phase 0: done'], ['- M1: the shell'], ['- Groves first'], [''], ['## Build', 'font-weight:800']];
  const TOML = [['[workspace]', 'color:#B85C2A'], ['members = [', ''], ['  "crates/*",', 'color:#3E7D5A'], [']', ''], [''], ['[workspace.package]', 'color:#B85C2A'], ['edition = "2024"', ''], ['license = "GPL-3.0"', ''], [''], ['[profile.release]', 'color:#B85C2A'], ['lto = "thin"', '']];
  const RS = [['use gtk4::prelude::*;', 'color:#A592D8'], [''], ['fn main() {', 'color:#E0B04E'], ['  let app = App::new(', ''], ['    "dev.alder.Shell");', 'color:#6DB58C'], ['  app.run()', ''], ['}', '']];
  // A PDF's first page: a heading, a paragraph, a figure.
  const pdf = (title, o = {}) => `<div class="fl-page pdf" style="width:${o.w || 58}px;height:${o.h || 76}px"><b>${title}</b><i></i><i></i><i style="width:70%"></i>
    <div class="fig">${o.fig || '<em style="height:40%"></em><em style="height:72%"></em><em style="height:55%"></em><em style="height:90%"></em>'}</div><i></i><i style="width:80%"></i><span class="fl-ext" style="background:#B5443A">PDF</span></div>`;
  const sheet = () => `<div class="fl-page sheet" style="width:58px;height:76px">${Array.from({ length: 9 }, (_, r) => `<div>${'<i></i>'.repeat(4)}</div>`).join('')}<span class="fl-ext" style="background:#3E7D5A">ODS</span></div>`;
  const shot = (w = 92, h = 58) => `<div class="fl-ph shot" style="width:${w}px;height:${h}px"><div class="theme-light" style="position:absolute;inset:0">${miniDesk('dawn')}</div></div>`;
  const svgArt = (w = 88, h = 62) => `<div class="fl-ph diag" style="width:${w}px;height:${h}px"><svg viewBox="0 0 88 62" width="${w}" height="${h}">
    <rect x="6" y="8" width="24" height="14" rx="3" fill="#3E7D5A22" stroke="#3E7D5A"/><rect x="58" y="8" width="24" height="14" rx="3" fill="#2F6F8322" stroke="#2F6F83"/>
    <rect x="32" y="40" width="24" height="14" rx="3" fill="#B85C2A22" stroke="#B85C2A"/><path d="M18 22v9h26v9M70 22v9H44" fill="none" stroke="#8A857C" stroke-width="1"/></svg></div>`;
  // A flame graph: the profile a cargo bench left in the rust grove.
  const flame = (w = 88, h = 62) => {
    const r = Alder.rng(9), rows = [];
    for (let y = 0; y < 7; y++) { let x = 2 + y * 3 * r(); while (x < w - 6) { const ww = 6 + r() * (34 - y * 3); if (r() > .18 + y * .09) rows.push(`<rect x="${x.toFixed(1)}" y="${h - 8 - y * 7.6}" width="${Math.min(ww, w - 2 - x).toFixed(1)}" height="6.6" rx="1" fill="${['#E0733A', '#E8913F', '#E0B04E', '#D9583A'][Math.floor(r() * 4)]}"/>`); x += ww + 1; } }
    return `<div class="fl-ph" style="width:${w}px;height:${h}px;background:#FBF4EA"><svg viewBox="0 0 ${w} ${h}" width="${w}" height="${h}">${rows.join('')}</svg></div>`;
  };
  const video = (i, w, h, dur) => `<div style="position:relative">${ph(i, w, h)}<span class="fl-dur">${icon('play', 8, 3)}${dur}</span></div>`;
  // A file with no preview: a document glyph with its type.
  const plain = (label, tint, glyph = 'file-text') => `<div class="fl-page plain" style="width:58px;height:76px"><span class="g" style="color:${tint}">${icon(glyph, 22, 1.6)}</span><span class="fl-ext" style="background:${tint}">${label}</span></div>`;

  // ---------- the sidebar ----------
  // o.current: the place shown; o.groves: { name: 'run' | '' }; o.usb: the stick's state
  const GROVES = [['work', 'run'], ['rust', 'run'], ['sandbox', ''], ['data', '']];
  function side(o = {}) {
    const cur = o.current || 'home';
    const row = (key, ic, label, tail = '') => `<div class="row ${cur === key ? 'on' : ''}">${ic}<span class="nm">${label}</span>${tail}</div>`;
    const i = n => icon(n, 16);
    const meter = (pct, warn) => `<span class="fl-meter ${warn ? 'warn' : ''}"><b style="width:${pct}%"></b></span>`;
    return `<aside class="side fl-side">
      <div class="fl-brand">${appIcon('files', 22)}<b>Files</b><div style="flex:1"></div><span class="tool" style="width:28px;height:28px">${icon('square-plus', 16)}</span></div>
      ${row('home', i('house'), 'Home')}${row('recent', i('clock'), 'Recents')}${row('starred', i('star'), 'Starred')}
      ${row('projects', i('folder-git-2'), 'Projects')}${row('downloads', i('download'), 'Downloads', o.dl ? `<span class="tail"><span class="badge" style="background:var(--fill-3);color:var(--ink-2)">${o.dl}</span></span>` : '')}
      ${row('pictures', i('image'), 'Pictures')}
      <h6>Groves</h6>
      ${GROVES.map(([g, st]) => row('g-' + g, distro(DK[g], 18), g, `<span class="tail"><span class="sdot ${st}"></span></span>`)).join('')}
      <h6>Devices</h6>
      ${row('laptop', i('laptop'), 'This laptop', `<span class="tail fl-free">212 GB free</span>`)}
      ${o.usb === false ? '' : row('usb', i('usb'), 'KINGSTON', `<span class="tail fl-eject">${o.usbBusy ? `<span class="fl-spin"></span>` : icon('eject', 15)}</span>`)}
      <h6>Network</h6>
      ${row('nas', i('server'), 'nas · Photos')}
      <div class="row fl-add">${icon('plus', 16)}<span>Connect to server…</span></div>
      <div style="flex:1"></div>
      ${row('trash', i('trash-2'), 'Trash', '<span class="tail">12</span>')}
    </aside>`;
  }

  // ---------- the header bar, tabs and footer ----------
  // o.path: [[glyph html, label], ...] (last is current); o.view: 'grid' | 'list'; o.pane: details pane open;
  // o.search: html that takes the path bar's place; o.ops: { pct } the operations button with its ring
  function head(o = {}) {
    const path = o.path || [[icon('house', 15), 'Home']];
    const crumbs = path.map(([g, l], i) => `<span class="${i === path.length - 1 ? 'cur' : ''}">${g || ''}${l}</span>`).join(`<em>${icon('chevron-right', 13, 2)}</em>`);
    const ring = o.ops ? (() => {
      const C = 2 * Math.PI * 8.5, p = o.ops.pct / 100;
      return `<span class="tool on fl-ops"><svg width="22" height="22" viewBox="0 0 22 22"><circle cx="11" cy="11" r="8.5" fill="none" stroke="var(--fill-3)" stroke-width="2.4"/>
        <circle cx="11" cy="11" r="8.5" fill="none" stroke="var(--accent)" stroke-width="2.4" stroke-linecap="round" stroke-dasharray="${(C * p).toFixed(1)} ${C.toFixed(1)}" transform="rotate(-90 11 11)"/>${o.ops.attn ? '<circle cx="18" cy="4" r="3.6" fill="var(--warn)" stroke="var(--paper)" stroke-width="1.6"/>' : ''}</svg></span>`;
    })() : '';
    return `<div class="head fl-head">
      <span class="tool">${icon('chevron-left', 18, 2)}</span><span class="tool ${o.fwd ? '' : 'dis'}">${icon('chevron-right', 18, 2)}</span>
      ${o.search || `<div class="pathbar fl-path">${crumbs}${o.pathTail || ''}</div>`}
      ${ring}
      ${o.search ? '' : `<span class="tool">${icon('search', 17)}</span>`}
      <span class="seg fl-view"><span class="${o.view === 'list' ? '' : 'on'}">${icon('layout-grid', 15)}</span><span class="${o.view === 'list' ? 'on' : ''}">${icon('list', 16)}</span></span>
      <span class="tool ${o.pane ? 'on' : ''}">${icon('panel-right', 17)}</span><span class="tool">${icon('menu', 17)}</span>
      <span style="width:1px;height:18px;background:var(--hairline-strong);margin:0 4px"></span>${winControls()}</div>`;
  }
  // AdwTabBar: tabs share the width; each carries its place's glyph.
  const tabs = list => `<div class="fl-tabs">${list.map(([g, l, on]) => `<div class="fl-tab ${on ? 'on' : ''}">${g}<span>${l}</span>${on ? `<span class="x">${icon('x', 13, 2)}</span>` : ''}</div>`).join('')}<span class="tool" style="width:30px;height:30px;margin-left:2px">${icon('plus', 16)}</span></div>`;
  const foot = (l, r = '') => `<div class="fl-foot">${l}<div style="flex:1"></div>${r}</div>`;

  // The window. p: { head, tabs, body, pane, foot, overlay }
  function app(o, p) {
    return win({ x: o.x, y: o.y, w: o.w, h: o.h, active: o.active !== false, cls: 'fl' }, `
      <div class="split">${side(o.side)}
        <div class="main">${p.head}${p.tabs || ''}
          <div class="fl-mid"><div class="fl-content">${p.body}</div>${p.pane || ''}</div>
          ${p.foot || ''}</div>
      </div>${p.overlay || ''}`);
  }

  // ---------- grid ----------
  // A tile: { art, name, meta, sel, hover, emblem, dim, cut }
  const tile = t => `<div class="fl-tile ${t.sel ? 'sel' : ''} ${t.hover ? 'hover' : ''} ${t.dim ? 'dim' : ''}">
    <div class="art">${t.art}${t.emblem ? `<span class="fl-emb">${t.emblem}</span>` : ''}${t.star ? `<span class="fl-star">${icon('star', 11, 2.4)}</span>` : ''}</div>
    <div class="nm">${t.name}</div>${t.meta ? `<div class="mt">${t.meta}</div>` : ''}</div>`;
  const grid = (tiles, cls = '') => `<div class="fl-grid ${cls}">${tiles.map(tile).join('')}</div>`;
  const sect = (label, right = '') => `<div class="fl-sect"><span class="label">${label}</span>${right}</div>`;

  // ---------- 15: Home, grid ----------
  function home() {
    const recent = (art, name, where, when, wide) => `<div class="fl-rc card"><div class="pv ${wide ? 'wide' : ''}">${art}</div><div class="tx"><b>${name}</b><small>${where} · ${when}</small></div></div>`;
    const strip = `<div class="fl-recent">
      ${recent(ph(2, 214, 96, 0), 'IMG_4790.HEIC', 'Pictures › Lisbon', '2 min ago', 1)}
      ${recent(`<div class="fl-pv-page">${page(MD, { w: 120, h: 156 })}</div>`, 'README.md', 'Projects › alder', '14 min ago')}
      ${recent(`<div class="fl-pv-page">${pdf('Lease renewal 2027', { w: 120, h: 156 })}</div>`, 'lease-renewal-2027.pdf', 'Downloads', 'yesterday')}
      ${recent(`<div style="position:absolute;inset:0;display:grid;place-items:center">${shot(214, 96)}</div>`, 'Screenshot 08-02-11.png', 'Pictures › Screenshots', 'today', 1)}
    </div>`;
    const F = (g, n, m, x = {}) => ({ art: folder(80, g), name: n, meta: m, ...x });
    // Name, folders first, case-insensitive (claim FL3): the order the section header names.
    const tiles = [
      F('', 'Desktop', 'Empty'), F('file-text', 'Documents', '38 items'), F('download', 'Downloads', '6 items'),
      { art: folder(80, 'boxes', ['#5F9A94', '#245258']), name: 'Groves', meta: '4 groves' },
      F('music', 'Music', '214 items'), F('image', 'Pictures', '1,206 items', { sel: true }),
      F('folder-git-2', 'Projects', '9 repositories', { star: true }), F('', 'Public', 'Empty'), F('video', 'Videos', '17 items'),
      { art: sheet(), name: 'budget-2027.ods', meta: '48 KB' },
      { art: pdf('Curriculum vitae', { fig: '' }), name: 'cv-rowan-2026.pdf', meta: '96 KB' },
      { art: plain('ZIP', '#56636E', 'file-archive'), name: 'fonts-backup.zip', meta: '86 MB' },
      { art: `<div class="fl-ph-wrap">${svgArt()}</div>`, name: 'keymap.svg', meta: '18 KB' },
      { art: `<div class="fl-ph-wrap">${ph(9, 92, 62)}</div>`, name: 'rowan.jpg', meta: '2.1 MB' },
      { art: pdf('Tax return 2025'), name: 'tax-return-2025.pdf', meta: '412 KB', hover: true },
      { art: page([['Groceries', 'font-weight:800;font-size:5.4px'], [''], ['- oat milk'], ['- lemons ×4'], ['- sourdough'], ['- coffee beans'], ['- miso'], [''], ['Pharmacy', 'font-weight:800'], ['- plasters']]), name: 'todo.txt', meta: '1 KB' },
      { art: `<div class="fl-ph-wrap">${video(8, 92, 62, '1:12')}</div>`, name: 'tram-28.mov', meta: '212 MB' },
    ];
    return `<div class="fl-pad">${sect('Continue', `<span class="fl-sect-r">${icon('clock', 13, 2)}Recents</span>`)}${strip}
      ${sect('In Home', `<span class="fl-sort">Name${icon('arrow-down', 12, 2.2)}<span class="faint">· folders first</span></span>`)}${grid(tiles)}</div>`;
  }

  // ---------- 15b: a project in list view ----------
  const gb = (k, t) => `<span class="fl-git ${k}" title="${t || ''}">${k === 'm' ? 'M' : k === 'a' ? 'A' : k === 'u' ? 'U' : k === 'd' ? 'D' : '•'}</span>`;
  // A list row: [glyph html, name, git, size, modified, opts]
  function lrow([g, name, git, size, mod, x = {}]) {
    return `<div class="fl-tr ${x.sel ? 'sel' : ''} ${x.hover ? 'hover' : ''} ${x.ign ? 'ign' : ''}">
      <span class="ic">${g}</span><span class="nm"><b>${name}</b>${x.note ? `<small>${x.note}</small>` : ''}</span>
      <span class="gt">${git || ''}</span><span class="c">${size}</span><span class="c wd">${mod}</span></div>`;
  }
  const fi = (kind, c) => `<span class="fl-fi" style="--c:${c}">${icon(kind, 15)}</span>`;
  const sf = (g = '') => folder(26, g);
  function projectList() {
    const open = (app, name) => `<span class="btn sm" role="button" aria-label="Open in ${name}" title="Open in ${name}">${appIcon(app, 18)}<span><span class="fl-verb">Open in </span>${name}</span></span>`;
    const strip = `<div class="fl-proj">
      <div class="fl-summary"><span class="gico" style="width:36px;height:36px;border-radius:10px;background:var(--accent-soft);color:var(--accent-text)">${icon('git-branch', 18)}</span>
      <div class="t"><b>alder <span class="fl-branch">${icon('git-branch', 12, 2.2)}main</span><span class="fl-ahead">↑2</span></b>
        <small>4 changed, 1 new · last commit 2 hours ago</small></div></div>
      <div class="fl-proj-actions">
        ${open('terminal', 'Terminal')}${open('vscode', 'VS Code')}
        <span class="btn sm fl-split"><span>${distro('fedora', 16)}rust</span><i></i>${icon('chevron-down', 13, 2)}</span>
      </div>
    </div>`;
    const rows = [
      [sf(), '.github', '', '3 items', '9 Dec'],
      [sf(), 'crates', gb('dot'), '6 items', 'Today, 07:40', { note: '1 changed inside' }],
      [sf(), 'design', gb('dot'), '9 items', 'Today, 08:02', { note: '1 changed inside' }],
      [sf(), 'docs', '', '31 items', 'Yesterday'],
      [sf(), 'image', '', '12 items', '10 Dec'],
      [sf(), 'tools', '', '6 items', 'Today, 06:51'],
      [sf(), 'target', '', '18.2 GB', 'Today, 08:13', { ign: true, note: 'ignored by .gitignore · build output' }],
      [fi('file-code', '#B85C2A'), 'Cargo.toml', gb('m'), '1.2 KB', 'Today, 07:40'],
      [fi('file-code', '#8A857C'), 'Cargo.lock', '', '96 KB', 'Today, 07:40'],
      [fi('file-text', '#57448A'), 'README.md', gb('m'), '8.4 KB', 'Today, 08:02', { sel: true }],
      [fi('file-text', '#57448A'), 'CONTRIBUTING.md', '', '3.1 KB', '28 Nov'],
      [fi('file-text', '#8A857C'), 'LICENSE', '', '35 KB', '2 Nov'],
      [fi('file-code', '#3B6E8F'), 'Justfile', gb('a'), '640 B', 'Today, 07:58', { hover: true }],
      [fi('file-code', '#8A857C'), '.gitignore', '', '212 B', '4 Nov'],
    ];
    const th = `<div class="fl-th"><span class="nm on">Name${icon('arrow-up', 12, 2.2)}</span><span class="gt">Git</span><span class="c">Size</span><span class="c wd">Modified</span></div>`;
    return `${strip}<div class="fl-table">${th}<div class="fl-rows">${rows.map(lrow).join('')}</div></div>`;
  }
  function readmePane() {
    const md = `<div class="fl-md"><h1>Alder</h1><p>A calm Linux desktop on Fedora bootc: KWin, a GTK 4 shell written in Rust, and groves for development.</p>
      <h2>Status</h2><ul><li>Phase 0: the image boots and updates</li><li class="add">M1: the shell, taskbar and launcher</li><li>Groves before 1.0</li></ul>
      <h2>Building</h2><pre>just image &amp;&amp; just vm</pre></div>`;
    const kv = (k, v) => `<div class="kv"><span>${k}</span><b>${v}</b></div>`;
    return `<aside class="fl-pane">
      <div class="pv doc">${md}</div>
      <div class="ttl"><b>README.md</b><small>Markdown document · 8.4 KB</small></div>
      <div class="fl-acts"><span class="btn primary fl-split"><span>${appIcon('editor', 18)}Open in Editor</span><i></i>${icon('chevron-down', 13, 2)}</span>
        <span class="tool">${icon('star', 16)}</span><span class="tool">${icon('share-2', 16)}</span><span class="tool">${icon('ellipsis', 16)}</span></div>
      <div class="fl-gitcard"><div class="h">${gb('m')}<b>Changed, not committed</b><span class="num"><em class="plus">+12</em> <em class="minus">−3</em></span></div>
        <div class="diff"><div class="dl add">+ - M1: the shell, taskbar and launcher</div><div class="dl del">− - M1: the shell</div></div></div>
      <div class="fl-kv">${kv('Modified', 'Today, 08:02')}${kv('Created', '2 Nov 2026')}${kv('Where', '~/Projects/alder')}${kv('Opens with', 'Text (default)')}</div>
    </aside>`;
  }

  // ---------- 15c: a grove's home, dark ----------
  function groveHome() {
    const banner = `<div class="fl-grove">${distro('fedora', 40)}
      <div class="t"><b>rust <span class="pill run" style="height:20px;font-size:11px">Running</span></b>
      <small>The grove’s home folder: inside <b>rust</b> this is <span class="mono">~</span>. Fedora 45, limited to 6 cores and 8 GB.</small></div>
      <div style="flex:1"></div>
      <span class="btn sm primary">${icon('square-terminal', 15)}Open in Terminal</span><span class="btn sm">${icon('code', 15)}Open in VS Code</span><span class="btn sm">${icon('arrow-up-right', 14, 2)}Groves</span></div>`;
    const F = (g, n, m, x = {}) => ({ art: folder(80, g), name: n, meta: m, ...x });
    const tiles = [
      F('folder-git-2', 'Projects', 'Your ~/Projects', { emblem: icon('link', 11, 2.4) }),
      F('', 'scratch', '23 items', { sel: true }), F('chart-line', 'bench', '8 items'), F('download', 'Downloads', '2 items'),
      F('', 'crates-cache', '1.4 GB', { dim: true }),
      { art: flame(), name: 'flamegraph.svg', meta: '1.8 MB' },
      { art: page(RS, { dark: true, tag: ['RS', '#B85C2A'] }), name: 'tokenizer.rs', meta: '6 KB' },
      { art: page([['# perf, 10 Dec', 'font-weight:800;font-size:5.4px'], [''], ['lexer: -18% after'], ['interning idents'], [''], ['parse: flat'], [''], ['todo: profile the'], ['release build']]), name: 'perf-notes.md', meta: '2 KB' },
      { art: page([['[toolchain]', 'color:#B85C2A'], ['channel = "1.92"'], ['components = ['], ['  "clippy",', 'color:#3E7D5A'], ['  "rust-src",', 'color:#3E7D5A'], [']']], { tag: ['TOML', '#B85C2A'] }), name: 'rust-toolchain.toml', meta: '140 B' },
      { art: plain('LOG', '#56636E', 'scroll-text'), name: 'build.log', meta: '310 KB' },
      { art: plain('JSON', '#B7801B', 'file-code'), name: 'hyperfine.json', meta: '22 KB' },
      { art: page([['ideas', 'font-weight:800;font-size:5.4px'], [''], ['- arena for tokens'], ['- SIMD for the'], ['  ident scan'], ['- try cranelift'], ['  for debug builds']]), name: 'ideas.txt', meta: '480 B' },
    ];
    return `<div class="fl-pad">${banner}${sect('In rust', `<span class="fl-sort">Modified${icon('arrow-down', 12, 2.2)}<span class="faint">· 18 hidden (.cargo, .rustup, …)</span></span>`)}${grid(tiles)}</div>`;
  }
  // A menu on a folder in a grove: open it in the grove's terminal or editor, or on the host.
  function groveMenu(x, y) {
    const mi = (ic, l, tail = '', cls = '') => `<div class="mi ${cls}">${ic}<span>${l}</span>${tail ? `<span class="tail">${tail}</span>` : ''}</div>`;
    const k = (...ks) => ks.map(s => `<span class="kbd">${s}</span>`).join('');
    return `<div class="menu fl-menu" style="left:${x}px;top:${y}px">
      ${mi(icon('folder-open', 16), 'Open', k('↵'))}${mi(icon('square-plus', 16), 'Open in new tab', k('Ctrl', '↵'))}<hr>
      <div class="fl-mh">${distro('fedora', 14)}In the rust grove</div>
      ${mi(appIcon('terminal', 16), 'Open in Terminal', k('Ctrl', 'Alt', 'T'), 'on')}${mi(appIcon('vscode', 16), 'Open in VS Code')}
      ${mi(icon('boxes', 16), 'Open in another grove', icon('chevron-right', 14, 2))}<hr>
      ${mi(icon('copy', 16), 'Copy path', '<span class="mono" style="font-size:11px">~/scratch</span>')}${mi(icon('star', 16), 'Star')}${mi(icon('pencil', 16), 'Rename…', k('F2'))}<hr>
      ${mi(icon('trash-2', 16), 'Move to Trash', k('Del'), 'danger')}</div>`;
  }

  // ---------- 15d: copying, with a conflict ----------
  function pictures() {
    const tiles = [];
    const names = [4790, 4791, 4793, 4794, 4796, 4797, 4799, 4800, 4802, 4803, 4805, 4806, 4809, 4811, 4812, 4814, 4815, 4817, 4818, 4820, 4821, 4822, 4824, 4825, 4826, 4829, 4830, 4831, 4833, 4834, 4836, 4838].map(n => 'IMG_' + n);
    names.forEach((n, i) => {
      const arriving = i >= 25, conflict = n === 'IMG_4821';
      tiles.push({ art: arriving ? `<div class="fl-ghost" style="width:92px;height:68px">${i === 25 ? `<b style="width:62%"></b>` : ''}</div>` : (i % 7 === 4 ? video(i, 92, 68, '0:24') : ph(i, 92, 68)),
        name: n + (i % 7 === 4 ? '.MOV' : '.HEIC'), meta: arriving ? (i === 25 ? 'Copying…' : 'Waiting') : conflict ? '<span style="color:var(--warn-text)">Already here</span>' : i % 7 === 4 ? '48 MB' : `${(2.2 + (i * 37 % 19) / 10).toFixed(1)} MB`,
        dim: arriving, emblem: conflict ? `<span style="color:var(--warn)">${icon('triangle-alert', 11, 2.4)}</span>` : '' });
    });
    return `<div class="fl-pad">${grid(tiles, 'tight')}</div>`;
  }
  function opsPopover() {
    const cmp = (art, where, size, when, on) => `<div class="fl-cmp ${on ? 'on' : ''}">${art}<div class="t"><b>${where}</b><small>${size} · ${when}</small></div></div>`;
    return `<div class="fl-pop" style="right:107px;top:50px">
      <div class="fl-op">
        <div class="h"><span class="gico" style="width:32px;height:32px;background:var(--accent-soft);color:var(--accent-text)">${icon('copy', 16)}</span>
          <div class="t"><b>Copying 214 photos to Lisbon</b><small>From KINGSTON · 1.3 of 3.8 GB · 52 MB/s · 50 s left</small></div>
          <span class="tool" style="width:28px;height:28px">${icon('pause', 15)}</span><span class="tool" style="width:28px;height:28px">${icon('x', 15, 2)}</span></div>
        <div class="bar" style="height:5px;margin:10px 0 0 44px"><b style="width:34%"></b></div>
        <div class="fl-conf">
          <div class="ch">${icon('triangle-alert', 15, 2)}<div><b>3 photos are already in Lisbon</b><small>Copying goes on with the others while you decide.</small></div></div>
          <div class="fl-same">${icon('circle-check', 14, 2)}<span><b>2 are identical</b>, byte for byte: they are skipped</span></div>
          <div class="fl-diff"><div class="fl-q"><b class="mono">IMG_4821.HEIC</b> differs</div>
            <div class="pair">${cmp(ph(12, 96, 66), 'In Lisbon', '3.1 MB', 'taken 14:02', false)}<span class="vs">${icon('arrow-left', 14, 2)}</span>${cmp(ph(12, 96, 66).replace('filter:', 'filter:brightness(1.08) contrast(1.06) '), 'From KINGSTON', '4.8 MB', 'edited 18:40', true)}</div>
            <div class="acts"><span class="btn sm">Skip</span><span class="btn sm">Replace</span><span class="btn sm primary">Keep both</span></div>
            <div class="fl-check"><span class="ck">${icon('check', 10, 3.4)}</span>Do the same for the rest of this copy</div></div>
        </div>
      </div>
      <div class="fl-op done"><div class="h"><span class="gico" style="width:32px;height:32px">${icon('trash-2', 16)}</span>
        <div class="t"><b>Moved 12 items to Trash</b><small>From Downloads · 2 min ago</small></div><span class="btn sm">Undo</span></div></div>
    </div>`;
  }

  // ---------- 15e: search ----------
  const hl = s => s.replace(/\[(.+?)\]/g, '<mark>$1</mark>');
  function searchHead() {
    return `<div class="fl-search"><span class="field live" style="flex:1;height:34px">${icon('search', 15)}<span style="color:var(--ink)">tok</span><span class="caret" style="margin-left:-6px"></span>
      <div style="flex:1"></div><span class="fl-scope">${icon('folder-git-2', 13)}In Projects<span class="x">${icon('x', 11, 2.4)}</span></span></span></div>`;
  }
  function searchBody() {
    const chip = (l, on) => `<span class="fl-chip ${on ? 'on' : ''}">${l}${icon('chevron-down', 12, 2)}</span>`;
    const r = ([g, name, where, meta, x = {}]) => `<div class="fl-tr fl-res ${x.sel ? 'sel' : ''}"><span class="ic">${g}</span>
      <span class="nm"><b>${hl(name)}</b><small>${where}</small>${x.snip ? `<span class="snip">${hl(x.snip)}</span>` : ''}</span><span class="c wd">${meta}</span></div>`;
    const grp = (h, rows, more = '') => `<div class="fl-rgrp"><div class="rh">${h}</div><div class="fl-rows">${rows.map(r).join('')}${more ? `<div class="fl-tr fl-showmore">${more}</div>` : ''}</div></div>`;
    return `<div class="fl-filters">${chip('Any type')}${chip('Any time')}${chip('Names and contents', 1)}<div style="flex:1"></div><span class="faint num" style="font-size:12px">26 results in 0.03 s · as you type</span></div>
      ${grp('Names', [
        [fi('file-code', '#B7801B'), '[tok]ens.json', 'Projects › alder › design', 'Today, 07:31', { sel: true }],
        [fi('file-code', '#2F6F83'), '[tok]ens.css', 'Projects › alder › design › mockups › src', 'Today, 07:31'],
        [fi('file-code', '#3E7D5A'), 'build-[tok]ens.mjs', 'Projects › alder › tools', '3 Dec'],
        [`${fi('file-code', '#B85C2A')}`, '[tok]enizer.rs', `${gchip('rust')} Groves › rust › scratch`, 'Yesterday'],
        [sf(), '[tok]io-tutorial', 'Projects', '14 Oct'],
      ])}
      ${grp('Inside files', [
        [fi('file-text', '#57448A'), 'v3.md', 'Projects › alder › design', 'Today', { snip: '…every colour comes from the [tok]ens (version 3.1); nothing is hard-coded…' }],
        [fi('file-code', '#B85C2A'), 'theme.rs', 'Projects › alder › crates › alder-taskbar › src', 'Yesterday', { snip: '// Colours come from the generated [tok]ens; never hard-code a hex here.' }],
        [fi('file-text', '#B5443A'), 'design-review-notes.pdf', 'Documents', '2 Dec', { snip: '…agreed: the [tok]en file is the single source for every surface…' }],
      ], `Show 18 more inside files${icon('chevron-down', 14, 2)}`)}
      <div class="fl-more">${icon('search', 14)}<span>Not here? <b>Search everywhere</b>, or in a grove: ${gchip('rust')} ${gchip('work')}</span></div>`;
  }
  function jsonPane() {
    const J = [['{', ''], ['  <s>"$version"</s>: <g>"3.1"</g>,', ''], ['  <s>"color"</s>: {', ''], ['    <s>"light"</s>: {', ''], ['      <s>"paper"</s>: <g>"#F6F2EA"</g>,', ''], ['      <s>"ink"</s>: <g>"#1D2320"</g>,', ''],
      ['      <s>"accent"</s>: <g>"#B85C2A"</g>,', ''], ['      <s>"hairline"</s>: <g>"#1D232014"</g>', ''], ['    },', ''], ['    <s>"dark"</s>: {', ''], ['      <s>"charcoal"</s>: {', ''], ['        <s>"paper"</s>: <g>"#24221F"</g>,', '']];
    const kv = (k, v) => `<div class="kv"><span>${k}</span><b>${v}</b></div>`;
    return `<aside class="fl-pane">
      <div class="pv code">${J.map(([l]) => `<div>${l}</div>`).join('')}</div>
      <div class="ttl"><b>tokens.json</b><small>JSON · 14 KB · 412 lines</small></div>
      <div class="fl-acts"><span class="btn primary fl-split"><span>${appIcon('editor', 18)}Open in Editor</span><i></i>${icon('chevron-down', 13, 2)}</span>
        <span class="tool">${icon('folder-open', 16)}</span><span class="tool">${icon('ellipsis', 16)}</span></div>
      <div class="fl-kv">${kv('Where', '~/Projects/alder/design')}${kv('Modified', 'Today, 07:31')}${kv('Git', 'Committed, unchanged')}</div>
      <div class="fl-hint">${icon('folder-open', 14)}<span><span class="kbd">Ctrl</span> <span class="kbd">↵</span> opens the folder it is in</span></div>
    </aside>`;
  }

  // ---------- 15f: the command palette ----------
  function palette() {
    const it = (g, l, sub, k = '', on) => `<div class="fl-pi ${on ? 'on' : ''}">${g}<div class="t"><b>${hl(l)}</b>${sub ? `<small>${sub}</small>` : ''}</div>${k ? `<span class="k">${k}</span>` : ''}</div>`;
    const kb = (...ks) => ks.map(s => `<span class="kbd">${s}</span>`).join('');
    return `<div class="fl-pal">
      <div class="in">${icon('command', 17)}<span style="color:var(--ink)">open in</span><span class="caret"></span><div style="flex:1"></div><span class="faint" style="font-size:12px">for <b style="color:var(--ink-2);font-weight:600">alder</b></span></div>
      <div class="ls">
        <div class="ph">Actions</div>
        ${it(appIcon('terminal', 22), '[Open in] Terminal', 'On this computer, in ~/Projects/alder', kb('Ctrl', 'Alt', 'T'), 1)}
        ${it(appIcon('vscode', 22), '[Open in] VS Code', 'On this computer', kb('Ctrl', 'Alt', 'C'))}
        ${it(distro('fedora', 22), '[Open in] grove rust: terminal', 'Fedora 45 · the folder is shared with the grove')}
        ${it(distro('fedora', 22), '[Open in] grove rust: VS Code', 'Attaches VS Code to the grove')}
        ${it(distro('ubuntu', 22), '[Open in] grove work: terminal', 'Ubuntu 26.04 LTS · stopped, starts it first')}
        ${it(`<span class="gico" style="width:22px;height:22px;border-radius:6px">${icon('square-plus', 13)}</span>`, '[Open in] new window', '', kb('Ctrl', 'N'))}
        ${it(appIcon('groves', 22), '[Open in] Groves', 'See which groves share this folder')}
      </div>
      <div class="ft"><span>${kb('↑', '↓')} choose</span><span>${kb('↵')} run</span><span>${kb('Tab')} more for a grove</span><div style="flex:1"></div><span>${kb('Esc')}</span></div>
    </div>`;
  }

  const GEOM = { x: 214, y: 76, w: 1300, h: 828 };
  window.Files = { app, head, tabs, foot, side, home, projectList, readmePane, groveHome, groveMenu, pictures, opsPopover, searchHead, searchBody, jsonPane, palette, folder, groveFolder, ph, GEOM, sf };
})();

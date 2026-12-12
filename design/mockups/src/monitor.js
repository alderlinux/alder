// Monitor (dev.alderlinux.Monitor): Alder's own system monitor, GTK 4 + libadwaita, after 1.0.
// One story across the pages: a 12-core laptop with 32 GB; the "rust" grove (limited to 6 cores and 8 GB in Groves)
// is running `cargo build --release`, Chrome has 14 tabs, the "work" grove serves a site with hugo.
// A grove is never a black box: it is a group like an app, with its totals, its limits and the real processes inside it,
// read from the grove's cgroup on the host (rootless Podman containers are host processes).
(function () {
  const { icon, appIcon, win, winControls, distro, rng } = Alder, { gchip } = Shell;

  // ---------- charts ----------
  // A deterministic series of n values in 0..1 that wanders around `base`.
  function series(seed, n, base, amp, pull = .22, lo = .02, hi = .98) {
    const r = rng(seed), out = []; let v = base;
    for (let i = 0; i < n; i++) { v = Math.max(lo, Math.min(hi, v + (r() - .5) * amp + (base - v) * pull)); out.push(v); }
    return out;
  }
  // Ramp a series from `a` to its own values between i0 and i1 (a build that started part-way through the minute).
  const ramp = (vals, a, i0, i1) => vals.map((v, i) => i < i0 ? a(i) : i < i1 ? a(i) + (v - a(i)) * ((i - i0) / (i1 - i0)) : v);
  // Smooth path through points (Catmull-Rom as cubic Béziers).
  function smooth(pts) {
    let d = `M${pts[0][0].toFixed(1)} ${pts[0][1].toFixed(1)}`;
    for (let i = 0; i < pts.length - 1; i++) {
      const p0 = pts[i - 1] || pts[i], p1 = pts[i], p2 = pts[i + 1], p3 = pts[i + 2] || p2;
      const c1 = [p1[0] + (p2[0] - p0[0]) / 6, p1[1] + (p2[1] - p0[1]) / 6], c2 = [p2[0] - (p3[0] - p1[0]) / 6, p2[1] - (p3[1] - p1[1]) / 6];
      d += ` C${c1[0].toFixed(1)} ${c1[1].toFixed(1)} ${c2[0].toFixed(1)} ${c2[1].toFixed(1)} ${p2[0].toFixed(1)} ${p2[1].toFixed(1)}`;
    }
    return d;
  }
  let gid = 0;
  const pts = (vals, w, h, top = 2) => vals.map((v, i) => [i / (vals.length - 1) * w, top + (1 - v) * (h - top)]);
  // area(vals, w, h, colour) -> an SVG: soft gradient fill under one line. o.grid: horizontal hairlines; o.line2: a second, dashed series.
  function area(vals, w, h, c, o = {}) {
    const id = `mg${gid++}`, p = pts(vals, w, h, o.top ?? 2), d = smooth(p);
    const grid = (o.grid || []).map(g => `<line x1="0" x2="${w}" y1="${(h - g * h).toFixed(1)}" y2="${(h - g * h).toFixed(1)}" stroke="var(--hairline)" stroke-dasharray="${o.dash ? '3 4' : ''}"/>`).join('');
    const l2 = o.line2 ? `<path d="${smooth(pts(o.line2, w, h, o.top ?? 2))}" fill="none" stroke="${c}" stroke-width="1.5" stroke-dasharray="3 3.5" stroke-linecap="round" opacity=".75"/>` : '';
    return `<svg class="chart" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" preserveAspectRatio="none" style="${o.style || ''}">
      <defs><linearGradient id="${id}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${c}" stop-opacity="${o.fill ?? .26}"/><stop offset="1" stop-color="${c}" stop-opacity="${o.fill2 ?? .02}"/></linearGradient></defs>
      ${grid}<path d="${d} L${w} ${h} L0 ${h} Z" fill="url(#${id})"/><path d="${d}" fill="none" stroke="${c}" stroke-width="${o.sw || 1.75}" stroke-linejoin="round" stroke-linecap="round"/>${l2}</svg>`;
  }
  // stack([[vals, opacity], ...], w, h, colour): layers of one hue, bottom first, each drawn on top of the sum below it.
  function stack(layers, w, h, c, o = {}) {
    const n = layers[0][0].length, acc = new Array(n).fill(0);
    let out = '';
    const grid = (o.grid || []).map(g => `<line x1="0" x2="${w}" y1="${(h - g * h).toFixed(1)}" y2="${(h - g * h).toFixed(1)}" stroke="var(--hairline-strong)" stroke-dasharray="2 4"/>`).join('');
    const bands = layers.map(([vals, op], li) => {
      const lower = acc.slice(); vals.forEach((v, i) => acc[i] += v);
      const up = pts(acc, w, h, 0), dn = pts(lower, w, h, 0).reverse();
      const top = smooth(up), bottom = li ? smooth(dn).replace(/^M/, 'L') : `L${w} ${h} L0 ${h}`;
      return `<path d="${top} ${bottom} Z" fill="${c}" fill-opacity="${op}"/>`;
    });
    out = grid + bands.join('') + `<path d="${smooth(pts(acc, w, h, 0))}" fill="none" stroke="${c}" stroke-width="2" stroke-linejoin="round"/>`;
    return `<svg class="chart" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" preserveAspectRatio="none" style="display:block">${out}</svg>`;
  }

  // ---------- the window ----------
  // o: geometry, current (sidebar key), dark; p: { title, actions, body, foot, overlay }
  const NAV = [
    ['overview', 'gauge', 'Overview'], ['apps', 'layout-grid', 'Apps & groves', '10'], null,
    ['cpu', 'cpu', 'Processor'], ['memory', 'memory-stick', 'Memory'], ['gpu', 'monitor', 'Graphics'], ['disk', 'hard-drive', 'Storage'],
    ['net', 'network', 'Network'], ['power', 'battery-medium', 'Power'], null, ['startup', 'rocket', 'Startup apps', '6'],
  ];
  function app(o, p) {
    const tails = o.tails || {};
    return win({ x: o.x, y: o.y, w: o.w, h: o.h, active: o.active !== false, cls: 'mn' }, `
      <div class="split">
        <aside class="side">
          <div style="height:40px;display:flex;align-items:center;gap:9px;padding:0 6px 0 8px;margin-bottom:4px">${appIcon('monitor', 22)}<b style="font-weight:640;font-size:13.5px">Monitor</b></div>
          ${NAV.map((n, i) => n === null ? (i === 2 ? '<h6>Performance</h6>' : '<div style="height:10px"></div>') :
            `<div class="row ${o.current === n[0] ? 'on' : ''}">${icon(n[1], 16)}<span>${n[2]}</span>${(tails[n[0]] ?? n[3]) ? `<span class="tail">${tails[n[0]] ?? n[3]}</span>` : ''}</div>`).join('')}
          <div style="flex:1"></div>
          <div class="machine"><b>Alder 26.12.1</b>12-core Ryzen · 32 GB · up 2 days</div>
        </aside>
        <div class="main">
          <div class="head gv-head">${p.title}<div style="flex:1"></div>${p.actions || ''}
            <span style="width:1px;height:18px;background:var(--hairline-strong);margin:0 4px"></span>${winControls()}</div>
          <div class="mn-body" style="${p.bodyStyle || ''}">${p.body}</div>
          ${p.foot ? `<div class="mn-foot">${p.foot}</div>` : ''}
        </div>
      </div>${p.overlay || ''}`);
  }
  const range = (on = '1 min') => `<span class="seg">${['1 min', '1 hour', '1 day'].map(r => `<span class="${r === on ? 'on' : ''}">${r}</span>`).join('')}</span>`;

  // ---------- Overview ----------
  const mini = (pct, c) => `<div class="mn-mini" style="--c:${c}"><b style="width:${pct}%"></b></div>`;
  const num = (v, sub, cls = '') => `<div class="mn-num ${cls}">${v}${sub || ''}</div>`;
  const grove = (name, d, size) => distro(d, size);
  // A row in "Using the most": [icon html, name html, sub, cpu, cpuPct, mem, memPct]
  const user = ([ic, name, sub, cpu, cp, mem, mp]) => `<div class="li mn-li">${ic}<div class="t"><b>${name}</b><small>${sub}</small></div>
    ${num(cpu, mini(cp, 'var(--chart-processor)'), cp < 3 ? 'lo' : '')}${num(mem, mini(mp, 'var(--chart-memory)'), mp < 3 ? 'lo' : '')}</div>`;
  const gtag = `<span class="tag">${icon('boxes', 11, 2)}Grove</span>`;

  function overview(o = {}) {
    const busy = o.state !== 'calm';
    const N = 61;
    const cpu = busy ? ramp(series(3, N, .58, .14, .3), i => .08 + Math.sin(i * 1.7) * .02, 14, 22) : series(5, N, .07, .06, .3);
    const gpu = series(busy ? 9 : 10, N, busy ? .16 : .05, .12, .3);
    const net = series(busy ? 14 : 15, N, busy ? .34 : .12, .32, .2), up = series(16, N, .07, .05, .4);
    const W = 252, H = 84;
    const hero = busy ? `
      <div class="mn-hero"><span class="mn-mark busy">${icon('hammer', 22)}</span>
        <div><h1>The rust grove is building, using all 6 of its cores</h1>
        <p><span class="mono">cargo build --release</span> started 4 minutes ago. Everything else has room: <b>42%</b> of the processor and <b>17.6&nbsp;GB</b> of memory are free.</p></div>
        ${range()}</div>` : `
      <div class="mn-hero"><span class="mn-mark calm">${icon('leaf', 22)}</span>
        <div><h1>Everything’s running smoothly</h1>
        <p>Nothing is working hard. Chrome is using the most memory, <b>4.2 GB</b> for 14 tabs. The rust grove is idle.</p></div>
        ${range()}</div>`;
    const tile = (c, label, right, v, s, chart) => `<div class="card mn-tile" style="--c:${c}"><div class="top"><i class="dot"></i><span class="label">${label}</span><span class="r">${right}</span></div>
      <div class="v">${v}</div><div class="s">${s}</div>${chart}</div>`;
    const mem = busy ? [7.1, 5.9, 1.4] : [6.9, 1.2, 1.4];
    const memT = (mem[0] + mem[1] + mem[2]).toFixed(1);
    const tiles = `<div class="mn-tiles">
      ${tile('var(--chart-processor)', 'Processor', busy ? '71 °C' : '48 °C', `${busy ? 58 : 7}%`, busy ? '12 cores · 4.1 GHz' : '12 cores · 1.6 GHz', area(cpu, W, H, 'var(--chart-processor)'))}
      ${tile('var(--chart-memory)', 'Memory', '32 GB', `${memT} GB<small>in use</small>`, `${(32 - memT).toFixed(1)} GB free · 9.6 GB cache`,
        `<div class="legend"><div class="mn-stack"><i style="width:${mem[0] / 32 * 100}%;background:var(--chart-memory)"></i><i style="width:${mem[1] / 32 * 100}%;background:var(--chart-memory);opacity:.55"></i><i style="width:${mem[2] / 32 * 100}%;background:var(--chart-memory);opacity:.28"></i></div>
        <div class="mn-key"><span><i style="background:var(--chart-memory)"></i>Apps <b>${mem[0]}</b></span><span><i style="background:var(--chart-memory);opacity:.55"></i>Groves <b>${mem[1]}</b></span><span><i style="background:var(--chart-memory);opacity:.28"></i>System <b>${mem[2]}</b></span></div></div>`)}
      ${tile('var(--chart-graphics)', 'Graphics', busy ? '64 °C' : '45 °C', `${busy ? 12 : 4}%`, 'Radeon 890M · 1.1 of 8 GB', area(gpu, W, H, 'var(--chart-graphics)'))}
      ${tile('var(--chart-network)', 'Network', 'Wi-Fi', `${busy ? '2.4' : '0.3'} MB/s<small>down</small>`, `${busy ? '180' : '24'} KB/s up · Fen 5 GHz`, area(net, W, H, 'var(--chart-network)', { line2: up }))}
    </div>`;
    const R = rowsFor(busy);
    const left = `<div class="grp" style="margin-top:22px"><div class="lh"><span class="label">Using the most</span><span class="colh"><span class="label">Processor</span><span class="label">Memory</span></span></div>
      <div class="list">${R.map(user).join('')}</div></div>`;
    const lim = (name, d, sub, cpuK, cpuV, cp, memK, memV, mp) => `<div class="li" style="display:block;padding:12px 16px 13px">
      <div style="display:flex;align-items:center;gap:11px">${grove(name, d, 28)}<div class="t" style="flex:1"><b style="display:flex;gap:8px;align-items:center">${name}<span class="pill run" style="height:20px;font-size:11px">Running</span></b></div>
      <span class="tool" style="width:28px;height:28px;margin-right:-8px">${icon('chevron-right', 16, 2)}</span></div>
      <div class="mn-gl"><div style="--c:var(--chart-processor)"><div class="kk">${cpuK}<span>${cpuV}</span></div><div class="bar"><b style="width:${cp}%"></b></div></div>
      <div style="--c:var(--chart-memory)"><div class="kk">${memK}<span>${memV}</span></div><div class="bar"><b style="width:${mp}%"></b></div></div></div></div>`;
    const right = `<div class="grp" style="margin-top:22px"><div class="lh"><span class="label">Groves</span><a>Open Groves${icon('arrow-up-right', 13, 2)}</a></div><div class="list">
      ${busy ? lim('rust', 'fedora', '', 'Processor', '6 of 6 cores', 100, 'Memory', '5.1 of 8 GB', 64) : lim('rust', 'fedora', '', 'Processor', '0.1 of 6 cores', 2, 'Memory', '1.0 of 8 GB', 13)}
      ${lim('work', 'ubuntu', '', 'Processor', '0.1 of 12 cores', 1, 'Memory', busy ? '0.8 GB, no limit' : '0.2 GB, no limit', busy ? 3 : 1)}
      </div></div>
      <div class="grp" style="margin-top:20px"><span class="label">This laptop</span><div class="list">
        <div class="li tight"><span class="faint">${icon('hard-drive', 16)}</span><div class="t" style="flex:1">Storage</div><span class="num muted">300 of 512 GB</span></div>
        <div class="li tight"><span class="faint">${icon('thermometer-sun', 16)}</span><div class="t" style="flex:1">Temperature</div><span class="num muted">${busy ? '71 °C · fans 2,900 rpm' : '48 °C · fans off'}</span></div>
        <div class="li tight"><span class="faint">${icon('battery-medium', 16)}</span><div class="t" style="flex:1">Battery</div><span class="num muted">82% · ${busy ? '31 W · 1 h 50 min' : '9 W · 6 h 10 min'} left</span></div>
      </div></div>`;
    return `${hero}${tiles}<div class="mn-cols">${left}<div>${right}</div></div>`;
  }
  function rowsFor(busy) {
    const g = (d) => distro(d, 32);
    return busy ? [
      [g('fedora'), `rust ${gtag}`, '<span class="mono">cargo build</span> · rustc ×8 · rust-analyzer', '50%', 100, '5.1 GB', 64],
      [appIcon('chrome', 32), 'Chrome', '14 tabs · 23 processes', '5.2%', 10, '4.2 GB', 52],
      [appIcon('vscode', 32), 'VS Code', '2 windows · 11 processes', '2.1%', 4, '1.6 GB', 20],
      [g('ubuntu'), `work ${gtag}`, '<span class="mono">hugo server</span> · 4 processes', '0.8%', 2, '0.8 GB', 10],
      [appIcon('terminal', 32), 'Terminal', '3 windows', '0.4%', 1, '0.2 GB', 3],
      [appIcon('files', 32), 'Files', '2 windows', '0.1%', 1, '0.2 GB', 3],
    ] : [
      [appIcon('chrome', 32), 'Chrome', '14 tabs · 23 processes', '3.1%', 6, '4.2 GB', 52],
      [appIcon('vscode', 32), 'VS Code', '2 windows · 11 processes', '1.2%', 3, '1.6 GB', 20],
      [g('fedora'), `rust ${gtag}`, 'rust-analyzer · idle', '0.1%', 1, '1.0 GB', 13],
      [appIcon('terminal', 32), 'Terminal', '3 windows', '0.3%', 1, '0.2 GB', 3],
      [g('ubuntu'), `work ${gtag}`, '<span class="mono">hugo server</span> · 4 processes', '0.1%', 1, '0.2 GB', 3],
      [appIcon('files', 32), 'Files', '2 windows', '0.1%', 1, '0.2 GB', 3],
    ];
  }

  // ---------- Apps & groves ----------
  // One tree table: apps and groves side by side, sorted by processor; a group opens into its processes.
  // A row: { ic, name, sub, open, cpu, mem, disk, net, hi, hover, sel, acts, kids, foot }
  const cell = (v, sub = '', cls = '') => `<div class="c ${cls}">${v}${sub}</div>`;
  const dash = '<span class="faint">–</span>';
  function tr(r) {
    const chev = r.kids || r.closed ? icon(r.kids ? 'chevron-down' : 'chevron-right', 16, 2) : '';
    const lo = v => /^0(\.0)?%|^–|^0 /.test(v) ? 'lo' : '';
    const row = `<div class="mn-tr ${r.hover ? 'hover' : ''} ${r.sel ? 'sel' : ''}"><span class="chev">${chev}</span>
      <div class="nm">${r.ic}<div class="t"><b>${r.name}</b>${r.sub ? `<small>${r.sub}</small>` : ''}</div></div>
      ${cell(r.cpu, r.cpuSub || '', r.hi === 'cpu' ? 'hi' : lo(r.cpu))}${cell(r.mem, r.memSub || '', r.hi === 'mem' ? 'hi' : lo(r.mem))}
      ${cell(r.disk || dash, '', lo(r.disk || '–'))}${cell(r.net || dash, '', lo(r.net || '–'))}
      <div class="a">${r.acts || ''}</div></div>`;
    if (!r.kids) return row;
    return row + `<div class="mn-sub">${r.kids.map(k => `<div class="mn-tr"><span class="chev"></span>
      <div class="nm"><span class="pico">${icon(k.ic || 'terminal', 14)}</span><div class="t"><b>${k.name}${k.n ? `<span class="n">${k.n}</span>` : ''}</b>${k.sub ? `<small>${k.sub}</small>` : ''}</div></div>
      ${cell(k.cpu, '', lo(k.cpu))}${cell(k.mem, '', lo(k.mem))}${cell(k.disk || dash, '', lo(k.disk || '–'))}${cell(k.net || dash, '', lo(k.net || '–'))}<div class="a">${k.acts || ''}</div></div>`).join('')}
      ${r.foot ? `<div class="foot">${r.foot}</div>` : ''}</div>`;
  }
  const endBtn = `<span class="btn sm">End</span><span class="tool" style="width:28px;height:28px">${icon('ellipsis-vertical', 15)}</span>`;
  const RUST_KIDS = [
    { ic: 'hammer', name: 'rustc', n: '×8', sub: 'Compiling gtk4, zbus and 6 more crates', cpu: '47.2%', mem: '3.4 GB', disk: '36 MB/s' },
    { ic: 'code', name: 'rust-analyzer', sub: 'Indexing ~/Projects/alder · for VS Code', cpu: '2.1%', mem: '1.2 GB', disk: '1.1 MB/s' },
    { ic: 'package', name: 'cargo build --release', sub: 'Started 08:10 in a Terminal tab', cpu: '0.4%', mem: '96 MB', net: '0.4 MB/s' },
    { ic: 'layers', name: 'sccache', sub: 'Compiler cache server', cpu: '0.3%', mem: '210 MB', disk: '0.6 MB/s' },
    { ic: 'square-terminal', name: 'bash, cargo watch', n: '4', sub: 'Shells in two Terminal tabs', cpu: '0.0%', mem: '38 MB' },
  ];
  function apps(o = {}) {
    const rustOpen = o.rustOpen !== false;
    const rows = [
      { ic: distro('fedora', 32), name: `rust ${gtag}<span class="pill run" style="height:20px;font-size:11px">Running</span>`, sub: 'Fedora 45 · limited in Groves to 6 cores and 8 GB',
        cpu: '50%', cpuSub: `<small>6 of 6 cores</small>`, mem: '5.1 GB', memSub: '<small>of 8 GB</small>', disk: '38 MB/s', net: '0.4 MB/s', hi: 'cpu',
        kids: rustOpen ? RUST_KIDS : null, closed: !rustOpen,
        foot: `${icon('container', 15)}<span>16 processes in the grove’s cgroup, measured on this computer.</span><div style="flex:1"></div>
          <span class="btn sm">${icon('arrow-up-right', 14, 2)}Open in Groves</span><span class="btn sm">${icon('circle-stop', 14)}Stop grove…</span>` },
      { ic: appIcon('chrome', 32), name: 'Chrome', sub: '14 tabs · 23 processes', cpu: '5.2%', mem: '4.2 GB', disk: '0.2 MB/s', net: '1.8 MB/s', closed: true, ...(o.chrome || {}) },
      { ic: appIcon('vscode', 32), name: 'VS Code', sub: '2 windows · 11 processes', cpu: '2.1%', mem: '1.6 GB', disk: '0.1 MB/s', closed: true, hover: o.hover !== false, acts: o.hover !== false ? endBtn : '' },
      { ic: distro('ubuntu', 32), name: `work ${gtag}<span class="pill run" style="height:20px;font-size:11px">Running</span>`, sub: '<span class="mono">hugo server</span> · 4 processes · no limits', cpu: '0.8%', mem: '0.8 GB', net: '12 KB/s', closed: true },
      { ic: appIcon('terminal', 32), name: 'Terminal', sub: '3 windows · 2 in groves', cpu: '0.4%', mem: '210 MB', closed: true },
      { ic: appIcon('files', 32), name: 'Files', sub: '2 windows', cpu: '0.0%', mem: '180 MB', closed: true },
      { ic: `<span class="gico" style="width:32px;height:32px;border-radius:9px">${icon('cog', 17)}</span>`, name: 'System', sub: 'Alder’s shell, KWin and 38 services · 96 processes', cpu: '1.4%', mem: '1.9 GB', disk: '0.3 MB/s', net: '4 KB/s', closed: true },
    ];
    const th = `<div class="mn-th"><span style="flex:1">Name</span><span class="c on">Processor${icon('arrow-down', 12, 2.2)}</span><span class="c">Memory</span><span class="c">Disk</span><span class="c">Network</span><span class="a"></span></div>`;
    return `<div class="mn-table">${th}<div class="list" style="overflow:hidden">${rows.map(tr).join('')}</div>
</div>`;
  }
  const appsTitle = (q) => `<h2>Apps &amp; groves</h2>`;
  const appsActions = (q = '') => `<div class="field mn-head-search">${icon('search', 15)}<span>${q || 'Search apps, groves and processes'}</span></div>
    <span class="seg" style="margin-left:8px"><span class="on">By app</span><span>All processes</span></span><span class="tool">${icon('menu', 17)}</span>`;

  const appsFoot = '<span>8 apps</span><span class="faint">·</span><span>2 groves running, 2 stopped</span><span class="faint">·</span><span>214 processes</span><div style="flex:1"></div><span>Updated every second</span>';

  // ---------- Processor ----------
  function processor(o = {}) {
    const N = 61;
    const build = i => { const t = Math.max(0, Math.min(1, (i - 14) / 9)); return t * t * (3 - 2 * t); };
    const rust = series(31, N, .5, .05, .5, .44, .5).map((v, i) => v * build(i));
    const apps = series(32, N, .055, .04, .35, .02, .12), sys = series(33, N, .02, .02, .4, .008, .05);
    const W = 968, H = 250;
    const leg = (op, label, v) => `<span style="display:inline-flex;align-items:center;gap:7px"><i style="width:10px;height:10px;border-radius:3px;background:var(--chart-processor);opacity:${op};display:block"></i>${label}<b class="num" style="font-weight:600">${v}</b></span>`;
    const big = `<div class="card mn-big">
      <div style="display:flex;align-items:center;gap:22px;font-size:12.5px;color:var(--ink-2);margin-bottom:12px">
        ${leg(.75, gchip('rust'), '50%')}${leg(.4, 'Apps', '6%')}${leg(.2, 'System', '2%')}<span style="margin-left:auto" class="faint">Last minute</span></div>
      <div style="position:relative">${stack([[rust, .5], [apps, .26], [sys, .12]], W, H, 'var(--chart-processor)', { grid: [.25, .5, .75] })}
        <span class="axis" style="top:-4px;left:4px;right:auto">100%</span><span class="axis" style="top:${H / 2 - 18}px;left:4px;right:auto">50%</span></div>
      <div class="when"><span>60 s ago</span><span>08:10 · cargo build started</span><span>now</span></div></div>`;
    const stat = (k, v) => `<div><span class="label">${k}</span><b>${v}</b></div>`;
    const stats = `<div class="mn-stats">${stat('In use', '58%')}${stat('Speed', '4.1 GHz<small>of 5.1</small>')}${stat('Temperature', '71 °C<small>fans 2,900 rpm</small>')}${stat('Processes', '214<small>2,816 threads</small>')}${stat('Up', '2 days 4 h')}</div>`;
    const cores = Array.from({ length: 12 }, (_, i) => {
      const hot = i < 6;
      const v = hot ? series(40 + i, 31, .9, .12, .5, .7, .99).map((x, j) => j < 7 ? .06 : j < 11 ? .06 + (x - .06) * (j - 7) / 4 : x) : series(60 + i, 31, .08 + (i % 3) * .03, .1, .3, .01, .3);
      const now = Math.round(v[v.length - 1] * 100);
      return `<div class="card mn-core"><div class="top">${hot ? distro('fedora', 14) : ''}<span>Core ${i + 1}</span><b class="num">${now}%</b></div>${area(v, 152, 54, 'var(--chart-processor)', { fill: hot ? .3 : .18, sw: 1.5, top: 1 })}</div>`;
    }).join('');
    return `<div class="mn-hero" style="padding-bottom:18px"><span class="mn-mark busy">${icon('cpu', 22)}</span>
        <div><h1>Processor</h1><p>12-core AMD Ryzen. Half of it is the build in <b>rust</b>; the other six cores are almost idle.</p></div>${range()}</div>
      ${big}${stats}
      <div class="grp" style="margin-top:22px"><div class="lh"><span class="label">Cores</span><span style="margin-left:auto;display:flex;align-items:center;gap:7px;font-size:12.5px;color:var(--ink-2)">${gchip('rust')} runs on cores 1–6, its limit in Groves</span></div>
      <div class="mn-cores">${cores}</div></div>`;
  }

  // AdwAlertDialog over the window: the second step of ending an app, offered only when it has not closed.
  const alert = (h, p, a, b) => `<div class="sheet-scrim"></div><div class="sheet adw-alert"><h2>${h}</h2><p>${p}</p><div class="acts"><span class="btn">${a}</span><span class="btn destructive">${b}</span></div></div>`;

  const GEOM = { x: 214, y: 76, w: 1300, h: 828 };
  const TAILS = {
    busy: { cpu: '58%', memory: '14.4 GB', gpu: '12%', disk: '38 MB/s', net: '2.4 MB/s', power: '31 W' },
    calm: { cpu: '7%', memory: '9.5 GB', gpu: '4%', disk: '0.2 MB/s', net: '0.3 MB/s', power: '9 W' },
  };
  const headActions = () => `<span class="tool">${icon('search', 17)}</span><span class="tool">${icon('menu', 17)}</span>`;

  window.Monitor = { alert, processor, appsFoot, apps, appsTitle, appsActions, tr, series, ramp, area, stack, app, overview, range, gtag, mini, gchip, GEOM, TAILS, headActions };
})();

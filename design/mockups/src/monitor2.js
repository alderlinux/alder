// Monitor's remaining pages and states, drawn with the same parts as monitor.js (the kit's M = window.Monitor).
// Memory, Graphics, Storage, Network, Power, Startup apps, search, All processes, the hour and day ranges, and the
// loading, empty and failed states. The same story: a 12-core laptop with 32 GB; the rust grove is building.
(function () {
  const { icon, appIcon, distro } = Alder, M = Monitor, { series, area, stack, range, gchip } = M;
  const G = n => ({ rust: 'fedora', work: 'ubuntu' }[n]);
  const mono = t => `<span class="mono">${t}</span>`;

  const hero = (ic, kind, h, p, on = '1 min') => `<div class="mn-hero" style="padding-bottom:16px"><span class="mn-mark ${kind}">${icon(ic, 22)}</span>
    <div><h1>${h}</h1><p>${p}</p></div>${range(on)}</div>`;
  const leg = (c, op, label, v) => `<span style="display:inline-flex;align-items:center;gap:7px"><i style="width:10px;height:10px;border-radius:3px;background:${c};opacity:${op};display:block"></i>${label}<b class="num" style="font-weight:600">${v}</b></span>`;
  const when = (a, b, c) => `<div class="when"><span>${a}</span><span>${b}</span><span>${c}</span></div>`;
  const stat = (k, v) => `<div><span class="label">${k}</span><b>${v}</b></div>`;
  const stats = a => `<div class="mn-stats" style="grid-template-columns:repeat(${a.length},1fr)">${a.map(([k, v]) => stat(k, v)).join('')}</div>`;
  const sm = t => `<small>${t}</small>`;
  const bigCard = (legend, chart, foot, rightLabel, axes = '') => `<div class="card mn-big"><div style="display:flex;align-items:center;gap:22px;font-size:12.5px;color:var(--ink-2);margin-bottom:12px">${legend}<span style="margin-left:auto" class="faint">${rightLabel}</span></div>
    <div style="position:relative">${chart}${axes}</div>${foot}</div>`;
  const ax = (H, top = '100%', mid = '50%') => `<span class="axis" style="top:-4px;left:4px;right:auto">${top}</span><span class="axis" style="top:${H / 2 - 18}px;left:4px;right:auto">${mid}</span>`;
  const num = (v, s, lo, c) => `<div class="mn-num ${lo ? 'lo' : ''}">${v}${s ? `<div class="mn-mini" style="--c:${c}"><b style="width:${s}%"></b></div>` : ''}</div>`;
  // a consumer row: icon, name and sub, then one or two measured columns
  const urow = (ic, name, sub, cols) => `<div class="li mn-li">${ic}<div class="t"><b>${name}</b><small>${sub}</small></div>${cols}</div>`;
  const gtag = M.gtag;
  const ghead = (label, r = '') => `<div class="mn-lh"><span class="label">${label}</span>${r ? `<span class="r">${r}</span>` : ''}</div>`;
  const geo = (cur, tails, p) => M.app({ ...M.GEOM, current: cur, tails }, p);
  const acts = { title: '', actions: M.headActions() };
  const apl = (ic, n) => appIcon(ic, 32);
  const gi = n => distro(G(n), 32);

  // ---------- Memory ----------
  function memory(o = {}) {
    const N = 61, W = 968, H = 190;
    const grove = series(71, N, .15, .01, .6, .13, .17).map((v, i) => i < 14 ? v * .8 : v + Math.min(.04, (i - 14) * .004));
    const apps = series(72, N, .22, .01, .6, .2, .24), sys = series(73, N, .045, .004, .6, .04, .05);
    const big = bigCard(leg('var(--chart-memory)', .75, 'Apps', '7.1 GB') + leg('var(--chart-memory)', .45, 'Groves', '5.9 GB') + leg('var(--chart-memory)', .22, 'System', '1.4 GB'),
      stack([[sys, .22], [grove, .45], [apps, .75]], W, H, 'var(--chart-memory)', { grid: [.25, .5, .75] }),
      when('60 s ago', '08:10 · cargo build started', 'now'), 'Last minute', ax(H, '32 GB', '16 GB'));
    const st = stats([['In use', '14.4 GB' + sm('of 32')], ['Available', '17.6 GB'], ['Cache', '9.6 GB' + sm('can be freed')], ['Compressed swap', '0.3 GB' + sm('of 16')], ['Pressure', 'None']]);
    const col = (v, p) => num(v, p, false, 'var(--chart-memory)');
    const left = `<div class="grp" style="margin-top:20px">${ghead('Using the most', 'Memory')}<div class="list">
      ${urow(apl('chrome'), 'Chrome', '14 tabs · 23 processes', col('4.2 GB', 52))}
      ${urow(gi('rust'), `rust ${gtag}`, 'limit 8 GB in Groves', col('5.1 GB', 64))}
      ${urow(apl('vscode'), 'VS Code', '2 windows · 11 processes', col('1.6 GB', 20))}
      </div></div>`;
    const lim = (n, d, a, b, p, sub) => `<div class="li" style="display:block;padding:11px 16px 12px"><div style="display:flex;align-items:center;gap:10px">${distro(d, 24)}<b style="font-weight:580;flex:1">${n}</b><span class="num muted" style="font-variant-numeric:tabular-nums">${a} <span class="faint">${b}</span></span></div>
      <div class="bar" style="margin-top:8px;height:5px"><b style="width:${p}%;background:var(--chart-memory)"></b></div><div class="faint" style="font-size:11.5px;margin-top:5px">${sub}</div></div>`;
    const right = `<div class="grp" style="margin-top:20px">${ghead('Groves against their limits')}<div class="list">
      ${lim('rust', 'fedora', '5.1 GB', 'of 8 GB', 64, 'Over 7 GB, the kernel starts to reclaim its cache first')}
      ${lim('work', 'ubuntu', '0.8 GB', 'no limit', 3, 'Can use all the free memory')}</div></div>`;
    return `${hero('memory-stick', 'busy', 'Memory', '14.4 of 32 GB is in use. The build in <b>rust</b> holds 5.1 GB of it; 17.6 GB is free for anything else.')}${big}${st}<div class="mn-two">${left}${right}</div>`;
  }

  // ---------- Graphics (dark in the set) ----------
  function graphics() {
    const N = 61, W = 968, H = 190;
    const g = series(81, N, .14, .1, .3), v = series(82, N, .14, .01, .5, .12, .16);
    const big = bigCard(leg('var(--chart-graphics)', 1, 'Graphics', '12%') + `<span style="display:inline-flex;align-items:center;gap:7px"><i style="width:14px;border-top:2px dashed var(--chart-graphics);display:block;opacity:.75"></i>Video memory<b class="num" style="font-weight:600">1.1 GB</b></span>`,
      area(g, W, H, 'var(--chart-graphics)', { line2: v, grid: [.25, .5, .75], top: 1 }), when('60 s ago', '', 'now'), 'Last minute', ax(H));
    const st = stats([['In use', '12%'], ['Memory', '1.1 GB' + sm('of 8 shared')], ['Speed', '1.2 GHz' + sm('of 2.9')], ['Temperature', '64 °C'], ['Driver', 'amdgpu' + sm('kernel 6.18')]]);
    const col = (a, b) => `<div class="mn-num">${a}</div><div class="mn-num lo">${b}</div>`;
    const list = `<div class="grp" style="margin-top:20px"><div class="lh"><span class="label">Using the graphics</span><span class="colh"><span class="label">Graphics</span><span class="label">Memory</span></span></div><div class="list">
      ${urow(`<span class="gico" style="width:32px;height:32px;border-radius:9px">${icon('cog', 17)}</span>`, 'Alder’s shell and KWin', 'The desk, blur and the overview', col('4%', '310 MB'))}
      ${urow(apl('chrome'), 'Chrome', 'Video in 2 tabs · hardware decoding', col('6%', '540 MB'))}
      ${urow(apl('vscode'), 'VS Code', 'Window drawing', col('1%', '190 MB'))}</div></div>`;
    const note = `<div class="mn-band info" style="margin-top:16px">${icon('info', 16)}<span>Radeon 890M has no memory of its own: it borrows <b>1.1 GB</b> of the 32 GB, which Memory counts as in use.</span></div>`;
    return `${hero('monitor', 'busy', 'Graphics', 'Radeon 890M is almost idle: the desk and one video use 12% of it.')}${big}${st}${list}${note}`;
  }

  // ---------- Storage ----------
  function storage() {
    const N = 61, W = 968, H = 150;
    const rd = series(91, N, .12, .12, .3), wr = series(92, N, .3, .3, .25).map((v, i) => i < 14 ? v * .2 : v);
    const big = bigCard(leg('var(--chart-storage)', 1, 'Writing', '36 MB/s') + `<span style="display:inline-flex;align-items:center;gap:7px"><i style="width:14px;border-top:2px dashed var(--chart-storage);display:block;opacity:.75"></i>Reading<b class="num" style="font-weight:600">1.4 MB/s</b></span>`,
      area(wr, W, H, 'var(--chart-storage)', { line2: rd, grid: [.5], top: 1 }), when('60 s ago', '08:10 · the build starts writing', 'now'), 'Last minute', ax(H, '100 MB/s', '50'));
    const dev = (ic, name, sub, size, segs, tail) => `<div class="li mn-dev"><span class="gico" style="width:36px;height:36px;border-radius:10px">${icon(ic, 18)}</span><div class="t"><b>${name}</b><small>${sub}</small>
      <div class="segbar">${segs.map(([w, o]) => `<i style="width:${w}%;background:var(--chart-storage);opacity:${o}"></i>`).join('')}</div></div>${tail}</div>`;
    const key = `<div class="mn-key" style="margin:12px 2px 0">${[['Apps', 1], ['Groves', .6], ['Your files', .35], ['System', .18]].map(([n, o]) => `<span><i style="background:var(--chart-storage);opacity:${o}"></i>${n}</span>`).join('')}<span><i style="background:var(--fill-3)"></i>Free</span></div>`;
    const list = `<div class="grp" style="margin-top:20px">${ghead('Drives')}<div class="list">
      ${dev('hard-drive', 'This laptop', 'NVMe 512 GB · healthy · 41 °C', '', [[9, 1], [5, .6], [37, .35], [8, .18]], `<div style="text-align:right"><b class="num" style="font-weight:600">212 GB free</b><div class="faint" style="font-size:12px">300 GB used</div></div>`)}
      ${dev('usb', 'Kingston USB stick', 'Mounted at /run/media/rowan · 64 GB', '', [[2, .35]], `<div style="text-align:right"><b class="num" style="font-weight:600">62 GB free</b><div class="faint" style="font-size:12px">Eject in Files</div></div>`)}</div>${key}</div>`;
    const busy = `<div class="grp" style="margin-top:22px"><span class="label">Writing the most</span><div class="list"><div class="li tight"><span class="faint">${icon('hammer', 16)}</span><div class="t" style="flex:1">rustc in <span class="muted">rust</span> ${gtag}</div><span class="num muted">36 MB/s</span></div>
      <div class="li tight"><span class="faint">${icon('code', 16)}</span><div class="t" style="flex:1">rust-analyzer</div><span class="num muted">1.1 MB/s</span></div></div></div>`;
    return `${hero('hard-drive', 'busy', 'Storage', 'The build is writing 36 MB/s. 212 GB of 512 GB is free, and the drive reports itself healthy.')}${big}${list.replace('margin-top:20px', 'margin-top:16px')}${busy}`;
  }

  // ---------- Network ----------
  function network() {
    const N = 61, W = 968, H = 190;
    const d = series(101, N, .3, .4, .2), u = series(102, N, .07, .05, .4);
    const big = bigCard(leg('var(--chart-network)', 1, 'Down', '2.4 MB/s') + `<span style="display:inline-flex;align-items:center;gap:7px"><i style="width:14px;border-top:2px dashed var(--chart-network);display:block;opacity:.75"></i>Up<b class="num" style="font-weight:600">180 KB/s</b></span>`,
      area(d, W, H, 'var(--chart-network)', { line2: u, grid: [.25, .5, .75], top: 1 }), when('60 s ago', '08:10 · cargo fetches crates', 'now'), 'Last minute', ax(H, '10 MB/s', '5'));
    const st = stats([['Connection', 'Wi-Fi' + sm('Fen 5 GHz')], ['Signal', 'Strong' + sm('−48 dBm')], ['Link speed', '866 Mb/s'], ['Address', mono('192.168.1.42')], ['Today', '3.1 GB' + sm('down · 0.4 up')]]);
    const col = (a, b) => `<div class="mn-num">${a}</div><div class="mn-num lo">${b}</div>`;
    const list = `<div class="grp" style="margin-top:20px"><div class="lh"><span class="label">Using the network</span><span class="colh"><span class="label">Down</span><span class="label">Up</span></span></div><div class="list">
      ${urow(apl('chrome'), 'Chrome', '14 tabs', col('1.8 MB/s', '96 KB/s'))}
      ${urow(gi('rust'), `rust ${gtag}`, mono('cargo') + ' fetching crates.io', col('0.4 MB/s', '12 KB/s'))}
      ${urow(`<span class="gico" style="width:32px;height:32px;border-radius:9px">${icon('cog', 17)}</span>`, 'System', 'Time, DNS and update checks', col('4 KB/s', '2 KB/s'))}</div></div>`;
    return `${hero('network', 'busy', 'Network', 'Wi-Fi is connected to Fen at 866 Mb/s. Chrome and the build share 2.4 MB/s; nothing is waiting.')}${big}${st}${list}`;
  }

  // ---------- Power (dark in the set) ----------
  function power() {
    const N = 61, W = 968, H = 170;
    const w = series(111, N, .5, .22, .25, .3, .9);
    const big = bigCard(leg('var(--chart-storage)', 1, 'Drawing', '31 W'),
      area(w, W, H, 'var(--chart-storage)', { grid: [.5], top: 1 }), when('60 s ago', '', 'now'), 'Last minute', ax(H, '60 W', '30'));
    const st = stats([['Battery', '82%' + sm('on battery')], ['Time left', '1 h 50 min' + sm('at this rate')], ['Health', '91%' + sm('of its design')], ['Charge limit', '80%' + sm('after Tuesday')], ['Power mode', 'Balanced']]);
    const col = a => `<div class="mn-num">${a}</div>`;
    const list = `<div class="grp" style="margin-top:20px">${ghead('Using the most power', 'Estimated from processor and graphics use')}<div class="list">
      ${urow(gi('rust'), `rust ${gtag}`, 'The build: 6 cores at full speed', col('15 W'))}
      ${urow(`<span class="gico" style="width:32px;height:32px;border-radius:9px">${icon('sun', 17)}</span>`, 'Screen', 'Brightness 70%', col('5 W'))}
      ${urow(apl('chrome'), 'Chrome', 'A video is playing', col('3 W'))}</div></div>`;
    const note = `<div class="mn-band info" style="margin-top:16px">${icon('leaf', 16)}<span>Power saver would add about <b>40 min</b>, and the build would take twice as long.</span><span class="btn sm">Power saver</span></div>`;
    return `${hero('battery-medium', 'busy', 'Power', 'On battery, drawing 31 W. About 1 h 50 min left while the build runs; 6 h 10 min when it stops.')}${big}${st}${list}${note}`;
  }

  // ---------- Startup apps ----------
  function startup() {
    const row = (ic, name, sub, imp, on, hi) => `<div class="li mn-li">${ic}<div class="t"><b>${name}</b><small>${sub}</small></div><span class="imp ${hi ? 'hi' : ''}">${imp}</span><span class="switch ${on ? 'on' : ''}"></span></div>`;
    const apps = `<div class="grp" style="margin-top:6px"><div class="lh"><span class="label">Apps</span><span class="colh"><span class="label" style="width:74px">Impact</span><span style="width:38px"></span></span></div><div class="list">
      ${row(apl('chrome'), 'Chrome', 'Opens the tabs you had when you signed out', 'High', true, true)}
      ${row(apl('terminal'), 'Terminal', 'Opens in the default grove, work', 'Low', true)}
      ${row(`<span class="gico" style="width:32px;height:32px;border-radius:9px">${icon('cloud', 17)}</span>`, 'Syncthing', 'Keeps ~/Sync up to date · runs in the background', 'Medium', true)}
      ${row(`<span class="gico" style="width:32px;height:32px;border-radius:9px">${icon('mail', 17)}</span>`, 'Thunderbird', 'Not started at sign-in', 'None', false)}</div></div>`;
    const groves = `<div class="grp" style="margin-top:22px"><div class="lh"><span class="label">Groves</span><a>Set in Groves${icon('arrow-up-right', 13, 2)}</a></div><div class="list">
      ${row(gi('rust'), `rust ${gtag}`, 'Starts with the session · rust-analyzer waits for a file to open', 'Medium', true)}
      ${row(gi('work'), `work ${gtag}`, `Starts with the session · ${mono('hugo server')}`, 'Low', true)}</div></div>`;
    const sys = `<div class="mn-band info" style="margin-top:20px">${icon('info', 16)}<span>Alder’s shell and KWin always start and are not listed. Signing in takes about <b>9 s</b> with everything on, and <b>6 s</b> without Chrome and Syncthing.</span></div>`;
    return `${hero('rocket', 'calm', 'Startup apps', 'Six things start when you sign in. Turn one off to save its memory and some seconds; it stays installed.').replace(range('1 min'), '')}${apps}${groves}${sys}`;
  }

  // ---------- Search results and All processes ----------
  const hl = (t, q) => t.replace(new RegExp(`(${q})`, 'i'), '<mark class="hl">$1</mark>');
  function search(q) {
    const pr = (ic, name, sub, cpu, mem) => `<div class="li mn-li">${ic}<div class="t"><b class="mono" style="font-weight:520;font-size:13px;letter-spacing:-.01em;display:block"><span>${hl(name, q)}</span></b><small>${sub}</small></div><div class="mn-num lo">${cpu}</div><div class="mn-num lo">${mem}</div></div>`;
    const ap = `<div class="grp" style="margin-top:6px">${ghead('Apps and groves', '1 match')}<div class="list">
      <div class="li mn-li">${gi('rust')}<div class="t"><b>${hl('rust', q)} ${gtag}<span class="pill run" style="height:20px;font-size:11px">Running</span></b><small>16 processes · 6 of 6 cores · 5.1 GB</small></div><div class="mn-num">50%</div><div class="mn-num">5.1 GB</div>
      <span class="tool" style="width:28px;height:28px;margin-right:-8px">${icon('chevron-right', 16, 2)}</span></div></div></div>`;
    const ps = `<div class="grp" style="margin-top:22px"><div class="lh"><span class="label">Processes</span><span class="colh"><span class="label">Processor</span><span class="label">Memory</span></span></div><div class="list">
      ${pr(`<span class="pico" style="width:32px;height:32px;border-radius:9px;display:grid;place-items:center;background:var(--fill-2);color:var(--ink-2)">${icon('hammer', 16)}</span>`, 'rustc', 'ï8 · in rust · Compiling gtk4, zbus'.replace('ï', '×'), '47.2%', '3.4 GB')}
      ${pr(`<span class="pico" style="width:32px;height:32px;border-radius:9px;display:grid;place-items:center;background:var(--fill-2);color:var(--ink-2)">${icon('code', 16)}</span>`, 'rust-analyzer', 'in rust · for VS Code', '2.1%', '1.2 GB')}
      ${pr(`<span class="pico" style="width:32px;height:32px;border-radius:9px;display:grid;place-items:center;background:var(--fill-2);color:var(--ink-2)">${icon('package', 16)}</span>`, 'rustup', 'on this computer · asleep', '0.0%', '12 MB')}</div></div>`;
    return ap + ps;
  }
  const searchBar = (q) => M.appsActions(q).replace('field mn-head-search', 'field live mn-head-search') ;
  function allProcs() {
    const th = `<div class="mn-th" style="padding-left:32px"><span style="flex:1">Name</span><span class="pid">PID</span><span class="own">Owner</span><span class="c on">Processor${icon('arrow-down', 12, 2.2)}</span><span class="c">Memory</span><span class="c">Disk</span><span class="a" style="width:60px"></span></div>`;
    const r = (n, pid, own, cpu, mem, disk, g, hi, sel) => `<div class="mn-tr ${sel ? 'sel' : ''}" style="min-height:40px;padding-left:16px"><div class="nm"><b style="font-family:var(--font-mono);font-weight:520;font-size:13px;letter-spacing:-.01em">${n}</b>${g ? gchip(g) : ''}</div>
      <span class="mn-pid">${pid}</span><span class="mn-own">${own}</span><div class="c ${hi ? 'hi' : ''}">${cpu}</div><div class="c">${mem}</div><div class="c ${disk ? '' : 'lo'}">${disk || '–'}</div><div class="a" style="width:60px">${sel ? '<span class="btn sm">End</span>' : ''}</div></div>`;
    const rows = [
      ['rustc', 31842, 'rowan', '6.8%', '512 MB', '5 MB/s', 'rust', 1, 1], ['rustc', 31844, 'rowan', '6.5%', '498 MB', '4 MB/s', 'rust', 1], ['rustc', 31845, 'rowan', '6.4%', '470 MB', '6 MB/s', 'rust', 1],
      ['rustc', 31847, 'rowan', '6.1%', '455 MB', '3 MB/s', 'rust', 1], ['chrome', 4410, 'rowan', '2.2%', '610 MB', '', null], ['rust-analyzer', 30911, 'rowan', '2.1%', '1.2 GB', '1.1 MB/s', 'rust'],
      ['code', 5120, 'rowan', '1.4%', '420 MB', '', null], ['kwin_wayland', 1302, 'rowan', '1.1%', '280 MB', '', null], ['hugo', 22017, 'rowan', '0.8%', '210 MB', '12 KB/s', 'work'],
      ['terminal', 4812, 'rowan', '0.4%', '120 MB', '', null], ['cargo', 31790, 'rowan', '0.4%', '96 MB', '', 'rust'], ['pipewire', 1190, 'rowan', '0.3%', '34 MB', '', null],
      ['systemd-journald', 612, 'root', '0.2%', '48 MB', '0.1 MB/s', null],
    ];
    return `<div class="mn-table">${th}<div class="list" style="overflow:hidden">${rows.map(x => r(...x)).join('')}</div></div>`;
  }
  const seg = on => `<span class="seg" style="margin-left:8px"><span class="${on === 0 ? 'on' : ''}">By app</span><span class="${on === 1 ? 'on' : ''}">All processes</span></span>`;
  const sbox = q => `<div class="field ${q ? 'live' : ''} mn-head-search">${icon('search', 15)}<span style="${q ? 'color:var(--ink)' : ''}">${q || 'Search apps, groves and processes'}</span>${q ? '<i class="caret"></i>' : ''}</div>`;
  const sActs = (q, on) => `${sbox(q)}${seg(on)}<span class="tool">${icon('menu', 17)}</span>`;
  const sFoot = a => `<span>${a}</span><div style="flex:1"></div><span>Updated every second</span>`;

  // ---------- ranges ----------
  function processorHour() {
    const N = 61, W = 968, H = 220;
    const rn = series(121, N, .5, .04, .5, .44, .5);
    const rust = rn.map((v, i) => i < 41 ? 0 : v * Math.min(1, (i - 41) / 5));
    const apps = series(122, N, .07, .08, .3, .02, .2).map((v, i) => i < 30 ? v * 1.5 : v), sys = series(123, N, .02, .02, .4, .008, .05);
    const axis = `<div class="mn-axis">${['07:15', '07:30', '07:45', '08:00', '08:14'].map((t, i) => `<span class="${i === 0 ? 'l' : i === 4 ? 'rr' : ''}" style="${i && i < 4 ? `left:${i * 25}%` : i === 4 ? 'left:100%' : ''}">${t}</span>`).join('')}</div>`;
    const big = bigCard(leg('var(--chart-processor)', .75, gchip('rust'), '50%') + leg('var(--chart-processor)', .4, 'Apps', '6%') + leg('var(--chart-processor)', .2, 'System', '2%'),
      stack([[rust, .5], [apps, .26], [sys, .12]], W, H, 'var(--chart-processor)', { grid: [.25, .5, .75] }), axis, 'Last hour', ax(H));
    return `${hero('cpu', 'busy', 'Processor', 'Over the last hour the processor was quiet until 07:55, when the build in <b>rust</b> began. Its average since is 52%.', '1 hour')}${big}${stats([['In use', '58%'], ['Average', '19%' + sm('this hour')], ['Peak', '94%' + sm('at 08:09')], ['Busiest', 'rust' + sm('since 07:55')], ['Longest above 90%', '4 min']])}
      <div class="mn-band info" style="margin-top:16px">${icon('info', 16)}<span>Per-core charts show the last minute. Choose <b>1 minute</b> to see them.</span></div>`;
  }
  function memoryDay() {
    const N = 97, W = 968, H = 190;
    const asleep = [14, 47]; // 23:40 to 07:55, counted from 20:14 yesterday: a gap, not zero
    const g = series(131, N, .14, .02, .3, .08, .2), a = series(132, N, .2, .03, .3, .1, .3), s = series(133, N, .045, .004, .6, .04, .05);
    const keep = i => !(i > asleep[0] && i < asleep[1]);
    const z = v => v.map((x, i) => keep(i) ? x : .0);
    const big = bigCard(leg('var(--chart-memory)', .75, 'Apps', '7.1 GB') + leg('var(--chart-memory)', .45, 'Groves', '5.9 GB') + leg('var(--chart-memory)', .22, 'System', '1.4 GB'),
      `<div style="position:relative">${stack([[z(s), .22], [z(g), .45], [z(a), .75]], W, H, 'var(--chart-memory)', { grid: [.25, .5, .75] })}
        <div class="hatch" style="position:absolute;top:0;bottom:0;left:${asleep[0] / (N - 1) * 100}%;width:${(asleep[1] - asleep[0]) / (N - 1) * 100}%;border-radius:4px;display:grid;place-items:center;font-size:12px;color:var(--ink-2)"><span style="background:var(--paper-raised);padding:3px 10px;border-radius:99px">Asleep · lid closed</span></div></div>`,
      `<div class="mn-axis">${['20:14 yesterday', '02:00', '08:00', '14:00', '20:14'].map((t, i) => `<span class="${i === 0 ? 'l' : i === 4 ? 'rr' : ''}" style="${i && i < 4 ? `left:${[0, 24.2, 49.2, 74.2][i]}%` : i === 4 ? 'left:100%' : ''}">${t}</span>`).join('')}</div>`, 'Last 24 hours', ax(H, '32 GB', '16 GB'));
    return `${hero('memory-stick', 'busy', 'Memory', 'The last 24 hours, with the night asleep. Memory peaked at 18.6 GB at 17:42, during a build, and has been steady since.', '1 day')}${big}${stats([['Now', '14.4 GB'], ['Average', '11.2 GB'], ['Peak', '18.6 GB' + sm('at 17:42')], ['Asleep', '8 h 15 min' + sm('23:40 to 07:55')], ['Pressure', 'None all day']])}
      <div class="mn-band info" style="margin-top:16px">${icon('history', 16)}<span>Monitor keeps <b>7 days</b> of history on this computer, at one point a minute. Nothing leaves it.</span><span class="btn sm">Clear history…</span></div>`;
  }

  // ---------- loading, empty, failed ----------
  const skRow = w => `<div class="li mn-li"><span class="sk" style="width:32px;height:32px;border-radius:9px"></span><div class="t" style="flex:1"><span class="sk" style="width:${w}px;height:12px"></span><span class="sk" style="width:${w + 90}px;height:10px;margin-top:8px"></span></div><span class="sk" style="width:48px;height:12px"></span><span class="sk" style="width:48px;height:12px;margin-left:44px"></span></div>`;
  function loading() {
    const tile = `<div class="card mn-tile"><div class="top"><span class="sk" style="width:8px;height:8px"></span><span class="sk" style="width:70px;height:10px"></span></div><span class="sk" style="width:96px;height:24px;margin-top:14px"></span><span class="sk" style="width:130px;height:10px;margin-top:10px"></span>
      <div style="position:absolute;left:0;right:0;bottom:0;height:70px;border-top:1px dashed var(--hairline-strong)"></div></div>`;
    return `<div class="mn-hero"><span class="mn-mark" style="background:var(--fill-2);color:var(--ink-3)">${icon('gauge', 22)}</span><div><h1>Reading this computer…</h1><p>Monitor has just opened. The first figures come in about a second; charts fill in from the left.</p></div>${range()}</div>
      <div class="mn-tiles">${tile.repeat(4)}</div>
      <div class="mn-cols"><div class="grp" style="margin-top:22px"><div class="lh"><span class="label">Using the most</span></div><div class="list">${skRow(90)}${skRow(70)}${skRow(110)}${skRow(60)}</div></div>
      <div class="grp" style="margin-top:22px"><div class="lh"><span class="label">Groves</span></div><div class="list">${skRow(50)}${skRow(60)}</div></div></div>`;
  }
  const groveDown = `<div class="mn-band err" style="margin:0 0 14px">${icon('circle-alert', 17)}<span><b>Groves isn’t running</b>, so Monitor can’t read the groves’ limits or names. Their processes are still counted below as <b>Other</b>.</span><span class="btn sm">${icon('arrow-up-right', 14, 2)}Open Groves</span></div>`;
  function appsDown() {
    const t = M.apps({ hover: false });
    const other = `<div class="mn-tr"><span class="chev">${icon('chevron-right', 16, 2)}</span><div class="nm"><span class="gico" style="width:32px;height:32px;border-radius:9px">${icon('container', 17)}</span><div class="t"><b>Other <span class="pill warn" style="height:20px;font-size:11px">Not named</span></b><small>16 + 4 processes in containers · limits unknown</small></div></div>
      <div class="c">50.8%</div><div class="c">5.9 GB</div><div class="c">38 MB/s</div><div class="c">0.4 MB/s</div><div class="a"></div></div>`;
    const th = `<div class="mn-th"><span style="flex:1">Name</span><span class="c on">Processor${icon('arrow-down', 12, 2.2)}</span><span class="c">Memory</span><span class="c">Disk</span><span class="c">Network</span><span class="a"></span></div>`;
    const apps = [
      { ic: appIcon('chrome', 32), name: 'Chrome', sub: '14 tabs · 23 processes', cpu: '5.2%', mem: '4.2 GB', disk: '0.2 MB/s', net: '1.8 MB/s', closed: true },
      { ic: appIcon('vscode', 32), name: 'VS Code', sub: '2 windows · 11 processes', cpu: '2.1%', mem: '1.6 GB', disk: '0.1 MB/s', closed: true },
      { ic: appIcon('terminal', 32), name: 'Terminal', sub: '3 windows', cpu: '0.4%', mem: '210 MB', closed: true },
      { ic: appIcon('files', 32), name: 'Files', sub: '2 windows', cpu: '0.0%', mem: '180 MB', closed: true },
      { ic: `<span class="gico" style="width:32px;height:32px;border-radius:9px">${icon('cog', 17)}</span>`, name: 'System', sub: 'Alder’s shell, KWin and 38 services · 96 processes', cpu: '1.4%', mem: '1.9 GB', disk: '0.3 MB/s', net: '4 KB/s', closed: true }];
    return `${groveDown}<div class="mn-table">${th}<div class="list" style="overflow:hidden">${other}${apps.map(M.tr).join('')}</div></div>`;
  }
  function noResults(q) {
    return `<div class="mn-empty"><span class="ring">${icon('search', 28)}</span><h1>Nothing is called “${q}”</h1>
      <p>No app, grove or running process matches. Monitor searches names, commands and the folders a process was started in. It does not search the files on this computer.</p>
      <div class="acts"><span class="btn">Clear the search</span><span class="btn">${icon('arrow-up-right', 14, 2)}Search files in Files</span></div></div>`;
  }

  window.Monitor2 = { geo, acts, memory, graphics, storage, network, power, startup, search, searchBar, allProcs, sActs, sFoot, processorHour, memoryDay, loading, appsDown, noResults, groveDown };
})();

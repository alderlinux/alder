// Groves: Alder's app for development environments. One Distrobox box on rootless Podman is one grove.
// Window contents for the Groves mockups; the scenes (09-… to 16-…) compose them.
(function () {
  const { icon, appIcon, win, winControls, distro, DISTROS } = Alder;

  // The four groves used across the mockups. One story: "work" is the default and is running, "rust" is running
  // with a limit (6 cores, 8 GB) and has 14 updates, "sandbox" and "data" are stopped.
  const GROVES = {
    work:    { d: 'ubuntu', state: 'running', def: true, disk: '6.8 GB', diskSub: '1.4 GB image', cpu: '3%', cpuSub: 'of 12 cores', mem: '1.9 GB', memSub: 'no limit', upd: 'Up to date', updSub: 'updated 2 days ago' },
    rust:    { d: 'fedora', state: 'running', updates: 14, disk: '9.4 GB', diskSub: '2.1 GB image', cpu: '12%', cpuSub: 'of 6 cores', mem: '2.6 GB', memSub: 'of 8 GB', upd: '14 available', updSub: 'updated 6 days ago' },
    sandbox: { d: 'arch', state: 'stopped', disk: '3.1 GB', diskSub: '1.2 GB image', upd: 'Up to date', updSub: 'as of 9 Nov', stale: true },
    data:    { d: 'debian', state: 'stopped', disk: '5.2 GB', diskSub: '0.9 GB image', upd: 'Up to date', updSub: 'as of 2 Dec', stale: true },
  };
  const ORDER = ['work', 'rust', 'sandbox', 'data'];
  const short = img => img.split('/').pop();
  const PILL = {
    running: ['run', 'Running'], stopped: ['', 'Stopped'], updating: ['busy', 'Updating'], creating: ['busy', 'Creating'],
    error: ['err', 'Needs attention'], missing: ['warn', 'Image missing'], deleting: ['', 'Deleting'],
  };
  const DOT = { running: 'run', updating: 'busy', creating: 'busy', error: 'err', missing: 'warn' };

  function stats(s) {
    const live = s.state === 'running' || s.state === 'updating' || s.state === 'error';
    const cell = (label, v, sub, cls = '') => `<div class="gv-stat ${cls}"><span class="label">${label}</span><b>${v}</b><small>${sub || '&nbsp;'}</small></div>`;
    return `<div class="gv-stats">
      ${cell('Disk', s.disk, s.diskSub)}
      ${live ? cell('CPU', s.cpu, s.cpuSub) : cell('CPU', '—', 'stopped', 'off')}
      ${live ? cell('Memory', s.mem, s.memSub) : cell('Memory', '—', '', 'off')}
      ${cell('Updates', s.upd, s.updSub, s.updates ? 'warn' : s.stale ? 'stale' : '')}
    </div>`;
  }
  const progress = (title, right, pct, line) => `<div class="gv-block"><div class="l1">${title}<span>${right}</span></div><div class="bar ${pct == null ? 'wait' : ''}"><b style="${pct == null ? '' : `width:${pct}%`}"></b></div><div class="l2 mono">${line}</div></div>`;
  const note = (kind, ic, html) => `<div class="gv-block note ${kind}">${icon(ic, 17)}<p>${html}</p></div>`;

  // One grove as a card. `o` overrides the stored grove: state, focus, block (HTML in place of the stats), acts.
  function card(name, o = {}) {
    const s = { ...GROVES[name], ...o };
    const d = DISTROS[s.d];
    const [pc, pl] = s.pill || PILL[s.state];
    const open = (dis) => `<span class="btn ${s.focus && !dis ? 'primary' : ''} ${dis ? 'dis' : ''}">${icon('square-terminal', 15)}Open in Terminal</span><span class="btn ${dis ? 'dis' : ''}">${icon('code', 15)}Open in VS Code</span>`;
    const more = `<span class="tool ${s.menu ? 'on' : ''}">${icon('ellipsis', 17)}</span>`;
    const acts = s.acts || ({
      running: `${open()}<span class="sp"></span>${s.updates ? `<span class="btn">${icon('refresh-cw', 14)}Update<span class="n">${s.updates}</span></span>` : ''}${more}`,
      stopped: `${open()}<span class="sp"></span>${s.updates ? `<span class="btn">${icon('refresh-cw', 14)}Update<span class="n">${s.updates}</span></span>` : ''}${more}`,
      updating: `${open()}<span class="sp"></span><span class="btn quiet">Show log</span>${more}`,
      creating: `${open(true)}<span class="sp"></span><span class="btn quiet">Cancel</span>`,
      error: `${open()}<span class="sp"></span><span class="btn">${icon('rotate-cw', 14)}Try again</span>${more}`,
      missing: `<span class="btn ${s.focus ? 'primary' : ''}">${icon('cloud-download', 15)}Recreate</span><span class="btn">${icon('folder-open', 15)}Open home</span><span class="sp"></span>${more}`,
      deleting: `${open(true)}<span class="sp"></span>`,
    })[s.state];
    return `<div class="card gv-card ${s.focus ? 'focus' : ''} ${s.state === 'deleting' ? 'dim' : ''}" style="${s.style || ''}">
      <div class="gv-top">${distro(s.d, 44)}
        <div class="gv-id"><div class="gv-name">${s.label || name}${s.def ? `<span class="chip">${icon('star', 10, 2.2)}Default</span>` : ''}</div>
          <div class="gv-sub">${d.name} ${d.ver} <span class="faint">·</span> <span class="mono">${short(d.image)}</span></div></div>
        <span class="pill ${pc}">${pl}</span>
      </div>
      ${s.block || stats(s)}
      <div class="gv-acts">${acts}</div>
      ${s.extra || ''}
    </div>`;
  }

  // The "more" menu of a card: every further action, with its key.
  function menu(o = {}) {
    const k = (...keys) => `<span class="tail">${keys.map(x => `<span class="kbd">${x}</span>`).join('')}</span>`;
    return `<div class="menu" style="${o.style || ''}">
      <div class="mi ${o.on === 'update' ? 'on' : ''}">${icon('refresh-cw', 15)}Update packages${k('Ctrl', 'U')}</div>
      <div class="mi">${icon('circle-stop', 15)}${o.stopped ? 'Start' : 'Stop'}</div>
      <hr>
      <div class="mi">${icon('star', 15)}Make default for new tabs</div>
      <div class="mi">${icon('arrow-up-from-line', 15)}Export an app…${k('Ctrl', 'E')}</div>
      <div class="mi">${icon('folder-open', 15)}Open home in Files</div>
      <hr>
      <div class="mi">${icon('rotate-ccw', 15)}Reset…</div>
      <div class="mi danger">${icon('trash-2', 15)}Delete…${k('Del')}</div>
    </div>`;
  }

  // Sidebar: All groves, each grove, the library, and what Podman's storage holds.
  function sidebar(current, o = {}) {
    const names = o.names || ORDER;
    const st = o.states || {};
    const row = (ic, name, key, tail = '') => `<div class="row ${current === key ? 'on' : ''}">${ic}<span>${name}</span>${tail ? `<span class="tail">${tail}</span>` : ''}</div>`;
    return `<aside class="side">
      <div style="height:40px;display:flex;align-items:center;gap:9px;padding:0 6px 0 8px;margin-bottom:2px">${appIcon('groves', 22)}<b style="font-weight:640;font-size:13.5px">Groves</b></div>
      ${row(icon('layout-grid', 16), 'All groves', 'all')}
      ${names.length ? `<h6>Groves</h6>${names.map(n => { const state = st[n] || GROVES[n].state; return row(distro(GROVES[n].d, 18), n, n, `<i class="sdot ${DOT[state] || ''}"></i>`); }).join('')}` : ''}
      <h6>Library</h6>
      ${row(icon('app-window', 16), 'Exported apps', 'exported', o.empty ? '' : '6')}
      ${row(icon('layers', 16), 'Images', 'images', o.empty ? '' : '4')}
      <div style="flex:1"></div>
      <div class="row" style="height:58px;align-items:center">${icon('hard-drive', 16)}<div style="flex:1"><div>Grove storage</div>
        <div style="height:4px;border-radius:4px;background:var(--fill-3);margin-top:5px"><div style="width:${o.empty ? 0 : 10}%;height:100%;border-radius:4px;background:var(--brand-2)"></div></div>
        <div class="faint num" style="font-size:11.5px;margin-top:4px">${o.empty ? 'Nothing yet' : '24.5 GB'} · 212 GB free</div></div></div>
    </aside>`;
  }

  // The Groves window: sidebar, a header with a title or breadcrumb, a body, an optional footer and overlay.
  function app(o, p) {
    return win({ x: o.x, y: o.y, w: o.w, h: o.h, active: o.active !== false }, `
      <div class="split">
        ${sidebar(p.current, p.side)}
        <div class="main">
          <div class="head gv-head">${p.title}<div style="flex:1"></div>${p.actions || ''}
            <span style="width:1px;height:18px;background:var(--hairline-strong);margin:0 4px"></span>${winControls()}</div>
          <div class="gv-body" style="${p.bodyStyle || ''}">${p.body}</div>
          ${p.foot ? `<div class="gv-foot">${p.foot}</div>` : ''}
        </div>
      </div>${p.overlay || ''}`);
  }

  const headActions = (o = {}) => `<span class="tool">${icon('search', 17)}</span>
    ${o.updating ? `<span class="btn dis">${icon('refresh-cw', 14)}${o.updating}</span>` : `<span class="btn">${icon('refresh-cw', 14)}Update all</span>`}
    <span class="btn ${o.primaryNew ? 'primary' : ''}">${icon('plus', 15, 2)}New grove</span>`;
  const foot = (left) => `${left}<div style="flex:1"></div><span>Podman 6.2.1</span><span class="faint">·</span><span>rootless</span>`;

  // The overview: every grove as a card. `cards` overrides per-grove card options.
  function overview(o = {}, cards = {}) {
    return app(o, {
      current: 'all', side: { ...(o.side || {}), ...(o.names ? { names: o.names } : {}) },
      title: '<h2>All groves</h2>', actions: headActions(o.head),
      body: `<div class="gv-grid" style="margin-top:10px">${(o.names || ORDER).map(n => card(n, cards[n] || {})).join('')}</div>`,
      foot: foot(o.foot || '<span>4 groves</span><span class="faint">·</span><span>2 running</span><span class="faint">·</span><span>14 updates in rust</span>'),
      overlay: o.overlay,
    });
  }

  window.Groves = { GROVES, ORDER, card, menu, sidebar, app, overview, headActions, foot, stats, progress, note, short };
})();

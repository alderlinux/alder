// Alder v3: the shell. One taskbar on the bottom edge and the surfaces that open from it.
// Functions return HTML strings, like the kit they sit on. Each maps to one layer-shell surface of the GTK shell.
(function () {
  const { icon, mark, appIcon, distro, APPS, wallpaper } = Alder;

  // Which distribution monogram a grove carries (the same four groves as the Groves mockups).
  const GROVE = { work: 'ubuntu', rust: 'fedora', sandbox: 'arch', data: 'debian' };
  // The mark that says "this window runs inside that grove": the grove's monogram and its name.
  const gchip = name => name ? `<span class="gchip">${distro(GROVE[name], 14)}${name}</span>` : '';

  // ---------- taskbar ----------
  // The default pins and what is running: Files has two windows, Ghostty three.
  const TASKS = [
    { app: 'files', n: 2 }, { app: 'chrome', n: 1 }, { app: 'ghostty', n: 3 }, { app: 'vscode', n: 1 },
    { app: 'editor' }, { app: 'groves' }, { app: 'bazaar' }, { app: 'settings' },
  ];
  // tasks({ files: { focus: true }, groves: { n: 1 } }) -> the default taskbar with those changes.
  const tasks = (st = {}, list = TASKS) => list.map(t => ({ ...t, ...(st[t.app] || {}) }));

  // One app. n = open windows (drawn as up to three marks), focus, hover, attn, progress (0..100).
  function task(t) {
    const n = Math.min(t.n || 0, 3);
    const cls = ['task', t.focus && 'focus', t.hover && 'hover', t.attn && 'attn'].filter(Boolean).join(' ');
    const under = t.progress != null ? `<span class="prog"><b style="width:${t.progress}%"></b></span>` : n ? `<span class="ind">${'<i></i>'.repeat(n)}</span>` : '';
    return `<span class="${cls}">${appIcon(t.app, 32)}${under}</span>`;
  }
  const BAR_W = 1728, ITEM = 44, GAP = 2;
  // Horizontal centre of the i-th app icon of n, for placing its preview.
  const taskX = (i, n = TASKS.length) => BAR_W / 2 - (n * ITEM + (n - 1) * GAP) / 2 + i * (ITEM + GAP) + ITEM / 2;

  // o.ws [{ name, empty }], o.activeWs, o.tasks, o.launcher / o.quick / o.centre (open), o.badge, o.time, o.date,
  // o.pct (show the battery percentage), o.appsButton: false hides the button for the full-screen app grid, o.dnd
  function taskbar(o = {}) {
    const ws = o.ws || [{ name: 'Desk' }, { name: 'Build' }, { name: 'Reading' }];
    const active = o.activeWs ?? 0;
    const list = o.tasks || tasks({ files: { focus: true } });
    return `<div class="taskbar ${o.cls || ''}" style="${o.style || ''}">
      <div class="tb-left">
        <span class="tb-btn tb-mark ${o.launcher ? 'on' : ''}">${mark(22, 'var(--shell-ink)')}</span>
        ${o.appsButton === false ? '' : `<span class="tb-btn tb-apps ${o.appsOpen ? 'on' : ''}">${icon('layout-grid', 18)}</span>`}
        <span class="tb-btn ws ${o.overview ? 'on' : ''}">${ws.map((w, i) => i === active ? `<b>${w.name}</b>` : `<i class="${w.empty ? 'vacant' : ''}"></i>`).join('')}</span>
      </div>
      <div class="tb-center">${list.map(t => t === '|' ? '<span class="tb-sep"></span>' : task(t)).join('')}</div>
      <div class="tb-right">
        <span class="tb-btn tray">${icon('chevron-up', 15, 2)}</span>
        <span class="tb-btn status ${o.quick ? 'on' : ''}">${icon('wifi', 16)}${icon('volume-2', 16)}${icon('battery-medium', 18)}${o.pct ? '<span class="pct">82%</span>' : ''}</span>
        <span class="tb-btn clock ${o.centre ? 'on' : ''}"><span class="tx"><span class="t">${o.time || '08:14'}</span><span class="d">${o.date || 'Thu 10 Dec'}</span></span>${o.dnd ? icon('moon', 15, 1.75, 'style="color:var(--ink-2)"') : o.badge ? `<span class="badge">${o.badge}</span>` : ''}</span>
      </div>
    </div>`;
  }

  // ---------- hover preview ----------
  // o.x: centre of the hovered icon. o.cards: [{ app, title, html, w, h, grove, where, cur, hover }]
  //   html is the window drawn at 0,0 in w x h; it is scaled into the card the way a live thumbnail would be.
  const CARD = 216, TW = CARD - 16, TH = 125;
  function pcard(c) {
    let thumb;
    if (c.html) {
      const s = Math.min(TW / c.w, TH / c.h);
      thumb = `<div class="pthumb"><div class="sc" style="width:${c.w}px;height:${c.h}px;transform:scale(${s.toFixed(4)});left:${((TW - c.w * s) / 2).toFixed(1)}px;top:${((TH - c.h * s) / 2).toFixed(1)}px">${c.html}</div></div>`;
    } else {
      thumb = `<div class="pthumb none">${appIcon(c.app, 44)}</div>`;
    }
    const meta = c.meta === false ? '' : `<div class="pmeta">${c.grove ? gchip(c.grove) : ''}${c.where ? `<span class="where">${icon('app-window', 12)}${c.where}</span>` : ''}</div>`;
    return `<div class="pcard ${c.cur ? 'cur' : ''} ${c.hover ? 'hover' : ''}">
      <div class="hd">${appIcon(c.app, 16)}<span>${c.title}</span><i class="x">${icon('x', 13, 2)}</i></div>${thumb}${meta}</div>`;
  }
  function preview(o) {
    const n = o.cards.length, w = n * CARD + (n - 1) * 2 + 12;
    const left = Math.max(8, Math.min(BAR_W - 8 - w, o.x - w / 2));
    return `<div class="preview frost" style="left:${left.toFixed(1)}px;${o.style || ''}">${o.cards.map(pcard).join('')}</div>`;
  }

  // ---------- toast ----------
  function toast(o) {
    return `<div class="panel frost toast" style="${o.style || ''}">
      ${appIcon(o.app, 34)}
      <div style="flex:1;min-width:0"><div style="display:flex;align-items:baseline;gap:8px"><b class="ti">${o.title}</b><span class="faint" style="margin-left:auto;font-size:12px">${o.when || 'now'}</span></div>
      <div class="muted" style="margin-top:1px">${o.body}</div>
      ${o.actions ? `<div class="acts">${o.actions.map((a, i) => `<span class="btn ${i === 0 ? 'primary' : ''}">${a}</span>`).join('')}${o.grove ? `<span style="margin-left:auto;align-self:center">${gchip(o.grove)}</span>` : ''}</div>` : ''}</div></div>`;
  }

  // ---------- quick settings ----------
  const art = (mood, seed, size) => `<div style="width:${size}px;height:${size}px;border-radius:8px;overflow:hidden;position:relative;flex:none;box-shadow:0 0 0 1px var(--hairline-strong)">${wallpaper(mood, 224, 224, seed).replace('<svg ', '<svg style="position:absolute;inset:0;width:100%;height:100%" ')}</div>`;
  const sl = (ic, pct, end = '') => `<div class="qs-sl">${icon(ic, 17)}<div class="slider"><div class="track"><b style="width:${pct}%"></b></div><div class="knob" style="left:${pct}%"></div></div>${end}</div>`;
  // o.first: the M1 panel, four controls only (Wi-Fi, Bluetooth, power mode, volume).
  function quick(o = {}) {
    const qt = (ic, label, on, more) => `<div class="qt ${on ? 'on' : ''}"><div class="b"><span class="ic">${icon(ic, 18)}</span>${more ? `<span class="mo">${icon('chevron-right', 15, 2)}</span>` : ''}</div><label>${label}</label></div>`;
    return `<div class="nc">
      ${o.media === false || o.first ? '' : `<div class="frost" style="padding:10px 12px 10px 10px;display:flex;gap:12px;align-items:center">
        ${art('dawn', 4, 48)}
        <div style="flex:1;min-width:0"><b style="font-weight:620;display:block;line-height:1.3">Low Tide</b><span class="muted" style="font-size:12.5px">Marsh Hours · Fenland</span></div>
        <div style="display:flex;align-items:center;gap:2px"><span class="tool" style="color:var(--ink)">${icon('skip-back', 16)}</span><span style="width:34px;height:34px;border-radius:99px;background:var(--ink);color:var(--paper);display:grid;place-items:center">${icon('pause', 15, 2.2)}</span><span class="tool" style="color:var(--ink)">${icon('skip-forward', 16)}</span></div>
      </div>`}
      <div class="frost" style="overflow:hidden">
        <div class="qs-body">
          <div class="qs-grid">
            ${qt('wifi', 'Fenwick 5G', 1, 1)}${qt('bluetooth', 'WH‑1000XM5', 1, 1)}${o.first ? '' : qt('moon', 'Do not disturb', o.dnd)}
            ${o.first ? '' : qt('sunset', 'Night light', o.night) + qt('contrast', 'Dark style', o.dark)}${qt('gauge', 'Balanced', 0, 1)}
          </div>
          <div>
            ${o.first ? '' : sl('sun', 78)}
            ${sl('volume-2', 64, `<span class="end">${icon('chevron-right', 16, 2)}</span>`)}
          </div>
        </div>
        <div class="qs-foot">${icon('battery-medium', 18)}<span class="num" style="font-weight:560;margin-left:4px">82%</span><span class="muted" style="margin-left:6px">about 5 h 20 min left</span>
          <div style="flex:1"></div><span class="tool">${icon('pencil', 15)}</span><span class="tool">${icon('settings', 16)}</span><span class="tool">${icon('power', 16)}</span></div>
      </div>
    </div>`;
  }

  // ---------- notification centre and calendar ----------
  function calendar(o = {}) {
    // December 2026 starts on a Tuesday. Weeks start on Monday.
    const days = [[30, 'out'], ...Array.from({ length: 31 }, (_, i) => [i + 1, '']), [1, 'out'], [2, 'out'], [3, 'out']];
    const events = new Set([4, 10, 11, 15, 24]);
    const cells = days.map(([d, cls], i) => {
      const c = [cls, i % 7 >= 5 && !cls ? 'we' : '', !cls && d === 10 ? 'today' : '', !cls && events.has(d) ? 'ev' : ''].filter(Boolean).join(' ');
      return `<span class="${c}">${!cls && d === 10 ? `<em>${d}</em>` : d}</span>`;
    }).join('');
    return `<div class="frost nc-cal">
      <div class="cal-top"><span class="day">Thursday, 10 December</span><span class="tool" style="margin-left:auto;margin-right:-6px">${icon('chevron-down', 17, 2)}</span></div>
      <div class="cal-month"><span>December 2026</span><span class="tool" style="margin-left:auto;width:28px;height:28px">${icon('chevron-up', 16, 2)}</span><span class="tool" style="width:28px;height:28px;margin-right:-6px">${icon('chevron-down', 16, 2)}</span></div>
      <div class="cal-grid">${['Mo', 'Tu', 'We', 'Th', 'Fr', 'Sa', 'Su'].map(d => `<span class="wd">${d}</span>`).join('')}${cells}</div>
      <div class="agenda">${(o.agenda || [['08:30 – 09:00', 'Design review', 'Call with Maya and Jonas'], ['13:00 – 14:00', 'Lunch with Jonas', '']]).map(([t, a, b]) => `<div><i></i><time>${t}</time><b style="font-weight:560">${a}</b><span class="faint" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis">${b}</span></div>`).join('')}</div>
    </div>`;
  }
  function centre(o = {}) {
    const hd = (app, name, when) => `<div class="hd">${appIcon(app, 18)}<span>${name}</span><span class="when">${when}</span></div>`;
    const start = o.start || '08:30 – 09:00';
    return `<div class="nc">
      <div class="frost nc-notes">
        <div class="nc-hd"><b>Notifications</b><div style="flex:1"></div><span class="btn quiet" style="height:28px;padding:0 9px;font-size:12.5px">${icon('bell-off', 14)}Do not disturb</span><span class="btn" style="height:28px;padding:0 11px;font-size:12.5px">Clear all</span></div>
        <div class="n urgent">
          ${hd('calendar', 'Calendar', 'in 16 min')}
          <b class="ti">Design review: taskbar and previews</b><p>${start} · Call with Maya and Jonas</p>
          <div class="acts"><span class="btn primary">${icon('video', 14)}Join</span><span class="btn">Snooze 5 min</span></div>
        </div>
        <div class="n">
          ${hd('chat', 'Chat · 3', '2 min')}
          <div style="display:flex;gap:11px"><span class="ava" style="background:linear-gradient(#D98B6A,#B5553A)">M</span><div><b class="ti">Maya Okafor</b><p>Pushed the workspace swipe curve. It finally feels like it has weight. Try it on the laptop.</p></div></div>
          <div class="acts"><span class="field" style="flex:1;height:30px;font-size:12.5px">Reply…</span><span class="btn" style="width:30px;padding:0;justify-content:center">${icon('send', 14)}</span></div>
        </div>
        <div class="n">
          ${hd('system', 'System Updates', o.updAt || 'Yesterday')}
          <b class="ti">Alder 26.12.1 is ready</b><p>Downloaded and verified in the background. It applies the next time you restart; 26.11.3 stays available to roll back to.</p>
          <div class="acts"><span class="btn">Restart tonight</span><span class="btn quiet">What’s new</span></div>
        </div>
        <div class="n line">${appIcon('groves', 18)}<span style="font-weight:540">rust is up to date</span><span class="faint">14 packages</span><span class="faint" style="margin-left:auto;font-size:12px">${o.grovesAt || 'Yesterday'}</span></div>
        <div style="display:flex;align-items:center;gap:8px;padding:2px 6px 0;font-size:12.5px;color:var(--ink-2)">${icon('history', 14)}<span>Earlier · 6</span><span style="margin-left:auto;display:flex;align-items:center;gap:6px">${icon('settings', 14)}Notification settings</span></div>
      </div>
      ${calendar(o)}
    </div>`;
  }

  // ---------- launcher: the v1 panel, centred ----------
  const NAMES = { editor: 'Text Editor', monitor: 'System Monitor' };
  const appName = k => NAMES[k] || APPS[k].name;
  const LAUNCH = ['files', 'chrome', 'ghostty', 'vscode', 'editor', 'groves', 'bazaar', 'settings', 'calc', 'calendar', 'music', 'photos', 'notes', 'clock'];
  function launcher(o = {}) {
    const chip = (ic, t, on) => `<span class="chip ${on ? 'on' : ''}">${ic ? icon(ic, 13) : ''}${t}</span>`;
    return `<div class="panel frost lpanel">
      <div class="q">${icon('search', 22, 1.9)}<span class="faint">Search apps, files, settings and actions</span><span style="flex:1"></span><span class="kbd">Super</span></div>
      <div class="chips">${chip('', 'All', 1)}${chip('layout-grid', 'Apps')}${chip('file', 'Files')}${chip('settings', 'Settings')}${chip('app-window', 'Windows')}${chip('box', 'Groves')}${chip('zap', 'Actions')}</div>
      <div style="height:1px;background:var(--hairline)"></div>
      <div class="sec"><span class="label">Pinned</span><span style="margin-left:auto;display:flex;align-items:center;gap:4px;font-size:12.5px;font-weight:540;color:var(--ink-2)">All apps ${icon('chevron-right', 14, 2)}</span></div>
      <div class="grid">${LAUNCH.map((k, i) => `<div class="app ${i === 0 ? 'on' : ''}">${appIcon(k, 52)}<span>${appName(k)}</span></div>`).join('')}</div>
      <div class="sec" style="padding-top:8px"><span class="label">Pick up where you left off</span></div>
      <div class="res"><span class="ic">${icon('file-text', 16)}</span><b>principles.md</b><small>Projects › alder › design</small><span class="where">Edited 12 min ago</span></div>
      <div class="res"><span class="ic">${icon('monitor', 16)}</span><b>Displays</b><small>Settings</small><span class="where">Opened today</span></div>
      <div class="res"><span class="ic">${icon('square-terminal', 16)}</span><b>rust: ~/Projects/alder/shell</b><small>Ghostty · workspace Build</small><span class="where">${gchip('rust')}Open window</span></div>
      <div class="foot"><span><span class="kbd">↵</span>Open</span><span><span class="kbd">Tab</span>Filter</span><span><span class="kbd">Ctrl</span><span class="kbd">K</span>Actions</span><span style="margin-left:auto">${mark(15, 'var(--ink-3)', 'var(--ink-3)')}<span class="faint">Type “=” to calculate, “>” to run a command</span></span></div>
    </div>`;
  }

  window.Shell = { taskbar, tasks, task, taskX, TASKS, preview, pcard, toast, quick, centre, calendar, launcher, gchip, appName, LAUNCH, GROVE, art };
})();

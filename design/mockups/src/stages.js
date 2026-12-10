// Pieces for the milestone mockups on the decided stack.
// Phase 0 is drawn as it really is: stock KDE Plasma (Breeze, its panel, Dolphin, Konsole), then KWin with no
// Plasma shell, the first GTK bar and GNOME apps in stock Adwaita. These are stand-ins for other projects' software,
// drawn roughly on purpose; none of it is Alder's design.
(function () {
  const { icon, appIcon, APPS, mark, wallpaper, win } = Alder;
  const pos = o => `left:${o.x}px;top:${o.y}px;width:${o.w}px;height:${o.h}px;${o.style || ''}`;

  // Another project's icon theme: the same glyph on a flat rounded square, to say "not ours".
  let sid = 0;
  function stockIcon(key, size = 26) {
    const a = APPS[key], id = `st${sid++}`;
    return `<svg class="stock-icon" width="${size}" height="${size}" viewBox="0 0 48 48"><defs><clipPath id="${id}"><rect x="3" y="3" width="42" height="42" rx="9"/></clipPath></defs><g clip-path="url(#${id})"><rect width="48" height="48" fill="${a.bg[1]}"/>${a.art}</g></svg>`;
  }
  // Breeze's and Adwaita's blue folders, and a plain document.
  const blueFolder = (s = 64, c = ['#2A8FD1', '#57BEF5', '#3DAEE9']) => `<svg width="${s}" height="${s}" viewBox="0 0 64 64"><path d="M6 16a4 4 0 0 1 4-4h14.200a4 4 0 0 1 3 1.300l3 3.300a4 4 0 0 0 3 1.300H54a4 4 0 0 1 4 4V47a4 4 0 0 1-4 4H10a4 4 0 0 1-4-4Z" fill="${c[0]}"/><path d="M6 26a4 4 0 0 1 4-4h44a4 4 0 0 1 4 4v21a4 4 0 0 1-4 4H10a4 4 0 0 1-4-4Z" fill="${c[2]}"/><path d="M6 26a4 4 0 0 1 4-4h44a4 4 0 0 1 4 4v2H6Z" fill="${c[1]}"/></svg>`;
  const adwFolder = (s = 64) => blueFolder(s, ['#438DE6', '#A4CAEE', '#62A0EA']);
  const plainDoc = (s = 64) => `<svg width="${s}" height="${s}" viewBox="0 0 64 64"><path d="M16 9a3 3 0 0 1 3-3h20l9 9v40a3 3 0 0 1-3 3H19a3 3 0 0 1-3-3Z" fill="#FFFFFF" stroke="#000" stroke-opacity=".22"/><path d="M39 6v6a3 3 0 0 0 3 3h6Z" fill="#D6D9DC"/><rect x="22" y="26" width="20" height="2.400" rx="1.200" fill="#000" opacity=".22"/><rect x="22" y="32" width="20" height="2.400" rx="1.200" fill="#000" opacity=".22"/><rect x="22" y="38" width="13" height="2.400" rx="1.200" fill="#000" opacity=".22"/></svg>`;

  // ---------- KDE: a window with the Breeze decoration ----------
  // cls 'alder' = Alder's colour scheme and font applied through kdeglobals; the shapes stay Breeze's.
  function kwin(o, title, body) {
    return `<section class="kw kde ${o.active ? 'active' : ''} ${o.cls || ''}" style="${pos(o)}">
      <div class="kw-title"><span class="ki">${o.icon || ''}</span><span class="t">${title}</span><span class="kb">${icon('chevron-down', 15, 2)}</span><span class="kb">${icon('chevron-up', 15, 2)}</span><span class="kb x">${icon('x', 14, 2.2)}</span></div>${body}</section>`;
  }
  const ktool = (ic, label = '') => `<span class="ktb">${icon(ic, 16)}${label}</span>`;

  // Dolphin, as Plasma ships it.
  function dolphin(o = {}) {
    const place = (ic, n, on) => `<div class="${on ? 'on' : ''}">${icon(ic, 16)}${n}</div>`;
    const items = [['design', 1], ['desktop', 1], ['evaluation', 1, 1], ['linux-image', 1], ['shell', 1], ['README.md'], ['tokens.json'], ['Containerfile'], ['Cargo.toml']];
    return kwin({ ...o, icon: stockIcon('files', 16) }, 'alder — Dolphin', `
      <div class="k-toolbar">${ktool('chevron-left')}${ktool('chevron-right')}<span class="sep"></span>${ktool('layout-grid')}${ktool('list')}${ktool('columns-2')}
        <div class="k-crumbs">${icon('house', 14)}Home<em>›</em>Projects<em>›</em><b>alder</b></div>${ktool('columns-2', 'Split')}${ktool('search')}${ktool('menu')}</div>
      <div class="k-split"><div class="k-places"><h6>Places</h6>${place('house', 'Home')}${place('monitor', 'Desktop')}${place('file-text', 'Documents')}${place('download', 'Downloads')}${place('music', 'Music')}${place('image', 'Pictures')}${place('video', 'Videos')}${place('trash-2', 'Trash')}
          <h6>Remote</h6>${place('network', 'Network')}<h6>Recent</h6>${place('clock', 'Recent Files')}<h6>Devices</h6>${place('hard-drive', '476.9 GiB Internal Drive')}</div>
        <div class="k-view"><div class="k-icons">${items.map(([n, f, sel]) => `<div class="${sel ? 'sel' : ''}">${f ? blueFolder(56) : plainDoc(56)}<span>${n}</span></div>`).join('')}</div>
          <div class="k-status">5 Folders, 4 Files (18.3 KiB)<span style="flex:1"></span>${icon('minus', 13, 2)}<i></i>${icon('plus', 13, 2)}<span style="margin-left:14px">212.4 GiB free</span></div></div></div>`);
  }

  // Konsole, as Plasma ships it. `lines` are HTML.
  function konsole(o = {}) {
    return kwin({ ...o, icon: stockIcon('terminal', 16) }, o.title || '~ : bash — Konsole', `
      <div class="k-menubar">${['File', 'Edit', 'View', 'Bookmarks', 'Plugins', 'Settings', 'Help'].map(m => `<span>${m}</span>`).join('')}</div>
      <div class="k-toolbar">${ktool('square-plus', 'New Tab')}${ktool('columns-2', 'Split View')}<span style="flex:1"></span>${ktool('copy', 'Copy')}${ktool('clipboard', 'Paste')}${ktool('search', 'Find…')}${ktool('menu')}</div>
      <div class="k-term">${(o.lines || []).join('\n')}</div>`);
  }

  // KDE System Settings. The fallback Settings until Alder's own exists (M1), wearing Alder's colour scheme there.
  function systemSettings(o = {}) {
    const groups = [['Input & Output', [['mouse', 'Mouse & Touchpad'], ['keyboard', 'Keyboard'], ['volume-2', 'Sound'], ['monitor', 'Display & Monitor'], ['accessibility', 'Accessibility']]],
      ['Connected Devices', [['bluetooth', 'Bluetooth'], ['hard-drive', 'Disks & Cameras']]], ['Networking', [['wifi', 'Wi-Fi & Internet']]],
      ['Appearance & Style', [['palette', 'Colors & Themes'], ['type', 'Text & Fonts'], ['image', 'Wallpaper']]], ['Apps & Windows', [['layout-grid', 'Default Applications'], ['app-window', 'Window Management']]],
      ['System', [['battery-medium', 'Power Management'], ['refresh-cw', 'Software Update'], ['info', 'About this System']]]];
    const cur = o.current || 'Colors & Themes';
    const scheme = (name, c, on) => `<div class="k-scheme ${on ? 'on' : ''}"><div class="pv" style="background:${c[0]}"><i style="background:${c[1]}"></i><b style="background:${c[2]}"></b><u style="background:${c[3]}"></u></div><span>${name}</span></div>`;
    const page = o.page || `<div class="k-pagehead"><b>Colors</b><span style="flex:1"></span>${ktool('download', 'Get New…')}${ktool('menu')}</div>
      <div class="k-schemes">${scheme('Alder Light', ['#F7F4ED', '#F1EDE4', '#1D2320', '#B85C2A'], o.alder)}${scheme('Alder Dark', ['#201E1C', '#1C1A18', '#EFEBE3', '#E08A52'])}${scheme('Breeze Light', ['#EFF0F1', '#DEE0E2', '#232629', '#3DAEE9'], !o.alder)}${scheme('Breeze Dark', ['#232629', '#31363B', '#FCFCFC', '#3DAEE9'])}${scheme('Breeze Classic', ['#EFF0F1', '#475057', '#232629', '#3DAEE9'])}</div>
      <div class="k-foot"><span class="k-btn">${icon('rotate-ccw', 14)}Defaults</span><span style="flex:1"></span><span class="k-btn dis">${icon('rotate-ccw', 14)}Reset</span><span class="k-btn dis">${icon('check', 14)}Apply</span></div>`;
    return kwin({ ...o, icon: stockIcon('settings', 16) }, `${cur} — System Settings`, `
      <div class="k-split"><div class="k-places" style="width:250px"><div class="k-search">${icon('search', 14)}Search…<span style="flex:1"></span>${icon('menu', 15)}</div>
          ${groups.map(([g, rows]) => `<h6>${g}</h6>${rows.map(([ic, n]) => `<div class="${n === cur ? 'on' : ''}">${icon(ic, 16)}${n}</div>`).join('')}`).join('')}</div>
        <div class="k-view" style="padding:0">${page}</div></div>`);
  }

  // Plasma's panel, as shipped: launcher, icons-only task manager, system tray, clock.
  function plasmaPanel(o = {}) {
    const tasks = o.tasks || [['settings'], ['bazaar'], ['files', 'focus'], ['web'], ['terminal', 'run']];
    return `<div class="k-panel kde ${o.cls || ''}"><span class="kp-launch">${icon('grip', 22, 2)}</span>
      ${tasks.map(([k, st]) => `<span class="kp-task ${st || ''}">${stockIcon(k, 30)}</span>`).join('')}<span style="flex:1"></span>
      <span class="kp-tray">${icon('clipboard', 16)}${icon('volume-2', 16)}${icon('bluetooth', 16)}${icon('wifi', 16)}${icon('battery-medium', 17)}${icon('chevron-up', 14, 2)}</span>
      <span class="kp-clock"><b>${o.time || '8:14 AM'}</b><span>${o.date || '12/10/26'}</span></span><span class="kp-peek">${icon('square', 14)}</span></div>`;
  }
  // A Plasma notification popup.
  function plasmaNote(o) {
    return `<div class="k-note kde" style="${o.style || ''}"><div class="h">${stockIcon(o.app || 'terminal', 16)}<span>${o.from}</span><span style="flex:1"></span><small>now</small>${icon('x', 13, 2)}</div><b>${o.title}</b><p>${o.body}</p></div>`;
  }
  // A stand-in for Plasma's default wallpaper: abstract, blue. Not Alder's.
  const plasmaWall = () => `<svg class="k-wall" viewBox="0 0 1728 1080" preserveAspectRatio="none"><defs><linearGradient id="kw1" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#2B5F9E"/><stop offset=".55" stop-color="#4E8FD0"/><stop offset="1" stop-color="#8FC3EC"/></linearGradient></defs>
    <rect width="1728" height="1080" fill="url(#kw1)"/><path d="M0 760C300 640 520 900 860 780S1400 560 1728 700V1080H0Z" fill="#1F4E8C" opacity=".55"/><path d="M0 900C380 800 700 1010 1100 900S1500 800 1728 860V1080H0Z" fill="#173E73" opacity=".7"/><circle cx="1320" cy="300" r="170" fill="#BFE0F7" opacity=".35"/></svg>`;

  // ---------- Phase 0: a session with no Plasma shell ----------
  // KWin alone draws no wallpaper: the screen behind the windows is black.
  const bare = (inner, cls = '') => `<div class="desk theme-light ${cls}" style="background:#000">${inner}</div>`;
  // The first GTK bar: every real window from KWin's list, the focused one marked, a clock. Stock GTK, no design.
  function bar0(tasks, o = {}) {
    return `<div class="bar0 ${o.cls || ''}">${tasks.map(([k, title, st]) => `<span class="tk ${st || ''}">${stockIcon(k, 22)}<span>${title}</span></span>`).join('')}<span class="ck">${o.time || '08:14'}</span></div>`;
  }
  // GNOME apps before Alder's GTK bridge: stock Adwaita colours. Wrap any window drawn with the kit.
  const stock = html => `<div class="stock-adw">${html}</div>`;

  window.Stages = { stockIcon, blueFolder, adwFolder, plainDoc, kwin, dolphin, konsole, systemSettings, plasmaPanel, plasmaNote, plasmaWall, bare, bar0, stock };
})();

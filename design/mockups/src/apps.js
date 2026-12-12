// GNOME's everyday apps as they look on Alder: libadwaita's own widget shapes, with Alder's colours, accent, fonts
// and icons through the GTK theme bridge (portal colour scheme and accent, a generated gtk.css of named colours).
// Nothing structural is restyled, so a selected sidebar row is libadwaita's neutral fill and not Alder's copper tint.
// Chrome and VS Code are in thirdparty.js; Terminal is in terminal.js; Alder's own Groves is in groves.js.
(function () {
  const { icon, appIcon, win, winControls, wallpaper } = Alder;

  const folder = (s = 64) => `<svg width="${s}" height="${s}" viewBox="0 0 64 64"><defs>
    <linearGradient id="fo-b" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#C98349"/><stop offset="1" stop-color="#B26D36"/></linearGradient>
    <linearGradient id="fo-f" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#F2C08A"/><stop offset="1" stop-color="#DF9C5E"/></linearGradient></defs>
    <path d="M6 16a5 5 0 0 1 5-5h13.2a5 5 0 0 1 3.7 1.64l2.7 2.96A5 5 0 0 0 34.3 17.24H53a5 5 0 0 1 5 5V47a5 5 0 0 1-5 5H11a5 5 0 0 1-5-5Z" fill="url(#fo-b)"/>
    <path d="M6 26.5a5 5 0 0 1 5-5h42a5 5 0 0 1 5 5V47a5 5 0 0 1-5 5H11a5 5 0 0 1-5-5Z" fill="url(#fo-f)"/>
    <path d="M6.5 26.5A4.5 4.5 0 0 1 11 22h42a4.5 4.5 0 0 1 4.5 4.5" fill="none" stroke="#fff" stroke-opacity=".55"/></svg>`;

  const doc = (label, tint) => `<svg width="64" height="64" viewBox="0 0 64 64">
    <path d="M15 11a5 5 0 0 1 5-5h18l11 11v36a5 5 0 0 1-5 5H20a5 5 0 0 1-5-5Z" fill="var(--doc, #FFFDF8)" stroke="var(--ink)" stroke-opacity=".16"/>
    <path d="M38 6v7a4 4 0 0 0 4 4h7Z" fill="var(--doc-fold, #E6E0D2)"/>
    <rect x="21" y="26" width="22" height="2.6" rx="1.3" fill="var(--ink)" opacity=".16"/><rect x="21" y="32" width="17" height="2.6" rx="1.3" fill="var(--ink)" opacity=".16"/>
    <rect x="20" y="41" width="${label.length * 5.4 + 8}" height="11" rx="3.5" fill="${tint}"/><text x="24" y="49.2" font-family="Inter" font-size="7.4" font-weight="700" letter-spacing=".3" fill="#fff">${label}</text></svg>`;

  const thumb = (mood, seed) => `<div style="width:64px;height:64px;display:grid;place-items:center"><div style="width:62px;height:42px;border-radius:5px;overflow:hidden;box-shadow:0 0 0 1px var(--hairline-strong),0 2px 5px #0F1A1433;position:relative">${wallpaper(mood, 248, 168, seed).replace('<svg ', '<svg style="position:absolute;inset:0;width:100%;height:100%" ')}</div></div>`;

  // GNOME Files in stock form, only for the Phase 0 pages (p0-*), which record the desk as it was before Alder's apps.
  // o.path: breadcrumb, o.items, o.selected
  function stockFiles(o = {}) {
    const F = o.folder || folder;   // the icon theme's folder: Alder's by default
    const items = o.items || [
      ['design', F()], ['desktop', F()], ['evaluation', F(), 'sel'], ['linux-image', F()], ['shell', F()],
      ['README.md', doc('MD', '#57448A')], ['tokens.json', doc('JSON', '#B7801B')], ['architecture.svg', doc('SVG', '#3E7D5A')],
      ['fen-dawn.png', thumb('dawn', 11)], ['fen-dusk.png', thumb('dusk', 11)], ['Containerfile', doc('OCI', '#3B6E8F')], ['Cargo.toml', doc('TOML', '#B85C2A')],
    ];
    const path = o.path || ['Home', 'Projects', 'alder'];
    const cur = o.place || 'Projects';
    const place = (ic, name, tail = '') => `<div class="row" style="${name === cur ? 'background:var(--fill-2);font-weight:600' : ''}">${icon(ic, 16)}<span>${name}</span>${tail ? `<span class="tail">${tail}</span>` : ''}</div>`;
    const rule = '<div style="height:1px;background:var(--hairline);margin:6px 8px"></div>';
    return win({ x: o.x, y: o.y, w: o.w, h: o.h, active: o.active }, `
      <div class="split">
        <aside class="side" style="padding-top:0">
          <div style="height:46px;display:flex;align-items:center;margin:0 -2px 2px">
            <span class="tool">${icon('search', 16)}</span><b style="flex:1;text-align:center;font-weight:700;font-size:13.5px">Files</b><span class="tool">${icon('menu', 16)}</span></div>
          ${place('house', 'Home')}${place('clock', 'Recent')}${place('star', 'Starred')}${place('network', 'Network')}${place('trash-2', 'Trash')}
          ${rule}
          ${place('file-text', 'Documents')}${place('download', 'Downloads')}${place('image', 'Pictures')}
          ${rule}
          ${place('folder', 'Projects')}${place('folder', 'Design')}
          ${rule}
          ${place('usb', 'Backup')}
        </aside>
        <div class="main">
          <div class="head" style="height:46px;padding:0 6px 0 8px;gap:6px">
            <span class="tool">${icon('chevron-left', 18, 2)}</span><span class="tool dis">${icon('chevron-right', 18, 2)}</span>
            <div class="pathbar">${path.map((p, i) => `<span class="${i === path.length - 1 ? 'cur' : ''}">${i === 0 ? icon('house', 14) : ''}${p}</span>`).join('<em>/</em>')}<div style="flex:1"></div><span class="tool" style="width:26px;height:26px">${icon('ellipsis-vertical', 15)}</span></div>
            <span class="tool">${icon('search', 16)}</span>
            <span class="tool" style="width:auto;padding:0 7px;gap:3px;display:flex;background:var(--fill-2);color:var(--ink)">${icon('layout-grid', 15)}${icon('chevron-down', 13, 2)}</span>
            ${winControls()}
          </div>
          <div style="flex:1;position:relative;padding:10px 18px;display:grid;grid-template-columns:repeat(auto-fill,112px);grid-auto-rows:118px;gap:6px 10px;align-content:start">
            ${items.map(([n, a, sel]) => `<div style="display:flex;flex-direction:column;align-items:center;gap:6px;padding:10px 4px 6px;border-radius:11px;${sel ? 'background:var(--accent-soft)' : ''}">${a}<span style="font-size:12.5px;font-weight:${sel ? 600 : 480};padding:1px 8px;border-radius:6px;white-space:nowrap;${sel ? 'background:var(--accent);color:var(--accent-ink)' : ''}">${n}</span></div>`).join('')}
            ${o.status === false ? '' : `<div style="position:absolute;right:10px;bottom:10px;height:28px;padding:0 11px;border-radius:8px;background:var(--paper-raised);box-shadow:0 0 0 1px var(--hairline),0 2px 6px #0F1A141F;display:flex;align-items:center;font-size:12px;color:var(--ink-2)">“evaluation” selected (containing 14 items)</div>`}
          </div>
        </div>
      </div>`);
  }

  // Files on the desk: Alder's own (files.js), at Home. The Phase 0 pages ask for the stock window.
  function files(o = {}) {
    if (o.folder || o.status === false) return stockFiles(o);
    const F = window.Files, { icon } = Alder;
    return F.app({ x: o.x, y: o.y, w: o.w, h: o.h, active: o.active, side: { current: 'home' } }, {
      head: F.head({ path: [[icon('house', 15), 'Home']] }),
      body: F.home(),
      foot: F.foot('<span>9 folders, 8 files</span><span class="faint">·</span><span>212 GB free of 512 GB</span>') });
  }

  // Editor, a compact window for the pages that only need one behind another (editor.js is the full app): a header bar with Open, the document title and the menu, then the page.
  function editor(o = {}) {
    return win({ x: o.x, y: o.y, w: o.w, h: o.h, active: o.active }, `
      <div class="head" style="height:46px;padding:0 6px 0 8px;position:relative;background:var(--paper-raised)">
        <span class="btn" style="height:32px;padding:0 10px 0 12px;font-weight:600">Open${icon('chevron-down', 13, 2)}</span><span class="tool">${icon('square-plus', 16)}</span>
        <div style="position:absolute;left:50%;transform:translateX(-50%);text-align:center;line-height:1.25"><b style="font-weight:700;font-size:13.5px;display:block">${o.title || 'principles.md'}</b><span class="faint" style="font-size:11.5px">${o.sub || '~/Projects/alder/design'}</span></div>
        <div style="flex:1"></div>
        <span class="tool">${icon('search', 16)}</span><span class="tool">${icon('menu', 16)}</span>${winControls()}
      </div>
      <div style="flex:1;padding:22px 0 0;overflow:hidden;background:var(--paper-raised);font:450 13px/1.75 var(--font-mono);color:var(--ink);white-space:pre">${[
        ['# Alder design principles', 1], [''], ['1. **Quiet by default.** Nothing moves, badges or glows unless it'], ['   carries information you asked for.'], [''],
        ['2. **One bar.** Launcher, workspaces, apps, status and the clock'], ['   share the bottom edge. There is no second bar.'], [''],
        ['3. **Frost is the system, paper is your work.** Only shell surfaces'], ['   are translucent. App windows are opaque.'], [''],
        ['4. **Things come from where they live.** Previews rise from an'], ['   icon, quick settings from the status group.'], [''],
        ['5. **Copper means "you are here".**'],
      ].map(([l, h], i) => `<div><span style="display:inline-block;width:52px;padding-right:16px;text-align:right;color:var(--ink-3)">${i + 1}</span><span style="${h ? 'font-weight:700;color:var(--accent-text)' : ''}">${l}</span></div>`).join('')}</div>`);
  }

  // Alder's Settings (GTK 4, libadwaita): a navigation split view. `page` is the content of the current page.
  // o.current, o.accessibility (1.0 adds the page), o.badge: false
  function settings(o, page) {
    const cats = [
      ['wifi', 'Network'], ['bluetooth', 'Bluetooth'], ['share-2', 'Sharing'], ['monitor', 'Displays'], ['volume-2', 'Sound'], ['printer', 'Printers'], ['battery-medium', 'Power'], null,
      ['palette', 'Appearance'], ['panel-bottom', 'Desk & Taskbar'], ['bell', 'Notifications'], ['app-window', 'Windows & Workspaces'], ['keyboard', 'Keyboard'], ['mouse', 'Mouse & Touchpad'], null,
      ['layout-grid', 'Apps'], ['shield', 'Privacy & Security'], ['users', 'Accounts'], ['hard-drive', 'Backup'], ['refresh-cw', 'System Updates', o.badge === false ? '' : '1'], ['cpu', 'Firmware'], ['info', 'About'],
    ];
    if (o.accessibility) cats.splice(cats.findIndex(c => c && c[1] === 'Mouse & Touchpad') + 1, 0, ['accessibility', 'Accessibility']);
    return win({ x: o.x, y: o.y, w: o.w, h: o.h, active: o.active !== false }, `
      <div class="split">
        <aside class="side" style="width:248px;padding-top:0">
          <div style="height:46px;display:flex;align-items:center;margin:0 -2px 2px">
            <span class="tool">${icon('search', 16)}</span><b style="flex:1;text-align:center;font-weight:700;font-size:13.5px">Settings</b><span class="tool">${icon('menu', 16)}</span></div>
          ${cats.map(c => c === null ? '<div style="height:1px;background:var(--hairline);margin:6px 8px"></div>' : `<div class="row" style="${c[1] === o.current ? 'background:var(--fill-2);font-weight:600' : ''}">${icon(c[0], 16)}<span>${c[1]}</span>${c[2] ? `<span class="tail"><span class="badge">${c[2]}</span></span>` : ''}</div>`).join('')}
        </aside>
        <div class="main">
          <div class="head" style="height:46px;padding:0 6px 0 8px;position:relative"><b style="position:absolute;left:50%;transform:translateX(-50%);font-weight:700;font-size:13.5px">${o.current}</b><div style="flex:1"></div>${winControls()}</div>
          ${o.banner || ''}
          <div class="pg" style="flex:1;overflow:hidden">${page}</div>
        </div>
      </div>`);
  }

  // A small desk, for style previews: wallpaper, one window, the taskbar. Colours come from the scope it is put in.
  const miniDesk = mood => `<div class="mini-desk">${wallpaper(mood, 432, 270, 11).replace('<svg ', '<svg style="position:absolute;inset:0;width:100%;height:100%" ')}
    <div class="mw"><i></i><b></b><b style="width:38%"></b><em></em></div><div class="mb"><u></u><u></u><u class="on"></u><u></u><u></u></div></div>`;

  // Settings > Appearance. o.style: 'light' | 'dark' | 'auto', o.accent
  const ACCENTS = [['copper', '#B85C2A', '#E08A52'], ['ochre', '#A8751A', '#E0B04E'], ['moss', '#3E7D5A', '#6DB58C'], ['fen', '#2F6F83', '#74A9CC'], ['heather', '#57448A', '#A592D8'], ['clay', '#B5443A', '#E0736A'], ['slate', '#56636E', '#9AA7B2']];
  function appearance(o = {}) {
    const style = o.style || 'light', acc = o.accent || 'copper', dark = style === 'dark';
    const ck = on => `<span class="radio ${on ? 'on' : ''}">${on ? icon('check', 10, 3.4) : ''}</span>`;
    const st = (key, label, note, pv) => `<div class="pick ${style === key ? 'on' : ''}"><div class="pv">${pv}</div><div class="cap">${ck(style === key)}<span>${label}</span><small>${note}</small></div></div>`;
    const darkPv = `<div class="theme-dark" style="position:absolute;inset:0">${miniDesk('dusk')}</div>`;
    const lightPv = `<div class="theme-light" style="position:absolute;inset:0">${miniDesk('dawn')}</div>`;
    return `<div class="clamp">
      <div class="grp" style="margin-top:6px"><h3>Style</h3>
        <div class="picks" style="grid-template-columns:repeat(3,1fr)">${st('light', 'Light', '', lightPv)}${st('dark', 'Dark', '', darkPv)}
          ${st('auto', 'Follow the sun', 'Dark at 16:12', `${lightPv}<div style="position:absolute;inset:0;clip-path:polygon(56% 0,100% 0,100% 100%,44% 100%)">${darkPv}</div>`)}</div></div>
      <div class="grp"><h3>Accent</h3><div class="list">
        <div class="li"><div class="t"><b>Accent colour</b><small>For focus, selection and the main action. Copper is Alder’s own.</small></div>
          <div class="r" style="gap:9px">${ACCENTS.map(([k, l, d]) => `<span class="swc ${acc === k ? 'on' : ''}" style="background:${dark ? d : l};--c:${dark ? d : l}">${acc === k ? icon('check', 13, 3) : ''}</span>`).join('')}</div></div>
      </div></div>
      <div class="grp"><h3>Surfaces</h3><div class="list">
        <div class="li"><div class="t"><b>Frosted taskbar and panels</b><small>Off: the same colours, opaque.</small></div><div class="r"><span class="switch on"></span></div></div>
        <div class="li tight"><div class="t"><b>Wallpaper</b></div><div class="r" style="color:var(--ink-2)">Fen, dawn and dusk${icon('chevron-right', 16, 2)}</div></div>
      </div></div>
    </div>`;
  }

  // GNOME Calculator (libadwaita).
  function calc(o = {}) {
    const keys = [['C', 'op'], ['(', 'op'], [')', 'op'], ['mod', 'op'], ['π', 'op'], ['7'], ['8'], ['9'], ['÷', 'op'], ['√', 'op'], ['4'], ['5'], ['6'], ['×', 'op'], ['x²', 'op'], ['1'], ['2'], ['3'], ['−', 'op'], ['=', 'sug', 2], ['0'], ['.'], ['%'], ['+', 'op']];
    return win({ x: o.x, y: o.y, w: o.w, h: o.h, active: o.active }, `
      <div class="head" style="height:46px;padding:0 6px 0 8px;position:relative"><span class="btn quiet" style="height:32px;padding:0 9px;font-weight:600">Basic${icon('chevron-down', 13, 2)}</span><b style="position:absolute;left:50%;transform:translateX(-50%);font-weight:700;font-size:13.5px">Calculator</b><div style="flex:1"></div><span class="tool">${icon('menu', 16)}</span>${winControls()}</div>
      <div style="padding:10px 18px 6px;text-align:right"><div class="muted num" style="font-size:14px">1728 × 1080 ÷ 2</div><div class="num" style="font-size:34px;font-weight:300;letter-spacing:-.02em;line-height:1.3">933120</div></div>
      <div style="flex:1;display:grid;grid-template-columns:repeat(5,1fr);grid-auto-rows:44px;gap:6px;padding:8px 12px 12px;align-content:end">${keys.map(([k, c, span]) => `<div class="adw-key ${c || ''}" style="${span ? `grid-row:span ${span};height:auto` : ''}">${k}</div>`).join('')}</div>`);
  }

  window.AlderApps = { files, editor, folder, doc, thumb, settings, appearance, miniDesk, calc, ACCENTS };
})();

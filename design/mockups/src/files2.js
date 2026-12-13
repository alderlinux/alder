// Files, the views and states 15 to 15f did not draw (issue #409). Same story: Rowan's laptop, the rust grove, the
// KINGSTON stick, the nas, and now a phone. Built on files.js; components only, the pages are 15g onward.
(function () {
  const { icon, appIcon, win, winControls, distro } = Alder, { gchip } = Shell, F = Files;
  const sf = F.sf, ph = F.ph;

  // ---------- the window: Files' own, with the sidebar's extra states ----------
  function side(o = {}) {
    let h = F.side(o);
    if (o.phone) h = h.replace('<h6>Network</h6>', `<div class="row ${o.current === 'phone' ? 'on' : ''}">${icon('smartphone', 16)}<span class="nm">Pixel 9</span><span class="tail fl-eject">${o.phone === 'wait' ? '<span class="fl-spin"></span>' : icon('eject', 15)}</span></div><h6>Network</h6>`);
    if (o.nas === 'off') h = h.replace('nas · Photos</span>', `nas · Photos</span><span class="tail" style="color:var(--warn)">${icon('triangle-alert', 14, 2)}</span>`);
    return h;
  }
  function app(o, p) {
    return win({ x: o.x, y: o.y, w: o.w, h: o.h, active: o.active !== false, cls: 'fl' }, `
      <div class="split">${side(o.side)}
        <div class="main">${p.head}${p.tabs || ''}
          <div class="fl-mid"><div class="fl-content">${p.body}</div>${p.pane || ''}</div>
          ${p.foot || ''}</div>
      </div>${p.overlay || ''}`);
  }
  // A dialog: title, body, actions (html). note: { warn, html } sits left of the buttons.
  const dlg = (w, title, body, acts, note) => `<div class="sheet-scrim"></div><div class="sheet fl-dlg" style="width:${w}px">
    <div class="dh"><h2>${title}</h2><span class="tool" style="width:28px;height:28px">${icon('x', 15, 2)}</span></div>
    <div class="db">${body}</div><div class="da">${note ? `<span class="note ${note.warn ? 'warn' : ''}">${note.html}</span>` : '<span class="note"></span>'}${acts}</div></div>`;

  // ---------- lists ----------
  const fi = (kind, c) => `<span class="fl-fi" style="--c:${c}">${icon(kind, 15)}</span>`;
  // cols: [[label, cls]]; the first column is Name. rows: [{ g, name, note, cells: [html], sel, hover, gone }]
  function table(cols, rows, o = {}) {
    const th = `<div class="fl-th"><span class="nm on">Name${icon('arrow-up', 12, 2.2)}</span>${cols.map(([l, c]) => `<span class="${c}">${l}</span>`).join('')}</div>`;
    const tr = r => `<div class="fl-tr ${r.sel ? 'sel' : ''} ${r.hover ? 'hover' : ''} ${r.gone ? 'gone' : ''}"><span class="ic">${r.g}</span>
      <span class="nm"><b>${r.name}</b>${r.note ? `<small>${r.note}</small>` : ''}</span>${r.cells.map((c, i) => `<span class="${cols[i][1]}">${c}</span>`).join('')}</div>`;
    return `<div class="${o.cls || 'fl-list'}">${th}<div class="fl-rows">${rows.map(tr).join('')}</div></div>`;
  }
  const bar = (...b) => `<div class="fl-bar">${b.join('')}</div>`;
  const PATH = (...p) => [[icon('house', 15), 'Home'], ...p.map(x => Array.isArray(x) ? x : ['', x])];

  // ---------- 15g: Properties and permissions ----------
  // sel: true selects the lease; an array of row numbers selects those rows (18 to 18h).
  function downloads(sel) {
    const on = (i) => Array.isArray(sel) ? sel.includes(i) : (i === 1 && !!sel);
    const d = (g, n, s, m, x = {}) => ({ g, name: n, cells: [s, m], ...x });
    return table([['Size', 'c'], ['Modified', 'c wd']], [
      d(fi('file-text', '#B5443A'), 'cv-rowan-2026.pdf', '96 KB', '3 Dec'),
      d(fi('file-text', '#B5443A'), 'lease-renewal-2027.pdf', '214 KB', 'Yesterday, 18:20', { sel: on(1) }),
      d(fi('file-text', '#57448A'), 'meeting-notes.md', '4.2 KB', '2 Dec', { sel: on(2) }),
      d(fi('file-archive', '#56636E'), 'fonts-backup.zip', '86 MB', '30 Nov', { sel: on(3) }),
      d(fi('file-spreadsheet', '#3E7D5A'), 'budget-2027.ods', '48 KB', '28 Nov', { sel: on(4) }),
      d(fi('image', '#2F6F83'), 'rowan.jpg', '2.1 MB', '21 Nov'),
    ]);
  }
  function properties() {
    const kv = (k, v) => `<div class="li tight"><span class="k">${k}</span><span class="muted" style="white-space:nowrap">${v}</span></div>`;
    const perm = (k, sub, v, lock) => `<div class="li"><span class="k">${k}<small>${sub}</small></span><span class="fl-dd ${lock ? 'lock' : ''}">${v}${icon(lock ? 'lock' : 'chevrons-up-down', 14, 2)}</span></div>`;
    return `<div class="fl-idt">${F.sf ? '' : ''}<div class="fl-page pdf" style="width:46px;height:60px;flex:none;margin:0;box-shadow:0 0 0 1px var(--hairline-strong)"><b>Lease</b><i></i><i></i><span class="fl-ext" style="background:var(--danger)">PDF</span></div>
      <div class="t"><b>lease-renewal-2027.pdf</b><small>PDF document · 214 KB (214,480 bytes)</small></div></div>
      <div class="grp"><div class="list">${kv('Where', '~/Downloads')}${kv('Modified', 'Yesterday, 18:20')}${kv('Created', '9 Dec 2026, 18:19')}${kv('Last opened', 'Yesterday, 18:21 in Chrome')}
        <div class="li tight"><span class="k">Open with</span><span class="fl-dd">${appIcon('chrome', 16)}Chrome${icon('chevrons-up-down', 14, 2)}</span></div></div></div>
      <div class="grp"><span class="label" style="display:block;margin:0 2px 8px">Permissions</span><div class="list">
        ${perm('Owner', 'rowan, you', 'Read and write')}${perm('Group', 'rowan', 'Read only')}${perm('Everyone else', 'other accounts on this computer', 'No access')}
        <div class="li"><span class="k">Allow running as a program<small>Off for documents; Files turns it on for scripts you make here</small></span><span class="switch"></span></div></div>
        <div class="fl-note">${icon('info', 14)}<span>Inside a grove the same file has the same owner and the same permissions; a grove cannot give a file more access than it has here.</span></div></div>`;
  }

  // ---------- 15h: batch rename ----------
  function renameBehind() {
    const names = [4790, 4791, 4793, 4794, 4796, 4797, 4799, 4800, 4802, 4803, 4805, 4806, 4809, 4811, 4812, 4814, 4815, 4817, 4818, 4820];
    return `<div class="fl-pad">${`<div class="fl-grid tight">${names.map((n, i) => `<div class="fl-tile ${i < 14 ? 'sel' : ''}"><div class="art">${ph(i, 92, 68)}</div><div class="nm">IMG_${n}.HEIC</div><div class="mt">${(2.2 + (i * 37 % 19) / 10).toFixed(1)} MB</div></div>`).join('')}</div>`}</div>`;
  }
  function renameDialog() {
    const ex = [['IMG_4790.HEIC', 'Lisbon-001.HEIC'], ['IMG_4791.HEIC', 'Lisbon-002.HEIC'], ['IMG_4793.HEIC', 'Lisbon-003.HEIC'], ['IMG_4794.HEIC', 'Lisbon-004.HEIC'], ['IMG_4796.HEIC', 'Lisbon-005.HEIC']];
    const body = `<span class="seg" style="display:inline-flex"><span class="on">Number</span><span>Replace text</span><span>Date</span></span>
      <div style="margin-top:16px"><div class="fl-frow"><label>Name</label><span class="fl-fld live">Lisbon-<span class="fl-tok">Number</span><span class="caret" style="height:18px"></span></span></div>
      <div class="fl-frow"><label>Start at</label><span class="fl-fld" style="flex:none;width:90px">1</span><label style="width:auto;margin-left:14px">Digits</label><span class="fl-fld" style="flex:none;width:70px">3</span>
        <label style="width:auto;margin-left:14px">In order of</label><span class="fl-dd">Date taken${icon('chevrons-up-down', 14, 2)}</span></div></div>
      <div class="fl-prev">${ex.map(([a, b]) => `<div class="pr"><span class="po">${a}</span>${icon('arrow-right', 13, 2)}<span class="pn">${b}</span></div>`).join('')}
        <div class="pr bad"><span class="po">IMG_4797.HEIC</span>${icon('arrow-right', 13, 2)}<span class="pn">Lisbon-006.HEIC</span><span class="pw">${icon('triangle-alert', 12, 2)} already in this folder</span></div>
        <div class="pr more">and 8 more</div></div>
      <div class="fl-note">${icon('info', 14)}<span>Extensions are kept. Nothing is renamed until you press Rename, and Undo in the header ring puts every name back.</span></div>`;
    return dlg(680, 'Rename 14 photos', body, `<span class="btn">Cancel</span><span class="btn primary dis">Rename 14</span>`, { warn: 1, html: `${icon('triangle-alert', 15, 2)}1 name is taken. Start at 7 or change the name.` });
  }

  // ---------- 15i: drag and drop ----------
  function dragBody() {
    const Fo = (n, m, x = {}) => ({ art: F.folder(80, ''), name: n, meta: m, ...x });
    const t = (o, cls = '') => `<div class="fl-tile ${cls} ${o.sel ? 'sel' : ''}"><div class="art">${o.art}${o.emblem ? `<span class="fl-emb">${o.emblem}</span>` : ''}</div><div class="nm">${o.name}</div><div class="mt">${o.meta}</div></div>`;
    const lockE = `<span class="fl-lock">${icon('lock', 11, 2.4)}</span>`;
    const photos = [0, 1, 2, 3, 4, 5].map(i => ({ art: ph(i + 3, 92, 62), name: 'IMG_' + (4830 + i * 3) + '.HEIC', meta: '2.8 MB', sel: i < 3 }));
    return `<div class="fl-pad"><div class="fl-sect"><span class="label">Folders</span><span class="fl-sort faint">Release to drop; folders that cannot take them fade</span></div>
      <div class="fl-grid">${t(Fo('Lisbon', '214 items'), 'drop')}${t(Fo('Porto', '96 items'))}${t(Fo('Screenshots', '312 items'))}${t(Fo('Wallpapers', '18 items'))}
        ${t(Fo('From the nas', 'Read only', { emblem: lockE }), 'no')}${t(Fo('Scans 2019', 'Read only', { emblem: lockE }), 'no')}</div>
      <div class="fl-sect" style="margin-top:14px"><span class="label">Photos</span></div>
      <div class="fl-grid">${photos.map(o => t(o, o.sel ? 'sel lift' : '')).join('')}</div></div>`;
  }
  function dragOverlay() {
    return `<div class="fl-drag" style="left:150px;top:150px"><div class="stk"><div style="position:absolute;left:7px;top:4px">${ph(5, 62, 48, 5)}</div><div style="position:absolute;left:0;top:0">${ph(3, 62, 48, 5)}</div><span class="cnt">3</span></div></div>
      <div class="fl-tip" style="left:225px;top:198px"><b>${icon('corner-down-left', 15, 2)}Move 3 photos to Lisbon</b><small>Hold <span class="kbd">Ctrl</span> to copy instead</small></div>`;
  }

  // ---------- 15j: an archive ----------
  function archive() {
    const band = `<div class="fl-band" style="margin:14px 22px 6px"><span class="gico" style="width:40px;height:40px;border-radius:11px">${icon('file-archive', 20)}</span>
      <div class="t"><b>fonts-backup.zip <span class="pill plain" style="height:20px;font-size:11px">Read only</span></b><small>86 MB packed, 214 files and 9 folders, 142 MB when extracted</small></div><div style="flex:1"></div>
      <span class="btn sm">Extract to…</span><span class="btn sm primary">${icon('arrow-down-to-line', 14, 2)}Extract here</span></div>`;
    const d = (g, n, s, m, x = {}) => ({ g, name: n, cells: [s, m], ...x });
    const rows = [
      d(sf(), 'Inter', '12 items', '2 Nov 2026', { sel: true }), d(sf(), 'JetBrainsMono', '9 items', '2 Nov 2026'), d(sf(), 'Fraunces', '4 items', '2 Nov 2026'),
      d(fi('file-text', '#8A857C'), 'LICENSES.txt', '14 KB', '2 Nov 2026'),
      d(fi('file-text', '#B5443A'), 'invoice-fonts.pdf', `<span class="lk">${icon('lock', 12, 2)}</span> 96 KB`, '2 Nov 2026', { note: 'Needs a password to open' }),
    ];
    return `${band}${table([['Size', 'c'], ['Modified', 'c wd']], rows)}
      <div class="fl-more" style="margin-top:14px">${icon('info', 14)}<span>Double-click opens a file by extracting it to a temporary folder; changes are not written back. <b>Extract</b> keeps the folder structure.</span></div>`;
  }

  // ---------- 15k: Trash ----------
  function trash() {
    const band = `<div class="fl-band" style="margin:14px 22px 6px"><span class="gico" style="width:40px;height:40px;border-radius:11px">${icon('trash-2', 20)}</span>
      <div class="t"><b>Trash</b><small>12 items, 340 MB. Items go for good 30 days after they were deleted.</small></div><div style="flex:1"></div><span class="btn sm danger">Empty Trash…</span></div>`;
    const d = (g, n, w, when, s, x = {}) => ({ g, name: n, cells: [w, when, s], ...x });
    const rows = [
      d(fi('file-text', '#57448A'), 'old-notes.md', '~/Documents', 'Today, 07:12', '3 KB'),
      d(sf(), 'draft-site', '~/Projects', 'Today, 06:40', '212 MB', { sel: true }),
      d(fi('file-archive', '#56636E'), 'photos-old.zip', '~/Downloads', 'Yesterday', '86 MB', { sel: true }),
      d(fi('file-code', '#B85C2A'), 'tokenizer-old.rs', `${gchip('rust')} ~/scratch`, 'Yesterday', '6 KB', { note: 'The grove’s Trash, kept for the grove' }),
      d(fi('image', '#2F6F83'), 'IMG_4001.HEIC', '~/Pictures/Lisbon', '9 Dec', '2.6 MB'),
      d(fi('file-text', '#B5443A'), 'scan-0412.pdf', '~/Documents/Scans', '4 Dec', '1.1 MB'),
      d(fi('file-spreadsheet', '#3E7D5A'), 'budget-2026.ods', '~/Documents', '22 Nov', '40 KB', { note: 'Goes in 5 days' }),
    ];
    const cols = [['Deleted from', 'wh'], ['Deleted', 'c wd'], ['Size', 'c']];
    return `${band}${table(cols, rows)}`;
  }
  const trashFoot = F.foot('<span><b>2 selected</b>, 298 MB</span><span class="faint">·</span><span>“draft-site” returns to ~/Projects; its folder is still there</span>',
    `<span class="btn sm primary">${icon('undo-2', 14, 2)}Restore</span><span class="btn sm danger">Delete permanently…</span>`);

  // ---------- 15l: Recents and 15m: Starred ----------
  function recents() {
    const r = (g, n, where, t, x = {}) => ({ g, name: n, note: where, cells: [t], ...x });
    const grp = (h, rows) => `<div class="fl-rgrp"><div class="rh">${h}</div>${table([['Opened', 'c wd']], rows, { cls: '' }).replace('<div class="fl-th">', '<div class="fl-th" style="display:none">')}</div>`;
    const chip = (l, on) => `<span class="fl-chip ${on ? 'on' : ''}">${l}${icon('chevron-down', 12, 2)}</span>`;
    return `<div class="fl-filters">${chip('Any type')}${chip('Any place')}<div style="flex:1"></div><span class="faint num" style="font-size:12px">Kept for 30 days</span><span class="btn sm" style="margin-left:6px">Clear history…</span></div>
      ${grp('Today', [r(fi('image', '#2F6F83'), 'IMG_4790.HEIC', 'Pictures › Lisbon', '2 min ago'), r(fi('file-text', '#57448A'), 'README.md', 'Projects › alder', '14 min ago', { sel: true }),
        r(fi('file-code', '#B85C2A'), 'tokenizer.rs', `${gchip('rust')} Groves › rust › scratch`, '07:50'), r(fi('image', '#2F6F83'), 'Screenshot 08-02-11.png', 'Pictures › Screenshots', '08:02')])}
      ${grp('Yesterday', [r(fi('file-text', '#B5443A'), 'lease-renewal-2027.pdf', 'Downloads', '18:21'), r(fi('file-spreadsheet', '#3E7D5A'), 'budget-2027.ods', 'Documents', '16:05'),
        r(fi('file-code', '#8A857C'), 'hosts', 'This laptop › etc', '11:30', { gone: true, note: 'This laptop › etc · opened as administrator' })])}
      ${grp('Earlier this week', [r(fi('file-text', '#57448A'), 'meeting-notes.md', 'Downloads', 'Tue 14:10'), r(fi('image', '#2F6F83'), 'IMG_4001.HEIC', '<span style="color:var(--warn-text)">Moved or deleted</span>', 'Mon 20:44', { gone: true })])}`;
  }
  function starred() {
    const t = (o, cls = '') => `<div class="fl-tile ${cls}"><div class="art">${o.art}<span class="fl-star">${icon('star', 11, 2.4)}</span>${o.emblem ? `<span class="fl-emb">${o.emblem}</span>` : ''}</div><div class="nm">${o.name}</div><div class="mt">${o.meta}</div></div>`;
    const f = (g, n, m, x = {}) => ({ art: F.folder(80, g), name: n, meta: m, ...x });
    return `<div class="fl-pad"><div class="fl-sect"><span class="label">Starred</span><span class="fl-sort">Name${icon('arrow-down', 12, 2.2)}<span class="faint">· wherever they are</span></span></div>
      <div class="fl-grid">${t(f('image', 'Lisbon', 'Pictures › 214 items'))}${t(f('folder-git-2', 'Projects', '9 repositories'))}
        ${t({ art: F.groveFolder('rust', 80), name: 'rust', meta: 'Grove · running' })}
        ${t({ art: F.groveFolder('work', 80), name: 'work', meta: 'Grove · stopped' })}
        ${t({ art: `<div class="fl-ph-wrap">${ph(2, 92, 62)}</div>`, name: 'IMG_4790.HEIC', meta: '2.4 MB' })}
        ${t({ art: `<div class="fl-page pdf" style="width:58px;height:76px"><b>Lease</b><i></i><i></i><span class="fl-ext" style="background:var(--danger)">PDF</span></div>`, name: 'lease-renewal-2027.pdf', meta: '214 KB' })}</div>
      <div class="fl-sect" style="margin-top:20px"><span class="label">Not available now</span><span class="fl-sort faint">Stars are kept; the files are not reachable</span></div>
      <div class="fl-grid">${t({ art: F.folder(80, ''), name: 'Trip 2024', meta: '<span style="color:var(--warn-text)">KINGSTON unplugged</span>', emblem: icon('usb', 11, 2.2) }, 'dim')}
        ${t({ art: `<div class="fl-page plain" style="width:58px;height:76px"><span class="g">${icon('file-text', 22, 1.6)}</span></div>`, name: 'old-draft.md', meta: '<span style="color:var(--warn-text)">Moved or deleted</span>', emblem: `<span style="color:var(--warn)">${icon('triangle-alert', 11, 2.4)}</span>` }, 'dim')}</div></div>`;
  }

  // ---------- 15n and 15p: network ----------
  function servers() {
    const t = (ic, cls, n, m, x = '') => `<div class="fl-tile fl-srv ${x}"><div class="art"><span class="fl-srvic ${cls}">${icon(ic, 28, 1.6)}</span></div><div class="nm">${n}</div><div class="mt">${m}</div></div>`;
    return `<div class="fl-pad"><div class="fl-sect"><span class="label">Connected</span></div>
      <div class="fl-grid">${t('server', 'on', 'nas · Photos', 'SMB · connected')}${t('server', 'on', 'pi · backups', 'SFTP · connected')}</div>
      <div class="fl-sect" style="margin-top:20px"><span class="label">Found on this network</span><span class="fl-sort faint">Fen 5 GHz · updated just now</span></div>
      <div class="fl-grid">${t('server', '', 'nas', 'SMB · 3 shares')}${t('printer', '', 'office-printer', 'IPP · scans only')}${t('tv', '', 'living-room-tv', 'DLNA · media')}</div>
      <div class="fl-sect" style="margin-top:20px"><span class="label">Bookmarks</span></div>
      <div class="fl-grid">${t('globe', '', 'cloud.example.org', 'WebDAV')}${t('server', '', 'work-server', 'SFTP · not reachable now', 'dim')}</div></div>`;
  }
  function connectDialog() {
    const body = `<div class="fl-frow" style="margin-top:2px"><label style="width:70px">Address</label><span class="fl-fld live">smb://nas.local/Photos<span class="caret" style="height:18px"></span></span></div>
      <div class="fl-kinds"><span class="on">smb://</span><span>sftp://</span><span>https:// (WebDAV)</span><span>nfs://</span><span>ftp://</span></div>
      <div class="grp" style="margin-top:18px"><span class="label" style="display:block;margin:0 2px 8px">Recent servers</span><div class="list">
        <div class="li tight">${icon('server', 16)}<span class="k">smb://nas.local/Photos</span><span class="faint" style="font-size:12px">today</span></div>
        <div class="li tight">${icon('server', 16)}<span class="k">sftp://pi.local/home/rowan/backups</span><span class="faint" style="font-size:12px">2 Dec</span></div></div></div>
      <div class="grp" style="margin-top:16px"><div class="list"><div class="li tight"><span class="k">Remember this server<small>Keeps the address in the sidebar; the password stays in the keyring</small></span><span class="switch on"></span></div></div></div>`;
    return dlg(520, 'Connect to server', body, `<span class="btn">Cancel</span><span class="btn primary">Connect</span>`);
  }
  function networkDown() {
    return `<div class="fl-empty"><span class="art">${icon('unplug', 42, 1.5)}</span><h2>nas isn’t answering</h2>
      <p>Files tried <span class="mono" style="font-size:12.5px">smb://nas.local/Photos</span> for 20 seconds. The computer may be off or asleep, or it may be on another network. You are on Fen 5 GHz.</p>
      <div class="acts"><span class="btn">Edit address…</span><span class="btn">Disconnect</span><span class="btn primary">${icon('rotate-cw', 15, 2)}Try again</span></div>
      <div class="tip">${icon('info', 15)}<span>Files that were open from <b>nas</b> are kept in the Recents list, greyed, until it is back.</span></div></div>`;
  }
  function networkLost() {
    const band = `<div class="fl-band warn" style="margin:14px 22px 14px"><span class="gico" style="width:40px;height:40px;border-radius:11px;background:var(--paper-raised);color:var(--warn-text)">${icon('cloud-off', 20)}</span>
      <div class="t"><b>Connection to nas was lost</b><small>You are looking at what was here at 08:02. Copying to it has paused, nothing was lost.</small></div><div style="flex:1"></div>
      <span class="btn sm">Disconnect</span><span class="btn sm primary">${icon('rotate-cw', 14, 2)}Reconnect</span></div>`;
    const t = (o) => `<div class="fl-tile dim lost"><div class="art">${o.art}</div><div class="nm">${o.name}</div><div class="mt">${o.meta}</div></div>`;
    return `<div class="fl-pad" style="padding-top:0">${band}<div class="fl-grid">${[['Lisbon', '214 items'], ['Porto', '96 items'], ['Family', '1,102 items'], ['Scans 2019', '402 items'], ['Wallpapers', '18 items']].map(([n, m]) => t({ art: F.folder(80, ''), name: n, meta: m })).join('')}
      ${[0, 1, 2].map(i => t({ art: `<div class="fl-ph-wrap">${ph(i + 6, 92, 62)}</div>`, name: 'DSC_' + (210 + i) + '.jpg', meta: '3.4 MB' })).join('')}</div></div>`;
  }

  // ---------- 15q: an empty folder ----------
  function emptyFolder() {
    return `<div class="fl-empty"><span class="art dash">${icon('folder-open', 42, 1.4)}</span><h2>This folder is empty</h2>
      <p>Drag files here from another window, or paste what you copied with <span class="kbd">Ctrl</span> <span class="kbd">V</span>.</p>
      <div class="acts"><span class="btn">${icon('folder', 15)}New folder</span><span class="btn">${icon('file', 15)}New document</span></div>
      <div class="tip">${icon('usb', 16)}<span><b>KINGSTON</b> has 214 photos that are not in Pictures. <b style="color:var(--accent-text)">Copy them here</b></span></div></div>`;
  }

  // ---------- 15r and 15s: a phone ----------
  function phoneLocked() {
    return `<div class="fl-empty"><span class="fl-phone">${icon('lock', 26, 1.6)}</span><h2>Pixel 9 is locked</h2>
      <p>A phone shares its files only while it is unlocked and set to transfer files.</p>
      <div class="fl-steps"><div class="now"><i>1</i><span>Unlock the phone</span></div><div><i>2</i><span>Pull down the notifications and tap <b>Charging this device via USB</b></span></div><div><i>3</i><span>Choose <b>File transfer</b></span></div></div>
      <div class="fl-wait"><span class="fl-spin"></span>Waiting for the phone…</div></div>`;
  }
  function phoneFiles() {
    const band = `<div class="fl-band" style="margin-bottom:16px"><span class="gico" style="width:40px;height:40px;border-radius:11px">${icon('smartphone', 20)}</span>
      <div class="t"><b>Pixel 9 · Internal storage</b><small>84 GB free of 256 GB. A phone shares files by copying: nothing you change here is written back.</small></div></div>`;
    const tiles = Array.from({ length: 12 }, (_, i) => `<div class="fl-tile ${i >= 2 && i <= 4 ? 'sel' : ''}"><div class="art">${i % 5 === 3 ? `<div class="fl-ph-wrap">${ph(i, 92, 62)}</div>` : `<div class="fl-ph-wrap">${ph(i + 4, 92, 62)}</div>`}</div><div class="nm">PXL_20261209_${(100 + i * 7)}.jpg</div><div class="mt">${(3 + (i * 13 % 9) / 10).toFixed(1)} MB</div></div>`).join('');
    return `<div class="fl-pad">${band}<div class="fl-sect"><span class="label">Camera</span><span class="fl-sort">Date taken${icon('arrow-down', 12, 2.2)}<span class="faint">· 1,482 photos and videos</span></span></div><div class="fl-grid tight">${tiles}</div></div>`;
  }

  // ---------- 15t: the narrow layout ----------
  function narrow(kind) {
    const tool = n => `<span class="tool" style="width:32px;height:32px">${icon(n, 17)}</span>`;
    const wc = winControls();
    if (kind === 'side') {
      const row = (ic, l, tail = '', on) => `<div class="row ${on ? 'on' : ''}">${ic}<span>${l}</span>${tail ? `<span class="tail">${tail}</span>` : ''}</div>`;
      const i = n => icon(n, 18);
      return `<div class="main"><div class="nhead">${appIcon('files', 24)}<h3>Files</h3>${tool('search')}${tool('menu')}${wc}</div>
        <div class="nbody" style="padding:0"><div class="nside">${row(i('house'), 'Home')}${row(i('clock'), 'Recents')}${row(i('star'), 'Starred')}${row(i('folder-git-2'), 'Projects')}${row(i('download'), 'Downloads')}${row(i('image'), 'Pictures', '', 1)}
          <h6>Groves</h6>${row(distro('ubuntu', 20), 'work', '<span class="sdot run"></span>')}${row(distro('fedora', 20), 'rust', '<span class="sdot run"></span>')}
          <h6>Devices</h6>${row(i('laptop'), 'This laptop', '212 GB free')}${row(i('usb'), 'KINGSTON', icon('eject', 16))}
          <h6>Network</h6>${row(i('server'), 'nas · Photos')}<div style="flex:1"></div>${row(i('trash-2'), 'Trash', '12')}</div></div></div>`;
    }
    const rows = [['IMG_4790.HEIC', 'Today, 08:11 · 2.4 MB', 'image', '#2F6F83'], ['IMG_4791.HEIC', 'Today, 08:11 · 3.1 MB', 'image', '#2F6F83'], ['Lisbon', '214 items', 0], ['Screenshots', '312 items', 0], ['Wallpapers', '18 items', 0], ['lease-renewal-2027.pdf', 'Yesterday · 214 KB', 'file-text', '#B5443A']];
    const list = rows.map(([n, s, ic, c], k) => `<div class="fl-tr ${k === 1 ? 'sel' : ''}"><span class="ic">${ic ? fi(ic, c) : sf()}</span><span class="nm"><b>${n}</b><small>${s}</small></span></div>`).join('');
    return `<div class="main"><div class="nhead"><span class="tool" style="width:32px;height:32px">${icon('panel-left', 17)}</span><h3>Pictures</h3>${tool('search')}${tool('layout-grid')}${tool('menu')}${wc}</div>
      <div class="nbody"><div class="fl-rows">${list}</div></div>
      <div class="fl-foot"><span><b>1</b> selected, 3.1 MB</span><div style="flex:1"></div><span class="btn sm primary">Open</span></div></div>`;
  }
  const narrowWin = (x, y, kind) => win({ x, y, w: 440, h: 780, active: kind !== 'side', cls: 'fl fln' }, narrow(kind));

  // ---------- 15u: Open with ----------
  function openWith() {
    const li = (ic, n, sub, x = {}) => `<div class="li ${x.on ? 'on' : ''}">${ic}<div class="t" style="flex:1"><b>${n}</b>${sub ? `<small>${sub}</small>` : ''}</div>${x.on ? `<span class="ck">${icon('check', 17, 2.4)}</span>` : x.tail || ''}</div>`;
    const body = `<div class="fl-ow"><div class="field" style="height:34px;margin-bottom:6px">${icon('search', 15)}<span>Search apps</span></div>
      <div class="fl-gh" style="margin-top:12px">Suggested for Markdown</div><div class="list">
        ${li(appIcon('editor', 32), 'Editor', 'Default for .md', { on: 1 })}${li(appIcon('vscode', 32), 'VS Code', 'On this computer')}${li(appIcon('chrome', 32), 'Chrome', 'Shows the rendered page')}</div>
      <div class="fl-gh">In a grove <span>the file is shared with it</span></div><div class="list">
        ${li(distro('fedora', 32), 'VS Code in rust', 'Attaches to the grove, opens ~/Projects/alder/README.md')}</div>
      <div class="list" style="margin-top:12px">${li(`<span class="gico" style="width:32px;height:32px;border-radius:9px">${icon('app-window', 17)}</span>`, 'Other application…', '', { tail: icon('chevron-right', 16, 2) })}</div></div>`;
    return dlg(500, 'Open README.md with', body, `<span class="btn">Cancel</span><span class="btn primary">Open</span>`,
      { html: `<span class="switch" style="width:34px;height:20px"></span>Always use this app for Markdown` });
  }

  window.Files2 = { app, side, dlg, table, PATH, downloads, properties, renameBehind, renameDialog, dragBody, dragOverlay, archive, trash, trashFoot, recents, starred, servers, connectDialog, networkDown, networkLost, emptyFolder, phoneLocked, phoneFiles, narrowWin, openWith, fi };
})();

// Files, sharing a folder: the menu entry, the Share sheet in its states, "Shared by you" in Network, and what goes
// wrong. Example data only: Rowan's laptop shares Pictures. The sheet is Files' dialog (files2.js); no new widget.
(function () {
  const { icon } = Alder, F = Files, G = Files2;
  const HOST = 'rowans-laptop';
  const radio = (on) => `<span class="radio ${on ? 'on' : ''}">${on ? icon('check', 10, 3.4) : ''}</span>`;
  const who = (can) => `<div class="grp"><span class="label" style="display:block;margin:0 2px 8px">Who can open it</span><div class="list">
      <div class="sh-row">${icon('wifi', 16)}<div class="t"><b>Anyone on this network</b><small>Computers on the same network as this one.</small></div></div>
      <div class="sh-row">${radio(can === 'view')}<div class="t"><b>Can view</b><small>They can open and copy the files.</small></div></div>
      <div class="sh-row">${radio(can === 'change')}<div class="t"><b>Can view and change</b><small>They can also add, change and delete files.</small></div></div></div>
      <div class="sh-note">${icon('info', 14)}<span>Anyone on your network can open these files without a password.</span></div></div>`;
  const addr = (name, dim) => `<div class="grp"><span class="label" style="display:block;margin:0 2px 8px">The address people type</span><div class="list">
      <div class="sh-row"><div class="t"><small>Mac and Linux</small><span class="sh-addr ${dim ? 'dim' : ''}">smb://${HOST}/${name}</span></div><span class="btn sm">${icon('copy', 14, 2)}Copy</span></div>
      <div class="sh-row"><div class="t"><small>Windows</small><span class="sh-addr ${dim ? 'dim' : ''}">\\\\${HOST}\\${name}</span></div><span class="btn sm">${icon('copy', 14, 2)}Copy</span></div></div></div>`;
  const nameField = (v, bad) => `<div class="fl-frow" style="margin-bottom:16px"><label style="width:92px">Share name</label><span class="fl-fld ${bad ? 'bad' : 'live'}">${v}${bad ? '' : '<span class="caret" style="height:18px"></span>'}</span></div>`;

  // The sheet before sharing (15w), after (15x).
  const sheet = (o = {}) => { const h = G.dlg(o.w || 540, o.title || 'Share “Pictures”', o.body, o.acts, o.note); return o.shift ? h.replace('style="width:', `style="left:calc(50% + ${o.shift}px);width:`) : h; };
  const before = () => sheet({ body: nameField('Pictures') + who('view') + addr('Pictures', true) + '<div style="height:6px"></div>',
    acts: `<span class="btn">Cancel</span><span class="btn primary">Share</span>` });
  const after = () => sheet({ w: 500, shift: -110, title: 'Pictures is shared', body: `<div class="sh-who" style="margin:0 2px 14px"><span class="sh-pill">${icon('circle-check', 13, 2.4)}Shared</span><span class="muted" style="font-size:12.5px">as <b style="font-weight:600;color:var(--ink)">Pictures</b></span></div>` + who('view') + addr('Pictures') + '<div style="height:6px"></div>',
    acts: `<span class="btn danger">Stop sharing</span><span style="flex:1"></span><span class="btn primary">Done</span>` });

  // Menu on a folder (15v): Share… beside Properties.
  function menu(x, y) {
    const mi = (ic, l, tail = '', cls = '') => `<div class="mi ${cls}">${ic}<span>${l}</span>${tail ? `<span class="tail">${tail}</span>` : ''}</div>`;
    const k = (...ks) => ks.map(s => `<span class="kbd">${s}</span>`).join('');
    return `<div class="menu fl-menu" style="left:${x}px;top:${y}px">
      ${mi(icon('folder-open', 16), 'Open', k('↵'))}${mi(icon('square-plus', 16), 'Open in new tab', k('Ctrl', '↵'))}<hr>
      ${mi(icon('copy', 16), 'Copy', k('Ctrl', 'C'))}${mi(icon('star', 16), 'Star')}${mi(icon('pencil', 16), 'Rename…', k('F2'))}<hr>
      ${mi(icon('share-2', 16), 'Share…', '', 'on')}${mi(icon('info', 16), 'Properties', k('Alt', '↵'))}<hr>
      ${mi(icon('trash-2', 16), 'Move to Trash', k('Del'), 'danger')}</div>`;
  }

  // Home's folders; the shared one carries the mark (and so does its sidebar row).
  function home(o = {}) {
    const t = (g, n, m, x = {}) => `<div class="fl-tile ${x.sel ? 'sel' : ''}"><div class="art">${F.folder(80, g)}${x.shared ? `<span class="fl-emb shared">${icon('share-2', 11, 2.4)}</span>` : ''}</div><div class="nm">${n}</div><div class="mt">${m}</div></div>`;
    return `<div class="fl-pad"><div class="fl-sect"><span class="label">In Home</span><span class="fl-sort">Name${icon('arrow-down', 12, 2.2)}<span class="faint">· folders first</span></span></div>
      <div class="fl-grid">${t('file-text', 'Documents', '38 items')}${t('download', 'Downloads', '6 items')}${t('music', 'Music', '214 items')}
      ${t('image', 'Pictures', o.shared ? '1,206 items · shared' : '1,206 items', { sel: true, shared: o.shared })}${t('video', 'Videos', '17 items')}${t('folder-git-2', 'Projects', '9 repositories')}</div></div>`;
  }
  const side = (shared) => {
    let h = F.side({ current: 'pictures' });
    return shared ? h.replace(/(<span class="nm">Pictures<\/span>)/, `$1<span class="shmark">${icon('share-2', 13, 2.2)}</span>`) : h;
  };
  const sideApp = (o, p) => G.app(o, p).replace(/<aside class="side fl-side">[\s\S]*?<\/aside>/, side(p.shared));

  // Network, with "Shared by you" first (15y), or empty (a cell of 15z).
  function networkShared(empty) {
    const rows = empty ? `<div class="fl-empty" style="padding:26px 18px 22px"><span class="art">${icon('share-2', 34, 1.5)}</span><h2 style="font-size:17px">Nothing is shared</h2>
        <p style="max-width:380px">Sharing lets other computers on your network open a folder from this one. Right-click a folder and choose Share…</p></div>` :
      `<div class="list">
        <div class="sh-row"><span class="fl-srvic on" style="width:40px;height:40px;border-radius:var(--r-card)">${icon('folder-open', 20, 1.6)}</span><div class="t"><b>Pictures</b><small>smb://${HOST}/Pictures · Can view</small></div><span class="btn sm">Stop sharing</span></div>
        <div class="sh-row"><span class="fl-srvic on" style="width:40px;height:40px;border-radius:var(--r-card)">${icon('folder-open', 20, 1.6)}</span><div class="t"><b>Projects</b><small>smb://${HOST}/Projects · Can view and change</small></div><span class="btn sm">Stop sharing</span></div></div>`;
    const t = (ic, cls, n, m, x = '') => `<div class="fl-tile fl-srv ${x}"><div class="art"><span class="fl-srvic ${cls}">${icon(ic, 28, 1.6)}</span></div><div class="nm">${n}</div><div class="mt">${m}</div></div>`;
    const below = `<div class="fl-sect" style="margin-top:22px"><span class="label">Connected</span></div><div class="fl-grid">${t('server', 'on', 'nas · Photos', 'SMB · connected')}${t('server', 'on', 'pi · backups', 'SFTP · connected')}</div>
      <div class="fl-sect" style="margin-top:20px"><span class="label">Found on this network</span><span class="fl-sort faint">Fen 5 GHz · updated just now</span></div>
      <div class="fl-grid">${t('server', '', 'nas', 'SMB · 3 shares')}${t('printer', '', 'office-printer', 'IPP · scans only')}${t('tv', '', 'living-room-tv', 'DLNA · media')}</div>`;
    return `<div class="fl-pad"><div class="fl-sect"><span class="label">Shared by you</span>${empty ? '' : `<span class="fl-sort faint">2 folders · anyone on Fen 5 GHz</span>`}</div>${rows}${empty ? '' : below}</div>`;
  }

  // What goes wrong: each sheet says how to fix it.
  const problem = (kind) => {
    const P = {
      unreadable: { title: 'Share “Taxes”', body: nameField('Taxes') + `<div class="sh-note warn">${icon('triangle-alert', 14)}<span>Other people on this computer cannot read this folder, so nobody on the network could either. <b style="font-weight:600">Everyone else</b> has <b style="font-weight:600">No access</b> to it; sharing needs <b style="font-weight:600">Read only</b>.</span></div>`,
        acts: `<span class="btn">Cancel</span><span class="btn primary">Allow read only</span>`, note: { html: 'Nothing is shared until you allow it.' } },
      grove: { title: 'Share “src”', body: `<div class="sh-note">${icon('boxes', 14)}<span>This folder is inside the rust grove. Shared folders belong to this computer, not to a grove, so it cannot be shared from here. Share a folder in Home, or copy this one to Home first.</span></div>`,
        acts: `<span class="btn primary">Close</span>`, note: { html: '' } },
      off: { title: 'Share “Pictures”', body: nameField('Pictures') + `<div class="sh-note err">${icon('circle-alert', 14)}<span>Sharing did not start, so nothing was shared. Try again. If it keeps happening, restart the computer.</span></div>`,
        acts: `<span class="btn">Cancel</span><span class="btn primary">Try again</span>`, note: { html: '' } },
      taken: { title: 'Share “Pictures”', body: nameField('Pictures', true) + `<div class="sh-note err">${icon('circle-alert', 14)}<span>Another folder on this computer is already shared as “Pictures”. Choose a different name.</span></div>`,
        acts: `<span class="btn">Cancel</span><span class="btn dis">Share</span>`, note: { html: '' } },
    }[kind];
    return G.dlg(700, P.title, P.body, P.acts, P.note && P.note.html ? P.note : null).replace('sheet fl-dlg', 'sheet fl-dlg sh-static').replace('<div class="sheet-scrim"></div>', '');
  };

  window.Share = { before, after, menu, home, sideApp, networkShared, problem, HOST };
})();

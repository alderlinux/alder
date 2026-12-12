// Settings' Backup page, its states and the restore dialog. Example data only: Rowan's laptop and Rowan's drive.
// The words are the Home backup RFC's (docs/rfcs/2026-12-12-home-backup.md) and the copy asked for in issues 662 and 569.
(function () {
  const { icon } = Alder;
  const DRIVE = 'Rowan’s drive', COMPUTER = 'Rowan’s laptop';
  const PATH = `Alder Backup/${COMPUTER}/Home`;
  const glyph = (ic, tone = '') => `<span class="bk-glyph ${tone}">${icon(ic, 16)}</span>`;
  const row = (g, title, sub, r, cls = '') => `<div class="li ${cls}">${g}<div class="t bk-st"><b>${title}</b>${sub ? `<small>${sub}</small>` : ''}</div><div class="r">${r || ''}</div></div>`;

  // Where the copy goes: the drive's name, the folder, free space, Change…
  const location = (o = {}) => row(glyph('hard-drive'),
    o.absent ? `${DRIVE} <span class="pill warn plain" style="margin-left:6px">Not connected</span>` : DRIVE,
    o.absent ? PATH : `${PATH} · 412 GB free`,
    `<span class="btn">Change…</span>`, o.absent ? '' : '');

  // The status beside Back up now, by state.
  const status = (s) => {
    const now = (dis) => `<span class="btn ${dis ? 'dis' : 'primary'}">Back up now</span>`;
    switch (s) {
      case 'ready': return row(glyph('circle-check', 'ok'), 'Last backup: Today, 08:02', '48,210 files, 31.4 GB.', now());
      case 'running': return `<div class="li">${glyph('refresh-cw', 'busy')}<div class="bk-prog"><div class="bk-st"><b>Backing up…</b><small class="num">12,400 of 48,210 files · 9.1 of 31.4 GB</small></div><div class="bar"><b style="width:26%"></b></div></div><div class="r"><span class="btn">Cancel</span></div></div>`;
      case 'absent': return row(glyph('unplug', 'warn'), `Connect ${DRIVE} to back up.`, 'Last backup: 3 days ago.', now(true));
      case 'skipped': return row(glyph('circle-check', 'ok'), 'Last backup: Today, 08:02', '48,208 files, 31.4 GB.', now()) +
        `<div class="li tight" style="min-height:44px">${glyph('triangle-alert', 'warn')}<div class="t bk-st"><b>2 files could not be read</b><small>They were skipped. The rest was copied.</small></div><div class="r" style="color:var(--ink-3)"><span class="num" style="font-weight:600;color:var(--ink-2)">Show the list</span>${icon('chevron-right', 16, 2)}</div></div>`;
      case 'failed': return row(glyph('circle-alert', 'err'), 'The last backup did not finish', `${DRIVE} was removed while it was copying. <b style="font-weight:600;color:var(--ink)">Your last backup, from Today, 08:02, is intact.</b>`, now(true));
      case 'unreadable': return row(glyph('circle-alert', 'err'), 'Nothing was copied', 'Alder can’t read <span class="mono" style="font-size:12px">.config/groves</span> in this backup. It belongs to another account on this drive. Open the drive as that account, or change who owns the Alder Backup folder.', now(true));
      default: return '';
    }
  };

  // One state of the page's top: location and status together.
  const top = (s, o = {}) => `<div class="list">${location({ absent: s === 'absent' })}${status(s)}</div>`;

  const emptyState = () => `<div class="list"><div class="bk-empty">${glyph('hard-drive', 'busy')}<b>No backup yet</b>
    <p>A copy of your Home on a drive you choose. If you ever reinstall Alder, restore it and your files and groves come back.</p>
    <span class="btn primary">Choose a drive or folder…</span></div></div>`;

  const unusable = () => `<div class="list"><div class="li">${glyph('hard-drive', 'err')}<div class="t bk-st"><b>${DRIVE}</b><small class="err">This drive is formatted as exFAT, which cannot keep links and permissions. Choose another, or format it in Disks.</small></div></div>
    <div class="li tight" style="min-height:56px"><div class="t" style="flex:1"></div><div class="r"><span class="btn">Open Disks</span><span class="btn primary">Choose another…</span></div></div></div>`;

  const managed = () => `<div class="list"><div class="li" style="background:var(--fill-1)">${glyph('info')}<div class="t bk-st"><b>Not saved</b><small>“Back up when this drive is connected” did not change. The file that holds it is kept by a dotfiles tool, so it is read only here.</small></div><div class="r"><span class="btn">Show in Files</span></div></div>
    <div class="li">${glyph('usb')}<div class="t bk-st"><b>Back up when this drive is connected</b><small>Plugging in ${DRIVE} starts a backup.</small></div><div class="r"><span class="switch" style="opacity:.45"></span></div></div></div>`;

  // The file that holds a setting cannot be written (not kept elsewhere: it is Alder's own and cannot be saved).
  const unwritable = () => `<div class="list"><div class="li" style="background:var(--fill-1)">${glyph('circle-alert', 'warn')}<div class="t bk-st"><b>Not saved</b><small>“Back up when this drive is connected” did not change, because the file that holds it cannot be written. Check that you own the settings folder, then try again.</small></div><div class="r"><span class="btn">Open the settings folder</span></div></div>
    <div class="li">${glyph('usb')}<div class="t bk-st"><b>Back up when this drive is connected</b><small>Plugging in ${DRIVE} starts a backup.</small></div><div class="r"><span class="switch"></span></div></div></div>`;

  const quiet = `<div class="bk-quiet">${icon('info', 14, 2)}<span>This copy is not encrypted. Anyone with the drive can read it, unless the drive itself is encrypted.</span></div>`;

  const out = (ic, title, sub, r) => `<div class="li tight" style="min-height:54px">${glyph(ic)}<div class="t bk-st"><b>${title}</b>${sub ? `<small>${sub}</small>` : ''}</div><div class="r">${r}</div></div>`;
  const rm = `<span class="bk-x" title="Remove">${icon('x', 14, 2)}</span>`;
  const leftOut = () => `<div class="grp"><h3>Left out of the backup</h3><div class="list">
    ${out('folder', 'Caches', 'Each app’s cache, in Home and in every grove’s home.', rm)}
    ${out('trash-2', 'Trash', '', rm)}
    ${out('folder', 'Downloaded packages and build caches', '<span class="bk-path">node_modules</span>, and folders that mark themselves as caches, such as Cargo’s <span class="bk-path">target</span>.', rm)}
    ${out('layout-grid', 'Apps’ own files', 'Their data is kept.', rm)}
    ${out('box', 'Groves’ containers and images', 'Rebuilt from their images, not restored.', '<span class="pill plain" style="background:var(--fill-2);color:var(--ink-2)">Always left out</span>')}
    ${out('folder', 'Videos/Raw', 'A folder you added.', rm)}
    <div class="li tight" style="min-height:44px;color:var(--ink-2)"><span class="gico" style="background:none">${icon('plus', 16, 2)}</span><span style="font-weight:560">Add a folder…</span></div>
  </div></div>`;

  // The page, set up (13c, 13d).
  function page(o = {}) {
    return `<div class="clamp">
      <p class="bk-intro">A copy of your Home on a drive you choose. If you ever reinstall Alder, restore it and your files and groves come back.</p>
      <div class="grp"><h3>Location</h3>${top('ready')}${quiet}
        <div class="bk-quiet" style="margin-top:6px">${icon('folder', 14, 2)}<span>Your files are in <span class="bk-path">${PATH}</span> on the drive, a folder you can open in Files.</span></div></div>
      <div class="grp"><div class="list">
        <div class="li"><div class="t bk-st"><b>Back up when this drive is connected</b><small>Plugging in ${DRIVE} starts a backup. You’ll be told when it can be removed.</small></div><div class="r"><span class="switch on"></span></div></div>
      </div></div>
      ${leftOut()}
      <div class="grp"><div class="list"><div class="li" style="min-height:52px"><div class="t bk-st"><b>Restore from a backup…</b><small>Bring back your files and groves from a drive.</small></div><div class="r" style="color:var(--ink-3)">${icon('chevron-right', 16, 2)}</div></div></div></div>
    </div>`;
  }

  // ---------- the restore dialog, four steps ----------
  const dh = (t, step) => `<div class="dh"><h2>${t}</h2><span class="bk-step">${step} of 4</span><span class="tool" style="width:28px;height:28px;margin-left:8px">${icon('x', 15, 2)}</span></div>`;
  const dlg = (w, t, step, body, acts, note) => `<div class="sheet bk-dlg" style="width:${w}px">${dh(t, step)}<div class="db">${body}</div><div class="da"><span class="note">${note || ''}</span>${acts}</div></div>`;
  const radio = on => `<span class="radio ${on ? 'on' : ''}">${on ? icon('check', 10, 3.4) : ''}</span>`;
  const found = (on, name, sub, extra = '') => `<div class="li ${extra}">${radio(on)}<div class="t bk-st"><b>${name}</b><small>${sub}</small></div></div>`;

  const step1 = () => dlg(620, 'Restore from a backup', 1, `
    <div class="bk-lead">Backups on ${DRIVE}</div>
    <div class="list" style="margin-top:10px">
      ${found(true, COMPUTER, 'Yesterday, 22:40 · 31.4 GB · 3 groves')}
      ${found(false, 'Old desktop', '14 November 2026 · 18.9 GB · 1 grove')}
      <div class="li bk-li-dim" style="opacity:1">${radio(false).replace('radio', 'radio" style="opacity:.4;"')}<div class="t bk-st" style="opacity:1"><b style="color:var(--ink-3)">Studio PC</b><small class="warn">Alder can’t read some of the files in this backup. They belong to another account on this drive. Open the drive as that account, or change who owns the Alder Backup folder.</small></div></div>
    </div>`, `<span class="btn">Cancel</span><span class="btn primary">Next</span>`, 'Your files are not changed yet.');

  const step2 = (chosen) => dlg(620, 'What will happen', 2, `
    <div class="bk-lead">${COMPUTER}, Yesterday, 22:40</div>
    <div class="bk-sum"><span class="cnt num">41,902</span><span>files will be added.</span><span class="cnt num">6,300</span><span>are already here.</span><span class="cnt num warn">8</span><span>are different on this computer.</span></div>
    <div class="grp" style="margin-top:16px"><h3>For the 8 that differ</h3><div class="list">
      ${found(chosen === 'keep', 'Keep the files on this computer', 'The backup’s version of those 8 is not restored.')}
      ${found(chosen === 'use', 'Use the backup’s files', 'The 8 files here are moved to the Trash first.')}
    </div></div>
    <div class="grp" style="margin-top:16px"><h3>Groves that will be rebuilt</h3><div class="list">
      <div class="li tight" style="min-height:44px"><div class="t bk-st"><b>rust, node</b></div><div class="r"><span class="pill plain" style="background:var(--fill-2);color:var(--ink-2)">From their images</span></div></div>
      <div class="li tight" style="min-height:44px"><div class="t bk-st"><b>data</b><small>A grove with this name is already here, so it is left as it is.</small></div></div>
    </div></div>`, `<span class="btn">Cancel</span><span class="btn dis">Restore</span>`, chosen ? '' : 'Choose one to go on.');

  const step3 = () => dlg(620, 'Restoring', 3, `
    <div class="bk-lead">Restoring your files</div>
    <div class="bk-prog" style="margin:6px 2px 4px"><div class="bar"><b style="width:52%"></b></div><div class="num muted" style="margin-top:8px;font-size:13px">21,600 of 41,902 files · 14.2 of 27.3 GB</div></div>
    <div class="grp" style="margin-top:18px"><h3>Groves</h3><div class="list">
      <div class="li tight" style="min-height:44px"><div class="t bk-st"><b>rust</b></div><div class="r"><span class="pill busy">Creating</span></div></div>
      <div class="li tight" style="min-height:44px;opacity:.7"><div class="t bk-st"><b>node</b></div><div class="r"><span class="faint" style="font-size:12.5px">Waiting</span></div></div>
    </div></div>`, `<span class="btn">Cancel</span>`, 'Nothing here is replaced.');

  const step4 = () => dlg(620, 'Restored', 4, `
    <div class="bk-who" style="padding:2px 2px 14px">${glyph('circle-check', 'ok').replace('bk-glyph', 'bk-glyph')}<div><div class="bk-lead" style="margin:0">Your files are back</div><div class="muted" style="font-size:13px">41,902 files restored. 8 files kept as they were on this computer.</div></div></div>
    <div class="list">
      <div class="li tight" style="min-height:44px"><div class="t bk-st"><b>rust</b></div><div class="r"><span class="pill run">Running</span></div></div>
      <div class="li tight" style="min-height:44px"><div class="t bk-st"><b>node</b><small class="err">Could not be created: the image could not be downloaded. Restore again when you are online.</small></div><div class="r"><span class="pill err">Failed</span></div></div>
      <div class="li tight" style="min-height:44px"><div class="t bk-st"><b>data</b><small>Skipped: a grove with this name already exists.</small></div><div class="r"><span class="pill plain" style="background:var(--fill-2);color:var(--ink-2)">Skipped</span></div></div>
    </div>`, `<span class="btn primary">Done</span>`, '');

  window.Backup = { page, top, status, emptyState, unusable, managed, unwritable, leftOut, step1, step2, step3, step4, dlg, PATH, DRIVE, COMPUTER };
})();

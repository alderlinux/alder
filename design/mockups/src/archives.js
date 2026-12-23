// Files, compressing and extracting. Example data only: Test User's Downloads. Dialogs are Files' own (files2.js); the
// progress and the conflict are the operation card and the conflict block of 15d, so a copy, a compress and an extract
// look and behave alike.
(function () {
  const { icon } = Alder, F = Files, G = Files2, fi = G.fi;
  const radio = (on) => `<span class="radio ${on ? 'on' : ''}">${on ? icon('check', 10, 3.4) : ''}</span>`;
  const k = (...ks) => ks.map(s => `<span class="kbd">${s}</span>`).join('');
  const mi = (ic, l, tail = '', cls = '') => `<div class="mi ${cls}">${ic}<span>${l}</span>${tail ? `<span class="tail">${tail}</span>` : ''}</div>`;

  // Downloads, with 3 files selected (to compress) or the archive (to extract).
  const list = (sel) => G.downloads(sel === 'three' ? [1, 2, 4] : sel === 'zip' ? [3] : []);

  // Menus (18, 18d)
  function menuSelection(x, y) {
    return `<div class="menu fl-menu" style="left:${x}px;top:${y}px">
      ${mi(icon('external-link', 16), 'Open', k('↵'))}${mi(icon('git-branch', 16), 'Open with…')}<hr>
      ${mi(icon('copy', 16), 'Copy', k('Ctrl', 'C'))}${mi(icon('scissors', 16), 'Cut', k('Ctrl', 'X'))}${mi(icon('star', 16), 'Star')}<hr>
      ${mi(icon('file-archive', 16), 'Compress…', '', 'on')}${mi(icon('info', 16), 'Properties', k('Alt', '↵'))}<hr>
      ${mi(icon('trash-2', 16), 'Move 3 items to Trash', k('Del'), 'danger')}</div>`;
  }
  function menuArchive(x, y) {
    return `<div class="menu fl-menu" style="left:${x}px;top:${y}px">
      ${mi(icon('folder-open', 16), 'Open', k('↵'))}<hr>
      ${mi(icon('arrow-down-to-line', 16), 'Extract here', '', 'on')}${mi(icon('folder-open', 16), 'Extract to…')}<hr>
      ${mi(icon('copy', 16), 'Copy', k('Ctrl', 'C'))}${mi(icon('star', 16), 'Star')}${mi(icon('pencil', 16), 'Rename…', k('F2'))}<hr>
      ${mi(icon('file-archive', 16), 'Compress…')}${mi(icon('info', 16), 'Properties', k('Alt', '↵'))}<hr>
      ${mi(icon('trash-2', 16), 'Move to Trash', k('Del'), 'danger')}</div>`;
  }

  // The Compress dialog (18b)
  function compressDialog() {
    const fmt = (on, name, ext, note) => `<div class="li ${on ? 'on' : ''}">${radio(on)}<div class="t"><b>${name}</b><small>${note}</small></div><span class="ar-ext">${ext}</span></div>`;
    const body = `<div class="ar-sum">${fi('file-archive', 'var(--ink-3)')}<div class="t"><b>3 items</b><small>lease-renewal-2027.pdf, meeting-notes.md and budget-2027.ods · 266 KB</small></div></div>
      <div class="fl-frow" style="margin-bottom:16px"><label style="width:70px">Name</label><span class="fl-fld live">lease-and-budget<span class="caret" style="height:18px"></span><span style="flex:1"></span><span class="ar-ext">.zip</span></span></div>
      <div class="grp"><span class="label" style="display:block;margin:0 2px 8px">Format</span><div class="list ar-fmt">
        ${fmt(true, 'zip', '.zip', 'Opens on every computer, including Windows and Mac.')}
        ${fmt(false, 'tar.zst', '.tar.zst', 'Smaller and quick; opens on Linux and recent Macs.')}
        ${fmt(false, 'tar.gz', '.tar.gz', 'The long-standing choice for Linux and servers.')}</div></div>
      <div class="ar-note">${icon('info', 14)}<span>The new file is made in Downloads, next to the originals. They stay where they are.</span></div>`;
    return G.dlg(540, 'Compress 3 items', body, '<span class="btn">Cancel</span><span class="btn primary">Compress</span>', { html: 'Archives are not encrypted.' });
  }

  // Operation cards, in the header's popover (18c, 18e, 18f).
  const gi = (ic, cls = '') => `<span class="gico ${cls}" style="width:32px;height:32px;${cls ? '' : 'background:var(--accent-soft);color:var(--accent-text)'}">${icon(ic, 16)}</span>`;
  const op = (ic, title, sub, bar, tail, cls = '', body = '') => `<div class="fl-op ${cls}"><div class="h">${gi(ic, cls === 'done' ? 'ar-done-ic' : '')}<div class="t"><b>${title}</b><small>${sub}</small></div>${tail}</div>${bar ? `<div class="bar" style="height:5px;margin:10px 0 0 44px"><b style="width:${bar}%"></b></div>` : ''}${body}</div>`;
  const stop = `<span class="tool" style="width:28px;height:28px">${icon('x', 15, 2)}</span>`;
  const pop = (...ops) => `<div class="fl-pop ar-pop">${ops.join('')}</div>`;
  const compressing = (pct = 58) => op('file-archive', 'Compressing 3 items', `To lease-and-budget.zip · ${(266 * pct / 100).toFixed(0)} of 266 KB`, pct, `<span class="btn sm">Cancel</span>`);
  const compressed = () => op('circle-check', 'Made lease-and-budget.zip', 'In Downloads · 142 KB', 0, `<span class="btn sm">Show in folder</span>`, 'done');
  const extracting = (pct = 41) => op('arrow-down-to-line', 'Extracting fonts-backup.zip', `To fonts-backup · ${Math.round(142 * pct / 100)} of 142 MB · 9 s`, pct, `<span class="btn sm">Cancel</span>`);
  const extracted = () => op('circle-check', 'Extracted fonts-backup', '214 files, 9 folders · 142 MB', 0, `<span class="btn sm">Show in folder</span>`, 'done');
  const extractConflict = () => {
    const cmp = (where, size, when, on) => `<div class="fl-cmp ${on ? 'on' : ''}"><div class="t"><b>${where}</b><small>${size} · ${when}</small></div></div>`;
    return op('arrow-down-to-line', 'Extracting fonts-backup.zip', 'To fonts-backup · 58 of 142 MB · 7 s', 41, stop, '', `<div class="fl-conf">
      <div class="ch">${icon('triangle-alert', 15, 2)}<div><b>3 files are already in fonts-backup</b><small>Extracting goes on with the others while you decide.</small></div></div>
      <div class="fl-same">${icon('circle-check', 14, 2)}<span><b>2 are identical</b>, byte for byte: they are skipped</span></div>
      <div class="fl-diff"><div class="fl-q"><b class="mono">Inter/Inter-Variable.ttf</b> differs</div>
        <div class="pair">${cmp('In the folder', '875 KB', 'changed 2 Nov', false)}<span class="vs">${icon('arrow-left', 14, 2)}</span>${cmp('From the archive', '892 KB', 'changed 28 Nov', true)}</div>
        <div class="acts"><span class="btn sm">Skip</span><span class="btn sm">Replace</span><span class="btn sm primary">Keep both</span></div>
        <div class="fl-check"><span class="ck">${icon('check', 10, 3.4)}</span>Do the same for the rest of this extract</div></div></div>`);
  };

  // Password and damaged (18g, 18h): the same sheet as Files' other dialogs.
  function password() {
    const body = `<div class="ar-head"><span class="ar-lock">${icon('lock', 24)}</span><div class="t"><b>fonts-backup.zip needs a password</b><small>1 of its 214 files is locked: invoice-fonts.pdf. The others can be extracted without a password.</small></div></div>
      <div class="fl-frow"><label style="width:78px">Password</label><span class="fl-fld live">••••••••<span class="caret" style="height:18px"></span></span></div>
      <div class="ar-note err">${icon('circle-alert', 14)}<span>That password did not open it. Check it and try again.</span></div>`;
    return G.dlg(520, 'Password needed', body, '<span class="btn">Cancel</span><span class="btn">Extract without it</span><span class="btn primary">Extract</span>', null);
  }
  function damaged() {
    const row = (g, n, m, r) => `<div class="li">${g}<div class="t" style="flex:1;min-width:0"><b style="font-weight:560">${n}</b><small style="display:block;color:var(--ink-2);font-size:12px">${m}</small></div><span class="muted" style="font-size:12.5px">${r}</span></div>`;
    const body = `<div class="ar-head"><span class="ar-lock bad">${icon('triangle-alert', 24)}</span><div class="t"><b>fonts-backup.zip is damaged</b><small>Extracted 187 of 214 files before it stopped 61 MB in.</small></div></div>
      <div class="list ar-list">${row(fi('image', 'var(--info)'), '187 files', 'In Downloads/fonts-backup, as far as it went', icon('circle-check', 16, 2))}${row(fi('file-archive', 'var(--ink-3)'), '27 files', 'Could not be read from the archive', icon('circle-alert', 16, 2))}</div>
      <div class="ar-note">${icon('info', 14)}<span>The download may have been cut short. Download it again, or ask whoever sent it for a new copy.</span></div>`;
    return G.dlg(540, 'Extracted part of it', body, '<span class="btn">Show the files</span><span style="flex:1"></span><span class="btn primary">Close</span>', null);
  }

  window.Arch = { list, menuSelection, menuArchive, compressDialog, pop, compressing, compressed, extracting, extracted, extractConflict, password, damaged };
})();

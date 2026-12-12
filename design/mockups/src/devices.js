// Settings' hardware pages: Bluetooth, Sharing, Printers, Firmware. Example data only (Rowan's laptop). Words state what
// happens and name jobs; no codes, no products beyond the device names a person would see.
(function () {
  const { icon, appIcon } = Alder;
  const glyph = (ic, tone = '') => `<span class="bk-glyph ${tone}">${icon(ic, 16)}</span>`;
  const row = (g, title, sub, r, cls = '') => `<div class="li ${cls}">${g}<div class="t bk-st"><b>${title}</b>${sub ? `<small>${sub}</small>` : ''}</div><div class="r">${r || ''}</div></div>`;
  const chev = `<span style="color:var(--ink-3)">${icon('chevron-right', 16, 2)}</span>`;
  const bat = (n, low) => `<span class="dv-meter ${low ? 'low' : ''}">${icon(n > 60 ? 'battery-full' : 'battery-medium', 16)}${n}%</span>`;
  const radio = on => `<span class="radio ${on ? 'on' : ''}">${on ? icon('check', 10, 3.4) : ''}</span>`;
  const dlg = (w, t, body, acts, note) => `<div class="sheet bk-dlg" style="width:${w}px"><div class="dh"><h2>${t}</h2><span class="tool" style="width:28px;height:28px;margin-left:8px">${icon('x', 15, 2)}</span></div><div class="db">${body}</div><div class="da"><span class="note">${note || ''}</span>${acts}</div></div>`;

  // ---------- Bluetooth ----------
  function bluetooth() {
    return `<div class="clamp">
      <div class="grp" style="margin-top:6px"><div class="list">
        <div class="li"><div class="t bk-st"><b>Bluetooth</b><small>Visible as “Rowan’s laptop” while this page is open.</small></div><div class="r"><span class="switch on"></span></div></div></div></div>
      <div class="grp"><h3>Your devices</h3><div class="list">
        ${row(glyph('headphones'), 'WH-1000XM5', 'Connected · Music', bat(72) + chev)}
        ${row(glyph('keyboard'), 'Keyboard K380', 'Connected', bat(18, true) + chev)}
        ${row(glyph('smartphone'), 'Pixel 9', 'Not connected', chev)}
      </div></div>
      <div class="grp"><div class="lh" style="display:flex;align-items:center;margin:0 2px 8px"><h3 style="margin:0">Nearby</h3><span class="dv-meter" style="margin-left:10px"><span class="dv-spin"></span>Looking…</span></div><div class="list">
        ${row(glyph('speaker'), 'JBL Flip 6', 'Speaker', '<span class="btn">Pair</span>')}
        ${row(glyph('headphones'), 'Galaxy Buds2', 'Earbuds', '<span class="btn">Pair</span>')}
        ${row(glyph('mouse'), 'MX Anywhere 3', 'Mouse', '<span class="btn">Pair</span>')}
      </div></div></div>`;
  }
  const pairNumber = () => dlg(520, 'Pair with JBL Flip 6?', `<div class="bk-lead" style="text-align:center;margin-top:6px">Check that this number is the same on the speaker</div><div class="dv-big">482 913</div>`, `<span class="btn">Cancel</span><span class="btn primary">Pair</span>`, 'Pairing lets this computer connect to it again.');
  const pairPin = () => dlg(520, 'Pair with Keyboard K380', `<div class="bk-lead" style="text-align:center;margin-top:6px">Type this PIN on the keyboard, then press Enter</div><div class="dv-big">7241</div>`, `<span class="btn">Cancel</span>`, 'Waiting for the keyboard…');

  // a device's page: audio
  function deviceAudio() {
    const codec = (on, name, note, off) => `<div class="li tight" style="${off ? 'opacity:.55' : ''}">${radio(on)}<div class="t bk-st"><b>${name}</b>${note ? `<small>${note}</small>` : ''}</div></div>`;
    return `<div class="clamp">
      <div class="dv-head">${glyph('headphones', 'busy').replace('bk-glyph', 'bk-glyph" style="width:52px;height:52px;border-radius:var(--r-card)')}<div class="t"><b>WH-1000XM5</b><small>Connected · battery 72%</small></div><div style="margin-left:auto;display:flex;gap:8px"><span class="btn">Rename…</span><span class="btn">${icon('send', 14, 2)}Send a file…</span></div></div>
      <div class="grp"><h3>Sound</h3><div class="list">
        <div class="li"><div class="t bk-st"><b>Use for</b><small>Calls use a different profile, with lower quality.</small></div><div class="r"><span class="seg"><span class="on">Music</span><span>Calls</span></span></div></div></div></div>
      <div class="grp"><h3>Codec</h3><p class="sub">In use now: LDAC. Automatic picks the best one both sides support.</p><div class="list">
        ${codec(true, 'Automatic', 'Currently LDAC')}${codec(false, 'LDAC', '')}${codec(false, 'AAC', '')}${codec(false, 'aptX', '')}${codec(false, 'SBC', 'Works everywhere; lowest quality')}${codec(false, 'LC3', 'Not supported by this device', true)}
      </div></div>
      <div class="grp"><div class="list"><div class="li"><div class="t bk-st"><b>Forget this device</b><small>It will need to be paired again to connect.</small></div><div class="r"><span class="btn danger">Forget</span></div></div></div></div></div>`;
  }

  // a file arriving from a phone: three moments
  const arrive = (state) => {
    const body = {
      ask: row(appIcon('files', 36).replace('<', '<'), 'Pixel 9 wants to send a file', 'lisbon-trip.mp4 · 212 MB', ''),
      go: row(appIcon('files', 36), 'Receiving from Pixel 9', 'lisbon-trip.mp4 · 96 of 212 MB', ''),
      done: row(appIcon('files', 36), 'Received from Pixel 9', 'lisbon-trip.mp4 is in Downloads.', ''),
    }[state];
    const acts = { ask: '<span class="btn sm primary">Accept</span><span class="btn sm">Decline</span>', go: '<span class="btn sm">Cancel</span>', done: '<span class="btn sm">Show in Files</span>' }[state];
    return `<div class="panel frost toast" style="position:static;width:420px;padding:13px 14px;display:flex;gap:12px;align-items:flex-start">${appIcon('settings', 34)}<div style="flex:1;min-width:0">
      <div style="display:flex;align-items:baseline;gap:8px"><b class="ti">${{ ask: 'Pixel 9 wants to send a file', go: 'Receiving from Pixel 9', done: 'Received from Pixel 9' }[state]}</b><span class="faint" style="margin-left:auto;font-size:12px">now</span></div>
      <div class="muted" style="margin-top:1px">${{ ask: 'lisbon-trip.mp4, 212 MB. It is saved to Downloads.', go: 'lisbon-trip.mp4, 96 of 212 MB.', done: 'lisbon-trip.mp4 is in Downloads.' }[state]}</div>
      ${state === 'go' ? '<div class="bar" style="margin-top:8px"><b style="width:45%"></b></div>' : ''}
      <div class="acts">${acts}</div></div></div>`;
  };

  // ---------- Sharing ----------
  function sharing() {
    return `<div class="clamp">
      <div class="grp" style="margin-top:6px"><h3>This computer</h3><div class="list">
        ${row('', 'Computer name', 'What other computers see. Others reach it as <span style="font:500 12px var(--font-mono)">rowans-laptop</span>.', '<span class="muted">Rowan’s laptop</span><span class="btn">Rename…</span>', '')}</div></div>
      <div class="grp"><h3>File sharing</h3><div class="list">
        <div class="li"><div class="t bk-st"><b>Share folders on this network</b><small>2 folders are shared. Turn this off to stop all sharing at once.</small></div><div class="r"><span class="switch on"></span></div></div>
        ${row(glyph('folder-open', 'ok'), 'Pictures', 'smb://rowans-laptop/Pictures · Can view', '<span class="btn">Stop sharing</span>')}
        ${row(glyph('folder-open', 'ok'), 'Projects', 'smb://rowans-laptop/Projects · Can view and change', '<span class="btn">Stop sharing</span>')}
      </div><div class="bk-quiet">${icon('info', 14, 2)}<span>To share another folder, right-click it in Files and choose Share…</span></div></div>
      <div class="grp"><h3>Remote desktop</h3><div class="list" style="opacity:.6">
        <div class="li"><div class="t bk-st"><b>Let another computer see and control this desktop</b><small>Not yet.</small></div><div class="r"><span class="pill plain" style="background:var(--fill-2);color:var(--ink-2)">Not yet</span></div></div></div></div></div>`;
  }

  // ---------- Printers ----------
  function printers() {
    return `<div class="clamp">
      <div class="grp" style="margin-top:6px"><h3>Printers</h3><div class="list">
        ${row(glyph('printer'), 'Office printer <span class="pill plain" style="margin-left:6px;background:var(--accent-soft);color:var(--accent-text)">Default</span>', 'On the network · Ready · Toner 64%', chev)}
        ${row(glyph('printer'), 'Laser Mono (USB)', 'Plugged in · Ready', chev)}
      </div></div>
      <div class="grp"><div class="lh" style="display:flex;align-items:center;margin:0 2px 8px"><h3 style="margin:0">Found</h3><span class="dv-meter" style="margin-left:10px"><span class="dv-spin"></span>Looking…</span></div><div class="list">
        ${row(glyph('printer'), 'Living room printer', 'On the network · Prints without a driver', '<span class="btn">Add</span>')}
        ${row(glyph('printer'), 'Colour Laser 400 (USB)', 'Plugged in · Needs a driver. Alder installs it when you add the printer.', '<span class="btn">Add</span>')}
      </div></div></div>`;
  }
  function printer() {
    const lv = (n, p, low) => `<div class="dv-lvl ${low ? 'low' : ''}"><span>${n}</span><div class="bar"><b style="width:${p}%"></b></div><span>${low ? 'Low · ' : ''}${p}%</span></div>`;
    return `<div class="clamp">
      <div class="dv-head">${glyph('printer', 'busy').replace('bk-glyph', 'bk-glyph" style="width:52px;height:52px;border-radius:var(--r-card)')}<div class="t"><b>Office printer</b><small>On the network · Ready</small></div><div style="margin-left:auto;display:flex;gap:8px"><span class="btn primary">Print a test page</span></div></div>
      <div class="grp"><div class="list"><div class="li"><div class="t bk-st"><b>Default printer</b><small>New print jobs go here unless you choose another.</small></div><div class="r"><span class="switch on"></span></div></div></div></div>
      <div class="grp"><h3>Ink and toner</h3><div class="list" style="padding:10px 16px">${lv('Dark', 64)}${lv('Cyan', 38)}${lv('Magenta', 12, true)}${lv('Yellow', 71)}</div></div>
      <div class="grp"><h3>Waiting to print</h3><div class="list">
        ${row('', 'lease-renewal-2027.pdf', 'Rowan · 3 pages · Printing, 40%', '<span class="btn">Cancel</span>', '')}
        ${row('', 'budget-2027.ods', 'Rowan · 1 page · Waiting', '<span class="btn">Cancel</span>', '')}
      </div></div>
      <div class="grp"><div class="list"><div class="li"><div class="t bk-st"><b>Remove this printer</b><small>You can add it again from Found.</small></div><div class="r"><span class="btn danger">Remove</span></div></div></div></div></div>`;
  }
  const printerAdding = () => `<div class="list">${row(glyph('printer', 'busy'), 'Colour Laser 400 (USB)', 'Installing the driver…', '')}<div class="li" style="min-height:36px"><div class="bk-prog" style="flex:1"><div class="bar" style="margin-top:0"><b style="width:55%"></b></div></div><div class="r"><span class="btn">Cancel</span></div></div></div>
    <div class="bk-quiet">${icon('info', 14, 2)}<span>Alder is installing the driver for this printer. You do not need to do anything.</span></div>`;
  const printerDown = () => `<div class="list">${row(glyph('printer', 'warn'), 'Office printer', 'Not answering. Check that it is on and on the same network. Jobs wait until it is back.', '<span class="btn">Try again</span><span class="btn danger">Remove</span>')}</div>`;
  const printerNone = () => `<div class="list"><div class="bk-empty">${glyph('printer', 'busy')}<b>No printers yet</b><p>Plug a printer in or turn it on. Printers on this network appear here, and most are added with one click.</p></div></div>`;

  // ---------- Firmware ----------
  function firmware(upToDate) {
    if (upToDate) return `<div class="clamp"><div class="list" style="margin-top:8px"><div class="bk-empty" style="padding:34px 24px">${glyph('circle-check', 'ok')}<b>Everything is up to date</b><p>Firmware updates come from each device’s maker. Last checked today at 08:14.</p><span class="btn">Check now</span></div></div>
      <div class="grp"><h3>Devices checked</h3><div class="list">
        ${row(glyph('laptop'), 'Laptop', 'System firmware 1.16', '<span class="muted">Up to date</span>')}
        ${row(glyph('cable'), 'USB dock', 'Firmware 2.3', '<span class="muted">Up to date</span>')}
        ${row(glyph('keyboard'), 'Keyboard K380', 'Firmware 1.0', '<span class="muted">Up to date</span>')}
      </div></div></div>`;
    const up = (ic, name, ver, what, extra) => `<div class="li" style="align-items:flex-start">${glyph(ic)}<div class="t bk-st"><b>${name} <span class="muted" style="font-weight:450">· ${ver}</span></b><small>${what}</small>${extra ? `<small class="warn" style="color:var(--warn-text)">${extra}</small>` : ''}</div><div class="r"><span class="btn">Install</span></div></div>`;
    return `<div class="clamp">
      <p class="bk-intro" style="margin-bottom:0">Firmware is the software inside your hardware. Updates come from each device’s maker.</p>
      <div class="grp"><div class="lh" style="display:flex;align-items:center;margin:0 2px 8px"><h3 style="margin:0">3 updates</h3><span style="margin-left:auto"><span class="btn primary">Install all</span></span></div><div class="list">
        ${up('laptop', 'Laptop', '1.14 to 1.16', 'Fixes the battery level jumping after sleep. Improves fan control.', 'Finishes when you restart. Nothing changes until then.')}
        ${up('cable', 'USB dock', '2.1 to 2.3', 'Fixes a second display that did not wake.')}
        ${up('keyboard', 'Keyboard K380', '0.9 to 1.0', 'Reconnects faster after sleep.')}
      </div></div>
      <div class="bk-quiet">${icon('clock', 14, 2)}<span>Last checked today at 08:14.</span></div></div>`;
  }
  const firmwareDone = () => `<div class="list">${row(glyph('laptop', 'warn'), 'Laptop', 'Firmware 1.16 is ready. Restart to finish.', '<span class="btn primary">Restart now</span>')}</div>`;

  window.Dev = { bluetooth, pairNumber, pairPin, deviceAudio, arrive, sharing, printers, printer, printerAdding, printerDown, printerNone, firmware, firmwareDone, dlg };
})();

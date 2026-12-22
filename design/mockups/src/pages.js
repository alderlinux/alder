// Settings' Network, Sound, Displays and Power pages. Example data only (Rowan's laptop, and a desktop for Power).
// What quick settings shows must agree: Fenwick 5G, the WH-1000XM5, volume 65%, Balanced, 82% and about 5 h 20 min left.
(function () {
  const { icon, appIcon } = Alder, { miniDesk } = AlderApps, { dlg } = Dev;
  const glyph = (ic, tone = '') => `<span class="bk-glyph ${tone}">${icon(ic, 16)}</span>`;
  const row = (g, title, sub, r, cls = '') => `<div class="li ${cls}">${g}<div class="t bk-st"><b>${title}</b>${sub ? `<small>${sub}</small>` : ''}</div><div class="r">${r || ''}</div></div>`;
  const grp = (h, body, extra = '') => `<div class="grp">${h ? `<h3>${h}</h3>` : ''}<div class="list">${body}</div>${extra}</div>`;
  const head = (h, right) => `<div class="lh" style="display:flex;align-items:center;margin:0 2px 8px"><h3 style="margin:0">${h}</h3><span style="margin-left:auto;display:flex">${right}</span></div>`;
  const sw = on => `<span class="switch ${on ? 'on' : ''}"></span>`;
  const chev = `<span style="color:var(--ink-3)">${icon('chevron-right', 16, 2)}</span>`;
  const radio = on => `<span class="radio ${on ? 'on' : ''}">${on ? icon('check', 10, 3.4) : ''}</span>`;
  const drop = t => `<span class="btn pg-drop">${t}${icon('chevron-down', 14, 2)}</span>`;
  const seg = (items, on) => `<span class="seg">${items.map(i => `<span class="${i === on ? 'on' : ''}">${i}</span>`).join('')}</span>`;
  const quiet = (ic, t) => `<div class="bk-quiet">${icon(ic, 14, 2)}<span>${t}</span></div>`;
  const slider = p => `<div class="slider"><div class="track"><b style="width:${p}%"></b></div><span class="knob" style="left:${p}%"></span></div>`;
  const vol = (ic, p, after = '') => `<div class="pg-vol">${icon(ic, 16)}${slider(p)}<span class="num">${p}%</span>${after}</div>`;
  const lock = `<span style="color:var(--ink-3)">${icon('lock', 14, 2)}</span>`;
  const over = sheet => `<div class="sheet-scrim"></div>${sheet.replace('class="sheet bk-dlg" style="', 'class="sheet bk-dlg pg-over" style="position:absolute;transform:translate(-50%,-50%);')}`;

  // ---------- Network ----------
  const net = (name, sub, r, tone) => row(glyph('wifi', tone), name, sub, r);
  function network() {
    return `<div class="clamp">
      ${grp('', row(glyph('ethernet-port'), 'Wired', 'No cable plugged in', ''), '').replace('class="grp"', 'class="grp" style="margin-top:6px"')}
      <div class="grp">${head('Wi-Fi', sw(true))}<div class="list">
        ${net('Fenwick 5G', 'Connected · Strong signal', lock + chev, 'ok')}
        ${net('Fenwick', 'Saved · Strong signal', lock + chev)}
        ${net('Harbour Guest', 'Good signal', lock)}
        ${net('Marsh Café', 'Weak signal · Open, not encrypted', '')}
        <div class="li tight" style="min-height:44px;color:var(--ink-2)">${glyph('plus')}<span style="font-weight:560">Join a hidden network…</span></div>
      </div></div>
      <div class="grp"><h3>VPN</h3><div class="list">
        ${row(glyph('shield', 'ok'), 'Work', 'WireGuard · Connected', sw(true) + chev)}
        ${row(glyph('shield'), 'Home', 'OpenVPN · Off', sw(false) + chev)}
        <div class="li tight" style="min-height:44px;color:var(--ink-2)">${glyph('plus')}<span style="font-weight:560">Import a VPN file…</span></div>
      </div></div></div>`;
  }
  const field = (typed, ok = true) => `<div class="field live pg-field"><span class="dots">${typed}</span>${icon('eye', 16)}</div>`;
  const password = (wrong) => dlg(480, 'Join “Harbour Guest”', `<div class="bk-fix" style="margin:0 2px 10px">This network asks for a password.</div>${field('••••••••••')}
    ${wrong ? '<div class="bk-fix" style="margin-top:10px"><b>That password was not accepted.</b> Check it and try again.</div>' : ''}`,
    '<span class="btn">Cancel</span><span class="btn primary">Join</span>', 'It is remembered.');
  const wifiOff = () => `<div class="list">${row(glyph('wifi-off'), 'Wi-Fi', 'Off. Turn it on to see the networks around you.', sw(false))}</div>`;
  const noRadio = () => `<div class="list">${row(glyph('ethernet-port', 'ok'), 'Wired', 'Connected · 1 Gb/s', chev)}</div>${quiet('info', 'This computer has no Wi-Fi. A USB Wi-Fi adapter appears here when you plug one in.')}`;
  const saved = () => `<div class="list">
    ${row('', 'Connect automatically', 'Join this network when it is in range.', sw(true))}
    <div class="li tight"><div class="t"><b>Address</b></div><div class="r"><span class="bk-path">192.168.1.24</span></div></div>
    ${row('', 'Forget this network', 'The password is removed from this computer.', '<span class="btn danger">Forget</span>')}</div>`;
  const modem = () => `<div class="list">${row(glyph('smartphone', 'ok'), 'Mobile broadband', 'Connected · Good signal', sw(true) + chev)}</div>${quiet('info', 'Shown only when this computer has a mobile modem.')}`;
  const vpnFailed = () => `<div class="list">${row(glyph('circle-alert', 'err'), 'Work', 'Could not connect: the server rejected the certificate.', sw(false) + '<span class="btn">Try again</span>')}</div>`;

  // ---------- Sound ----------
  const pick = (on, ic, name, sub) => `<div class="li">${radio(on)}${glyph(ic)}<div class="t bk-st"><b>${name}</b><small>${sub}</small></div></div>`;
  const appRow = (id, name, p) => `<div class="li tight">${appIcon(id, 24)}<div class="t pg-name"><b>${name}</b></div><div class="r">${vol(p ? 'volume-2' : 'volume-x', p)}</div></div>`;
  const level = (p) => `<div class="bar" style="width:300px;margin:0"><b style="width:${p}%"></b></div>`;
  function sound() {
    return `<div class="clamp">
      <div class="grp" style="margin-top:6px"><h3>Output</h3><div class="list">
        ${pick(true, 'bluetooth', 'WH-1000XM5', 'Bluetooth headset · Music')}
        ${pick(false, 'laptop', 'Laptop speakers', 'Built in')}
        ${pick(false, 'monitor', 'Desk display', 'Over HDMI')}
        <div class="li"><div class="t"><b>Volume</b></div><div class="r">${vol('volume-2', 65, '<span class="btn">Test</span>')}</div></div>
      </div></div>
      <div class="grp"><h3>Input</h3><div class="list">
        ${pick(true, 'laptop', 'Laptop microphone', 'Built in')}
        ${pick(false, 'bluetooth', 'WH-1000XM5 microphone', 'Choosing it switches the headset to calls')}
        <div class="li tight"><div class="t"><b>Input volume</b></div><div class="r">${slider(70).replace('class="slider"', 'class="slider" style="width:300px;flex:none"')}<span class="num muted" style="width:38px;text-align:right;font-size:12.5px">70%</span></div></div>
        <div class="li tight"><div class="t"><b>Level</b></div><div class="r">${level(38)}<span style="width:38px"></span></div></div>
      </div></div>
      <div class="grp"><h3>Apps playing sound</h3><div class="list">${appRow('chrome', 'Chrome', 100)}${appRow('settings', 'System sounds', 50)}</div></div></div>`;
  }
  function soundTest() {
    return `<div class="clamp">
      <div class="grp" style="margin-top:6px"><h3>Output</h3><div class="list">
        ${pick(true, 'laptop', 'Laptop speakers', 'Built in')}
        ${pick(false, 'monitor', 'Desk display', 'Over HDMI')}
        <div class="li"><div class="t"><b>Volume</b></div><div class="r">${vol('volume-2', 45, '<span class="btn">Stop</span>')}</div></div>
        <div class="li tight" style="min-height:48px">${glyph('volume-2', 'busy')}<div class="t bk-st"><b>Playing a test tone: left speaker</b></div><div class="r">${seg(['Left', 'Right'], 'Left')}</div></div>
        <div class="li"><div class="t bk-st"><b>Balance</b><small>Centre</small></div><div class="r">${slider(50).replace('class="slider"', 'class="slider" style="width:300px;flex:none"').replace(/<b style="width:50%"><\/b>/, '')}<span style="width:38px"></span></div></div>
      </div></div>
      ${grp('Input', row(glyph('unplug'), 'No microphone', 'Plug one in or connect a headset and it appears here.', ''))}
      ${grp('Apps playing sound', '<div class="li tight"><div class="t muted">Nothing is playing.</div></div>')}</div>`;
  }

  // ---------- Displays ----------
  const screen = (on, n, name, w, h, mood, note) => `<div class="pick ${on ? 'on' : ''}" style="width:${w + 14}px"><div class="pv theme-${mood === 'dusk' ? 'dark' : 'light'}" style="height:${h}px">${miniDesk(mood)}</div><div class="cap">${radio(on)}<span>${n}${name}</span><small>${note || ''}</small></div></div>`;
  const hz = on => seg(['60 Hz', '120 Hz'], on);
  const scale = on => seg(['100%', '125%', '150%', '175%', '200%'], on);
  const setting = (t, sub, r) => row('', t, sub, r);
  function displays(mood = 'dawn') {
    return `<div class="clamp">
      <div class="grp" style="margin-top:6px"><div class="pg-screens">${screen(false, '1 · ', 'Laptop', 180, 112, mood)}${screen(true, '2 · ', 'Desk display', 248, 140, mood, 'Main')}</div>
        <div class="pg-hint">Drag a display to where it sits on your desk.</div></div>
      ${grp('', setting('With two displays', 'Join them into one desk, or show the same picture on both.', seg(['Join', 'Mirror'], 'Join')))}
      ${grp('Desk display', `
        ${setting('Use as the main display', 'New windows and notifications appear here.', sw(true))}
        ${setting('Resolution', '', drop('2560 × 1440 (recommended)'))}
        ${setting('Scale', 'Makes text and everything else larger.', scale('125%'))}
        ${setting('Refresh rate', '', hz('120 Hz'))}`)}</div>`;
  }
  function displayOne() {
    return `<div class="clamp">
      <div class="grp" style="margin-top:6px"><div class="pg-screens">${screen(true, '', 'Laptop', 248, 155, 'dawn', 'Built in')}</div></div>
      ${grp('', `
        ${setting('Brightness', '', vol('sun', 78))}
        ${setting('Resolution', '', drop('1920 × 1200 (recommended)'))}
        ${setting('Scale', 'Makes text and everything else larger.', scale('125%'))}
        ${setting('Refresh rate', '', hz('60 Hz'))}`)}
      ${quiet('info', 'Plug in another display and it appears here, joined to this one.')}</div>`;
  }
  // The question after a change: the countdown is the RFC's 15 seconds.
  const keep = (left) => dlg(480, 'Keep these display settings?', `<div class="bk-lead" style="text-align:center;margin-top:6px">Going back in ${left} seconds</div>
    <div class="bar" style="margin:14px 2px 6px"><b style="width:${Math.round(left / 15 * 100)}%"></b></div>
    <div class="bk-fix" style="text-align:center">If the screen is unreadable, wait: the old settings return.</div>`,
    '<span class="btn">Revert</span><span class="btn primary">Keep</span>', 'Esc reverts.');

  // ---------- Power ----------
  const mode = (on, ic, name, sub) => pick(on, ic, name, sub);
  const modes = () => grp('Power mode', `
    ${mode(false, 'leaf', 'Power saver', 'Longer on battery; slower and quieter.')}
    ${mode(true, 'gauge', 'Balanced', 'Fast when you need it.')}
    ${mode(false, 'zap', 'Performance', 'As fast as it can go; warmer and louder.')}`);
  const two = (bat, mains) => `<span class="pg-pair">On battery ${drop(bat)}</span><span class="pg-pair">Plugged in ${drop(mains)}</span>`;
  function power() {
    return `<div class="clamp">
      <div class="grp" style="margin-top:6px"><h3>Battery</h3><div class="list">
        <div class="li">${glyph('battery-medium', 'ok')}<div class="bk-prog"><div class="bk-st"><b class="num">82% · about 5 h 20 min left</b></div><div class="bar"><b style="width:82%"></b></div></div></div>
        ${row('', 'Show the percentage in the taskbar', '', sw(false), 'tight')}
      </div></div>
      ${modes()}
      ${grp('When idle', `${row('', 'Turn off the screen', '', two('5 min', '10 min'), 'tight')}${row('', 'Sleep', '', two('15 min', 'Never'), 'tight')}`)}
      ${grp('Lid', `${row('', 'When the lid is closed', 'With another display connected, it keeps running.', drop('Sleep'), '')}`)}</div>`;
  }
  function powerDesktop() {
    return `<div class="clamp">
      ${modes().replace('class="grp"', 'class="grp" style="margin-top:6px"')}
      ${grp('When idle', `${row('', 'Turn off the screen', '', drop('10 min'))}${row('', 'Sleep', 'Open apps stay as they are.', drop('Never'))}`)}
      ${grp('Power button', row('', 'When the power button is pressed', '', drop('Ask what to do')))}</div>`;
  }

  // ---------- Wallpaper chooser ----------
  // The sheet the Wallpaper row of Appearance opens. A choice applies at once: there is nothing to confirm.
  // o.own: the file name of a picture of one's own; o.on: 'auto' | 'dawn' | 'dusk' | 'night' | 'own'.
  const full = svg => svg.replace('<svg ', '<svg preserveAspectRatio="xMidYMid slice" style="position:absolute;inset:0;width:100%;height:100%" ');
  const fen = mood => full(Alder.wallpaper(mood, 432, 270, 11));
  // Stands for a photograph of the person's own: drawn, so that no real picture is in the repository.
  const ownArt = full(`<svg viewBox="0 0 160 100" xmlns="http://www.w3.org/2000/svg"><rect width="160" height="100" style="fill:var(--info-soft)"/><circle cx="122" cy="26" r="11" style="fill:var(--grove-ochre)"/><path d="M0 62 Q40 50 80 61 T160 58 V100 H0Z" style="fill:var(--grove-fen)"/><path d="M0 78 Q45 70 90 79 T160 76 V100 H0Z" style="fill:var(--info)"/><path d="M58 64 L58 30 L82 64Z" style="fill:var(--knob)"/><path d="M55 64 L55 38 L40 64Z" style="fill:var(--grove-clay)"/><path d="M36 66 H86 L78 73 H45Z" style="fill:var(--grove-slate)"/></svg>`);
  const wpick = (on, art, label) => `<div class="pick ${on ? 'on' : ''}"><div class="pv">${art}</div><div class="cap">${radio(on)}<span>${label}</span></div></div>`;
  const wallpapers = (o = {}) => dlg(720, 'Wallpaper', `
    <div class="grp" style="margin-top:0"><h3>Fen</h3>
      <div class="picks pg-walls">
        ${wpick(o.on === 'auto', `${fen('dawn')}<div style="position:absolute;inset:0;clip-path:polygon(56% 0,100% 0,100% 100%,44% 100%)">${fen('dusk')}</div>`, 'Follows the day')}
        ${wpick(o.on === 'dawn', fen('dawn'), 'Dawn')}
        ${wpick(o.on === 'dusk', fen('dusk'), 'Dusk')}
        ${wpick(o.on === 'night', fen('night'), 'Night')}
      </div></div>
    <div class="grp"><h3>Your picture</h3>
      <div class="picks pg-walls">
        ${o.own ? wpick(o.on === 'own', ownArt, `<span class="pg-file">${o.own}</span>`) : ''}
        <div class="pick pg-add"><div class="pv">${icon('plus', 22)}</div><div class="cap"><span>Choose a picture…</span></div></div>
      </div></div>`,
    '<span class="btn">Done</span>', o.own && o.on === 'own' ? 'Choose a Fen picture to go back.' : '');

  window.Pages = { wallpapers, network, password, wifiOff, noRadio, saved, modem, vpnFailed, sound, soundTest, displays, displayOne, keep, over, power, powerDesktop };
})();

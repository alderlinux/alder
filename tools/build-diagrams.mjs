// Generates the architecture and roadmap diagrams as plain, editable SVG (design/diagrams/*.svg).
// Usage: node tools/build-diagrams.mjs
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
const here = path.dirname(fileURLToPath(import.meta.url));
const outDir = path.join(here, '../design/diagrams');
fs.mkdirSync(outDir, { recursive: true });

const C = {
  paper: '#F7F4ED', raised: '#FDFBF6', sunken: '#EFEBE1', ink: '#1D2320', ink2: '#565E57', ink3: '#8B9189', line: '#D9D4C8',
  copper: '#B85C2A', copperSoft: '#F6E3D4', copperLine: '#DFA47E', copperText: '#8A3F17',
  green: '#1F3A2E', green2: '#3F6B55', greenSoft: '#E2ECE4', greenLine: '#9DBBA8',
};
const UI = `Inter, 'Noto Sans', system-ui, sans-serif`;
const DISPLAY = UI;
const MONO = `'JetBrains Mono', ui-monospace, monospace`;
const esc = s => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

function wrap(text, maxW, fs, k = 0.53) {
  const out = []; let line = '';
  for (const w of String(text).split(' ')) {
    const t = line ? line + ' ' + w : w;
    if (t.length * fs * k > maxW && line) { out.push(line); line = w; } else line = t;
  }
  if (line) out.push(line);
  return out;
}
const KIND = {
  alder: { fill: C.copperSoft, stroke: C.copperLine, title: C.copperText, sub: '#6B4A36' },
  rust:  { fill: C.greenSoft, stroke: C.greenLine, title: C.green, sub: '#45584C' },
  up:    { fill: C.raised, stroke: C.line, title: C.ink, sub: C.ink2 },
  dark:  { fill: C.green, stroke: C.green, title: '#FFFFFF', sub: '#C9DACE' },
  ghost: { fill: 'none', stroke: C.ink3, title: C.ink2, sub: C.ink3, dash: '5 5' },
};
function box(x, y, w, h, title, sub = '', kind = 'up', o = {}) {
  const k = KIND[kind]; const pad = o.pad ?? 16; const tfs = o.tfs ?? 15; const sfs = o.sfs ?? 12.5;
  const tl = wrap(title, w - pad * 2, tfs, 0.56); const sl = sub ? wrap(sub, w - pad * 2, sfs) : [];
  const totalH = tl.length * tfs * 1.25 + (sl.length ? 5 + sl.length * sfs * 1.38 : 0);
  let ty = o.top ? y + pad + tfs * 0.85 : y + (h - totalH) / 2 + tfs * 0.95;
  let s = `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${o.r ?? 11}" fill="${k.fill}" stroke="${k.stroke}" stroke-width="1.25"${k.dash ? ` stroke-dasharray="${k.dash}"` : ''}/>`;
  for (const l of tl) { s += `<text x="${x + pad}" y="${ty.toFixed(1)}" font-family="${UI}" font-size="${tfs}" font-weight="650" fill="${k.title}" letter-spacing="-0.1">${esc(l)}</text>`; ty += tfs * 1.25; }
  ty += 5 - tfs * 0.1;
  for (const l of sl) { s += `<text x="${x + pad}" y="${ty.toFixed(1)}" font-family="${UI}" font-size="${sfs}" fill="${k.sub}">${esc(l)}</text>`; ty += sfs * 1.38; }
  return s;
}
const text = (x, y, t, o = {}) => `<text x="${x}" y="${y}" font-family="${o.font ?? UI}" font-size="${o.fs ?? 13}" font-weight="${o.w ?? 400}" fill="${o.fill ?? C.ink2}"${o.anchor ? ` text-anchor="${o.anchor}"` : ''}${o.ls ? ` letter-spacing="${o.ls}"` : ''}>${esc(t)}</text>`;
const lines = (x, y, arr, o = {}) => arr.map((t, i) => text(x, y + i * (o.lh ?? (o.fs ?? 13) * 1.4), t, o)).join('');
const label = (x, y, t, fill = C.copperText) => text(x, y, t.toUpperCase(), { fs: 11, w: 700, fill, ls: 1 });
function arrow(pts, o = {}) {
  const d = pts.map((p, i) => (i ? 'L' : 'M') + p[0] + ' ' + p[1]).join(' ');
  const col = o.color ?? C.ink2;
  return `<path d="${d}" fill="none" stroke="${col}" stroke-width="${o.sw ?? 1.6}" ${o.dash ? `stroke-dasharray="${o.dash}"` : ''} marker-end="url(#ah-${o.m ?? 'ink'})" ${o.both ? `marker-start="url(#as-${o.m ?? 'ink'})"` : ''} stroke-linejoin="round"/>`;
}
function pill(x, y, t, o = {}) {
  const fs = o.fs ?? 11.5; const w = o.w ?? t.length * fs * 0.56 + 18;
  return `<rect x="${x - (o.center ? w / 2 : 0)}" y="${y - 11}" width="${w}" height="22" rx="11" fill="${o.fill ?? C.paper}" stroke="${o.stroke ?? C.line}"/>` +
    text(x + (o.center ? 0 : w / 2), y + 4, t, { fs, w: 560, fill: o.color ?? C.ink2, anchor: 'middle', font: o.mono ? MONO : UI });
}
function doc(w, h, title, sub, body, o = {}) {
  const marker = (id, col, start) => `<marker id="${id}" viewBox="0 0 10 10" refX="${start ? 1.5 : 8.5}" refY="5" markerWidth="7.5" markerHeight="7.5" orient="${start ? 'auto-start-reverse' : 'auto'}"><path d="M1 1.5 L8.5 5 L1 8.5" fill="none" stroke="${col}" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></marker>`;
  return `<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}" font-family="${UI}">
<defs>${marker('ah-ink', C.ink2)}${marker('as-ink', C.ink2, 1)}${marker('ah-copper', C.copper)}${marker('as-copper', C.copper, 1)}${marker('ah-green', C.green2)}${marker('as-green', C.green2, 1)}</defs>
<rect width="${w}" height="${h}" fill="${C.paper}"/>
<g transform="translate(60 46)"><path d="M17 3.700C10.200 9.400 6.900 17.900 8.900 29.800" stroke="${C.green}" stroke-width="3.400" fill="none" stroke-linecap="round"/><path d="M17 3.700c6.800 5.700 10.100 14.200 8.100 26.100" stroke="${C.green}" stroke-width="3.400" fill="none" stroke-linecap="round"/><path d="M11.900 21.500c3.300-2.100 6.900-2.100 10.200 0" stroke="${C.copper}" stroke-width="3.400" fill="none" stroke-linecap="round"/></g>
${text(108, 76, title, { font: DISPLAY, fs: 32, w: 650, fill: C.ink, ls: -0.8 })}
${text(109, 102, sub, { fs: 14.5, fill: C.ink2 })}
${o.legend === false ? '' : legend(w - 60)}
${body}
</svg>
`;
}
function legend(right) {
  const items = [['alder', 'Alder builds this'], ['rust', 'Reused · Rust upstream'], ['up', 'Reused · other upstream']];
  let x = right - 560, s = '';
  for (const [k, t] of items) {
    s += `<rect x="${x}" y="58" width="18" height="18" rx="5" fill="${KIND[k].fill}" stroke="${KIND[k].stroke}" stroke-width="1.25"/>` + text(x + 26, 72, t, { fs: 12.5, w: 540, fill: C.ink });
    x += 44 + t.length * 6.6;
  }
  return s;
}

// ---------------------------------------------------------------- 1. stack
{
  const W = 1600, left = 60, bx = 262, bw = W - 60 - bx, rowH = 96, gap = 14; let y = 140, body = '';
  const rows = [
    ['Apps', ['What people install', 'and work in'], [
      ['Flatpak apps', 'Flathub: browsers, GTK and Electron apps, each sandboxed', 'up', 2],
      ['GNOME apps, Ghostty, Bazaar', 'Files, Text Editor, the terminal and the store, in Alder’s colours', 'up', 2.2],
      ['Alder apps', 'Settings, Welcome, updates, installer. GTK 4 and libadwaita', 'alder', 1.8],
      ['Groves', 'development environments on rootless Podman. On Flathub first', 'alder', 1.7]]],
    ['Shell', ['Everything on screen', 'that is not an app'], [
      ['Taskbar', 'pinned and running apps, status, clock', 'alder', 1],
      ['Launcher', 'apps, files, settings, windows', 'alder', 1],
      ['Notifications', 'toasts and the notification centre', 'alder', 1],
      ['Quick settings', 'network, sound, power, do not disturb', 'alder', 1],
      ['KWin effects, decoration', 'window motion, title bars, overview look', 'alder', 1.25],
      ['Lock and login', 'QML themes for KDE’s locker and login', 'alder', 1.1]]],
    ['Design system', ['One look, shared by', 'every toolkit'], [
      ['alder-theme-bridges', 'tokens.json → stylesheet, GTK and KDE colours, QML constants, Ghostty and VS Code themes', 'alder', 2.4],
      ['GTK 4 + libadwaita', 'the toolkit of the shell and the apps, through gtk4-rs and Relm4, with gtk4-layer-shell', 'up', 2.1],
      ['Appearance service', 'one writer applies style and accent everywhere', 'alder', 1.6]]],
    ['Session services', ['Long-lived and', 'restartable'], [
      ['Notification service', 'org.freedesktop.Notifications, history, do not disturb', 'alder', 1.5],
      ['alder-update', 'stages OS images and Flatpak updates, offers rollback', 'alder', 1.5],
      ['Plasma’s services', 'PowerDevil, KScreen, portal backend, polkit agent, locker, login manager. No plasmashell', 'up', 2],
      ['Platform daemons', 'PipeWire, WirePlumber, NetworkManager, BlueZ, UPower, xdg-desktop-portal', 'up', 2.1]]],
    ['Compositor', ['Windows, input,', 'outputs, colour'], [
      ['KWin', 'Unmodified. HDR and colour management, fractional scaling, VRR, screen capture, gestures, input methods, session restore', 'dark', 3.2],
      ['alder-kwin', 'one adapter crate for the window list, virtual desktops and activation; the only Alder code that speaks to KWin', 'alder', 2.2],
      ['Xwayland', 'legacy X11 apps', 'up', 1]]],
    ['OS image', ['One signed image,', 'updated atomically'], [
      ['Fedora bootc base', 'kernel, systemd, glibc, Mesa, firmware, SELinux policy', 'up', 2.2],
      ['bootc', 'A/B deployments, rollback, OCI registry transport', 'rust', 1.7],
      ['Alder image recipe', 'Containerfile, package set, defaults, branding, CI, signing', 'alder', 2.1],
      ['Flatpak + runtimes', 'apps update on their own', 'up', 1.4]]],
    ['Hardware', ['A few machines,', 'tuned and measured'], [
      ['x86-64 UEFI', 'Secure Boot through Fedora’s signed shim and kernel', 'up', 1.6],
      ['AMD and Intel graphics', 'Mesa, in the base image', 'up', 1.4],
      ['NVIDIA variant', 'separate image with signed modules, after the MVP', 'ghost', 1.6],
      ['Reference machines', 'two laptops and a desktop: tuned, measured, photographed', 'alder', 1.8]]],
  ];
  for (const [name, cap, boxes] of rows) {
    body += text(left, y + 34, name, { fs: 17, w: 650, fill: C.ink, ls: -0.2 }) + lines(left, y + 56, cap, { fs: 12.5, fill: C.ink3 });
    const total = boxes.reduce((a, b) => a + b[3], 0); const g = 12; const unit = (bw - g * (boxes.length - 1)) / total; let x = bx;
    for (const [t, s, k, wgt] of boxes) { const w = unit * wgt; body += box(Math.round(x), y, Math.round(w), rowH, t, s, k); x += w + g; }
    y += rowH + gap;
    body += `<line x1="${left}" y1="${y - gap / 2}" x2="${left + 170}" y2="${y - gap / 2}" stroke="${C.line}"/>`;
  }
  body += `<rect x="${left}" y="${y + 8}" width="${W - 120}" height="54" rx="12" fill="${C.sunken}"/>` +
    text(left + 22, y + 41, 'Copper is what Alder writes: Rust for the shell, the apps and the services, and small QML pieces inside KWin. Everything else is upstream work that Alder integrates, tunes, tests and ships.', { fs: 14, fill: C.ink, w: 500 });
  fs.writeFileSync(path.join(outDir, '01-build-vs-reuse.svg'), doc(W, y + 92, 'What Alder builds, and what it stands on', 'The stack, from the hardware up. A small team owns the copper boxes and nothing else.', body));
}

// ---------------------------------------------------------------- 2. session
{
  const W = 1600, H = 990; let b = '';
  // login band
  b += label(60, 150, 'Sign-in');
  const ly = 164, lh = 72;
  b += box(60, ly, 230, lh, 'Login manager', 'KDE’s, with PAM', 'up') + box(330, ly, 250, lh, 'Login theme', 'QML, generated from the tokens', 'alder') +
    box(620, ly, 250, lh, 'logind session', 'seat, runtime dir, user manager', 'up') + box(910, ly, 300, lh, 'Alder session', 'starts KWin and the services, without plasmashell', 'alder') +
    box(1250, ly, 290, lh, 'systemd --user', 'supervises every shell process; a crash restarts one unit', 'up');
  b += arrow([[290, ly + 36], [326, ly + 36]]) + arrow([[580, ly + 36], [616, ly + 36]]) + arrow([[870, ly + 36], [906, ly + 36]]) + arrow([[1210, ly + 36], [1246, ly + 36]]);
  // middle
  const my = 300;
  b += label(60, my, 'Alder shell · restartable');
  b += `<rect x="60" y="${my + 14}" width="400" height="388" rx="16" fill="none" stroke="${C.copperLine}" stroke-dasharray="6 6" stroke-width="1.25"/>`;
  const sh = [['Taskbar', 'GTK 4 on layer-shell, one per output'], ['Launcher', 'layer-shell overlay, keyboard-exclusive'], ['Notifications', 'toasts and the notification centre'], ['Quick settings · OSD', 'panels anchored to the taskbar'], ['Effects · decoration · lock theme', 'QML and JS, loaded by KWin and its locker']];
  sh.forEach(([t, s], i) => { b += box(78, my + 30 + i * 72, 364, 60, t, s, 'alder', { tfs: 14.5, sfs: 12 }); });
  // compositor
  b += box(620, my + 60, 360, 250, 'KWin', 'The only process that touches the GPU, input devices and outputs. Owns focus, stacking, virtual desktops, colour and the final frame. Runs Alder’s effects and draws its decorations. Enforces the lock.', 'dark', { tfs: 24, sfs: 13.5, pad: 26, r: 16 });
  b += box(620, my + 326, 360, 76, 'alder-kwin', 'the only Alder code that speaks to KWin', 'alder');
  // apps
  b += label(1140, my, 'Applications', C.ink2);
  b += `<rect x="1140" y="${my + 14}" width="400" height="388" rx="16" fill="none" stroke="${C.line}" stroke-dasharray="6 6" stroke-width="1.25"/>`;
  const ap = [['Alder apps and Groves', 'GTK 4 and libadwaita, Alder’s stylesheet', 'alder'], ['GTK 4 and libadwaita apps', 'generated colours, accent, fonts, icons', 'up'], ['GTK 3 apps', 'adw-gtk3 with the same colours', 'up'], ['Electron and Chromium', 'portal: light and dark; text tuned to match', 'up'], ['X11 apps', 'through Xwayland, scaled by the compositor', 'up']];
  ap.forEach(([t, s, k], i) => { b += box(1158, my + 30 + i * 72, 364, 60, t, s, k, { tfs: 14.5, sfs: 12 }); });
  // arrows shell<->comp and apps<->comp
  b += arrow([[464, my + 150], [616, my + 150]], { both: true, m: 'copper', color: C.copper });
  b += pill(540, my + 106, 'layer-shell', { center: true, mono: true }) + pill(540, my + 190, 'effects API', { center: true, mono: true }) + pill(540, my + 216, 'decoration API', { center: true, mono: true });
  b += arrow([[464, my + 364], [616, my + 364]], { both: true, m: 'copper', color: C.copper });
  b += pill(540, my + 326, 'window list', { center: true, mono: true }) + pill(540, my + 402, 'virtual desktops', { center: true, mono: true });
  b += arrow([[1136, my + 180], [984, my + 180]], { both: true });
  b += pill(1060, my + 138, 'xdg-shell', { center: true, mono: true }) + pill(1060, my + 220, 'fractional-scale', { center: true, mono: true }) + pill(1060, my + 246, 'xdg-decoration', { center: true, mono: true });
  // bus
  const by = 740;
  b += label(470, by, 'Session and system bus · D-Bus', C.ink2);
  b += `<rect x="60" y="${by + 14}" width="1480" height="10" rx="5" fill="${C.green2}" opacity=".85"/>`;
  const sv = [['Notification service', 'receives, groups, stores; shell only presents', 'alder'], ['alder-update', 'bootc + Flatpak; staged, verified, reversible', 'alder'], ['Appearance service', 'style, accent, fonts → GTK, KDE, portal', 'alder'], ['Desktop portals', 'file chooser, screen cast, colour scheme', 'up'], ['PipeWire · WirePlumber', 'audio and screen-capture streams', 'up'], ['NetworkManager · BlueZ · UPower', 'connectivity and power state', 'up']];
  const sw = (1480 - 5 * 12) / 6;
  sv.forEach(([t, s, k], i) => { const x = 60 + i * (sw + 12); b += box(Math.round(x), by + 54, Math.round(sw), 96, t, s, k, { tfs: 14, sfs: 12, pad: 14 }) + `<line x1="${x + sw / 2}" y1="${by + 24}" x2="${x + sw / 2}" y2="${by + 54}" stroke="${C.green2}" stroke-width="1.6"/>`; });
  b += arrow([[270, my + 402], [270, by + 10]], { both: true, m: 'copper', color: C.copper }) + text(284, my + 432, 'status and commands', { fs: 12, fill: C.copperText, w: 540 });
  b += arrow([[1330, my + 402], [1330, by + 10]], { both: true }) + text(1344, my + 432, 'portal requests', { fs: 12, w: 540 });
  b += arrow([[800, my + 402], [800, by + 10]], { dash: '4 5' }) + text(814, my + 432, 'capture frames → PipeWire', { fs: 12, w: 540 });
  b += text(60, H - 34, 'Restart rule: any copper box can crash or be upgraded without closing a window. The compositor and the apps never depend on the shell being alive.', { fs: 13.5, fill: C.ink, w: 500 });
  fs.writeFileSync(path.join(outDir, '02-session-architecture.svg'), doc(W, H, 'The running session', 'Who talks to whom after sign-in. The shell is a set of ordinary Wayland clients; KWin is the only privileged process.', b));
}

// ---------------------------------------------------------------- 3. image pipeline
{
  const W = 1600, H = 884; let b = '';
  const step = (x, y, w, n, t, s, k = 'up', h = 132) => box(x, y, w, h, t, s, k, { top: true, pad: 18 }) + `<circle cx="${x + w - 24}" cy="${y + 24}" r="12" fill="${k === 'dark' ? '#FFFFFF22' : C.sunken}"/>` + text(x + w - 24, y + 28.500, n, { fs: 12, w: 700, anchor: 'middle', fill: k === 'dark' ? '#fff' : C.ink2 });
  b += label(60, 150, 'Build and release · GitHub Actions');
  const y1 = 166, w = 272, g = 30; const xs = i => 60 + i * (w + g);
  b += step(xs(0), y1, w, '1', 'One repository', 'Containerfile, Rust workspace, tokens, defaults. A pull request is the only way in.', 'alder');
  b += step(xs(1), y1, w, '2', 'Build', 'Stage 1 compiles the Alder crates. Stage 2 is FROM fedora-bootc plus a pinned package set and the binaries.', 'alder');
  b += step(xs(2), y1, w, '3', 'Candidate image', 'OCI image pushed to the registry by digest and signed with cosign. The digest is the release.', 'rust');
  b += step(xs(3), y1, w, '4', 'Qualify', 'In a VM: install, update A → B, roll back to A, shell smoke tests, renders compared with the mockups.', 'alder');
  b += step(xs(4), y1, w, '5', 'Promote', 'Move :stable to the tested digest. Build the installer ISO from the same digest.', 'dark');
  for (let i = 0; i < 4; i++) b += arrow([[xs(i) + w + 3, y1 + 66], [xs(i + 1) - 4, y1 + 66]]);
  b += label(60, 378, 'On the machine', C.ink2);
  const y2 = 394;
  b += step(xs(0), y2, w, '6', 'Install', 'ISO runs bootc install: EFI partition, LUKS2 root, the image as deployment A. Works offline.', 'up');
  b += step(xs(1), y2, w, '7', 'Run', '/usr is the read-only image. /etc is merged per deployment. /var and /home persist.', 'up');
  b += step(xs(2), y2, w, '8', 'Stage an update', 'alder-update pulls the new digest in the background, verifies the signature and stages deployment B.', 'alder');
  b += step(xs(3), y2, w, '9', 'Restart into B', 'One notification, no forced reboot. A stays on disk as the previous deployment.', 'rust');
  b += step(xs(4), y2, w, '10', 'Roll back', 'Pick A in the boot menu or in Settings → System Updates. Home and app data are untouched.', 'rust');
  for (let i = 0; i < 4; i++) b += arrow([[xs(i) + w + 3, y2 + 66], [xs(i + 1) - 4, y2 + 66]]);
  b += arrow([[xs(4) + w / 2, y1 + 136], [xs(4) + w / 2, y1 + 178], [xs(0) + w / 2, y1 + 178], [xs(0) + w / 2, y2 - 4]], { m: 'green', color: C.green2 }) + pill(xs(2) + w / 2, y1 + 178, 'installer ISO and :stable tag', { center: true, color: C.green });
  b += `<path d="M${xs(4) + w / 2} ${y2 + 136} V ${y2 + 166} H ${xs(1) + w / 2} V ${y2 + 138}" fill="none" stroke="${C.ink2}" stroke-width="1.6" stroke-dasharray="4 5" marker-end="url(#ah-ink)"/>` + pill(xs(3), y2 + 166, 'next release', { center: true });
  // lower strip
  const y3 = 628;
  b += label(60, y3, 'Beside the image', C.ink2);
  b += box(60, y3 + 16, 480, 104, 'Apps: Flatpak', 'Installed and updated per user from Flathub, independent of the OS release. A broken app update never blocks an OS update, and the reverse.', 'up', { top: true, pad: 18 });
  b += box(560, y3 + 16, 480, 104, 'Development: Groves', 'Ubuntu, Fedora, Arch or Debian environments in rootless Podman, each with its own home, managed by Groves. The host stays small and identical on every machine.', 'up', { top: true, pad: 18 });
  b += box(1060, y3 + 16, 480, 104, 'Later: sealed boot', 'Signed UKI + systemd-boot + composefs, binding the root filesystem digest into the boot chain. Adopt it when Fedora ships it, not before.', 'ghost', { top: true, pad: 18 });
  b += text(60, H - 60, 'Alder maintains a Containerfile, a package list and its defaults. It does not maintain a distribution: the kernel, security updates and the signed boot chain come from the base.', { fs: 13.5, fill: C.ink, w: 500 });
  b += text(60, H - 36, 'First proof: two images, A → B → A in one QEMU VM, with a user file surviving both transitions and an interrupted download leaving A usable.', { fs: 13.5, fill: C.ink2 });
  fs.writeFileSync(path.join(outDir, '03-image-and-updates.svg'), doc(W, H, 'From a commit to an updated machine', 'The OS is one container image. CI builds and tests it; machines pull it, stage it and can always go back.', b));
}

// ---------------------------------------------------------------- 4. roadmap
{
  const W = 1600, H = 888; let b = '';
  const x0 = 250, x1 = 1540, months = 26, mw = (x1 - x0) / months, top = 168;
  const X = m => x0 + m * mw;
  const phases = [[0, 2, 'Phase 0', 'Prove it'], [2, 6, 'M1', 'Alpha: the author lives in it'], [6, 10, 'M2', 'MVP: public beta'], [10, 24, '1.0', 'Polish'], [24, 26, '', 'Maintain']];
  phases.forEach(([a, z, n, t], i) => {
    b += `<rect x="${X(a) + 3}" y="${top}" width="${X(z) - X(a) - 6}" height="${H - top - 62}" rx="14" fill="${i % 2 ? C.sunken : '#F2EEE5'}" opacity="${i === 4 ? .5 : 1}"/>`;
    b += text(X(a) + 16, top + 26, n.toUpperCase(), { fs: 11, w: 700, fill: C.copperText, ls: 1 }) + wrap(t, X(z) - X(a) - 28, 15, .56).map((l, j) => text(X(a) + 16, top + 48 + j * 19, l, { fs: 15, w: 650, fill: C.ink })).join('');
  });
  for (let m = 0; m <= months; m += 2) b += text(X(m), top - 10, m === 0 ? 'month 0' : String(m), { fs: 11.5, fill: C.ink3, anchor: m === 0 ? 'start' : 'middle' });
  const tracks = [
    ['Groves', [[0, 4, 'Groves 0.1 on Flathub', 'alder'], [4, 10, 'Groves 1.0; preinstalled on Alder', 'alder'], [10, 24, 'own init for curated images, translations, upkeep', 'alder']]],
    ['Image and release', [[0, 2, 'A→B→A', 'alder'], [2, 6, 'CI, signing, installer image, background staging', 'alder'], [6, 10, 'update UI, rollback, release notes', 'alder'], [10, 24, 'installer, first run, sealed boot when upstream is ready', 'alder']]],
    ['Shell', [[0, 2, 'taskbar gate', 'alder'], [2, 6, 'taskbar, launcher, toasts, quick settings', 'alder'], [6, 10, 'notification centre, live previews, app grid', 'alder'], [10, 24, 'gestures, session restore, docking, every keyboard path', 'alder']]],
    ['KWin and design system', [[0, 2, 'effect, lock', 'alder'], [2, 6, 'stylesheet, bridges, effects, frost', 'alder'], [6, 24, 'overview, decoration, dark, the “looks right” matrix, every state drawn', 'alder']]],
    ['Apps and settings', [[2, 6, 'Ghostty, Bazaar, GNOME apps', 'alder'], [6, 10, 'Alder’s Settings, Welcome', 'alder'], [10, 24, 'Settings complete, curated Flatpak set, third-party Qt', 'alder']]],
    ['Polish', [[0, 2, 'text lab, rig', 'alder'], [2, 6, 'first laptop tuned', 'alder'], [6, 10, 'budgets met on two machines', 'alder'], [10, 24, 'accessibility, input methods, translations, third machine, docs', 'alder']]],
  ];
  let y = top + 92;
  for (const [name, bars] of tracks) {
    b += text(60, y + 27, name, { fs: 15, w: 650, fill: C.ink });
    for (const [a, z, t, k] of bars) {
      const w = X(z) - X(a) - 8; const K = KIND[k]; const tl = wrap(t, w - 20, 12, .52).slice(0, 2);
      b += `<rect x="${X(a) + 4}" y="${y}" width="${w}" height="44" rx="9" fill="${K.fill}" stroke="${K.stroke}" stroke-width="1.25"/>`;
      tl.forEach((l, j) => { b += text(X(a) + 14, y + (tl.length === 1 ? 27 : 19) + j * 15, l, { fs: 12, w: 540, fill: K.title }); });
    }
    y += 62;
  }
  // milestones
  const ms = [[2, 'M0', 'Five gates answered; the image updates and rolls back'], [6, 'M1', 'Author daily-drives it on the first reference laptop'], [10, 'M2', 'Public beta; 50–200 outside users'], [24, 'M3', 'Alder 1.0']];
  const myy = y + 26;
  b += `<line x1="${x0}" y1="${myy}" x2="${x1}" y2="${myy}" stroke="${C.ink3}" stroke-width="1.5"/>` + text(60, myy + 5, 'Milestones', { fs: 15, w: 650, fill: C.ink });
  ms.forEach(([m, n, t], i) => {
    const x = X(m); b += `<path d="M${x} ${myy - 11} l11 11 l-11 11 l-11 -11 Z" fill="${C.copper}"/>` + text(x, myy + 4, n.slice(1), { fs: 10.5, w: 700, fill: '#fff', anchor: 'middle' });
    const tl = wrap(t, i === 3 ? 120 : 210, 12, .52); const ax = i === 3 ? x - 16 : x + 18; 
    tl.forEach((l, j) => { b += text(ax, myy + 30 + j * 15 - (i === 3 ? 0 : 0), l, { fs: 12, w: j === 0 ? 600 : 500, fill: C.ink, anchor: i === 3 ? 'end' : 'start' }); });
  });
  // team
  const ty = myy + 84;
  b += text(60, ty + 24, 'Team', { fs: 15, w: 650, fill: C.ink });
  const team = [[0, 6, '1–2 engineers. Design by the owner.', 1.5], [6, 10, '2–3 engineers', 2.5], [10, 24, '4–5 people: 3 Rust engineers, 1 designer, 1 release and QA', 4.5], [24, 26, '3–4', 3.5]];
  team.forEach(([a, z, t, n]) => {
    b += `<rect x="${X(a) + 4}" y="${ty}" width="${X(z) - X(a) - 8}" height="38" rx="9" fill="${C.green}" opacity="${0.35 + n * 0.14}"/>` + text(X(a) + 16, ty + 24, t, { fs: 12.5, w: 600, fill: '#fff' });
  });
  b += text(60, H - 26, 'About 2 person-years to the MVP and 6–9 to 1.0. Groves 0.1 is about 0.3 person-years, in parallel, and ships first. Estimates, not measurements.', { fs: 13.5, fill: C.ink, w: 500 });
  fs.writeFileSync(path.join(outDir, '04-roadmap.svg'), doc(W, H, 'Roadmap', 'Groves ships first; then four phases, each ending in something a person can use. Months are elapsed time from the first commit.', b));
}
console.log('wrote diagrams');

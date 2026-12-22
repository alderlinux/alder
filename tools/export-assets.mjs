// Exports standalone SVG assets from the mockup kit: wallpapers, app icons, the Alder mark and the
// symbolic icons used by the Rust spike. The app icons Alder ships are copied from the same export.
// Usage: node export-assets.mjs [--check]   (--check writes nothing and fails when a file differs)
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';
const here = path.dirname(fileURLToPath(import.meta.url));
const src = path.join(here, '../design/mockups/src');
const ctx = { window: { ALDER_GRAIN: true }, console };
ctx.window.window = ctx.window;
vm.createContext(ctx);
for (const f of ['icons.js', 'kit.js']) vm.runInContext(fs.readFileSync(path.join(src, f), 'utf8'), ctx);
const { Alder, ICONS } = ctx.window;

const root = path.join(here, '..');
const out = path.join(root, 'design/assets');
const check = process.argv.includes('--check');
const stale = [];
function write(file, content) {
  if (check) {
    if (!fs.existsSync(file) || fs.readFileSync(file, 'utf8') !== content) stale.push(path.relative(root, file));
    return;
  }
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, content);
}

// Where each shipped app's hicolor icon lives. Welcome's is under image/rootfs with its desktop file.
const hicolor = (dir, app) => path.join(root, dir, 'hicolor/scalable/apps', `dev.alderlinux.${app}.svg`);
const SHIPPED = {
  files: hicolor('apps/files/data/icons', 'Files'),
  terminal: hicolor('apps/terminal/data/icons', 'Terminal'),
  editor: hicolor('apps/editor/data/icons', 'Editor'),
  settings: hicolor('apps/settings/data/icons', 'Settings'),
  monitor: hicolor('apps/monitor/data/icons', 'Monitor'),
  groves: hicolor('apps/groves/data/icons', 'Groves'),
  welcome: hicolor('image/rootfs/usr/share/icons', 'Welcome'),
};
// What the kit draws of the system's apps and windows (#1374), under the icon name each one's launcher asks for.
// Alder's theme draws them; the apps are unchanged. KDE System Settings stands in for Alder's Settings (#148).
// Vendor marks (Chrome, VS Code, Bazaar) and anything the kit has no drawing of are not listed.
const THEMED = {
  settings: 'systemsettings',
  accounts: 'gnome-online-accounts-gtk',
  // The portal that draws file pickers and permission questions asks for KDE's mark by this name (#1392).
  dialog: 'kde',
  calc: 'org.gnome.Calculator',
  camera: 'org.gnome.Snapshot',
  characters: 'org.gnome.Characters',
  contacts: 'org.gnome.Contacts',
  disks: 'org.gnome.DiskUtility',
  documents: 'org.gnome.Papers',
  logs: 'org.gnome.Logs',
  remote: 'org.gnome.Connections',
  scanner: 'org.gnome.SimpleScan',
  usage: 'org.gnome.baobab',
  calendar: 'org.gnome.Calendar',
  clock: 'org.gnome.clocks',
  maps: 'org.gnome.Maps',
  music: 'org.gnome.Music',
  photos: 'org.gnome.Loupe',
  video: 'org.gnome.Showtime',
  weather: 'org.gnome.Weather',
};
const themed = name => path.join(root, 'image/rootfs/usr/share/icons/Alder/scalable/apps', `${name}.svg`);
for (const mood of ['dawn', 'dusk', 'night']) write(path.join(out, 'wallpapers', `fen-${mood}.svg`), Alder.wallpaper(mood, 3840, 2400, 11) + '\n');
for (const k of Object.keys(Alder.APPS)) {
  // Stand-ins for other people's apps are not Alder's artwork, and an alias is a second name for one drawing.
  if (Alder.APPS[k].placeholder || Alder.APPS[k].alias) continue;
  const svg = Alder.appIcon(k, 256).replace('<svg class="app-icon"', '<svg xmlns="http://www.w3.org/2000/svg"');
  // Qt's SVG renderer (KWin, System Settings) ignores clipPath, which would leave the tile square. So the
  // tile is filled as the squircle itself; the gradient keeps the 48-unit span the clipped square gave it.
  const sq = svg.match(/<clipPath id="ai\d+c"><path d="([^"]+)"/)[1];
  const file = svg
    .replace(/(<linearGradient id="ai\d+") x1="0" y1="0" x2="0" y2="1"/, '$1 gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="0" y2="48"')
    .replace(/(<g clip-path="[^"]+">)<rect width="48" height="48" fill="(url\(#ai\d+\))"\/>/, `<path d="${sq}" fill="$2"/>$1`)
    .replace(/\n\s+/g, '\n') + '\n';
  write(path.join(out, 'app-icons', `${k}.svg`), file);
  const to = [SHIPPED[k], THEMED[k] && themed(THEMED[k])].filter(Boolean);
  if (!to.length) continue;
  // An installed icon draws itself: no font, no colour from the theme, nothing loaded from elsewhere.
  const bad = file.match(/<text|currentColor|href=|url\((?!#)/);
  if (bad) throw new Error(`${k}: a shipped app icon may not contain ${bad[0]}`);
  for (const f of to) write(f, file);
}
const markSvg = (c, a) => Alder.mark(256, c, a).replace('<svg class="i mark"', '<svg xmlns="http://www.w3.org/2000/svg"');
write(path.join(out, 'alder-mark.svg'), markSvg('#1F3A2E', '#B85C2A') + '\n');
write(path.join(out, 'alder-mark-light.svg'), markSvg('#F4EEDF', '#E08A52') + '\n');
for (const n of ['search', 'wifi', 'volume-2', 'battery-medium', 'plus', 'chevron-right', 'file-text', 'monitor', 'terminal', 'layout-grid', 'file', 'settings', 'app-window', 'zap', 'corner-down-left']) {
  write(path.join(out, 'symbolic', `${n}.svg`),
    `<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#1D2320" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[n]}</svg>\n`);
}
if (stale.length) {
  console.error(`stale, run node tools/export-assets.mjs:\n  ${stale.join('\n  ')}`);
  process.exit(1);
}
console.log(check ? 'exported assets are current' : `exported assets to ${out}`);
